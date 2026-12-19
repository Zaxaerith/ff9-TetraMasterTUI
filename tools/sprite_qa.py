# SPDX-License-Identifier: GPL-3.0-only
"""Validate FF9 Tetra Master .px v3 sprites and their provenance manifest."""

import argparse
import json
import re
from pathlib import Path

try:
    import tomllib
except ImportError:
    tomllib = None

ROOT = Path(__file__).resolve().parent.parent
SPRITES = ROOT / "assets" / "sprites"
MANIFEST = ROOT / "assets" / "MANIFEST.toml"
SPDX = "SPDX-License-Identifier: GPL-3.0-only"
SOURCES = {"original-tmt", "adapted-ffrk", "adapted-ff9-ps1"}
GRID_RE = re.compile(r"^---(\d+)x(\d+)---$")
COLOR_RE = re.compile(r"^#[0-9a-fA-F]{6}$")
CARD_FILE_RE = re.compile(r"^(00[1-9]|0[1-9]\d|100)_([a-z0-9_]+)\.px$")


def load_card_catalog(errors):
    path = ROOT / "assets" / "data" / "cards.v1.json"
    try:
        document = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, UnicodeDecodeError, json.JSONDecodeError) as exc:
        errors.append("assets/data/cards.v1.json: {}".format(exc))
        return {}
    cards = document.get("cards") if isinstance(document, dict) else None
    if not isinstance(cards, list) or len(cards) != 100:
        errors.append("assets/data/cards.v1.json must contain exactly 100 cards")
        return {}
    by_sprite_key = {}
    for species_id, card in enumerate(cards):
        if not isinstance(card, dict) or card.get("id") != species_id:
            errors.append("cards[{}] must identify species_id {}".format(species_id, species_id))
            continue
        sprite_key = card.get("sprite_key")
        match = re.fullmatch(r"cards/(\d{3})_[a-z0-9_]+\.px", sprite_key or "")
        if match is None or int(match.group(1)) != species_id + 1:
            errors.append("cards[{}].sprite_key must use the 1-based {:03d} card-book number".format(species_id, species_id + 1))
            continue
        if sprite_key in by_sprite_key:
            errors.append("Duplicate cards.v1.json sprite_key: {}".format(sprite_key))
        by_sprite_key[sprite_key] = card
    return by_sprite_key


def parse_sprite(path, card_catalog):
    errors = []
    try:
        text = path.read_text(encoding="utf-8")
    except (OSError, UnicodeDecodeError) as exc:
        return {}, [], ["{}: {}".format(path.relative_to(ROOT).as_posix(), exc)]
    lines = text.splitlines()
    meta = {}
    comments = []
    section = "header"
    palette = {}
    grids = {}
    current = None
    for number, line in enumerate(lines, 1):
        stripped = line.strip()
        grid_match = GRID_RE.fullmatch(stripped)
        if stripped == "---palette---":
            if section != "header":
                errors.append("line {}: unexpected palette marker".format(number))
            section, current = "palette", None
        elif grid_match:
            dims = (int(grid_match.group(1)), int(grid_match.group(2)))
            if dims in grids:
                errors.append("line {}: duplicate grid {}x{}".format(number, *dims))
            grids.setdefault(dims, [])
            section, current = "grid", dims
        elif section == "header":
            if not stripped:
                continue
            if stripped.startswith("#"):
                comments.append(stripped)
            elif ":" in line:
                key, value = line.split(":", 1)
                key = key.strip()
                if key in meta:
                    errors.append("line {}: duplicate header field {}".format(number, key))
                meta[key] = value.strip()
            else:
                errors.append("line {}: invalid header line".format(number))
        elif section == "palette":
            if not stripped or stripped.startswith("#"):
                continue
            if "=" not in stripped:
                errors.append("line {}: palette entry must be KEY=#RRGGBB".format(number))
                continue
            key, color = (part.strip() for part in stripped.split("=", 1))
            if len(key) != 1 or ord(key) > 127 or not key.isprintable() or key == ".":
                errors.append("line {}: palette key must be one printable ASCII character other than '.'".format(number))
            if not COLOR_RE.fullmatch(color):
                errors.append("line {}: invalid palette color {}".format(number, color))
            if key in palette:
                errors.append("line {}: duplicate palette key {}".format(number, key))
            palette[key] = color
        elif current is not None:
            grids[current].append(line)

    rel = path.relative_to(ROOT).as_posix()
    source = meta.get("source", "")
    if meta.get("format") != "px3":
        errors.append("{}: format must be px3".format(rel))
    if source not in SOURCES:
        errors.append("{}: invalid or missing source".format(rel))
    elif source == "original-tmt":
        if not lines or lines[0].strip() != "# " + SPDX:
            errors.append("{}: original-tmt must start with GPL-3.0-only SPDX".format(rel))
    else:
        if SPDX in text:
            errors.append("{}: adapted sprite must not contain GPL SPDX".format(rel))
        comment = " ".join(comments).lower()
        if "unofficial" not in comment or ("fan adaptation" not in comment and "not covered by gpl" not in comment):
            errors.append("{}: adapted sprite needs an unofficial fan-adaptation notice".format(rel))
    slug = meta.get("slug", "")
    if not slug or slug != path.stem:
        errors.append("{}: slug must match filename stem".format(rel))
    if len(palette) > 24:
        errors.append("{}: palette has more than 24 colors".format(rel))
    if not palette:
        errors.append("{}: palette is empty".format(rel))
    if not grids:
        errors.append("{}: no pixel grids".format(rel))
    if path.parent.name == "cards":
        card_match = CARD_FILE_RE.fullmatch(path.name)
        if not card_match:
            errors.append("{}: card filename prefix must be a 1-based card-book number 001..100".format(rel))
        else:
            file_number = int(card_match.group(1))
            species_id = file_number - 1
            expected_key = "cards/" + path.name
            card = card_catalog.get(expected_key)
            if card is None:
                errors.append("{}: filename does not match any cards.v1.json sprite_key".format(rel))
            elif card.get("id") != species_id:
                errors.append("{}: card file number {} maps to species_id {}, expected {}".format(rel, file_number, species_id, card.get("id")))
            try:
                header_id = int(meta.get("id", "-1"))
            except ValueError:
                header_id = -1
            if header_id != species_id:
                errors.append("{}: .px id must be species_id {} (file number minus one)".format(rel, species_id))
            if card is not None and path.name != Path(card.get("sprite_key", "")).name:
                errors.append("{}: filename differs from cards.v1.json sprite_key".format(rel))
        if set(grids) != {(32, 40), (16, 20)}:
            errors.append("{}: card must contain exactly 32x40 and 16x20 grids".format(rel))
    used = set()
    for (width, height), rows in grids.items():
        if width < 1 or height < 1:
            errors.append("{}: grid dimensions must be positive".format(rel))
        if len(rows) != height:
            errors.append("{}: {}x{} has {} rows, expected {}".format(rel, width, height, len(rows), height))
        for row_number, row in enumerate(rows, 1):
            if len(row) != width:
                errors.append("{}: {}x{} row {} has width {}, expected {}".format(rel, width, height, row_number, len(row), width))
            unknown = set(row) - set(palette) - {"."}
            if unknown:
                errors.append("{}: undefined palette characters {}".format(rel, "".join(sorted(unknown))))
            used.update(set(row) - {"."})
    if len(used) > 24:
        errors.append("{}: grids use more than 24 colors".format(rel))
    dimensions = ["{}x{}".format(w, h) for w, h in sorted(grids, reverse=True)]
    return {"path": rel, "slug": slug, "source": source,
            "category": path.parent.name, "dimensions": dimensions}, lines, errors


def load_manifest():
    if not MANIFEST.is_file():
        return None
    text = MANIFEST.read_text(encoding="utf-8")
    if tomllib is not None:
        return tomllib.loads(text)
    manifest = {"sprites": []}
    current = None
    for line in text.splitlines():
        stripped = line.strip()
        if not stripped or stripped.startswith("#"):
            continue
        if stripped == "[[sprites]]":
            current = {}
            manifest["sprites"].append(current)
        elif "=" in stripped:
            key, value = (part.strip() for part in stripped.split("=", 1))
            parsed = json.loads(value)
            if current is None:
                manifest[key] = parsed
            else:
                current[key] = parsed
    return manifest


def check_manifest(actual, errors):
    try:
        manifest = load_manifest()
    except (OSError, UnicodeDecodeError, ValueError, RuntimeError) as exc:
        errors.append("assets/MANIFEST.toml: {}".format(exc))
        return
    if manifest is None:
        errors.append("assets/MANIFEST.toml is missing; run python tools/sync_manifest.py")
        return
    if manifest.get("schema_version") != 1:
        errors.append("assets/MANIFEST.toml schema_version must be 1")
    entries = manifest.get("sprites")
    if not isinstance(entries, list):
        errors.append("assets/MANIFEST.toml must contain [[sprites]] entries")
        return
    expected = {item["path"]: item for item in actual}
    registered = {}
    for item in entries:
        if not isinstance(item, dict) or not isinstance(item.get("path"), str):
            errors.append("assets/MANIFEST.toml contains an invalid sprite entry")
            continue
        if item["path"] in registered:
            errors.append("assets/MANIFEST.toml repeats {}".format(item["path"]))
        registered[item["path"]] = item
    for path in sorted(set(expected) - set(registered)):
        errors.append("{} is missing from assets/MANIFEST.toml".format(path))
    for path in sorted(set(registered) - set(expected)):
        errors.append("{} is registered but no .px file exists".format(path))
    for path in sorted(set(expected) & set(registered)):
        for field in ("slug", "source", "category", "dimensions"):
            if expected[path][field] != registered[path].get(field):
                errors.append("{} manifest field {} is out of sync".format(path, field))


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="validate all sprites and the provenance manifest")
    args = parser.parse_args(argv)
    if not args.check:
        parser.error("specify --check")
    files = sorted(SPRITES.rglob("*.px"), key=lambda path: path.relative_to(ROOT).as_posix()) if SPRITES.is_dir() else []
    entries, errors = [], []
    card_catalog = load_card_catalog(errors)
    for path in files:
        entry, _, sprite_errors = parse_sprite(path, card_catalog)
        entries.append(entry)
        errors.extend(sprite_errors)
    check_manifest(entries, errors)
    if errors:
        print("Sprite QA failed:")
        for error in errors:
            print("  ERROR: " + error)
        return 1
    print("Sprite QA passed: {} .px sprites match the v3 protocol and manifest.".format(len(files)))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
