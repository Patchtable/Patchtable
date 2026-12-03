# Building Patchtable (Rust)

Patchtable is built locally; releases are built on your own machines and published by hand (see [docs/RELEASE.md](docs/RELEASE.md)). GitHub Actions only runs the automatic checks (`ci.yml`, see [docs/GITHUB-ACTIONS.md](docs/GITHUB-ACTIONS.md)). This guide walks step by step through Windows, Linux and macOS and ends with the optional steps (icon, file association, installer) and the test commands.

> **Beta:** Patchtable is developed and most thoroughly tried on Linux. The Windows, macOS and Android branches (especially `pt-vst`: loading plugin modules, search paths) are less tried; errors may occur on the first build on your own machine. How to report them is described in the section [Reporting problems](#reporting-problems).

> **All platforms from one Windows PC** (Windows, Linux via VMs, Android, macOS via a macOS VM): [docs/BUILD-ALLE-PLATTFORMEN.md](docs/BUILD-ALLE-PLATTFORMEN.md), with the collecting script `tools/build-all.ps1`.

> **Publishing a release** (signed `releases.json`, GitHub release, checksums): [docs/RELEASE.md](docs/RELEASE.md).

> **Android (tablets, phones, Chromebooks):** short version in the section [Android](#android-apk-and-play-store-bundle) below, in detail in [docs/ANDROID.md](docs/ANDROID.md) (Android Studio, NDK, `cargo-ndk`, Gradle project in `android/`).

## Overview

| | |
|---|---|
| Rust | **1.95 or newer** (required by eframe/egui 0.37). After `rustup update stable`, check with `rustc -V`. |
| Workspace | `Cargo.toml` in the project folder, six crates under `crates/` (`pt-core`, `pt-audio`, `pt-vst`, `pt-net`, `pt-app` and `pt-android`; the last one is empty on the desktop) |
| Program | The program is called **`patchtable`** (Windows: `patchtable.exe`), not `pt-app`: the crate is called `pt-app`, and the program file is named in its `Cargo.toml` as `[[bin]] name = "patchtable"`. |
| Result | `target/release/patchtable` (Windows: `target\release\patchtable.exe`) |
| VST search | Runs in a separate process that the app starts from the **same program file** (`patchtable --vst-scan <plugin>`). There is no second helper program any more; a single `patchtable` or `patchtable.exe` is enough. (`pt-vst-scan` remains only as a test helper in the crate `pt-vst`.) |
| Duration | The first release build downloads many packages and takes several minutes depending on the machine (egui, symphonia, rustls). Later builds are incremental. |
| Memory | The release build uses `lto = "thin"`; plan for at least 4 GB of free RAM and a few GB of disk space for `target/`. |

### What you can build and how (overview)

| Target | Where to build | Command / script | Result |
|---|---|---|---|
| Windows x86_64 | Windows (x64) | `cargo build --release -p pt-app` | `target\release\patchtable.exe` |
| Windows ARM64 | Windows on ARM (or x64 with the ARM64 add-on) | as above, if needed `--target aarch64-pc-windows-msvc` | `patchtable.exe` (ARM64) |
| Linux x86_64 / aarch64 | Linux of the same architecture (ARM natively on an ARM machine) | `cargo build --release -p pt-app` | `target/release/patchtable` |
| Linux packages (tar.gz, .deb, .rpm, Arch, .bin, AppImage, Flatpak) | Linux | `tools/ci/package-linux*.sh`, see [Building Linux packages](#building-linux-packages) | `patchtable-<V>-linux-<arch>.<extension>` |
| macOS universal (Intel + Apple silicon) | macOS | two builds, then `tools/ci/package-macos.sh <V> out` | `.app`, `.dmg`, `.zip` |
| Android (all processor types) | Windows/Linux/macOS with Android SDK and NDK | `android/scripts/build.sh release` (Windows: `build.ps1`) | APK; `bundle` gives the `.aab` for the Play Store |
| **Everything from one Windows PC** | Windows PC + VMware VMs (Ubuntu, macOS) | `pt-build` in the Ubuntu VM, macOS script in the macOS VM, then `tools\build-all.ps1` | `dist\<version>\` with all release files ([docs/BUILD-ALLE-PLATTFORMEN.md](docs/BUILD-ALLE-PLATTFORMEN.md)) |

**Chromebooks:** no separate builds needed; the Android APK contains ARM 32/64 and Intel 32/64, and in the Chromebook's Linux environment the `.deb` and Flatpak (`x86_64`/`aarch64`) work.

File names of the release files: `patchtable-<version>-<windows|linux|macos|android>-<x86_64|aarch64|universal>.<extension>` (the website and the self-update rely on this).

The recommended build order, the same everywhere:

```
cargo check -p pt-vst                       # first: finds errors of the Windows/macOS branches quickly
cargo build --release -p pt-app   # builds the single program file patchtable
```

`cargo build --release --workspace` additionally builds all other crates (and the test helper `pt-vst-scan`), but is not needed for normal use.

---

## Windows 10/11 (x86_64 and ARM64)

1. **Install Visual Studio Build Tools (MSVC).** Download "Build Tools for Visual Studio 2022" from visualstudio.microsoft.com and choose the workload **"Desktop development with C++"** in the installer (it contains MSVC v143 and the Windows 10/11 SDK). Or in the command prompt:

   ```
   winget install Microsoft.VisualStudio.2022.BuildTools --override "--wait --passive --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
   ```

   Then restart the PC if the installer asks for it. The GNU toolchain (MinGW) is not supported; please use the MSVC variant.
2. **Install Rust** (`rustup-init.exe` from rustup.rs). Choose the default installation when asked; the host triple must be `x86_64-pc-windows-msvc`. Open a new command prompt or PowerShell and check:

   ```
   rustc -V          :: must show 1.95 or higher
   rustup update stable
   ```
3. **Open the project folder** (the cloned folder, e.g. `C:\Users\<name>\Patchtable`):

   ```
   cd /d C:\Users\<name>\Patchtable
   cargo check -p pt-vst
   cargo build --release -p pt-app -p pt-vst
   ```
4. **Result:** `target\release\patchtable.exe` (a single file with the program icon embedded, runs without further files). Start it with a double-click or with `cargo run -p pt-app --release`.
5. **Windows on ARM (ARM64), optional:**
   - *On an ARM machine* (Surface Pro X/Copilot+ PC …): Visual Studio Build Tools with the component **"MSVC v143 – VS 2022 C++ ARM64 build tools"** and Rust with the host triple `aarch64-pc-windows-msvc`; then exactly the commands above.
   - *On an x64 machine (cross build):* choose the same component in the installer, then `rustup target add aarch64-pc-windows-msvc` and `cargo build --release -p pt-app --target aarch64-pc-windows-msvc`; result `target\aarch64-pc-windows-msvc\release\patchtable.exe`.
   - **Clang is needed:** the TLS library `ring` compiles C code with Clang for ARM64. Without it cargo aborts with "failed to find tool \"clang\"". Install: `winget install LLVM.LLVM` (then a new terminal) or "C++ Clang tools for Windows" in the Visual Studio installer; for a cross build from x64 additionally `set CC_aarch64_pc_windows_msvc=clang-cl`. `tools\build-all.ps1` finds Clang itself.
   - The ARM64 version has not yet been tried on real hardware (`ring`/TLS and the resource compiler are the most likely stumbling blocks).
6. **Creating the release files by hand** (`<arch>` = `x86_64` or `aarch64`), PowerShell in the project folder:

   ```
   $v = "0.1.1"; $arch = "x86_64"; $name = "patchtable-$v-windows-$arch"
   New-Item -ItemType Directory -Force out | Out-Null
   Copy-Item target\release\patchtable.exe "out\$name.exe"
   New-Item -ItemType Directory -Force "out\stage\$name" | Out-Null
   Copy-Item target\release\patchtable.exe, LICENSE "out\stage\$name"
   Compress-Archive -Path "out\stage\$name" -DestinationPath "out\$name.zip" -Force
   ```

   There is no installer (only the single file and the ZIP).
7. **Windows notes**
   - The file you built yourself is not signed: SmartScreen may require "More info → Run anyway"; the firewall may ask on the first connection (version check at GitHub).
   - Audio runs through WASAPI, MIDI through WinMM (via cpal and midir, no additional drivers needed). ASIO is not built in.
   - Standard search folders for VST3: `%CommonProgramFiles%\VST3` and `%LOCALAPPDATA%\Programs\Common\VST3`; further folders in the settings under "Paths".
   - If an additional console window opens at start, the program lacks the attribute `#![windows_subsystem = "windows"]` in `crates/pt-app/src/main.rs` (currently not set). Please mention it in the bug report.
   - The app only gets its taskbar entry and file icon with an embedded icon (see [Icon and resources](#embedding-icon-and-resources)).

## Linux (Debian, Ubuntu, Arch, Fedora, openSUSE and derivatives; x86_64 and aarch64)

Ready-made packages for all common distributions and what Patchtable needs at run time: [docs/LINUX.md](docs/LINUX.md). This section is about building it yourself; the packages below apply to Debian and Ubuntu, and the equivalents for other distributions follow after the block.

1. **Install packages:**

   ```
   sudo apt update
   sudo apt install build-essential curl git pkg-config \
     libasound2-dev libx11-dev libxkbcommon-dev libwayland-dev libxcb1-dev \
     libgl1-mesa-dev libssl-dev libudev-dev
   ```


   What of this is really needed:
   - **`build-essential`, `pkg-config`, `libasound2-dev`** are certainly required for building (ALSA for audio and MIDI through `cpal` and `midir`).
   - `libx11-dev`, `libxkbcommon-dev`, `libwayland-dev`, `libxcb1-dev`, `libgl1-mesa-dev` provide the windowing/graphics libraries; to our knowledge the interface only loads X11, XKB and Wayland at run time, but the packages are still the safe choice (and the runtime libraries must be installed).
   - `libssl-dev` and `libudev-dev` do not occur in the current `Cargo.lock` (TLS runs through rustls, no udev); they do no harm and cover later dependencies.
   - **File dialogs** (open, save) run through the XDG desktop portal on Linux: `xdg-desktop-portal` plus a backend (`xdg-desktop-portal-gtk` or `-kde`) should be installed, otherwise no dialog appears.
   - Audio servers: PipeWire, PulseAudio and JACK are addressed through the ALSA interface; a running server with an ALSA bridge is enough.

   For other distributions (only a C compiler, `pkg-config` and the ALSA development files are mandatory for building; the other packages ensure the runtime libraries, untested):
   - **Arch, Manjaro, EndeavourOS:** `sudo pacman -S --needed base-devel git curl alsa-lib libx11 libxkbcommon libxkbcommon-x11 wayland libxcb libglvnd`
   - **Fedora, RHEL and derivatives:** `sudo dnf install gcc git curl pkgconf-pkg-config alsa-lib-devel libX11-devel libxkbcommon-devel libxkbcommon-x11-devel wayland-devel libxcb-devel mesa-libGL-devel mesa-libEGL-devel` (additionally `dbus-devel` only for `keyring-store`)
   - **openSUSE:** `sudo zypper install gcc git curl pkg-config alsa-devel libX11-devel libxkbcommon-devel libxkbcommon-x11-devel wayland-devel libxcb-devel Mesa-libGL-devel Mesa-libEGL-devel`
   - **Void (glibc):** `sudo xbps-install base-devel git curl pkg-config alsa-lib-devel libX11-devel libxkbcommon-devel wayland-devel libxcb-devel libglvnd-devel`
2. **Install Rust:**

   ```
   curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
   source "$HOME/.cargo/env"
   rustup update stable
   rustc -V          # 1.95 or higher
   ```
3. **Build:**

   ```
   cd Patchtable-Rust
   cargo check -p pt-vst
   cargo build --release -p pt-app -p pt-vst
   ```
4. **Result:** `target/release/patchtable` (a single file). Start: `./target/release/patchtable` or `cargo run -p pt-app --release`. **aarch64** (Raspberry Pi 4/5 with a 64-bit system, ARM notebooks, ARM servers): the same steps natively on the ARM machine; the package lists above apply unchanged. A cross build from x86_64 is not planned.
5. **Notes**
   - For release files (packages), build on Ubuntu 22.04 (glibc 2.35) so that the result runs on older distributions; a program you build yourself only runs on systems with at least the glibc of the build system.
   - On weak machines (2 cores) do not test the whole workspace at once; build single crates one after another and keep `CARGO_TARGET_DIR` shared.
   - Standard search folders for VST3: `~/.vst3`, `/usr/lib/vst3`, `/usr/local/lib/vst3`. The editor embedding (not connected yet) will only support plugins without an `IRunLoop` requirement on Linux.
   - File association and menu entry: see [File association](#file-association).

### Building Linux packages

All scripts are in `tools/ci/`, take the finished program file (`cargo build --release -p pt-app`) and write to `<output folder>`; they detect the machine's architecture (`uname -m`: `x86_64` or `aarch64`) and put it into the file name. Always call them from the project folder:

```
V=0.1.1
tools/ci/package-linux.sh          $V target/release/patchtable out     # tar.gz with install.sh (any distribution)
tools/ci/package-linux-deb.sh      $V target/release/patchtable out     # .deb          (needs dpkg-deb)
tools/ci/package-linux-rpm.sh      $V target/release/patchtable out     # .rpm          (needs rpmbuild)
tools/ci/package-linux-arch.sh     $V out/patchtable-$V-linux-x86_64.tar.gz out   # Arch package, x86_64 only (docker or makepkg)
tools/ci/package-linux-appimage.sh $V target/release/patchtable out     # .AppImage     (downloads appimagetool, see below)
tools/ci/package-linux-flatpak.sh  $V target/release/patchtable out     # .flatpak      (needs flatpak and flatpak-builder)
install -m755 target/release/patchtable out/patchtable-$V-linux-x86_64.bin   # single file for the self-update (strip optional)
```

| File | For whom | Notes |
|---|---|---|
| `….tar.gz` | any distribution | contains `install.sh` (user installation into `~/.local`) |
| `….deb`, `….rpm` | Debian/Ubuntu/Mint, Fedora/openSUSE/RHEL | x86_64 and aarch64 |
| `….pkg.tar.zst` | Arch, Manjaro, EndeavourOS | x86_64 only; template for the AUR in `docs/packaging/arch/PKGBUILD` |
| `….bin` | anyone who only wants the program file; self-update | name exactly `patchtable-<V>-linux-<arch>.bin` |
| `….AppImage` | any desktop distribution, without installation | `appimagetool` 1.9.1 with a pinned checksum (`tools/ci/appimage-tools.env`); trial run without checksum: `PT_APPIMAGE_TOFU=1`; own tool: `APPIMAGETOOL=/path`; runtime locally: `APPIMAGE_RUNTIME_FILE` |
| `….flatpak` | everyone with Flatpak, also ChromeOS | ID `net.patchtable.Patchtable`, runtime `org.freedesktop.Platform` 25.08 (fetched from Flathub on the first build, network needed); manifest in `docs/packaging/flatpak/`; no Flathub listing |

AppImage and Flatpak never replace themselves; the app offers the matching file for download when there is a new version. Which file for whom: [docs/LINUX.md](docs/LINUX.md). The AppImage and Flatpak scripts have so far only been tested with dummies (beta). An `aarch64` Flatpak on an x86_64 machine needs `qemu-user-static` with `binfmt_misc` (`sudo apt install qemu-user-static binfmt-support`) and `PT_ARCH=aarch64`; `tools/vm/guest-build-ubuntu.sh` sets that up.

## macOS (universal: Intel from 10.13, Apple silicon from 11)

1. **Install the Xcode Command Line Tools** (compiler, linker, SDK; full Xcode is not needed):

   ```
   xcode-select --install
   ```
2. **Install Rust:**

   ```
   curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
   source "$HOME/.cargo/env"
   rustup update stable
   rustc -V          # 1.95 or higher
   ```
3. **Build:**

   ```
   cd Patchtable-Rust
   cargo check -p pt-vst           # first test for the macOS branch (core-foundation)
   cargo build --release -p pt-app -p pt-vst
   ```
4. **Result:** `target/release/patchtable`. For a program for both architectures:

   ```
   rustup target add x86_64-apple-darwin aarch64-apple-darwin
   MACOSX_DEPLOYMENT_TARGET=10.13 cargo build --release -p pt-app -p pt-vst --target x86_64-apple-darwin   # minimum version of the Intel part
   MACOSX_DEPLOYMENT_TARGET=11.0 cargo build --release -p pt-app -p pt-vst --target aarch64-apple-darwin
   lipo -create -output patchtable target/x86_64-apple-darwin/release/patchtable target/aarch64-apple-darwin/release/patchtable
   ```
   The minimum version of the Intel part is 10.13 (High Sierra, `MACOSX_DEPLOYMENT_TARGET`); Apple silicon technically starts at 11.0. Whether the file runs on such an old Mac has not been tried; if in doubt, replace `10.13` with `11.0`.
5. **App bundle, ZIP and DMG with one script** (after the two builds from step 4, without manual `lipo` work):

   ```
   MACOS_MIN_VERSION=10.13 tools/ci/package-macos.sh 0.1.1 out
   ```

   Result: `out/patchtable-0.1.1-macos-universal.dmg` and `.zip` (universal `Patchtable.app`, Info.plist from `docs/packaging/Info.plist.example` with the version and `LSMinimumSystemVersion` set, icon from `assets/icon.svg`). The script only signs with the environment variables `MACOS_CERT_P12_BASE64`, `MACOS_CERT_PASSWORD`, `MACOS_SIGN_IDENTITY` (Developer ID) and only notarises with `MACOS_NOTARY_APPLE_ID`, `MACOS_NOTARY_PASSWORD`, `MACOS_NOTARY_TEAM_ID`; without them it is signed ad hoc. For your own Mac the manual way is enough:
6. **App bundle (`Patchtable.app`) by hand** from the building blocks (Info.plist template: `docs/packaging/Info.plist.example`):

   ```
   mkdir -p Patchtable.app/Contents/MacOS Patchtable.app/Contents/Resources
   cp target/release/patchtable Patchtable.app/Contents/MacOS/
   cp docs/packaging/Info.plist.example Patchtable.app/Contents/Info.plist     # check the values first
   cp Patchtable.icns Patchtable.app/Contents/Resources/                        # see the icon section
   codesign --force --deep --sign - Patchtable.app                              # ad-hoc signature (for your own Mac only)
   ```

   Gatekeeper: a non-notarised app can be started on the first launch with right-click → "Open"; for downloaded copies `xattr -dr com.apple.quarantine Patchtable.app` helps. Passing it on to other Macs needs a developer certificate and notarisation (not part of this project).
7. **macOS notes:** audio through CoreAudio, MIDI through CoreMIDI (no permission prompt). Standard search folders for VST3: `/Library/Audio/Plug-Ins/VST3` and `~/Library/Audio/Plug-Ins/VST3`. macOS hands over files and addresses by Apple Event, not by command line; the app does not evaluate Apple Events yet (see File association).

## Android (APK and Play Store bundle)

Detailed guide with troubleshooting: [docs/ANDROID.md](docs/ANDROID.md). Short version:

1. **Requirements:** Rust with the Android targets (`rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android i686-linux-android`), Android Studio with **SDK Platform 36**, **NDK 27.2.12479018**, build tools, JDK 17+, `cargo install cargo-ndk`, `ANDROID_HOME` set.
2. **Build** in the project folder (Windows: `android\scripts\build.ps1`, otherwise `android/scripts/build.sh`):

   ```
   android/scripts/build.sh debug                                               # APK for trying out (arm64-v8a and x86_64)
   android/scripts/build.sh release -PrustAbis=arm64-v8a,armeabi-v7a,x86_64,x86 -PversionName=0.1.1 -PversionCode=1   # one APK for all devices
   android/scripts/build.sh bundle  -PrustAbis=arm64-v8a,armeabi-v7a,x86_64,x86 -PversionName=0.1.1 -PversionCode=1   # .aab for the Play Store
   ```

   Results: `android/app/build/outputs/apk/release/app-release.apk` or `…/bundle/release/app-release.aab`. For the release, rename the APK to `patchtable-<V>-android-universal.apk`.
3. **Signing:** release and bundle need your own key (`android/keystore.properties`, instructions in ANDROID.md); without it the release build aborts (`-PallowDebugSigning=true` allows the debug key for trying out only).
4. **Versions:** `-PversionName` (e.g. `0.1.1`) and `-PversionCode` (an integer that must rise with every Play upload). Without them the defaults in `android/app/build.gradle.kts` apply.
5. **Platform:** `minSdk` 26 (Android 8.0), `compileSdk`/`targetSdk` 36 (Play Store requirement). Chromebooks: the same APK; a touchscreen is not required in the manifest.

## Publishing a release

Releases are built on your own machines and published by hand with `gh`; the whole procedure (signing key, `releases.json`, checksums, draft release, publishing) is described step by step in [docs/RELEASE.md](docs/RELEASE.md). In short:

1. **Once:** create the repository on GitHub, enter the repository in `crates/pt-net/src/release_source.rs` (`RELEASE_REPO`) and the update key in `update_keys.rs`.
2. **Raise the version** in `Cargo.toml`.
3. **Build** all platforms (`tools\build-all.ps1` collects everything in `dist\<version>\`).
4. **Sign and publish** with `node tools/release.js …` and `gh release create …` as in RELEASE.md. **Do not tick "Set as a pre-release"** when publishing, otherwise `releases/latest` ignores the release (the app's update check, the download page).

---

## Build options

### VST editor window (`editor`)

The feature `editor` (embedding the plugin interface in a native window) is switched on by default in `pt-app`: on Windows the app opens its own Win32 window (`windows-sys`) for it, on Linux an X11 window. macOS is not implemented yet (there the parameter list stays in the inspector).

### Embedding icon and resources

The source image is `assets/icon.svg`. All targets need a raster image from it; with ImageMagick (with SVG support) or Inkscape:

```
magick -background none -density 384 assets/icon.svg -define icon:auto-resize=256,128,64,48,32,16 patchtable.ico     # Windows
magick -background none -density 384 assets/icon.svg -resize 512x512 patchtable.png                                   # Linux
magick -background none -density 384 assets/icon.svg -resize 1024x1024 icon_1024.png                                  # macOS (source image)
```

**Windows (`patchtable.ico` into the .exe)**, two ways:

1. *Without code in the project:* after building, with [rcedit](https://github.com/electron/rcedit):

   ```
   rcedit target\release\patchtable.exe --set-icon patchtable.ico --set-version-string ProductName "Patchtable" --set-version-string FileDescription "Patchtable" --set-file-version 0.1.1 --set-product-version 0.1.1
   ```
2. *Fixed in the build (proposal for the crate `pt-app`, up to its maintainers):* `build.rs` with `embed-resource` and the template `docs/packaging/patchtable.rc.example` (copy it to `crates/pt-app/patchtable.rc` and put `patchtable.ico` next to it):

   ```toml
   # crates/pt-app/Cargo.toml
   [build-dependencies]
   embed-resource = "2"
   ```

   ```rust
   // crates/pt-app/build.rs
   fn main() {
       if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
           embed_resource::compile("patchtable.rc", embed_resource::NONE);
       }
       println!("cargo:rerun-if-changed=patchtable.rc");
   }
   ```

   `embed-resource` uses `rc.exe` from the Build Tools (or `windres` with the GNU toolchain). With version 3 of the crate, `compile` has a different return type (append `.manifest_optional()`); the respective crate documentation applies. The window/taskbar icon at run time is set by the app itself (viewport icon); that is independent of the .exe resource.

**Linux:** the icon is shown through the `.desktop` entry (`Icon=patchtable`):

```
install -Dm644 assets/icon.svg ~/.local/share/icons/hicolor/scalable/apps/patchtable.svg
```

**macOS (`Patchtable.icns`)** from the 1024-pixel image:

```
mkdir Patchtable.iconset
for s in 16 32 128 256 512; do
  sips -z $s $s icon_1024.png --out Patchtable.iconset/icon_${s}x${s}.png
  sips -z $((s*2)) $((s*2)) icon_1024.png --out Patchtable.iconset/icon_${s}x${s}@2x.png
done
iconutil -c icns Patchtable.iconset -o Patchtable.icns
```

### File association

The goal is an association: files `*.ptbl` (and the old extension `*.ptable`) open in Patchtable (MIME type `application/x-patchtable`, file identifier `PTBL`). The templates are in `docs/packaging/`:

| File | Purpose |
|---|---|
| `patchtable.reg` | Windows: registry entries under `HKEY_CURRENT_USER\Software\Classes` (no administrator needed) |
| `patchtable.desktop` | Linux: menu entry, associates `*.ptbl` |
| `patchtable-mime.xml` | Linux: MIME type `application/x-patchtable` (extension and magic `PTBL`) |
| `Info.plist.example` | macOS: excerpt for `Patchtable.app` (document type, UTI) |
| `patchtable.rc.example` | Windows: resource file for embedding icon and version information |

> **Self-update:** so that the running exe can replace itself, a version in the latest GitHub release needs a single file per platform, named `patchtable-<version>-windows-x86_64.exe` or `patchtable-<version>-linux-x86_64.bin` (signed with `tools/release.js … --sign-key`; the public key is in `crates/pt-net/src/update_keys.rs`). Archives, installers and the macOS package remain normal downloads.
>
> **Updates always come from the latest GitHub release** (`releases.json` as an asset, files under `releases/download/v<version>/`). Anyone who builds or forks the project themselves enters **their** repository in `RELEASE_REPO` (`crates/pt-net/src/release_source.rs`, `"owner/repo"`) and **their** public key in `crates/pt-net/src/update_keys.rs`; without both the app reports "Updates not set up" and downloads nothing. The release procedure: [docs/RELEASE.md](docs/RELEASE.md).

> **Without manual work (portable exe):** in the app under **Settings → Appearance → "Association with the system"**, one click on "Associate with the system" sets up Windows (registry under `HKEY_CURRENT_USER`, via `reg.exe`) or Linux (`~/.local/share/applications/patchtable-portable.desktop`, MIME type, `xdg-mime default`) for the currently running file; "Remove association" undoes everything (module `crates/pt-app/src/assoc.rs`; macOS and Android: no button). The templates above remain for installers, packages and manual setup.

> **Note:** all associations pass a file path to the app as an argument at start. `crates/pt-app/src/main.rs` evaluates it (`patchtable [file.ptbl]`, module `launch.rs`, detection through `launch::parse_launch_args`): the table is opened after the start. With the setting "Single window only" (default: on) a second start hands the argument to the running window and exits (local port on 127.0.0.1, port in the file `instance.port` in the data folder); `PATCHTABLE_MULTI=1` switches that off. Only what is recognised as a `.ptbl` path is passed on. Apple Events are **not** evaluated: on macOS files arrive that way instead of as an argument, so the association does not work there yet. Dragging a file into the window and File → Open work everywhere.

**Windows:**
1. In `docs\packaging\patchtable.reg`, replace the path to `patchtable.exe` (backslashes in `.reg` doubled: `C:\\Programs\\Patchtable\\patchtable.exe`). The preset is the placeholder `C:\\Path\\to\\patchtable.exe`.
2. Double-click the `.reg` file and confirm. The entries only apply to the signed-in user.
3. Undo: `reg delete HKCU\Software\Classes\.ptbl /f`, `reg delete HKCU\Software\Classes\Patchtable.Table /f` (and, if present from an older version, `reg delete HKCU\Software\Classes\patchtable /f`).

**Linux:**

```
install -Dm644 docs/packaging/patchtable-mime.xml ~/.local/share/mime/packages/patchtable.xml
update-mime-database ~/.local/share/mime
install -Dm644 docs/packaging/patchtable.desktop ~/.local/share/applications/patchtable.desktop
update-desktop-database ~/.local/share/applications
xdg-mime default patchtable.desktop application/x-patchtable
```

`Exec=patchtable %U` assumes that `patchtable` is in the `PATH`; otherwise put the full path in the `.desktop` file (e.g. `Exec=/home/me/Patchtable-Rust/target/release/patchtable %U`).

**macOS:** take over the Info.plist excerpt into `Patchtable.app/Contents/Info.plist` (see above). After that `/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -f Patchtable.app` registers the bundle (or open it once in the Finder). For files to arrive, the app has to handle Apple Events (see the note above).

### Installer (optional)

An installer is not required; the single file `patchtable` is enough. If you want one:

- **Windows:** [Inno Setup](https://jrsoftware.org/isinfo.php) or WiX/`cargo-wix`. An Inno script copies `patchtable.exe` to `{autopf}\Patchtable`, creates a Start menu entry and writes the entries from `patchtable.reg` in the `[Registry]` section (root `HKA`, path `Software\Classes\...`, `{app}\patchtable.exe` instead of fixed paths). Alternative: the ZIP with the exe and the `.reg` template (the release already contains `patchtable-<V>-windows-<arch>.zip`).
- **Linux:** the scripts `tools/ci/package-linux*.sh` build `.deb`, `.rpm`, Arch package and tar.gz with `install.sh` (see [docs/LINUX.md](docs/LINUX.md)); plus AppImage (`package-linux-appimage.sh`) and Flatpak (`package-linux-flatpak.sh`), each for `x86_64` and `aarch64`. The AppImage is not more independent than the tar.gz, because the program loads the windowing and graphics libraries from the system anyway; it is just a single file that starts without installation.
- **macOS:** `hdiutil create -volname Patchtable -srcfolder Patchtable.app -ov -format UDZO Patchtable.dmg`.

The program writes nothing next to its own file: settings, bank and recovery are in the user folder (see the README, section "Folders and environment variables"). With `PATCHTABLE_CONFIG_DIR`, `PATCHTABLE_DATA_DIR` and `PATCHTABLE_HOME` (plus the paths for tables, samples and exports in the settings) a portable setup can be arranged, e.g. on a USB stick.

---

## Tests

```
cargo test -p pt-core        # data model, .ptbl, scene import, history, templates
cargo test -p pt-audio       # engine, sources, effects, modulators, export, MIDI, sampler
cargo test -p pt-vst         # VST3 hosting with a built-in test plugin (no real plugins needed)
cargo test -p pt-net         # update check; no real network
cargo test -p pt-app         # actions, document, settings, lessons, export, integration
cargo test --workspace       # everything in sequence
```

Further checks:

| Command | Purpose |
|---|---|
| `cargo test --release -p pt-audio -- --ignored lastprobe --nocapture` | load test of the engine (22 pucks ≈ 12 % of one core) |
| `cargo test --release -p pt-audio fx::tests::bench -- --ignored --nocapture` | run time of all effects |
| `cargo test -p pt-audio -- --ignored --nocapture kalibrierung` | level overview of the drum sources |
| `cargo test -p pt-audio voices::melodic -- --ignored melodic_report` | diagnosis of the melodic sources |
| `PT_VST_TEST_MODULE=/path/to/plugin.vst3 cargo test -p pt-vst --test real_module` | loads a real `.vst3` bundle from disk (Windows: `set PT_VST_TEST_MODULE=C:\...\plugin.vst3`) |
| `bash tests/install-sh-test.sh` | tests the Linux install script `install.sh` against a local mock server (needs bash, python3, tar; no network) |
| `cargo check -p pt-vst` | type check, also of the Windows/macOS branches, on the respective platform |

The test counts grow with development; what matters is that all are green (`cargo test --workspace` shows the total).

**Trying out the language:** "Automatic" takes the display language of the system (Windows, macOS) or `LANG` (Linux). With `PT_LANG=en` (or `de`) another language can be forced without touching the settings.

**Visual check after building:**
1. The program starts, the window appears, the welcome window can be closed.
2. Settings → Audio shows devices; "Load techno starter" and the space bar sound; the level meter moves.
3. Drag a puck, controls on the edge and ring, step dots, undo/redo.
4. Save, restart the program, open the file; Export → WAV opens in an audio program.
5. Sample puck: drag an audio file onto the puck. VST puck: "Find plugins" in the inspector (on a PC with VST3 instruments installed).
6. Settings → Network: the update check works with "Check now" (after the repository is set in `RELEASE_REPO`).

## License texts

Patchtable is under GPL-3.0-or-later; every distribution of the program file must include the license text. Three things take care of that:

1. **In the program:** `LICENSE` and `crates/pt-app/assets/THIRD-PARTY-LICENSES.txt` are embedded with `include_str!` (`crates/pt-app/src/licenses.rs`) and are available under **Help → Licences …** (on Android as well; there is no file next to the APK). On Linux/macOS: `patchtable --version | --license | --licenses`.
2. **In the packages:** the scripts in `tools/ci/` (tar.gz, .deb, .rpm, AppImage, Flatpak, macOS app) as well as `tools/build-all.ps1` (Windows ZIP) add both files.
3. **Keeping `THIRD-PARTY-LICENSES.txt` current:** after every change to `Cargo.lock` (new crate, new version) run `python tools/licenses/gen-third-party.py` (needs only Python 3 and Cargo; `--check` verifies that the file matches). Otherwise the test `cargo test -p pt-app licenses` fails. New fonts or Android libraries are entered in the script (`MANUAL`) and under `crates/pt-app/assets/fonts/LICENSE-*.txt`.

License check of the dependencies: `cargo install cargo-deny --locked`, then `cargo deny check licenses` (the allowed licenses are in `deny.toml`).

## Reporting problems

Especially on Windows and macOS there can be errors on the first build. This is how they can be fixed quickly:

1. Capture the error **completely**, not just the last line: the first `error[E…]` (with the lines above and below it) is usually the cause, the following ones are consequences.

   ```
   cargo check -p pt-vst 2>&1 | tee build.log          # Linux/macOS
   cargo check -p pt-vst 2>&1 | Tee-Object build.log   # Windows PowerShell
   ```
2. In addition, state `rustc -Vv`, the operating system with version (Windows build number, macOS version, Linux distribution) and the CPU architecture.
3. For run-time errors (crash, no sound, no window): what happened, what the notice in the app or on the table says, and – if available – the console output (`RUST_BACKTRACE=1 patchtable`). For a crash in a plugin: name and manufacturer of the VST3 plugin.
4. Submit both (log and description) as a [GitHub issue](https://github.com/Patchtable/Patchtable/issues/new/choose) (template "Build" or "Bug"). The file `build.log` contains no personal data except paths.
