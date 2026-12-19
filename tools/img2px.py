# SPDX-License-Identifier: GPL-3.0-only
"""Convert a PNG from local_art_scratch/ into an adapted FF9 card sprite (.px v3)."""

import argparse
import json
import struct
import sys
import zlib
from collections import Counter, deque
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
GRID_SIZES = ((32, 40), (16, 20))
PALETTE_KEYS = "ABCDEFGHIJKLMNOPQRSTUVWX"


def decode_png(path):
    raw = path.read_bytes()
    if raw[:8] != b"\x89PNG\r\n\x1a\n":
        raise ValueError("input is not a PNG file")
    offset, compressed, palette, transparency = 8, bytearray(), [], b""
    width = height = depth = color_type = interlace = None
    while offset < len(raw):
        size = struct.unpack(">I", raw[offset:offset + 4])[0]
        kind = raw[offset + 4:offset + 8]
        data = raw[offset + 8:offset + 8 + size]
        offset += size + 12
        if kind == b"IHDR":
            width, height, depth, color_type, compression, filtering, interlace = struct.unpack(">IIBBBBB", data)
            if depth != 8 or interlace != 0 or compression != 0 or filtering != 0:
                raise ValueError("PNG must use 8-bit, non-interlaced samples")
        elif kind == b"IDAT":
            compressed.extend(data)
        elif kind == b"PLTE":
            palette = [tuple(data[index:index + 3]) for index in range(0, len(data), 3)]
        elif kind == b"tRNS":
            transparency = data
        elif kind == b"IEND":
            break
    channel_counts = {0: 1, 2: 3, 3: 1, 4: 2, 6: 4}
    if color_type not in channel_counts or not width or not height:
        raise ValueError("PNG color type or dimensions are unsupported")
    channels = channel_counts[color_type]
    stride = width * channels
    decoded = zlib.decompress(compressed)
    rows, cursor = [], 0
    previous = bytearray(stride)
    for _ in range(height):
        filter_type = decoded[cursor]
        cursor += 1
        scan = bytearray(decoded[cursor:cursor + stride])
        cursor += stride
        for index in range(stride):
            left = scan[index - channels] if index >= channels else 0
            up = previous[index]
            upper_left = previous[index - channels] if index >= channels else 0
            if filter_type == 1:
                scan[index] = (scan[index] + left) & 255
            elif filter_type == 2:
                scan[index] = (scan[index] + up) & 255
            elif filter_type == 3:
                scan[index] = (scan[index] + ((left + up) // 2)) & 255
            elif filter_type == 4:
                p = left + up - upper_left
                pa, pb, pc = abs(p - left), abs(p - up), abs(p - upper_left)
                predictor = left if pa <= pb and pa <= pc else up if pb <= pc else upper_left
                scan[index] = (scan[index] + predictor) & 255
            elif filter_type != 0:
                raise ValueError("unsupported PNG filter {}".format(filter_type))
        rows.append(scan)
        previous = scan
    pixels = []
    for row in rows:
        for x in range(width):
            sample = row[x * channels:(x + 1) * channels]
            if color_type == 6:
                rgba = tuple(sample)
            elif color_type == 2:
                rgba = (sample[0], sample[1], sample[2], 255)
            elif color_type == 0:
                rgba = (sample[0], sample[0], sample[0], 255)
            elif color_type == 4:
                rgba = (sample[0], sample[0], sample[0], sample[1])
            else:
                palette_index = sample[0]
                if palette_index >= len(palette):
                    raise ValueError("PNG palette index is out of range")
                color = palette[palette_index]
                alpha = transparency[palette_index] if palette_index < len(transparency) else 255
                rgba = color + (alpha,)
            pixels.append(rgba)
    return width, height, pixels


def remove_edge_background(width, height, pixels):
    opaque_edges = [pixels[index][:3] for index in range(width * height)
                    if index % width in (0, width - 1) or index // width in (0, height - 1)
                    if pixels[index][3] >= 128]
    if not opaque_edges:
        return pixels
    background = Counter(opaque_edges).most_common(1)[0][0]
    cleared = list(pixels)
    queue = deque()
    visited = set()
    for x in range(width):
        queue.extend((x, y) for y in (0, height - 1))
    for y in range(height):
        queue.extend((x, y) for x in (0, width - 1))
    while queue:
        x, y = queue.popleft()
        index = y * width + x
        if index in visited:
            continue
        visited.add(index)
        pixel = pixels[index]
        if pixel[3] < 128 or sum((pixel[i] - background[i]) ** 2 for i in range(3)) > 24 ** 2:
            continue
        cleared[index] = (0, 0, 0, 0)
        if x:
            queue.append((x - 1, y))
        if x + 1 < width:
            queue.append((x + 1, y))
        if y:
            queue.append((x, y - 1))
        if y + 1 < height:
            queue.append((x, y + 1))
    return cleared


def resize_contain(width, height, pixels, out_width, out_height):
    occupied = [index for index, pixel in enumerate(pixels) if pixel[3] >= 128]
    if not occupied:
        raise ValueError("PNG contains no visible pixels after background removal")
    left = min(index % width for index in occupied)
    right = max(index % width for index in occupied) + 1
    top = min(index // width for index in occupied)
    bottom = max(index // width for index in occupied) + 1
    box_width, box_height = right - left, bottom - top
    scale = min((out_width - 2) / box_width, (out_height - 2) / box_height)
    resized_width = max(1, round(box_width * scale))
    resized_height = max(1, round(box_height * scale))
    x0 = (out_width - resized_width) // 2
    y0 = (out_height - resized_height) // 2
    result = [(0, 0, 0, 0)] * (out_width * out_height)
    for y in range(resized_height):
        source_y = top + min(box_height - 1, y * box_height // resized_height)
        for x in range(resized_width):
            source_x = left + min(box_width - 1, x * box_width // resized_width)
            result[(y0 + y) * out_width + x0 + x] = pixels[source_y * width + source_x]
    return result


def quantize(grids):
    colors = Counter(pixel[:3] for grid in grids for pixel in grid if pixel[3] >= 128)
    palette = [color for color, _ in colors.most_common(24)]
    if not palette:
        raise ValueError("image quantized to an empty palette")
    def nearest(pixel):
        return min(range(len(palette)), key=lambda index: sum((pixel[channel] - palette[index][channel]) ** 2 for channel in range(3)))
    indexed = []
    for grid in grids:
        indexed.append([None if pixel[3] < 128 else nearest(pixel[:3]) for pixel in grid])
    return palette, indexed


def format_sprite(card_id, slug, source, palette, indexed):
    lines = [
        "# Unofficial fan adaptation of Final Fantasy IX imagery; NOT covered by GPL-3.0-only",
        "# Source reference: local art scratch conversion input",
        "format: px3",
        "id: {}".format(card_id),
        "slug: {}".format(slug),
        "source: {}".format(source),
        "style: pixel art",
        "---palette---",
    ]
    for index, (red, green, blue) in enumerate(palette):
        lines.append("{}=#{:02X}{:02X}{:02X}".format(PALETTE_KEYS[index], red, green, blue))
    for (width, height), grid in zip(GRID_SIZES, indexed):
        lines.append("---{}x{}---".format(width, height))
        for y in range(height):
            row = grid[y * width:(y + 1) * width]
            lines.append("".join("." if color is None else PALETTE_KEYS[color] for color in row))
    return "\n".join(lines) + "\n"


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("input", type=Path, help="PNG located under local_art_scratch/")
    parser.add_argument("--id", type=int, required=True, help="1-based card-book number, 1..100")
    parser.add_argument("--slug", required=True, help="lowercase card slug, without numeric prefix")
    parser.add_argument("--source", choices=("adapted-ffrk", "adapted-ff9-ps1"), default="adapted-ffrk")
    parser.add_argument("--out", type=Path, help="output .px path (default: assets/sprites/cards/NNN_slug.px)")
    args = parser.parse_args(argv)
    if not 1 <= args.id <= 100:
        parser.error("--id must be a 1-based card-book number in 1..100")
    if not args.slug or any(char not in "abcdefghijklmnopqrstuvwxyz0123456789_" for char in args.slug):
        parser.error("--slug must contain lowercase ASCII letters, digits, and underscores")
    source = args.input.resolve()
    scratch = (ROOT / "local_art_scratch").resolve()
    if source != scratch and scratch not in source.parents:
        parser.error("input must be inside local_art_scratch/")
    if source.suffix.lower() != ".png":
        parser.error("input must be a PNG")
    species_id = args.id - 1
    catalog_path = ROOT / "assets" / "data" / "cards.v1.json"
    catalog = json.loads(catalog_path.read_text(encoding="utf-8"))
    card = catalog["cards"][species_id]
    filename = "{:03d}_{}.px".format(args.id, args.slug)
    expected_sprite_key = "cards/" + filename
    if card["id"] != species_id or card["sprite_key"] != expected_sprite_key:
        parser.error("--id and --slug must match cards.v1.json sprite_key {!r}".format(card["sprite_key"]))
    output = args.out or ROOT / "assets" / "sprites" / "cards" / filename
    if output.suffix.lower() != ".px":
        parser.error("output path must end in .px")
    if output.name != filename:
        parser.error("output filename must match the 1-based card-book key {}".format(filename))
    try:
        width, height, pixels = decode_png(source)
        pixels = remove_edge_background(width, height, pixels)
        grids = [resize_contain(width, height, pixels, *dims) for dims in GRID_SIZES]
        palette, indexed = quantize(grids)
        output.parent.mkdir(parents=True, exist_ok=True)
        with output.open("w", encoding="utf-8", newline="\n") as stream:
            stream.write(format_sprite(species_id, filename[:-3], args.source, palette, indexed))
    except (OSError, ValueError, zlib.error, struct.error) as exc:
        print("img2px: {}".format(exc), file=sys.stderr)
        return 1
    print("Wrote {} ({}x{}, {} colors, transparent background).".format(output, 32, 40, len(palette)))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
