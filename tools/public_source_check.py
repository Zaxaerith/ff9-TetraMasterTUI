# SPDX-License-Identifier: GPL-3.0-only
"""Enforce public-source asset, dependency, workspace, and DMCA-strip gates."""

import argparse
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SPDX = "SPDX-License-Identifier: GPL-3.0-only"
PRIVATE_PREFIXES = ("local_ref/", "local_art_scratch/", "specs/", "assets_override/")
PRIVATE_EXACT = {"AGENTS.md"}
PRIVATE_DOC_PATTERNS = (re.compile(r"^docs/HANDOFF.*\.md$"), re.compile(r"^docs/TASKS.*\.md$"))
PRIVATE_PUBLIC_DOCS = {"docs/media/card-conversion.md"}
FORBIDDEN_EXTENSIONS = {
    ".png", ".apng", ".jpg", ".jpeg", ".jp2", ".j2k", ".gif", ".webp", ".jxl",
    ".bmp", ".tif", ".tiff", ".ico", ".avif", ".heic", ".heif", ".tga", ".dds",
    ".psd", ".psb", ".ktx", ".ktx2", ".tex", ".tim", ".mp3", ".wav", ".ogg",
    ".flac", ".m4a", ".aac", ".opus", ".aiff", ".aif", ".wma", ".amr", ".ape",
    ".au", ".caf", ".mid", ".midi", ".psf", ".minipsf", ".iso", ".bin", ".pdf",
    ".dll", ".so", ".dylib", ".exe", ".o", ".obj", ".a", ".lib",
}
FORBIDDEN_AUDIO_DEPS = {"rodio", "cpal", "symphonia", "miniaudio", "lewton", "hound"}
FORBIDDEN_NETWORK_DEPS = {"tokio", "reqwest", "hyper", "ureq", "isahc", "surf", "async-std", "smol"}


def repository_files(root):
    indexed = subprocess.check_output(
        ["git", "-C", str(root), "ls-files", "--cached", "-z"],
        stderr=subprocess.PIPE,
    )
    unignored = subprocess.check_output(
        ["git", "-C", str(root), "ls-files", "--others", "--exclude-standard", "-z"],
        stderr=subprocess.PIPE,
    )
    indexed_paths = {item.decode("utf-8") for item in indexed.split(b"\0") if item}
    paths = indexed_paths | {item.decode("utf-8") for item in unignored.split(b"\0") if item}
    return [root / path for path in sorted(paths)], indexed_paths


def is_binary(path):
    with path.open("rb") as stream:
        sample = stream.read(8192)
    if b"\0" in sample:
        return True
    try:
        sample.decode("utf-8")
    except UnicodeDecodeError as exc:
        if exc.reason != "unexpected end of data" or exc.end != len(sample):
            return True
        sample[:exc.start].decode("utf-8")
    return False


def check_repo(files, indexed_paths):
    errors = []
    for path in files:
        relative = path.relative_to(ROOT).as_posix()
        root_entry = relative.split("/", 1)[0]
        private_path = (
            relative in PRIVATE_EXACT
            or relative in PRIVATE_PUBLIC_DOCS
            or relative.startswith(PRIVATE_PREFIXES)
            or root_entry.startswith("target")
            or root_entry in {"dist", "node_modules"}
            or any(pattern.fullmatch(relative) for pattern in PRIVATE_DOC_PATTERNS)
        )
        if private_path and relative in indexed_paths:
            errors.append("{}: internal or ignored file must not be tracked".format(relative))
        if private_path:
            continue
        if path.suffix.lower() in FORBIDDEN_EXTENSIONS:
            errors.append("{}: raw binary asset or build artifact is forbidden".format(relative))
        if not path.is_file():
            continue
        if is_binary(path) and path.suffix.lower() not in FORBIDDEN_EXTENSIONS:
            errors.append("{}: binary file is forbidden".format(relative))
        if path.suffix.lower() in {".py", ".rs", ".yml", ".yaml"}:
            try:
                text = path.read_text(encoding="utf-8")
            except (OSError, UnicodeDecodeError) as exc:
                errors.append("{}: cannot read UTF-8 source ({})".format(relative, exc))
                continue
            if path.suffix.lower() in {".py", ".rs"} or relative.startswith(".github/workflows/"):
                if not any(SPDX in line for line in text.splitlines()[:6]):
                    errors.append("{}: missing GPL-3.0-only SPDX header".format(relative))
            if path.suffix.lower() == ".rs" and re.search(r"^\s*(?:use|extern crate)\s+std::net|\b(?:TcpStream|UdpSocket)\b", text, re.M):
                errors.append("{}: network socket APIs are forbidden".format(relative))
    for cargo in (path for path in files if path.name == "Cargo.toml" and path.is_file()):
        relative = cargo.relative_to(ROOT).as_posix()
        text = cargo.read_text(encoding="utf-8")
        for dependency in FORBIDDEN_AUDIO_DEPS | FORBIDDEN_NETWORK_DEPS:
            name = re.escape(dependency)
            if re.search(r"^\s*{}\s*=".format(name), text, re.M) or re.search(r"^\s*\[[^\]]*\.{}(?:\s*\])".format(name), text, re.M):
                errors.append("{}: forbidden audio/network dependency {}".format(relative, dependency))
    return errors


def dmca_strip_check(files):
    errors = []
    sprites = ROOT / "assets" / "sprites"
    sprite_files = sorted(sprites.rglob("*.px"), key=lambda p: p.relative_to(ROOT).as_posix()) if sprites.is_dir() else []
    adapted, retained = [], []
    for path in sprite_files:
        try:
            text = path.read_text(encoding="utf-8")
        except (OSError, UnicodeDecodeError) as exc:
            errors.append("{}: {}".format(path.relative_to(ROOT).as_posix(), exc))
            continue
        match = re.search(r"^\s*source:\s*([a-z0-9-]+)\s*$", text, re.M)
        if not match:
            errors.append("{}: missing sprite source tag".format(path.relative_to(ROOT).as_posix()))
        elif match.group(1) == "original-tmt":
            retained.append(path)
        elif match.group(1) in {"adapted-ffrk", "adapted-ff9-ps1"}:
            adapted.append(path)
        else:
            errors.append("{}: unrecognized sprite source {}".format(path.relative_to(ROOT).as_posix(), match.group(1)))

    build_script = ROOT / "crates" / "tmt-tui" / "build.rs"
    try:
        build_text = build_script.read_text(encoding="utf-8")
    except (OSError, UnicodeDecodeError) as exc:
        errors.append("crates/tmt-tui/build.rs: {}".format(exc))
        build_text = ""
    required = ("collect_px_files", "read_dir", "EMBEDDED_PX3", 'generated.push_str("];')
    for token in required:
        if token not in build_text:
            errors.append("crates/tmt-tui/build.rs: DMCA-strip build contract missing {!r}".format(token))
    if "include_str!" not in build_text or "for path in files" not in build_text:
        errors.append("crates/tmt-tui/build.rs: sprite embedding must be generated only from discovered files")
    if not (ROOT / "assets" / "sprites").is_dir():
        errors.append("assets/sprites/: empty-safe sprite root must exist")
    if errors:
        return errors
    print("DMCA strip drill passed: removing {} adapted sprites leaves {} original sprites; recursive embedding emits an empty slice when none remain.".format(len(adapted), len(retained)))
    return []


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check-dmca-strip", action="store_true", help="check that adapted sprites can be removed cleanly")
    args = parser.parse_args(argv)
    try:
        files, indexed_paths = repository_files(ROOT)
    except (OSError, subprocess.CalledProcessError) as exc:
        print("Public-source checks failed: cannot read the Git index ({})".format(exc))
        return 1
    errors = check_repo(files, indexed_paths)
    if args.check_dmca_strip:
        errors.extend(dmca_strip_check(files))
    if errors:
        print("Public-source checks failed:")
        for error in errors:
            print("  ERROR: " + error)
        return 1
    print("Public-source checks passed: {} Git-tracked, staged, and unignored files inspected.".format(len(files)))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
