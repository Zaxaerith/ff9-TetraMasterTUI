# FF9 Tetra Master TUI

FF9 Tetra Master TUI (TMT) is an offline Rust terminal implementation of the
PlayStation version of Final Fantasy IX Tetra Master. The workspace contains
the game rules (`tmt-core`), bot engine and TMI v1 interface (`tmt-ai`), and
terminal interface (`tmt-tui`).

## Build

Install the Rust stable toolchain, then run:

```sh
cargo run -p tmt-tui --bin tmt
```

Build the standalone bot engine with:

```sh
cargo build --release -p tmt-ai --bin tmt-engine
```

Game rules target PS1 fidelity. The application has no audio or network
features. See [NOTICE](NOTICE) for the project status and sprite licensing
policy.

## Asset tools

Python 3.11 or later is used by the CI asset gates:

```sh
python tools/validate_data.py
python tools/sprite_qa.py --check
python tools/public_source_check.py --check-dmca-strip
```

After adding or changing `.px` sprites, run `python tools/sync_manifest.py`.
`tools/img2px.py` converts PNG files from the ignored `local_art_scratch/`
directory to the `.px` v3 card format.
