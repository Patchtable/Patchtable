# Contributing to Patchtable

Thank you for wanting to help! Bug reports, ideas, translations, documentation and code are welcome. All code comments and Markdown files are written in English; the user interface is German/English, and the German manual is [docs/HILFE-DE.md](docs/HILFE-DE.md).

## Reporting bugs and ideas

- **Bugs:** choose *Help → Report a problem …* in the program (the report contains the version, system and audio status, but no tables and no audio data) and paste it into a [new issue](https://github.com/Patchtable/Patchtable/issues/new/choose). Helpful: what you did, what you expected, what happened, and whether it can be repeated. For build problems: the **first** error in the log, `rustc -Vv` and your operating system (see [BUILD.md](BUILD.md#reporting-problems)).
- **Ideas and wishes:** also as an issue ("Feature request"). Describe what you want to achieve, not only the solution.
- **Security vulnerabilities:** please not in public, see [SECURITY.md](SECURITY.md).

## Development environment

Requirements and commands per system are in [BUILD.md](BUILD.md). In short:

```bash
git clone https://github.com/Patchtable/Patchtable.git
cd Patchtable
cargo build -p pt-app            # development build
cargo run -p pt-app --release    # start the program
cargo test --workspace           # all tests
```

The program is called `patchtable` (crate `pt-app`). Rust 1.95 or newer is required. The first build downloads many packages; later ones are incremental. On machines with few cores or little memory, do not build the whole workspace at once but crate by crate (`cargo test -p pt-core`, …).

## Structure

| Crate | Purpose |
|---|---|
| `pt-core` | Data model, catalogue, music theory, `.ptbl` file format, table logic, history, templates. Knows neither audio nor the interface. |
| `pt-audio` | Audio engine: DSP, sources, effects, modulators, sequencer/mixer, device, export, MIDI, sampler |
| `pt-vst` | VST3 hosting |
| `pt-net` | Update check |
| `pt-app` | Interface (egui/eframe), program `patchtable` |
| `pt-android` | Android shell |

`pt-core` and `pt-net` have their own `README.md` with API and tests ([pt-core](crates/pt-core/README.md), [pt-net](crates/pt-net/README.md)). Direction of dependencies: `pt-core` ← `pt-audio`, `pt-net` ← `pt-vst` ← `pt-app`.

## Rules for changes

- **Offline first.** Patchtable works without a network and has no telemetry. Network access is limited to the signed version check; new features must not introduce a requirement to be online.
- **Audio thread:** no memory allocation, no locks, no I/O. The offline export must stay deterministic (fixed random seed, the same scene gives the same bits).
- **Untrusted input** (tables, samples, plugins, manifests, network responses): check limits, never rely on `unwrap()`. The rules are in [docs/SICHERHEIT.md](docs/SICHERHEIT.md).
- **Tests:** every change comes with tests (`cargo test -p <crate>`). `cargo test --workspace --locked` must be green; CI checks this on Ubuntu and builds on Windows and macOS.
- **Texts:** the interface and the manual exist in German and English. New texts in code are written in German inside `tr("…")`, and the English translation goes into `crates/pt-app/assets/i18n/en.json` (the German text is the key). Please add operating instructions to the manual ([docs/HILFE-DE.md](docs/HILFE-DE.md), [docs/HILFE-EN.md](docs/HILFE-EN.md)).
- **Change list:** add user-visible changes briefly to [CHANGELOG.md](CHANGELOG.md).
- **Dependencies and license:** Patchtable is under GPL-3.0-or-later; new dependencies must be compatible (`cargo deny check licenses`, rules in `deny.toml`). After changes to `Cargo.lock`, run `python tools/licenses/gen-third-party.py` (it updates `THIRD-PARTY-LICENSES.txt`; the test `licenses::tests::third_party_is_complete` reports when this is missing).
- **Style:** code identifiers and comments are in English; follow the style of the surrounding code. `rustfmt` is not enforced; please do not submit pure reformatting in pull requests.
- **Linux install script:** changes to `install.sh` are checked by `bash tests/install-sh-test.sh` (needs bash, python3, tar; optionally shellcheck and dash).

## Pull requests

1. Fork the repository and create a branch (`feature/…` or `fix/…`).
2. Keep the change small and focused on one topic; describe in the pull request what changes and why.
3. Run `cargo test --workspace --locked` (and, if you touched `install.sh`, the script test).
4. By submitting, you agree that your contribution is published under the **GPL-3.0-or-later** like the rest of the project.

## Translations

More languages can be added as `crates/pt-app/assets/i18n/<code>.json` (model: `en.json`; the original German text is the key). Corrections of the English texts are welcome, too.
