# Changelog

## v1.0.0 - 2026-12-20

First stable release of **FF9 Tetra Master TUI (`tmt`)** and its standalone **`TMI v1`** engine (`tmt-engine`).

### Gameplay & Core Rules (`tmt-core`)
- Faithful 2000 PS1 *Final Fantasy IX* Tetra Master deterministic rule engine with zero runtime I/O: directional captures, randomized battles, chains/combos, multi-target selection (with optional symmetric 2P target selection toggle), post-match card growth, and settlement.
- Strict `BotView` information isolation hiding opponent hands, unrevealed low nibbles, and RNG seed during play and external engine communication.
- Full canonical v1 data catalogs: 100 cards, Gaia world (14 regions / 46 sub-locations / 75 NPCs), 16 authored puzzles, 5-lesson / 16-exercise tutorials, Daily Challenge, Puzzle Workshop, Achievements, `ReplayRecord`, and 4 locales (`zh-CN`, `zh-TW`, `en`, `ja`).

### AI Engine & Protocol (`tmt-ai` / `tmt-engine`)
- Expectimax with Star1/Star2 pruning and Alpha-Beta move ordering, transposition table, zero-allocation battle probability evaluation, and catalog-based PS1 arrow-distribution belief sampling with CVaR analysis.
- Standalone zero-TUI `tmt-engine` binary speaking line-oriented `TMI v1` over stdio, plus `tools/sample_tmi_bot.py` reference bot.

### Terminal Interface & Visuals (`tmt-tui`)
- Ratatui 0.30 interface with 7 Gaia themes (`ff9-classic` default, `alexandria`, `treno`, `lindblum`, `memoria`, `amber`, `mono`), non-blocking 30 fps frame-driven `Presenter`, panic-hook terminal restoration, and DECSET 1004 focus-change isolation.
- Zero-white-bar 24-bit TrueColor Halfblock renderer writing directly to `Buffer`, with `32×40` / `16×20` dual-resolution `.px v3` sprites, automatic transparent-edge trimming, 3-stop PS1 `POLY_G4` card gradients, centered `PTDM` overlays, and `TextOnly` fallback.
- Complete navigation and screens: QBT-style Title Stage, 3-category Play Hub, Quick Setup, System Settings, 112-asset Pixel Gallery (`--preview`), Gaia World Tour with high-res map and 14 anchors, Treno 3-round tournament with trophy, Memoria 5 phantoms, 3-column Deck Select (5 active slots + 8-way arrow radar), 100-card multi-copy Binder & 32-rank Collector Hall, 100-card overflow discard, 16 official puzzles, 5 interactive tutorials, Daily Challenge, Puzzle Workshop (with async solvability verification & OSC 52 share codes), Achievements Wall, real `ReplayRecord` viewer with board-linked graphical Multi-PV Coach, and local 2P anti-peek mode.
- Unified keyboard, mouse, Xbox/XInput, PlayStation, Switch, and Windows `winmm.dll` gamepad support with dynamic glyph prompts and rebinding.
- Full CLI: `--lang`, `--theme`, `--engine-p2`, `--assets-dir`, `--save-dir`, `--original-art-only`, `--preview`, `-V/--version`, `-h/--help`.
- Atomic JSON persistence (`%APPDATA%\TetraMasterTUI` on Windows; `$XDG_DATA_HOME/tetra-master-tui` or `~/.tetra-master-tui` on Unix) with automatic corruption backup.

### Dual-Track Assets, Compliance & CI (ADR-014)
- 112 `.px v3` sprites verified by `sprite_qa.py`: **101 adapted** (`adapted-ffrk` / `adapted-ff9-ps1`, including 100 card sprites and `ff9_world.px`, excluded from GPL-3.0-only) and **11 original** (`original-tmt`, GPL-3.0-only, including `ff9_world_fallback.px`, `title_crest.px`, 4 category fallback card faces, and UI sprites).
- DMCA-strip-compatible recursive asset embedding verified via `public_source_check.py --check-dmca-strip`; zero binary images, audio stack, or network stack.
- Cross-platform CI and release workflows (Windows / Linux / macOS) with `--locked` builds, release binary smoke checks (`tmt --version`, `tmt --help`, `tmt-engine` TMI handshake), and SHA-256 archive checksums.
