# FF9 Tetra Master TUI

**FF9 Tetra Master TUI (`tmt`)** is an offline, native Rust terminal game inspired by the **2000 PlayStation (PS1)** version of *Final Fantasy IX* Tetra Master. The workspace produces two standalone binaries:

- **`tmt`**: Full-featured Ratatui 0.30 terminal game (`tmt-tui`).
- **`tmt-engine`**: Zero-TUI AI & analysis engine speaking line-oriented **`TMI v1`** over stdio (`tmt-ai`).

All rules run in `tmt-core` with zero runtime I/O, zero audio stack, and zero networking stack.

## Features

- **Authentic PS1 rules fidelity**: Directional captures, battle rolls, chains/combos, multi-target selection, card stat growth, match settlement, and `BotView` information isolation (no peeking at hidden opponent hands, unrevealed low nibbles, RNG seed, or live cheat win-rate bars).
- **4×4 TrueColor Halfblock tabletop**: Dual-resolution `.px v3` sprites (`32×40` HD / `16×20` compact) with automatic transparent-edge trimming, 3-stop PS1 `POLY_G4` card backing gradients, faction-matched 8-way golden arrows, centered `PTDM` overlays drawn directly into the Ratatui `Buffer` (zero white bars), and a `TextOnly` fallback mode.
- **7 curated Gaia terminal themes**: `ff9-classic` (default), `alexandria`, `treno`, `lindblum`, `memoria`, `amber`, and `mono`.
- **4 languages (synchronized catalog)**: Simplified Chinese (`zh-CN`), Traditional Chinese (`zh-TW`), English (`en`), and Japanese (`ja`).
- **Gaia World Tour & Career**: High-resolution Gaia world map (`ff9_world.px`, with original `ff9_world_fallback.px` fallback) across **14 regions, 46 sub-locations, and 75 NPCs**, Treno 3-round tournament (with trophy sprite), Memoria 5 phantoms, post-match growth/capture, and 100-card overflow discard.
- **Collection Binder & Collector Hall**: 100-card multi-copy binder with arrow browsing and the 32-rank Collector Hall (0–1700 point breakdown).
- **3-Column Deck Select**: Inventory filtering/sorting on the left, 5-card active slots with 8-way arrow coverage radar and `P/M/X/A` averages in the center, and `32×40` card showcase on the right.
- **All 6 bonus & training modes**:
  - 16 authored official puzzles (`PuzzleSession`)
  - 5-lesson / 16-exercise interactive tutorial (`TutorialSession`)
  - Date-seeded Daily Challenge (`DailySession`)
  - Puzzle Workshop with async solvability verification and OSC 52 share codes (`WorkshopDraft`)
  - Achievements Wall (`AchievementProgress`)
  - Real `ReplayRecord` library and board-linked graphical **Multi-PV Coach** (background post-match analysis)
- **Local 2P & External TMI v1 Bots**: Local two-player mode with anti-peek privacy curtain and symmetric multi-target selection, plus `--engine-p2 <CMD>` to mount `tmt-engine` or any `TMI v1` stdio bot asynchronously.
- **Broad input & terminal safety**: Keyboard, mouse, and gamepads (Xbox/XInput, PlayStation, Switch, plus Windows `winmm.dll` companion driver) with dynamic glyph prompts, customizable rebinding, **DECSET 1004** focus-change isolation, panic-hook terminal restoration, and a non-blocking 30 fps frame-driven `Presenter` (zero `thread::sleep`).
- **Standalone 112-asset Pixel Gallery**: Launch `tmt --preview` to browse all `.px v3` sprites with live Red/Blue gradient toggles.

## Offline, Privacy & Dual-Track Licensing

- **100% offline**: Zero audio dependencies (`rodio`/`cpal`/`symphonia`) and zero network dependencies (`tokio`/`reqwest`/`TcpStream`/`UdpSocket`).
- **Original source code**: Licensed under **`GPL-3.0-only`** (see [LICENSE](LICENSE)).
- **ADR-014 dual-track sprite policy** (see [NOTICE](NOTICE) and `assets/MANIFEST.toml`):
  - **101 adapted sprites** (`source: adapted-ffrk` / `adapted-ff9-ps1`): 100 card sprites + `assets/sprites/maps/ff9_world.px`. These are unofficial fan adaptations, **not** covered by GPL-3.0-only, and can be stripped cleanly for rights-holder requests.
  - **11 original sprites** (`source: original-tmt`): `maps/ff9_world_fallback.px`, `ui/title_crest.px`, 4 category fallback card faces (`ui/fallback_{monster,summon,weapon,airship}.px`), `ui/card_back.px`, `ui/block.px`, `ui/coin_{player,enemy}.px`, and `ui/treno_trophy.px`, covered by GPL-3.0-only.
  - Total: **112 `.px v3` sprites**. Building with adapted sprites removed (or running with `--original-art-only`) degrades gracefully without errors.

## Build and Run

Requires the Rust stable toolchain (Edition 2024). On Linux, install `pkg-config` and `libudev-dev` for `gilrs` gamepad support.

From the repository root:

```sh
# Build both release binaries with locked dependencies
cargo build --release --locked -p tmt-ai --bin tmt-engine
cargo build --release --locked -p tmt-tui --bin tmt
```

Run the game:

```sh
# Standard launch (Windows: .\target\release\tmt.exe)
target/release/tmt

# Browse all 112 .px v3 assets
target/release/tmt --preview

# Use only original-tmt GPL sprites (DMCA-safe fallback art & map)
target/release/tmt --original-art-only

# Override theme or language
target/release/tmt --theme alexandria --lang en

# Mount standalone tmt-engine as Red Opponent
target/release/tmt --engine-p2 target/release/tmt-engine
```

### CLI Options

| Flag | Description |
| :--- | :--- |
| `--lang <CODE>` | Override startup language (`zh-CN` \| `zh-TW` \| `en` \| `ja`) |
| `--theme <NAME>` | Override theme (`ff9-classic` \| `alexandria` \| `treno` \| `lindblum` \| `memoria` \| `amber` \| `mono`) |
| `--engine-p2 <CMD>` | Mount an external `TMI v1` stdio engine as Red Opponent (e.g., `"tmt-engine"`) |
| `--assets-dir <DIR>` | Load/hot-reload external JSON catalogs and `.px v3` sprites |
| `--save-dir <DIR>` | Override local save/settings directory |
| `--original-art-only` | Load only `original-tmt` pixel art (skip fan-adapted sprites) |
| `--preview` | Launch the standalone 112-asset Pixel Gallery (`.px v3`) |
| `-V`, `--version` | Show version (`1.0.0`) and GNU GPLv3 license notice |
| `-h`, `--help` | Show CLI usage and options |

### Asset Loading Priority & Save Locations

- **JSON catalogs** (`data/{cards,world,puzzles,tutorials}.v1.json`, `i18n/i18n.v1.json`): if `--assets-dir <DIR>` is provided and `<DIR>/<relative>` exists, it is loaded from disk; otherwise compile-time embedded JSON is used.
- **Sprites (`.px v3`)**: compile-time embedded `.px v3` sprites are loaded first; if `--assets-dir <DIR>` is provided, sprites under `<DIR>/sprites/` (or `<DIR>/` if `sprites/` does not exist) overlay matching keys. Both stages respect `--original-art-only`, and `Ctrl+R` triggers hot reload. Missing card sprites automatically resolve to `ui/fallback_{monster,summon,weapon,airship}.px`; a missing `maps/ff9_world.px` resolves to `maps/ff9_world_fallback.px`.
- **Save directory** (when `--save-dir` is omitted):
  - **Windows**: `%APPDATA%\TetraMasterTUI`
  - **Linux / macOS**: `$XDG_DATA_HOME/tetra-master-tui`, else `~/.tetra-master-tui` (fallback `.tmt-save`)
  - All saves use atomic temp-file write + `sync_all` + rename, with automatic backup of corrupted files.

## Controls

Gamepad glyph prompts adapt dynamically across **Xbox**, **PlayStation**, and **Switch** (auto-detected or configurable in Settings, including confirm/cancel swap).

| Action | Keyboard | Mouse | Gamepad (Xbox / PS / Switch) |
| :--- | :--- | :--- | :--- |
| Navigate | `↑/↓/←/→`, `W/A/S/D`, `K/J/H/L` | Hover / wheel | D-pad / Left stick |
| Confirm / Select / Place | `Enter`, `Space`, `Z` | Left click | `A` / `×` / `B` (South) |
| Cancel / Back | `Esc`, `Backspace`, `X` | — | `B` / `○` / `A` (East) |
| Inspect Board / Card | `I`, `Tab` | — | `X` / `□` / `Y` (West) |
| Toggle Pixel / Text Mode | `M` | — | `Y` / `△` / `X` (North) |
| Help / Controls | `?`, `F1` | — | `Menu` / `Opt` / `+` (Start) |
| Prev / Next Tab | `[` / `]` | Click tab | `LB`/`RB` · `L1`/`R1` · `L`/`R` |
| Page Prev / Next | `PageUp` / `PageDown` (`E`) | Wheel | — |
| Quick Start / Launch | `F5` | Click button | — |
| Select Hand / Deck Slot 1–5 | `1`–`5` | Click slot | — |
| Filter Toggle / Sort Cycle | `F` / `O` | Click control | — |
| Cycle Theme (7 themes) | `T` | — | `View` / `Share` / `-` (Select) |
| Cycle Language (4 locales) | `G`, `Alt+L` | — | — |
| Hot-Reload Assets | `Ctrl+R` | — | — |
| Quit | `Q`, `Ctrl+C` | — | — |

## TMI v1 Engine & Sample Bot

`tmt-engine` implements the line-oriented `TMI v1` protocol over stdio using masked `TMPos` positions (Expectimax + Star1/Star2 + Alpha-Beta + TT + catalog belief sampling):

```sh
printf "tmi\nisready\nquit\n" | target/release/tmt-engine
```

A minimal offline Python 3.10+ reference bot is included at `tools/sample_tmi_bot.py`:

```sh
python tools/sample_tmi_bot.py
```

## Asset, QA & Compliance Checks

Requires Python 3.10 or later:

```sh
python tools/validate_data.py
python tools/sprite_qa.py --check
python tools/public_source_check.py --check-dmca-strip
```

Rust workspace gates:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --offline --locked -- -D warnings
cargo test --workspace --offline --locked
```

After updating `.px v3` sprites, regenerate `assets/MANIFEST.toml` with `python tools/sync_manifest.py`. `tools/img2px.py` converts scratch images from the ignored `local_art_scratch/` directory to `.px v3`. No raw binary images or audio files are permitted in the repository.
