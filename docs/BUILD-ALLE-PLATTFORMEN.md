# All builds from one Windows PC

Summary (state 02.12.2026): **From a single Windows PC with VMware Workstation** all release files can be produced: Windows x86_64 and ARM64 and Android (all processor types, also for Chromebooks) you build directly on the PC, Linux (x86_64 and aarch64) in an Ubuntu 22.04 VM, macOS (universal) in a macOS VM. `tools\build-all.ps1` collects everything in `dist\<version>\` (section 7). Publishing the result is described in [RELEASE.md](RELEASE.md).

> **Without a macOS machine of your own:** `docs/packaging/build-macos.yml` is a template for a GitHub Actions workflow that builds the universal `Patchtable.app` in the cloud (section 6.1). The automatic checks of the project are described in [GITHUB-ACTIONS.md](GITHUB-ACTIONS.md).

> **State 24.11.2026:** this guide and the script `tools/build-all.ps1` were written on Linux and checked against the project files, but **not run on a real Windows PC**. Something may go wrong on the first run; the section [Troubleshooting](#troubleshooting) covers the most likely cases.

## 1. What works where?

| Target | On the Windows PC? | How | Result |
|---|---|---|---|
| **Windows** (x64) | yes, directly | Rust + Visual Studio Build Tools (MSVC) | `patchtable.exe` |
| **Windows ARM64** | yes, by **cross build** (but it only runs on Windows on ARM) | additionally the ARM64 build tools of Visual Studio **and LLVM/Clang** (`winget install LLVM.LLVM`), Rust target `aarch64-pc-windows-msvc` | `patchtable.exe` (ARM64) |
| **Linux** (x86_64 and aarch64) | yes, in the **Ubuntu 22.04 VM** (`tools\vm`, command `pt-build`); aarch64 by cross build | `tools\vm\guest-build-ubuntu.sh` sets it up | `.tar.gz`, `.deb`, `.rpm`, Arch, `.bin`, AppImage, Flatpak (x86_64 only) |
| **Android** (tablets, phones, **Chromebooks**) | yes, directly | Android Studio, NDK, `cargo-ndk`, Gradle | one `.apk` for all processor types, `.aab` for the Play Store |
| **macOS** (Intel and Apple silicon) | in the **macOS VM** (`tools\vm\guest-build-macos.sh`), otherwise GitHub Actions or a Mac | Intel part natively, Apple silicon part by cross build | `.dmg`, `.zip` |

**Chromebooks need no builds of their own:** ChromeOS runs Android apps (the APK contains ARM 32/64 and Intel 32/64 – so every kind of Chromebook) and Linux programs in the Linux environment (Crostini, Debian: the `.deb` for `x86_64` or `aarch64`; the Flatpak works too). 32-bit ARM Linux (older ARM Chromebooks) is not built; there the Android app remains.

**What cannot be checked here:** ARM files (Windows ARM64, Linux aarch64, the Apple silicon part of macOS) do not run on these x64 machines; they are built but untested. A Flatpak for aarch64 is only built with an ARM runner or emulation.

**Why not macOS locally?** The program needs Apple's system libraries (CoreAudio, CoreMIDI, Metal/OpenGL, CoreFoundation) and Apple's macOS SDK. According to Apple's license, the SDK may only be used on Apple computers; virtualising macOS on Windows is not permitted for the same reason. Technically something can be put together with `cargo-zigbuild` and an extracted SDK, but that is legally grey, error-prone for this project (audio, MIDI, VST3 via `core-foundation`) and untried – so it is not recommended. Signing and notarising also belong to Apple's tools (see [section 6](#6-macos)).

**Space and time (rough guide):** Rust + Build Tools about 8 GB, Android Studio with SDK and NDK about 12 GB, WSL2 with Ubuntu and Rust about 8 GB; `target\` per platform 2–4 GB. The first build of a platform takes 10–25 minutes, later ones are incremental.

## 2. Set up once

The order does not matter; each block is independent.

### 2.1 Windows (MSVC) – see also BUILD.md

1. In a command prompt as a normal user:

   ```
   winget install Microsoft.VisualStudio.2022.BuildTools --override "--wait --passive --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
   winget install Rustlang.Rustup
   ```
2. Open a **new** command prompt and check: `rustc -V` must show **1.95 or newer** (otherwise `rustup update stable`), `rustup show` the target `x86_64-pc-windows-msvc`.

### 2.2 Linux through WSL2

1. PowerShell **as administrator**:

   ```
   wsl --install -d Ubuntu-22.04
   ```

   Restart, then set a user name and password on the first start of the Ubuntu console. Requirement: Windows 10 (from 2004) or 11 and virtualisation switched on in the BIOS. Check with `wsl -l -v` (VERSION must be **2**).

   *Why Ubuntu 22.04?* A program built on an older distribution also runs on newer ones, but not the other way round (glibc). 22.04 is a good compromise. With `-d Ubuntu` (newest LTS) it works too, but the result then only runs on correspondingly new distributions.
2. In the Ubuntu console, install the packages and Rust (packages as in BUILD.md):

   ```
   sudo apt update
   sudo apt install -y build-essential curl git pkg-config rsync \
     libasound2-dev libx11-dev libxkbcommon-dev libwayland-dev libxcb1-dev \
     libgl1-mesa-dev libssl-dev libudev-dev
   curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
   source "$HOME/.cargo/env"
   rustc -V        # 1.95 or newer
   ```

### 2.3 Android

1. Install **Android Studio** (provides the JDK and SDK management). In the *SDK Manager*: SDK Platform **Android 16 (API 36)**, SDK Tools **NDK (Side by side) 27.2.12479018**, **Platform-Tools**, **Build-Tools**.
2. Set the environment variable (Windows settings → "Edit environment variables", or once in PowerShell):

   ```
   setx ANDROID_HOME "%LOCALAPPDATA%\Android\Sdk"
   ```
3. Rust targets and tool (command prompt, Windows Rust from 2.1):

   ```
   rustup target add aarch64-linux-android x86_64-linux-android
   cargo install cargo-ndk
   ```
4. Have everything checked (open a **new** console after `setx`):

   ```
   cd /d C:\Users\<name>\Patchtable
   powershell -ExecutionPolicy Bypass -File android\scripts\doctor.ps1
   ```

   The script says what is still missing.
5. **Only for release builds:** create a signing key and fill in `android\keystore.properties` (commands in [ANDROID.md](ANDROID.md), section "Signing"). Without a key, Gradle also signs the release with the debug key (for trying out, not for passing on).

### 2.4 macOS (optional, only if you want to be independent of a local Mac)

Nothing to set up – see [section 6](#6-macos).

## 3. Building Windows

```
cd /d C:\Users\<name>\Patchtable
cargo build --release -p pt-app
```

Result: `target\release\patchtable.exe`. A single file; the VST search starts the same file as a helper process.

## 4. Building Linux (from Windows)

**Important:** build in the Linux file system, not under `/mnt/e/…`. Access to Windows drives is very slow in WSL2, and the build would take many times as long. The source is simply copied over for this.

By hand in the Ubuntu console:

```
mkdir -p ~/build/Patchtable-Rust
rsync -a --delete --exclude target --exclude dist --exclude android --exclude .git /mnt/c/Users/<name>/Patchtable/ ~/build/Patchtable-Rust/
cd ~/build/Patchtable-Rust
cargo build --release -p pt-app
cp target/release/patchtable /mnt/c/Users/<name>/Patchtable/dist/patchtable-linux-x64   # create the target folder first
```

**Trying it in WSL:** Windows 11 (and Windows 10 with a current WSL) comes with **WSLg**: `./target/release/patchtable` opens a window on the Windows desktop. Sound needs WSLg's Pulse bridge; if no output device appears: `sudo apt install libasound2-plugins pulseaudio-utils`. Better to test on real Linux hardware – WSL is meant for "does it start, does it look right", not for latency measurements.

**Passing it on:** the single file is enough. For a `.deb`, AppImage or `.desktop` files: BUILD.md, sections "File association" and "Installer". This applies to x86_64; **Linux on ARM** (Raspberry Pi etc.) would need `cross` or an ARM machine and is not set up here. The packages of all Linux flavours are built by the Ubuntu VM (section 7).

## 5. Building Android

```
cd /d C:\Users\<name>\Patchtable
powershell -ExecutionPolicy Bypass -File android\scripts\build.ps1 debug -PrustAbis=arm64-v8a
```

| Command | Result |
|---|---|
| `build.ps1 debug` | `android\app\build\outputs\apk\debug\app-debug.apk` (installable at once, debug key) |
| `build.ps1 release` | `android\app\build\outputs\apk\release\app-release.apk` (optimised) |
| `build.ps1 bundle` | `android\app\build\outputs\bundle\release\app-release.aab` (for the Play Store) |

`-PrustAbis=arm64-v8a` builds only for real tablets (faster); `-PrustAbis=arm64-v8a,x86_64` adds the emulator. Installing on a tablet connected by USB (USB debugging on): `powershell -File android\scripts\install.ps1 debug`. The first run downloads Gradle and all packages and needs a lot of time and space. The app only runs on tablets (shortest side from 600 dp).

## 6. macOS

There are three sensible ways, in this order of recommendation:

### 6.1 macOS VM or GitHub Actions (no Mac of your own needed)

- **macOS VM:** `tools\vm\guest-build-macos.sh` builds the universal app in a macOS VM (see section 7).
- **GitHub Actions (free for public repositories, no Mac needed):** GitHub provides Mac machines in the cloud. You upload the project to a GitHub repository, a workflow builds there and delivers a finished `Patchtable.app` as a ZIP.

  1. Account on github.com, create a new repository, upload the project (without `target\`, `dist\` and `android\app\build` – the supplied `.gitignore` takes care of that; `android\keystore.properties` and `*.jks` also stay out).
  2. Put the file `docs\packaging\build-macos.yml` into the repository as **`.github/workflows/build-macos.yml`**.
  3. On GitHub: *Actions → Build macOS → Run workflow*. After a few minutes, download **patchtable-macos** under *Artifacts*.
  4. The ZIP contains a **universal** `Patchtable.app` (Intel and Apple silicon), signed ad hoc. On your own Mac: right-click → "Open". For downloaded copies on other Macs: `xattr -dr com.apple.quarantine Patchtable.app`.
  5. Put the ZIP into `dist\<version>\macos\`; `tools\build-all.ps1` includes it in the checksums.

  Costs (as far as I know; please check at github.com/pricing and in the billing settings before use): for public repositories the run time is free; for private ones a part of the monthly free allowance counts, and macOS minutes are counted at a **multiple**. A run takes roughly 10–20 minutes.

### 6.2 Using or renting a Mac

A Mac among friends is enough: BUILD.md, section "macOS". For renting, there are remote Mac services (e.g. MacinCloud, MacStadium or Amazon EC2 Mac); there you run the same steps as in BUILD.md through remote desktop.

### 6.3 Passing it on to others: signing and notarising

Without an Apple developer account (99 US dollars a year), every copy stays "unverified", and users have to get past the warning themselves. With an account, the Developer ID certificate and notarisation can be done with Apple's tools or with the tool `rcodesign` without a Mac (store credentials as secrets, never write them into the files). This is not set up.

## 7. Everything with one command

Each time in this order (the VMs must be running and the shared folder `Austausch` mounted, see `tools\vm\setup-vmware.ps1`):

1. **Ubuntu VM:** `pt-build` (builds x86_64 and aarch64, all Linux files into `Austausch\dist`; `PT_AARCH64=0 pt-build` leaves out ARM, `PT_TEST=1 pt-build` tests first).
2. **macOS VM:** `bash "/Volumes/VMware Shared Folders/austausch/guest-build-macos.sh"` (Intel 10.13, Apple silicon 11.0; `MACOS_MIN_VERSION=11.0` in front changes that).
3. **Windows PC:**

```
cd /d C:\Users\<name>\Patchtable
powershell -ExecutionPolicy Bypass -File tools\build-all.ps1
```

`build-all.ps1` builds Windows x86_64, Windows ARM64 (cross build) and Android, fetches Linux and macOS from `Austausch\dist`, writes `SHA256SUMS` and shows at the end which release files are there and which (mandatory/optional) are missing. If a requirement is missing, only that step is skipped, with a reason; the others continue.

| Switch | Effect |
|---|---|
| `-Skip android` | leave out steps (`windows-x86_64`, `windows-aarch64`, `android`, `linux`, `macos`; several separated by commas) |
| `-Only windows-x86_64` | only these steps |
| `-Test` | `cargo test --workspace` beforehand |
| `-AndroidKind debug` | debug APK (no key of your own needed; not for the Play Store and releases) |
| `-Abis arm64-v8a,x86_64` | fewer Android processor types (faster; default: all four) |
| `-VersionCode 42` | Android version code (must rise with every Play upload; default: minutes since 01.01.2026) |
| `-ShareDir <exchange folder>` | folder with the VMs' `dist\` (default: `D:\VMs\Austausch`) |

Requirements for ARM64 and Android: ARM64 build tools in the Visual Studio installer ("MSVC v143 – VS 2022 C++ ARM64/ARM64EC build tools") **plus Clang** (`winget install LLVM.LLVM` or the installer component "C++ Clang tools for Windows"; without Clang cargo reports "failed to find tool clang" at `ring`), or Android SDK/NDK, `cargo-ndk` and a key in `android\keystore.properties` (without it only `….debug.apk` is produced, without `.aab`; the key is created by `android\scripts\make-keystore.ps1`). **Ubuntu VM:** after an update of the scripts, run `bash /mnt/hgfs/quellcode/tools/vm/guest-build-ubuntu.sh` once in the VM – this renews `pt-build` (otherwise `.bin`, AppImage, Flatpak and aarch64 are missing).

Result, for example:

```
dist\0.1.2\patchtable-0.1.2-windows-x86_64.exe  …windows-x86_64.zip  …windows-aarch64.exe  …windows-aarch64.zip
dist\0.1.2\patchtable-0.1.2-linux-x86_64.tar.gz  .deb  .rpm  .pkg.tar.zst  .bin  .AppImage  .flatpak
dist\0.1.2\patchtable-0.1.2-linux-aarch64.tar.gz  .deb  .rpm  .bin  .AppImage
dist\0.1.2\patchtable-0.1.2-macos-universal.dmg  …macos-universal.zip
dist\0.1.2\patchtable-0.1.2-android-universal.apk
dist\0.1.2\play-store\patchtable-0.1.2-android.aab      (only for uploading to the Play Console)
dist\0.1.2\SHA256SUMS
```

The folder has exactly the file names of the release scheme: it can be turned into the signed `releases.json` with `node tools\release.js --downloads dist\<version> --sign-key …` (website project) and attached to the GitHub release with `gh release create` (RELEASE.md). The script changes nothing outside `target\`, `android\app\build` and `dist\`. It no longer uses WSL (section 4 remains as an alternative without VMs).

## 8. Checking after building

1. **Checksums:** keep `SHA256SUMS`; recipients check with `certutil -hashfile <file> SHA256` (Windows) or `sha256sum -c SHA256SUMS` (Linux).
2. **Tests** (before building, once per machine is enough): `cargo test --workspace` on Windows; in WSL additionally `cargo test -p pt-core -p pt-audio -p pt-net` (Linux is the best-tested platform).
3. **Visual check** per platform with the list in BUILD.md ("Visual check after building"): starts, sound, save/open, export. On Android additionally: open a table with "Open with …" on a `.ptbl` file.
4. **Version number** is in `Cargo.toml` (`version = …`) and in the Android project (`android/app/build.gradle.kts`, `versionName`/`versionCode`); raise both before a release.

## Troubleshooting

| Message / symptom | Cause and remedy |
|---|---|
| `linker 'link.exe' not found` | The Visual Studio Build Tools with the workload **Desktop development with C++** are missing or the console is old: install, open a **new** console. |
| `error: package requires rustc 1.95` | `rustup update stable`, likewise in WSL (the two Rust installations are separate). |
| `wsl` unknown / "distribution not found" | WSL is not installed (`wsl --install -d Ubuntu-22.04`, restart) or the name is wrong: `wsl -l -v` shows the names, give it with `-Distro`. |
| Linux build takes forever | It is being built under `/mnt/e/…`. Build in the Linux home (`~/build`) as in section 4. |
| `Package alsa was not found` / `pkg-config` missing | `sudo apt install libasound2-dev pkg-config` in WSL. |
| WSL: window does not appear | Windows 10 without WSLg: `wsl --update`; or only build and test on real Linux hardware. |
| Android: `ANDROID_HOME is not set` / SDK not found | Set the variable (2.3), open a **new** console; `android\scripts\doctor.ps1` shows it. |
| Android: `cargo-ndk` not found | `cargo install cargo-ndk` (with the Windows Rust, not in WSL). |
| Android: NDK missing | SDK Manager → SDK Tools → NDK (Side by side) 27.2.12479018. |
| Android: Gradle reports a wrong Java version | JDK 17 or newer is needed; Android Studio brings one (*Settings → Build Tools → Gradle → Gradle JDK*). |
| Android: `Keystore … not found` | `android\keystore.properties` points to a missing file; check the path or use `-AndroidKind debug`. |
| `build-all.ps1` cannot be run | Start it with `powershell -ExecutionPolicy Bypass -File …` (see above). |
| Windows: SmartScreen warns about the `.exe` | Normal for unsigned programs: "More info → Run anyway". A code-signing certificate would fix that. |

If an error remains: note the **first** `error[E…]` together with the environment (Windows build, `rustc -Vv`), as in BUILD.md, section "Reporting problems".
