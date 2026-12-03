# Patchtable for Android tablets

On Android, Patchtable runs **on tablets only** (shortest screen side 600 dp or more). Smartphones are deliberately excluded: the table with pucks, inspector and side bars needs room. This guide leads from the source code to the APK on the tablet. It builds on [BUILD.md](../BUILD.md) (Rust installation, project folder).

> **Status 24.11.2026 – please read first:** the Android branch was **only type-checked** on Linux (`cargo check` for `aarch64`, `x86_64` and `armv7` Android; the Rust standard library for it came from conda-forge because `static.rust-lang.org` was blocked behind the proxy; details below in the section "What was tested"). There was **no Android SDK and no NDK** there: the Gradle project, Java class and manifest are carefully written, but **were never built or started on a device**. Errors may occur on the first build on the PC; for what to do, see the section [Troubleshooting](#troubleshooting).

## Overview

| | |
|---|---|
| Target | Android 8.0 (API 26) or newer; tablets, phones and **Chromebooks**; ABIs `arm64-v8a`, `armeabi-v7a`, `x86_64` and `x86` (the release APK contains all four, `-PrustAbis=…` selects); `compileSdk` and `targetSdk` 36 (Play Store requirement since 31.08.2026) |
| Graphics | OpenGL ES 3.0 (eframe/egui with `glow`) |
| Audio | `cpal` with Oboe (AAudio, OpenSL ES on older devices), no microphone needed |
| Activity | `GameActivity` (AndroidX Games 4.4.0) – only it provides the on-screen keyboard; `NativeActivity` is not enough for that |
| Rust crates | `pt-app` (all logic, module `android`), **`pt-android`** (only a `cdylib` with `android_main`; empty on the desktop) |
| Android project | `android/` (Gradle, manifest, `MainActivity.java`, icons, scripts) |
| Package name | `de.scarala.patchtable`, library `libpt_android.so` |

**Why a separate crate `pt-android`?** Android loads a `cdylib`. If `pt-app` itself had `crate-type = ["cdylib", "rlib"]`, every desktop build would additionally link a large shared library (time, space). `pt-android` is empty on the desktop and costs nothing there; on Android it just forwards `android_main` to `pt_app::android::run`.

## Requirements

1. **Rust 1.95 or newer** (see BUILD.md) and the Android targets:

   ```
   rustup target add aarch64-linux-android x86_64-linux-android
   rustup target add armv7-linux-androideabi i686-linux-android   # 32-bit devices and the x86 emulator
   ```
2. **Android Studio** (provides SDK management, JDK 17+ and the emulator). In the *SDK Manager*:
   - SDK Platform **Android 16 (API 36)**
   - SDK Tools: **NDK (Side by side) 27.2.12479018** (r27c; from r26 it usually works too, none was tested), **Android SDK Platform-Tools** (adb), **Android SDK Build-Tools**, **CMake is not needed**
3. **Environment variables:** `ANDROID_HOME` = SDK folder (on Windows usually `%LOCALAPPDATA%\Android\Sdk`, Linux `~/Android/Sdk`, macOS `~/Library/Android/sdk`). `ANDROID_NDK_HOME` is optional: Gradle finds the NDK itself through `ndkVersion` and passes the path on to `cargo ndk`.
4. **cargo-ndk:**

   ```
   cargo install cargo-ndk
   ```
5. **Check** of the whole chain (shows what is missing):

   ```
   android/scripts/doctor.sh        # Linux/macOS
   android\scripts\doctor.ps1       # Windows PowerShell
   ```

**No C compiler other than the NDK** is needed; `oboe-sys` (audio), `ring` (TLS) and the GameActivity layer of `android-activity` are built by `cargo ndk` with the NDK's Clang.

## Building

### Way 1 (recommended): Gradle builds everything, including the Rust part

In the project folder (`C:\Users\<name>\Patchtable`):

```
android\scripts\build.ps1 debug        # Windows
android/scripts/build.sh debug         # Linux/macOS
```

This calls `android/gradlew assembleDebug`. Before that, the Gradle task `cargoNdkDebug` runs `cargo ndk -t arm64-v8a -t x86_64 --platform 26 -o app/src/main/jniLibs build -p pt-android`. Result:

| Command | Result |
|---|---|
| `build debug` | `android/app/build/outputs/apk/debug/app-debug.apk` |
| `build release` | `android/app/build/outputs/apk/release/app-release.apk` (optimised, `lto = "thin"`) |
| `build bundle` | `android/app/build/outputs/bundle/release/app-release.aab` (for the Play Store) |

The first run downloads Gradle 8.14.3, the Android Gradle plugin and the AndroidX packages, and then builds all Rust dependencies (release: many minutes, 4 GB of free memory recommended).

**Performance on the tablet:** the "CPU" display in the toolbar only measures the computing time of the audio callback relative to the time it has (not the load of the interface). For smooth sound the build matters: **`build debug` now optimises the Rust part at level 2** (`CARGO_PROFILE_DEV_OPT_LEVEL=2`, in `android/app/build.gradle.kts`); earlier it ran without optimisation and was 10–30× slower on tablets. `build release` is fastest (`lto = "thin"`, one translation unit for `pt-audio`/`pt-core`). Additionally on Android: *Audio threads* "Automatic" = 1 core, *Sound quality* "Balanced" (Settings → Audio), and while playing the interface draws at most 30 frames/s and only on demand when idle. Measuring: Settings → Audio shows load, dropouts and frames/s; on the computer `cargo run --release -p pt-audio --example perf -- techno 20 256 [0|1|2]`.

Useful Gradle switches (append after `build.ps1 debug` or `build.sh debug`):

| Switch | Effect |
|---|---|
| `-PrustAbis=arm64-v8a` | build only one ABI (faster; enough for real tablets) |
| `-PrustAbis=arm64-v8a,armeabi-v7a,x86_64,x86` | all four (this is what a release build uses) |
| `-PskipRust` | do not rebuild Rust (only Java/manifest/icons changed) |
| `-PcargoNdkExtra="--features foo"` | additional arguments to `cargo ndk` |

### Way 2: Rust and Gradle separately

```
cargo ndk -t arm64-v8a -t x86_64 --platform 26 -o android/app/src/main/jniLibs build --release -p pt-android
cd android
./gradlew assembleRelease -PskipRust            # Windows: .\gradlew.bat assembleRelease -PskipRust
```

### Way 3: Android Studio

Open the folder `android/` as a project (*Open*), choose a device or emulator, press ▶. The Rust part is built through the same Gradle task; `cargo` must be in the `PATH` that Android Studio inherits (restart Android Studio after setting `PATH`).

### `cargo apk` / `xbuild`

These are **not** set up: both tools only build `NativeActivity` without their own Java classes. Patchtable needs `GameActivity` (on-screen keyboard) and its own `MainActivity` (open files, share, full screen).

## Signing, installing, testing

The **debug APK** is signed with Android Studio's debug key and can be installed right away.

**Create the release key** (once; keep the file and the passwords safe and **do not** pass them on):

On Windows, `android\scripts\make-keystore.ps1` does this (asks for the password, creates `android\patchtable-release.jks` and `android\keystore.properties`, never overwrites anything). By hand:

```
keytool -genkeypair -v -keystore patchtable-release.jks -alias patchtable -keyalg RSA -keysize 4096 -validity 10000
```

File `android/keystore.properties` (listed in `android/.gitignore`):

```
storeFile=../patchtable-release.jks
storePassword=…
keyAlias=patchtable
keyPassword=…
```

After that, `build release` and `build bundle` are signed with this key. Without `keystore.properties`, Gradle also signs the release with the debug key (for trying out only; not for the Play Store).

**Install on the tablet** (Developer options → USB debugging on, connect the tablet by USB or by Wi-Fi with `adb pair`/`adb connect`):

```
adb devices
android/scripts/install.sh debug          # Windows: android\scripts\install.ps1 debug
# or by hand:
adb install -r android/app/build/outputs/apk/debug/app-debug.apk
adb shell am start -n de.scarala.patchtable/.MainActivity
```

**Follow the log:**

```
adb logcat -s Patchtable:V RustStdoutStderr:V AndroidRuntime:E DEBUG:V
```

**Emulator:** in Android Studio create a tablet device (e.g. "Pixel Tablet", system image `x86_64`, API 34 or 35, graphics *Hardware*). The emulator needs OpenGL ES 3.0; audio runs through the host, and the latency there is higher than on real devices. Smartphone profiles start the app as well, but show the notice "Display too small".

**Getting data off the tablet:** tables and exports are in the app folder on the storage, see below; it is more convenient with the **Share / Save** button (it appears after saving or exporting, for 60 seconds at the bottom right).

## What is different on Android

| Topic | Desktop | Android tablet |
|---|---|---|
| Window, full screen | window modes, F11 | always full screen (immersive: system bars hidden, swiping from the edge shows them briefly); rotating and multi-window only change the size |
| File dialogs | `rfd` (native) | **Open:** system picker (Storage Access Framework); the chosen file is copied into the app folder and then opened, or loaded onto the chosen sample puck. **Save, export:** immediately into the app's folder without a dialog (with the same name "name (2).ptbl", nothing is overwritten); afterwards **Share / Save** |
| Folders | Documents/Patchtable, the system's configuration folder | Settings (internal, private): `/data/data/de.scarala.patchtable/files/config`, `…/data`. Tables, samples, exports: `Android/data/de.scarala.patchtable/files/Patchtable/…` (`Samples/`, `Export/`); from Android 11 this folder is only reachable with `adb pull` or via Share |
| File association | `.reg`, `.desktop`, Info.plist | in the manifest: `*.ptbl` ("Open with …", also "Share" from other apps) |
| Single window (loopback port) | yes | off (the `singleTask` activity takes over; new intents arrive via `onNewIntent`) |
| VST3 | load plugins | **not available**; VST pucks stay in the table but stay silent, and the inspector shows a notice |
| MIDI | `midir` | **not yet**; the device list is empty (stand-in module `pt_audio::midi_backend`). Planned: USB/Bluetooth MIDI via `android.media.midi` |
| Permissions | – | none; the app declares no `INTERNET` permission and works completely offline (updates come through the Play Store); no microphone, no storage access |
| Language | system environment | language of the device (setting "Language: auto") |

### Lifecycle (pause and resume)

When the app goes to the background (Home, another program, screen off), eframe stops it (the window disappears) and calls `App::save`. `pt_app::android::on_save` turns that into: write the table's recovery state (`recovery.write_latest`), save settings, **pause the audio stream** (`Engine::set_suspended(true)`). On the first frame after returning the stream runs again (`set_suspended(false)`); if an audio device drops out meanwhile (headphones, Bluetooth), the existing device monitoring (`Engine::tick`, once per second) restarts the stream. If the app dies in the background, the next start offers the saved table for recovery.

### Touch and on-screen keyboard

- egui receives touches from winit as pointer and touch events (one finger = mouse, two fingers = zoom/pan, as far as the interface uses them). The interface takes care of the table's gestures (dragging pucks, controls); this module only sets larger minimum sizes for controls (`apply_touch_style`: 40 × 34 points) and tooltips without delay.
- Scaling: `pixels_per_point` comes from the device's screen density (winit scale factor); the setting "Interface scaling" applies on top.
- **On-screen keyboard:** as soon as a text field has focus, egui shows the keyboard through winit. winit 0.30 does not forward text input from the GameTextInput keyboard as an event. That is why `text_bridge` compares the keyboard's text every frame and hands characters and backspaces to egui. Hardware keyboards work as normal key events.
- Rotation: `fullSensor`; the activity is not recreated on rotation and size changes (`configChanges`), and egui lays out the interface again.

### Audio and latency

- At start `pt-audio` chooses the default device with the sample rate AAudio reports (usually 48 000 Hz). The default "Buffer: automatic" uses Oboe in low-latency mode.
- If it crackles, choose a fixed buffer (256 or 512 frames) in Settings → Audio. Device changes and connection drops (Bluetooth) are handled by the monitoring.
- Bluetooth headphones have 100 ms or more of latency by design; for playing by touch, a cable or USB audio is better.

## What was tested (and what was not)

Tested (Linux, 24.11.2026):
- `cargo check --target aarch64-linux-android -p pt-android` and the same for `x86_64-linux-android` and `armv7-linux-androideabi`: **no errors**. The whole dependency chain was type-checked (eframe/egui/winit/glutin, android-activity, cpal/oboe, ureq/rustls, pt-core/pt-audio/pt-vst/pt-net/pt-app).
- The Rust standard library for these targets came from conda-forge (`rust-std-*-1.97.0`), because `static.rust-lang.org` and `dl.google.com` are blocked behind the proxy. The C/C++ parts of the build scripts (`ring`, `oboe-sys`, GameActivity) were "built" with a **dummy** instead of the NDK compiler (it only produces empty object files); that is enough for `cargo check`, but does **not** replace a real build and no linking.
- Desktop unchanged: `cargo check --workspace`, `cargo test -p pt-core -p pt-net`, `cargo test -p pt-app android` (tests for minimum size, incoming folder, file names and keyboard comparison also run on the desktop).

**Not tested:** Gradle run, `cargo ndk`, linking to `libpt_android.so`, Java class, manifest, installation, start, sound, touch, keyboard, sharing. The versions in the Gradle project (AGP 8.13.2, Gradle 8.14.3, compileSdk 36, games-activity 4.4.0, appcompat 1.7.0, core 1.15.0) were chosen from the crates' requirements and the state of the tools, but are untested.

## Icon and Gradle warnings

- **Launcher icon:** `assets/icon.svg` is the source. `python3 tools/make-android-icons.py` (needs `rsvg-convert` and Pillow) creates `ic_launcher.png`, `ic_launcher_round.png` (fallback images), `ic_launcher_foreground.png` (foreground of the adaptive icon, 108 dp, symbol in the safe zone) and `ic_launcher_monochrome.png` (single-colour layer for "themed icons" from Android 13) in `res/mipmap-*dpi/`, plus `ic_launcher-playstore.png` (512 px, for the Play Console) in `android/app/src/main/`. `res/mipmap-anydpi-v26/ic_launcher.xml` and `ic_launcher_round.xml` assemble background (`drawable/ic_launcher_background.xml`), foreground and the monochrome layer; the manifest names both (`icon`, `roundIcon`). The file `drawable/ic_launcher_foreground.xml` (old vector version) is no longer used and can be deleted. After a change to `icon.svg`, run the script again.
- **Note on "APK has no icon":** an `.apk` never shows the app icon in Windows Explorer or a file manager, that is normal; the icon only appears in the app menu after installing.
- **"Deprecated Gradle features were used … incompatible with Gradle 9.0"** is a warning, not an error: the build succeeds. It comes from the Android Gradle plugin itself (and its lint tasks), not from the project code; `android/build/reports/problems/problems-report.html` lists the same entries (state with AGP 8.10.1: 8 warnings, 0 errors). The plugin is now at 8.13.2; `./gradlew assembleRelease --warning-mode all` shows what is left. Only move to Gradle 9 once the plugin is released for it (AGP 9 additionally requires restructuring).

## Troubleshooting

1. **Always write down the first error first** (not the last one) from the Gradle or Cargo log, plus `rustc -Vv`, Gradle version, NDK version, device and Android version (`adb shell getprop ro.build.version.release`).
2. *`cargo ndk` not found / `cargo: command not found` in Gradle:* `cargo` must be in the `PATH` of the Gradle process (restart Android Studio, or start Gradle in a terminal).
3. *`Could not find NDK` / `ANDROID_NDK_HOME`:* install the NDK with exactly the version named in `android/app/build.gradle.kts` (`ndkVersion`) in the SDK Manager, or enter the installed one there.
4. *`error: linker aarch64-linux-android…-clang not found`:* `cargo ndk` provides the linker; do not build directly with `cargo build --target …`.
5. *App crashes immediately, `UnsatisfiedLinkError … libpt_android.so`:* the file is missing in `android/app/src/main/jniLibs/<abi>/` (Rust not built, or `-PskipRust` without an earlier library) or the tablet's ABI is missing in `rustAbis`. `adb shell getprop ro.product.cpu.abi` shows the ABI.
6. *`NoSuchMethodError`/`ClassNotFoundException … GameActivity`:* `androidx.games:games-activity` must match the version of `android-activity` in `Cargo.lock` (0.6.x ↔ 4.0.0 to 4.4.0). Do not enable Prefab.
7. *`libc++_shared.so not found`:* should not occur (everything links `c++_static`). If it does: `-PcargoNdkExtra="--link-libcxx-shared"`.
8. *Black screen:* search `adb logcat` for `EGL`, `glutin`, `Patchtable`; the emulator needs graphics *Hardware (GLES 3.0)*.
9. *No sound:* `adb logcat -s Patchtable AAudio oboe`; the message "No audio output device found" is shown by the interface on the table. Check the "Media" volume; Settings → Audio.
10. *Keyboard appears but text does not arrive:* report it with the keyboard app (e.g. Gboard, Samsung keyboard) and the Android version to the maintainer; `text_bridge` in `crates/pt-app/src/android.rs` is the place.

## Open / planned

- USB/Bluetooth MIDI via `android.media.midi` (JNI, replacement for `midi_backend`).
- Saving/exporting with a system dialog (`ACTION_CREATE_DOCUMENT`) instead of app folder plus Share.
- Folder selection for the sample folder (currently fixed in the app folder; files individually via the system picker).
- Android target platform in `pt-net` (`Platform::Android`) and on the website (download page).
- Play Store listing (privacy details, icons as PNG, screenshots). Updates run through the store there: on Android the app never checks for new versions itself (the settings only show a notice). The APK in the GitHub release is meant for users without the store.
- Back button/gesture (currently it ends the app; the table is safe through recovery).
- Notch/cut-outs (display cutouts): the interface uses the whole area.

## Signing and sharing (audit report 01.12.2026, M-3)
- **A release without a key aborts.** `build release` requires `android/keystore.properties` (see above). Only for trial runs: `-PallowDebugSigning=true` or the environment variable `PT_ALLOW_DEBUG_SIGNING=1`; then it is signed with the debug key and the file is called `.debug.apk`. Never publish an APK signed like that.
- **FileProvider:** `res/xml/file_paths.xml` only exposes `Patchtable/` and `exports/` in the app folder (before, the whole folder, including settings).
- **Shrinking (R8) stays off;** `proguard-rules.pro` keeps the classes called via JNI. Before enabling it, check sharing, opening files and the keyboard on a device.
- **Check once after every release build:** save a table → **Share / Save** → send it to another app; open a `.ptbl` from another app.

## Chromebooks (ChromeOS)

Chromebooks with Google Play run Android apps; Patchtable runs there without its own version. The manifest does **not** require a touchscreen (`android.hardware.touchscreen` with `required="false"`), so that devices without touch see the app in the Play Store; mouse and keyboard go through the normal Android events. Chromebooks come with ARM and Intel/AMD processors, so the release APK contains all four ABIs (`…-android-universal.apk`). Untested: window size and behaviour in the ChromeOS Android environment, MIDI over USB. An alternative is the Linux version in Crostini ([LINUX.md](LINUX.md)).

## Play Store: bundle (AAB) and versions

- `build bundle` (see above) creates a signed Android App Bundle when `android/keystore.properties` exists; you upload this `.aab` in the Play Console. Without a key there is no bundle.
- `versionName` is the release version, `versionCode` a consecutive number; it must rise with every upload, as the store requires. The defaults are in `android/app/build.gradle.kts`; override them with `-PversionName=…`/`-PversionCode=…`.
- After switching to a new repository or resetting counters, `versionCode` must stay higher than the last uploaded value (set `-PversionCode=` by hand).
