<div align="center">

<picture>
  <source media="(prefers-color-scheme: light)" srcset="assets/branding/banner-light.svg">
  <img alt="Patchtable – the virtual music table" src="assets/branding/banner-dark.svg" width="860">
</picture>

<br>

[![Latest version](https://img.shields.io/github/v/release/Patchtable/Patchtable?label=Version&color=4d7cff&labelColor=141926)](https://github.com/Patchtable/Patchtable/releases/latest)
[![License GPL-3.0-or-later](https://img.shields.io/badge/License-GPL--3.0--or--later-4d7cff?labelColor=141926)](LICENSE)
[![CI](https://img.shields.io/github/actions/workflow/status/Patchtable/Patchtable/ci.yml?branch=main&label=CI&labelColor=141926)](https://github.com/Patchtable/Patchtable/actions/workflows/ci.yml)
![Platforms](https://img.shields.io/badge/Windows%20%C2%B7%20macOS%20%C2%B7%20Linux%20%C2%B7%20Android-4d7cff?labelColor=141926&label=Platforms)
![Rust 1.95+](https://img.shields.io/badge/Rust-1.95%2B-4d7cff?labelColor=141926&logo=rust&logoColor=white)
![Beta](https://img.shields.io/badge/Status-Beta-ffb84d?labelColor=141926)

**[Download](https://github.com/Patchtable/Patchtable/releases/latest)** &nbsp;·&nbsp;
**[Installation](docs/INSTALL.md)** &nbsp;·&nbsp;
**[Manual](docs/HILFE-EN.md)** &nbsp;·&nbsp;
**[Build from source](BUILD.md)** &nbsp;·&nbsp;
**[patchtable.net](https://patchtable.net)**

<br>

<img alt="Patchtable: a table with 18 pucks and the inspector open" src="docs/images/tisch.png" width="860">

</div>

## What is Patchtable?

Patchtable is a virtual music table inspired by the Reactable. You place **pucks** on an infinite table, rotate them and push them together. Position, rotation and neighbourhood shape the sound: sources produce tones, effects shape them, modulators move controls, and the pucks connect to each other by themselves.

- **Its own audio engine** (`pt-audio`, Rust): band-limited oscillators, filters, reverb, sampler, VST3 hosting. It runs in real time without memory allocation or locks on the audio thread; the offline export is bit-exact reproducible.
- **Runs offline.** Everything stays on your device. You exchange tables as `.ptbl` files. No telemetry; the network is only used for the update check (GitHub).
- **One program file** for Windows, macOS and Linux, plus an Android version for tablets and Chromebooks.
- **Free software** under GPL-3.0-or-later.

> [!NOTE]
> **Beta.** Patchtable 0.1.1 is a beta version for trying things out. There may be bugs, crashes and changes, including to the file format. Keep important tables as files as well, and report problems via *Help → Report a problem …* or as an [issue](https://github.com/Patchtable/Patchtable/issues/new/choose).

The program's interface is available in German and English. The user manual exists in both languages: [English](docs/HILFE-EN.md) · [Deutsch](docs/HILFE-DE.md).

## Contents

[Download and installation](#download-and-installation) · [System requirements](#system-requirements) · [Screenshots](#screenshots) · [Features](#features) · [Quick start](#quick-start) · [Build from source](#build-from-source) · [Project structure](#project-structure) · [File format](#file-format-ptbl) · [Folders and variables](#folders-and-environment-variables) · [Network and privacy](#network-and-privacy) · [Contributing](#contributing) · [Documentation](#documentation) · [License](#license)

## Download and installation

The finished programs are published as **[GitHub releases](https://github.com/Patchtable/Patchtable/releases/latest)** (and on the download page of [patchtable.net](https://patchtable.net)). The full guide with troubleshooting: **[docs/INSTALL.md](docs/INSTALL.md)** · German: [docs/INSTALL.de.md](docs/INSTALL.de.md).

| System | File | Short guide |
|---|---|---|
| **Windows** 10/11 | `patchtable-<version>-windows-x86_64.exe` (or `.zip`; ARM64: `…-windows-aarch64.exe`) | Put the file in a folder and start it. If SmartScreen reports "protected your PC": *More info → Run anyway*. |
| **macOS** 10.13+ / Apple silicon 11+ | `patchtable-<version>-macos-universal.dmg` (or `.zip`) | Drag `Patchtable` to *Applications*. First start: right-click → *Open* (macOS 15: *System Settings → Privacy & Security → Open Anyway*). |
| **Linux** x86_64 / aarch64 | `.deb`, `.rpm`, `.pkg.tar.zst`, `.tar.gz`, `.AppImage`, `.flatpak`, `.bin` | One command, see below. |
| **Android** 8.0+ | `patchtable-<version>-android-universal.apk` | Open the APK, allow "install apps from this source", install. |

Checksums of all files are in `SHA256SUMS` in the release.

### Linux: one command

The script [`install.sh`](install.sh) detects architecture and distribution, fetches the matching file from the **latest release**, verifies the SHA-256 checksum and installs it for your own user into `~/.local` (no administrator rights needed):

```bash
wget -qO- https://raw.githubusercontent.com/Patchtable/Patchtable/main/install.sh | sh
```

```bash
curl -fsSL https://raw.githubusercontent.com/Patchtable/Patchtable/main/install.sh | sh
```

With options, for example system-wide using your distribution's package (`.deb`, `.rpm`, Arch package; asks via `sudo`):

```bash
curl -fsSL https://raw.githubusercontent.com/Patchtable/Patchtable/main/install.sh | sh -s -- --system
```

More options: `--version 0.1.1`, `--appimage`, `--bin`, `--install-deps`, `--uninstall`, `--dry-run` (see `sh install.sh --help`). If you want to read the script first, download it and start it with `sh install.sh`.

## System requirements

| | Software | Hardware |
|---|---|---|
| **Windows** | Windows 10 or 11, 64 bit (x86_64; ARM64 file available). Graphics driver with OpenGL. | Multi-core processor (2 cores or more), 4 GB RAM recommended, audio device, screen of 1280 × 800 or more recommended (window minimum 760 × 480). |
| **macOS** | Intel from macOS 10.13 or Apple silicon from macOS 11 (universal program). | as above |
| **Linux** | x86_64 or aarch64, **glibc 2.35 or newer** (Debian 12/13, Ubuntu 22.04/24.04, Fedora, openSUSE, Arch and derivatives), ALSA, OpenGL (EGL/GL), X11 or Wayland session, `xdg-desktop-portal` for file dialogs. No musl (Alpine), no 32 bit. | as above |
| **Android** | Android 8.0 (API 26) or newer, OpenGL ES 3.0; tablet interface (shortest side from 600 dp), Chromebooks too. | Tablet or Chromebook with audio output |
| **Build from source** | Rust 1.95 or newer, C compiler or MSVC/Xcode tools, details in [BUILD.md](BUILD.md). | at least 4 GB of free RAM and a few GB of disk space for `target/` |

The hardware figures are recommendations, not measured limits. Samples and VST3 plugins need additional memory. VST3 plugins work on Windows, Linux and macOS, not on Android. You do not need the internet to play.

## Screenshots

<table>
  <tr>
    <td width="50%"><img alt="Inspector with controls, sound variant and envelope" src="docs/images/inspektor.png"><br><sub><b>Inspector:</b> controls, sound variants, envelope and pattern for each puck</sub></td>
    <td width="50%"><img alt="Template gallery" src="docs/images/galerie.png"><br><sub><b>Template gallery:</b> starting points from "First beat" to "Eurorack workshop"</sub></td>
  </tr>
  <tr>
    <td width="50%"><img alt="Welcome window" src="docs/images/willkommen.png"><br><sub><b>Welcome:</b> choose language and view level, load a template or start the tour</sub></td>
    <td width="50%"><img alt="Settings, Audio page" src="docs/images/einstellungen.png"><br><sub><b>Settings:</b> audio, MIDI, paths, appearance, network, saving</sub></td>
  </tr>
</table>

The screenshots are produced by [`tools/screenshots/make-screenshots.sh`](tools/screenshots/make-screenshots.sh) on a virtual display (Linux, software rendering, silent audio device) and show the German interface. The Android interface is the same; photos from a tablet are welcome.

## Features

**Table and pucks**
- Infinite, zoomable table; create pucks by dragging them from the bar at the bottom (or by clicking), then move, rotate, select (box, multi-select), duplicate, copy/paste and delete them.
- 48 puck types (plus master): sources, sound and room effects, modulators, slaves (sub-mixes). A list is in the [manual](docs/HILFE-EN.md).
- Wiring is automatic by proximity or by hand (cable mode, several cables per output), mute, bypass, solo.
- Step ring with 2 to 64 steps, dice, shift, chance, ratchets, hold, slide, accent, micro-timing and swing per puck; piano roll, envelope editor.
- Key, scale, chord progressions (also your own), groove templates.
- Eight scenes with crossfade, song order, movements (recorded control curves with a curve editor), bank (store pucks with their settings), history with undo/redo, template gallery, stage (performance view).
- View levels Beginner, Advanced and Expert: the level shows or hides controls but never changes the data.

**Sound (own engine `pt-audio`)**
- Several sound variants per source (e.g. kick: 808 sub, 909, techno punch, acoustic, hard kick, sub boom, lo-fi, electro tight).
- Band-limited oscillators (PolyBLEP/wavetable), 2× oversampling for distortion, filters (SVF and Moog ladder), reverb (Dattorro plate), stereo chorus/unison.
- Master compressor and limiter, level, peak and loudness meters (LUFS), load meter.

**Sampler and VST3**
- Sample puck, slicer, granular: your own audio files (WAV, AIFF, FLAC, MP3, OGG, AAC/M4A) via file picker or by dragging onto the puck; built-in sounds (clap, rim, tom, chime, kit).
- VST3 puck: plugin search in the standard folders, load an instrument, parameters in the inspector, plugin state is stored in the table. The scan runs in a child process so that a faulty plugin cannot take the app down.

**Input and output**
- Export: WAV (16/24/32 bit), seamless loop, stems (per puck or group, optionally ZIP), standard MIDI file; live WAV recording (key `R`).
- MIDI input with learn function, follow controls, follow/send MIDI clock, program change → scenes, play aids (hold, arpeggio, chord mode), note recording, computer keyboard.
- Crash recovery, automatic restore points, backup copy (`.bak`) when saving.
- "Idea": builds a small, coherent random table at the press of a button. WAV recordings carry the table with them and can be opened again.

**Learning and usability**
- Tour and lessons (three levels, about 95 lessons) with automatically checked goals, quizzes and badges; progress is stored locally only.
- Interface in German and English; light/dark; scaling 60–250 %; keyboard operation and screen-reader support.

## Quick start

1. **Start.** On the first start the welcome window appears: choose language and view level, then load a template ("First beat" is a good start), *Empty table*, *Start tour* or *Lessons*.
2. **Play.** The puck bar is at the bottom. Drag a kick and a hi-hat onto the table, click the dots on the ring (steps) and press the space bar.
3. **No sound?** *Settings* (`Ctrl+,`) → Audio: choose device, sample rate and buffer size, then "Apply and restart audio".
4. **Save** with `Ctrl+S` as `.ptbl`. Help with `F1`, command palette with `Ctrl+K`, all shortcuts with `?`.

| Key | Effect | Key | Effect |
|---|---|---|---|
| `Space` | Start/pause | `Ctrl+Z` / `Ctrl+Y` | Undo / redo |
| `Ctrl+S` / `Ctrl+O` | Save / open | `Ctrl+K` | Command palette |
| `1`…`8` | Recall scene | `Shift+1`…`8` | Store scene |
| `M` / `S` | Mute / solo (selected puck) | `D` | Duplicate |
| `R` | WAV recording | `P` | Stage |
| `K` | Cable mode | `0` | Show all |

The full list is in the [manual, chapter 20](docs/HILFE-EN.md#20-keyboard-shortcuts).

## Build from source

You need **Rust 1.95 or newer** ([rustup.rs](https://rustup.rs)) and, depending on the system:

| System | Additionally required |
|---|---|
| Windows | Visual Studio Build Tools with "Desktop development with C++" (MSVC, Windows SDK) |
| Linux | C compiler, `pkg-config`, ALSA development files, windowing/graphics libraries |
| macOS | Xcode Command Line Tools (`xcode-select --install`) |
| Android | Android Studio with SDK Platform 36 and NDK 27.2.12479018, JDK 17+, `cargo-ndk` |

**Linux, Debian/Ubuntu** (packages for other distributions in [BUILD.md](BUILD.md#linux-debian-ubuntu-arch-fedora-opensuse-and-derivatives-x86_64-and-aarch64)):

```bash
sudo apt install build-essential curl git pkg-config \
  libasound2-dev libx11-dev libxkbcommon-dev libwayland-dev libxcb1-dev libgl1-mesa-dev
git clone https://github.com/Patchtable/Patchtable.git
cd Patchtable
cargo build --release -p pt-app -p pt-vst
./target/release/patchtable
```

**macOS:**

```bash
xcode-select --install
git clone https://github.com/Patchtable/Patchtable.git && cd Patchtable
cargo build --release -p pt-app -p pt-vst
./target/release/patchtable
```

**Windows** (PowerShell or Command Prompt, after installing Build Tools and Rust):

```powershell
git clone https://github.com/Patchtable/Patchtable.git
cd Patchtable
cargo build --release -p pt-app -p pt-vst
.\target\release\patchtable.exe
```

**Android** (tablet or emulator, in the project folder):

```bash
rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android i686-linux-android
cargo install cargo-ndk
android/scripts/build.sh debug        # Windows: android\scripts\build.ps1 debug
adb install -r android/app/build/outputs/apk/debug/app-debug.apk
```

The finished program is called **`patchtable`** (`patchtable.exe` on Windows; the crate is called `pt-app`). You can also build and start directly with `cargo run -p pt-app --release`.

**Tests:**

```bash
cargo test --workspace              # all crates
cargo test -p pt-core               # single crates: pt-core, pt-audio, pt-vst, pt-net, pt-app
bash tests/install-sh-test.sh       # Linux install script against a local mock server
```

Packages (`.deb`, `.rpm`, AppImage, Flatpak, macOS app, Android bundle), universal macOS builds, ARM, signing, icon and file association are described in **[BUILD.md](BUILD.md)**; building all platforms from one Windows PC: [docs/BUILD-ALLE-PLATTFORMEN.md](docs/BUILD-ALLE-PLATTFORMEN.md); publishing a release: [docs/RELEASE.md](docs/RELEASE.md).

## Project structure

```
Patchtable/
  Cargo.toml            Workspace (version 0.1.1, license GPL-3.0-or-later)
  README.md  BUILD.md  CHANGELOG.md  CONTRIBUTING.md  SECURITY.md  LICENSE
  install.sh            Linux installer (wget/curl one-liner)
  assets/               puck-catalog.json (catalogue of puck types), icon.svg, branding/ (logo, banner)
  docs/                 Installation, manual DE/EN, Linux, Android, packaging, images
  tests/                Test of the install script
  tools/                Packaging (ci/), licenses, screenshots, VM scripts
  android/              Gradle project of the Android version
  crates/
    pt-core/            Data model, catalogue, music theory, .ptbl, table logic, history, templates
    pt-audio/           Engine: DSP, sources, effects, modulators, sequencer/mixer, device, export, MIDI, sampler
    pt-vst/             VST3 hosting (search, load, notes, parameters, state)
    pt-net/             Update check (GitHub release, signed)
    pt-app/             egui/eframe interface (program: patchtable)
    pt-android/         Android shell (cdylib with android_main; empty on the desktop)
```

`pt-core` is the base (it knows neither audio nor the interface); `pt-audio` and `pt-net` use `pt-core`; `pt-vst` uses `pt-audio` and `pt-core`; `pt-app` ties everything together. Detailed descriptions with API and tests: [pt-core](crates/pt-core/README.md) and [pt-net](crates/pt-net/README.md).

## File format .ptbl

A table is a file with the extension `.ptbl` (MIME type `application/x-patchtable`). It contains pucks, cables, scenes, song, movements, MIDI mapping, notes and – locally – embedded samples and the state of VST plugins. Older files with the extension `.ptable` can still be opened; `.ptbl` is what gets written.

Layout (little endian): header `PTBL` · format version `u16` (currently 1) · flags `u16` · number of sections `u32`. Each section consists of an identifier (4 bytes), a length `u32`, a CRC-32 (over identifier and content) and the content:

| Identifier | Content | Required |
|---|---|---|
| `MODL` | Model of the table as JSON, zlib-compressed (without samples) | yes, exactly once |
| `META` | Name, author, tags, created/modified, creating program | no |
| `THMB` | Preview image (PNG) | no |
| `SMPL` | one embedded sample (f32 or i16), one section per sample | no |

Unknown sections are skipped (forward compatibility), a newer format version is rejected, and truncated or damaged files are detected by the section count and the checksums. After reading, the table is sanitised (ranges, references, cable cycles); repairs are reported as notices. Saving is atomic (temporary file, then rename). Limits: file up to 256 MiB, unpacked model up to 64 MiB, at most 64 samples (at most 64 Mi values in total); details in [docs/SICHERHEIT.md](docs/SICHERHEIT.md). Scenes in the JSON format (v1–v4) are recognised and converted when opening.

## Folders and environment variables

| What | Location |
|---|---|
| Settings (`settings.json`) | Linux `~/.config/Patchtable/`, Windows `%APPDATA%\Patchtable\`, macOS `~/Library/Application Support/Patchtable/` |
| Data (bank, recovery) | Linux `~/.local/share/Patchtable/`, Windows `%APPDATA%\Patchtable\`, macOS `~/Library/Application Support/Patchtable/` |
| Tables, samples, exports (configurable) | `Documents/Patchtable`, containing `Samples` and `Export` |

| Variable | Effect |
|---|---|
| `PATCHTABLE_CONFIG_DIR`, `PATCHTABLE_DATA_DIR` | Redirect the app's settings or data folder (e.g. for portable use) |
| `PATCHTABLE_HOME` | Portable operation of the network layer (`config/`, `data/`, `cache/` below the folder) |
| `PT_LANG` | Force the language (`de` or `en`) |

On the command line: `patchtable [file.ptbl]` opens a table; `patchtable --version`, `--license` and `--licenses` print the version and the license texts.

## Network and privacy

Patchtable needs **no connection** to any server; playing, saving, export, lessons and badges stay on your device, and there is no telemetry. Only one function uses the network, and it can be switched off:

- **Updates:** the version check at start (Settings → Network) and the self-update (Windows `.exe` and Linux `.bin`, only on request) download exclusively from the project's latest GitHub release and only with a valid Ed25519 signature ([docs/SICHERHEIT.md](docs/SICHERHEIT.md)).

## Contributing

Bugs, ideas and pull requests are welcome: [CONTRIBUTING.md](CONTRIBUTING.md) describes the structure, conventions and the checks before a pull request. Reporting bugs: *Help → Report a problem …* in the program produces a report (without tables, without audio) to paste into an [issue](https://github.com/Patchtable/Patchtable/issues/new/choose). Please do not report security vulnerabilities in public: [SECURITY.md](SECURITY.md).

## Documentation

- [docs/INSTALL.md](docs/INSTALL.md) · [docs/INSTALL.de.md](docs/INSTALL.de.md) – installation for Windows, macOS, Linux and Android
- [docs/HILFE-EN.md](docs/HILFE-EN.md) · [docs/HILFE-DE.md](docs/HILFE-DE.md) – user manual
- [BUILD.md](BUILD.md) – building on Windows, Linux, macOS and Android; icon, file association, installer, tests
- [docs/LINUX.md](docs/LINUX.md) – Linux: which file for which distribution, runtime libraries, building packages yourself
- [docs/ANDROID.md](docs/ANDROID.md) – Android: building, signing, peculiarities
- [docs/RELEASE.md](docs/RELEASE.md) – publishing a release, step by step
- [docs/GITHUB-ACTIONS.md](docs/GITHUB-ACTIONS.md) – automatic checks (continuous integration)
- [docs/SICHERHEIT.md](docs/SICHERHEIT.md) – security concept
- [CHANGELOG.md](CHANGELOG.md) – changes

## AI DISCLAIMER
Patchtable was developed with substantial assistance from AI coding tools(Claude Sonnet 5.5 and Claude Opus 5.5). We want to be completely transparent about that.
The concept, architecture, technical direction and development decisions are our own. We used AI as a coding assistant throughout implementation.

## License

© 2026 Patchtable.net. Patchtable is free software and is licensed under the **GNU General Public License, version 3 or later (GPL-3.0-or-later)**, see [LICENSE](LICENSE). You may use, share and modify it, also commercially, as long as you supply the license and the source code and pass on modified versions under the GPL as well. There is no warranty. Source code: <https://github.com/Patchtable/Patchtable>.

**Third-party components** (Rust crates, fonts, Android libraries): `crates/pt-app/assets/THIRD-PARTY-LICENSES.txt`. Both texts are embedded in the program file and are available on all platforms under **Help → Licences …**; all packages additionally include `LICENSE` and `THIRD-PARTY-LICENSES.txt`. The second file is generated by `python tools/licenses/gen-third-party.py` from `Cargo.lock` (re-run it after every change to the dependencies); `deny.toml` only allows licenses compatible with the GPL-3.0 (`cargo deny check licenses`). The bundled fonts Inter (SIL OFL 1.1) and DejaVu Sans (Bitstream Vera License) are under their own free licenses (`crates/pt-app/assets/fonts/`).
