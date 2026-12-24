# Development

**English** · [Русский](DEVELOPMENT.ru.md)

You need [Rust](https://rustup.rs). The tools for dictionaries and translations also need Python 3.

## Checks before a commit

```powershell
cargo fmt
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
python tools/check_i18n.py
```

The tests also run on Linux: the engine and the detector do not depend on Windows. `tools/check_i18n.py` finds interface strings without a Russian translation.

## Quality checks

| Command | What it measures |
|---|---|
| `cargo run --release --example regress` | Quick check against limits, run by CI |
| `cargo run --release --example eval -- <en.txt> <ru.txt>` | Layout detector on your word lists |
| `cargo run --release --example eval_uk -- <en.txt> <ru.txt> <uk.txt>` | Detector with the Ukrainian dictionary |
| `cargo run --release --example eval_cyr` | Russian against Ukrainian |
| `cargo run --release --example eval_typo_layout` | A typo in a word typed in the wrong layout |
| `cargo run --release --example eval_spell` | Spelling: made-up typos |
| `cargo run --release --example eval_real` | Spelling: real mistakes, names and slang |
| `cargo run --release --example eval_rare` | Spelling: rare words not in the dictionary |

## Rebuilding the dictionaries

Frequency dictionaries and trigram tables:

```powershell
pip install wordfreq
python tools/gen_data.py
```

Full word form dictionaries (`data/*.fst`):

```powershell
python tools/gen_lexicon.py
cargo run --release --example build_lexicon
```

Common mistakes are in `data/misspellings.txt`.

## Other tools

| File | What it is for |
|---|---|
| `tools/gen_icons.py` | Builds the `.ico` from the SVG |
| `tools/cross-build.sh` | Builds the Windows exe on Linux |
| `tools/gen_manifests.py` | Manifests for winget and Scoop, run by CI |
| `installer/openswitch.iss` | Installer, Inno Setup 6 |

Publishing a new version is described in [Releasing](RELEASING.md).
