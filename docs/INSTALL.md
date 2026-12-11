# Installing Patchtable

This guide covers **Patchtable 0.1.2 (Beta)** on Windows, macOS, Linux and Android. Deutsch: [INSTALL.de.md](INSTALL.de.md).

The ready-made builds are on the **[GitHub releases page](https://github.com/Patchtable/Patchtable/releases/latest)** and on the download page of [patchtable.net](https://patchtable.net). To build from source, see [BUILD.md](../BUILD.md).

- [System requirements](#system-requirements)
- [Which file do I need?](#which-file-do-i-need)
- [Windows](#windows)
- [macOS](#macos)
- [Linux](#linux)
- [Android](#android)
- [Verifying the checksum](#verifying-the-checksum)
- [Updating](#updating)
- [Uninstalling](#uninstalling)
- [Where is my data?](#where-is-my-data)
- [Troubleshooting](#troubleshooting)

## System requirements

| | Software | Hardware |
|---|---|---|
| **Windows** | Windows 10 or 11, 64-bit (x86_64; an ARM64 build exists too). A graphics driver with OpenGL (the regular Intel, AMD and NVIDIA drivers are enough). | Multi-core CPU (2 cores or more), 4 GB RAM recommended, any audio device, a screen of 1280 × 800 or larger recommended (the window can shrink to 760 × 480). |
| **macOS** | Intel with macOS 10.13 (High Sierra) or later, or Apple silicon with macOS 11 or later; one universal app for both. | as above; audio via CoreAudio, MIDI via CoreMIDI. |
| **Linux** | x86_64 or aarch64 with **glibc 2.35 or newer** (Debian 12/13, Ubuntu 22.04/24.04, Fedora, openSUSE, Arch and derivatives), ALSA (`libasound.so.2`), OpenGL via libEGL/libGL, an X11 or Wayland session, `xdg-desktop-portal` for file dialogs. Not supported: musl (Alpine) and 32-bit systems. | as above; PipeWire, PulseAudio and JACK are used through the ALSA interface. |
| **Android** | Android 8.0 (API 26) or newer, OpenGL ES 3.0. The interface is designed for tablets (shortest side 600 dp or more) and also runs on Chromebooks. | Tablet or Chromebook with audio output; the APK contains 64-bit ARM, 32-bit ARM, x86_64 and x86. |

Further notes: no minimum CPU model has been measured; the figures above are recommendations. Samples and plugins need additional memory. The program is a single file; tables, bank and samples live in your user folder. **VST3 plugins** work on Windows, Linux and macOS, not on Android. **No internet connection** is needed to play; only the update check (GitHub) uses the network.

## Which file do I need?

All files are named `patchtable-<version>-<system>-<architecture>.<extension>`, for example `patchtable-0.1.2-windows-x86_64.exe`.

| System | File | Note |
|---|---|---|
| Windows | `…-windows-x86_64.exe` or `….zip` | The `.exe` is the entire program (no installer). The `.zip` holds `patchtable.exe` and the license. For Windows on ARM: `…-windows-aarch64.exe`. |
| macOS | `…-macos-universal.dmg` or `….zip` | `Patchtable.app` for Intel and Apple silicon. |
| Linux | `.deb`, `.rpm`, `.pkg.tar.zst`, `.tar.gz`, `.AppImage`, `.flatpak`, `.bin` | see [Linux](#linux). `uname -m` shows your architecture (`x86_64` or `aarch64`). |
| Android | `…-android-universal.apk` | One APK for all devices. |
| all | `SHA256SUMS` | Checksums to verify your downloads. |

## Windows

1. Download `patchtable-0.1.2-windows-x86_64.exe` (or the `.zip`) from the download page.
2. Put the file in a folder where it can stay, for example `C:\Program Files\Patchtable` or `C:\Users\<name>\Patchtable`. For the `.zip`: right-click → *Extract All …*.
3. Start `patchtable.exe` with a double-click. Optional: right-click → *Pin to Start*, or put a shortcut on the desktop.
4. **SmartScreen:** On first start Windows may say “Windows protected your PC”, because the file is new and rarely downloaded. Click *More info* → *Run anyway*. If you want to check first, compare the checksum (see below).
5. **Opening `.ptbl` files with Patchtable:** in Patchtable open *Settings* and click “Link with the system (optional)”. It is optional and can be undone. By hand, use the template `docs/packaging/patchtable.reg` (enter the path to `patchtable.exe` first).
6. **Sound:** Patchtable uses WASAPI; pick the device under *Settings → Audio*.

## macOS

1. Download `patchtable-0.1.2-macos-universal.dmg`.
2. Open the `.dmg` and drag **Patchtable** into the *Applications* folder.
3. **First start:** The app is not notarized by Apple, so macOS blocks the first launch (“cannot be opened”). To allow it:
   - **macOS 14 and older:** right-click (or Ctrl-click) *Patchtable* → *Open* → click *Open* again in the dialog. Once is enough.
   - **macOS 15 and newer:** try to open *Patchtable* once (it is refused), then go to *System Settings → Privacy & Security*, scroll to the message about Patchtable and click *Open Anyway*.
   - **Alternatively in Terminal** (any version):
     ```
     xattr -dr com.apple.quarantine /Applications/Patchtable.app
     ```
4. **Folder access:** The first time Patchtable accesses folders such as *Documents* (tables, samples), macOS asks for permission.
5. **Opening `.ptbl` files:** right-click a `.ptbl` file → *Get Info* → *Open with* → Patchtable → *Change All …*.

## Linux

### The quick way: one command

The script [`install.sh`](../install.sh) detects your architecture and distribution, fetches the right file from the **latest GitHub release**, verifies the SHA-256 checksum and installs it.

```
wget -qO- https://raw.githubusercontent.com/Patchtable/Patchtable/main/install.sh | sh
```

or with curl:

```
curl -fsSL https://raw.githubusercontent.com/Patchtable/Patchtable/main/install.sh | sh
```

Without options it installs **for your own user** into `~/.local` (no administrator rights): program, icon, menu entry and the `.ptbl` file association. Afterwards it checks that the system libraries are present and names any missing packages together with the command to install them.

Options (after `sh -s --`):

```
curl -fsSL https://raw.githubusercontent.com/Patchtable/Patchtable/main/install.sh | sh -s -- --system
```

| Option | Effect |
|---|---|
| `--system` | system-wide with your distribution's package (`.deb` on Debian/Ubuntu/Mint, `.rpm` on Fedora/openSUSE, the package on Arch/Manjaro); asks for `sudo`. Without a matching package: the archive into `/usr/local`. |
| `--deb`, `--rpm`, `--pacman`, `--tar`, `--appimage`, `--bin` | use exactly this format. `--appimage` and `--bin` put the file into `~/.local/bin`. |
| `--version 0.1.2` | a specific version instead of the latest |
| `--install-deps` | install missing system libraries through the package manager |
| `--uninstall` | remove Patchtable again (with `--system` also the system package) |
| `--dry-run` | only show what would happen |
| `-y`, `--yes` | no confirmation prompt |

The script aborts if the checksum does not match and installs nothing in that case. If you prefer to read a script before running it (recommended), download it first: `wget https://raw.githubusercontent.com/Patchtable/Patchtable/main/install.sh`, read it, and run `sh install.sh`.

Then: find Patchtable in the application menu or type `patchtable` in a terminal (if `~/.local/bin` is not in your `PATH`, add `export PATH="$HOME/.local/bin:$PATH"` to `~/.profile` and log in again).

### By hand: the right file

| Distribution | File | Install |
|---|---|---|
| Debian, Ubuntu, Linux Mint, Pop!_OS … | `patchtable-0.1.2-linux-x86_64.deb` | `sudo apt install ./patchtable-0.1.2-linux-x86_64.deb` |
| Fedora, RHEL, Rocky, Alma, Nobara | `patchtable-0.1.2-linux-x86_64.rpm` | `sudo dnf install ./patchtable-0.1.2-linux-x86_64.rpm` |
| openSUSE | `patchtable-0.1.2-linux-x86_64.rpm` | `sudo zypper install --allow-unsigned-rpm ./patchtable-0.1.2-linux-x86_64.rpm` |
| Arch, Manjaro, EndeavourOS, CachyOS | `patchtable-0.1.2-linux-x86_64.pkg.tar.zst` | `sudo pacman -U patchtable-0.1.2-linux-x86_64.pkg.tar.zst` |
| any other distribution | `patchtable-0.1.2-linux-x86_64.tar.gz` | `tar xzf patchtable-0.1.2-linux-x86_64.tar.gz && cd patchtable-0.1.2-linux-x86_64 && ./install.sh` |
| no installation | `patchtable-0.1.2-linux-x86_64.AppImage` | `chmod +x patchtable-0.1.2-linux-x86_64.AppImage && ./patchtable-0.1.2-linux-x86_64.AppImage` |
| Flatpak (also ChromeOS) | `patchtable-0.1.2-linux-x86_64.flatpak` | `flatpak install --user ./patchtable-0.1.2-linux-x86_64.flatpak`, run with `flatpak run net.patchtable.Patchtable` |
| just the program | `patchtable-0.1.2-linux-x86_64.bin` | `chmod +x patchtable-0.1.2-linux-x86_64.bin && ./patchtable-0.1.2-linux-x86_64.bin` |

On ARM machines (Raspberry Pi 4/5 with a 64-bit system, ARM laptops) the file name says `aarch64` instead of `x86_64`; the Arch package exists for x86_64 only.

The archive ships its own `install.sh` (`--check` only checks, `--install-deps` installs missing libraries, `--uninstall` removes, `PREFIX=/usr/local sudo -E ./install.sh` installs system-wide). Details, including libraries per distribution, AppImage without FUSE and Flatpak permissions, are in [LINUX.md](LINUX.md).

### Required system libraries

On a regular desktop everything is already there. Only the C library and ALSA (`libasound.so.2`) are linked hard; graphics (EGL/GL), keyboard (xkbcommon) and the window system (X11 or Wayland) are loaded at startup. The `.deb`, `.rpm` and Arch packages pull in the libraries themselves; with the archive, `./install.sh --install-deps` helps.

## Android

1. Download `patchtable-0.1.2-android-universal.apk` to the tablet (or download it on a computer and copy it over).
2. Open the file in a file manager or from the browser's downloads. Android asks for permission to **install apps from this source** (depending on the version: *Settings → Apps → Special app access → Install unknown apps*). Allow it for the browser or file manager you are using.
3. Tap *Install*. If “Google Play Protect” warns about an unknown app, that is normal for apps from outside the Play Store; choose *Install anyway*.
4. Start *Patchtable* from the app list.

Via USB with `adb` (Developer options → USB debugging): `adb install -r patchtable-0.1.2-android-universal.apk`.

The interface is meant for tablets (shortest screen side 600 dp or more); the same APK runs on Chromebooks. Folders and specifics on Android: [ANDROID.md](ANDROID.md). The Android version has no VST3 plugins.

## Verifying the checksum

Every release includes a `SHA256SUMS` file. To check a download:

- **Linux, macOS:** `sha256sum -c SHA256SUMS --ignore-missing` (macOS: `shasum -a 256 -c SHA256SUMS --ignore-missing`), in the folder with the file.
- **Windows (PowerShell):** `Get-FileHash .\patchtable-0.1.2-windows-x86_64.exe -Algorithm SHA256`; the value must match the line in `SHA256SUMS`.

The packages are not signed by a certificate authority; the checksum shows that the file is complete and unmodified. The Linux script `install.sh` checks it automatically.

## Updating

- Patchtable checks at startup (can be switched off) whether a newer version exists and shows a notice. Updates always come from the project's latest GitHub release and are accepted only with a valid Ed25519 signature.
- The **Windows `.exe`** and the Linux **`.bin`** can replace themselves after a confirmation if their folder is writable.
- For **AppImage, Flatpak, packages, macOS and Android** you download the new file and install it as above; tables and settings are kept. On Linux, running the one-liner again is enough.

## Uninstalling

| System | How |
|---|---|
| Windows | Delete `patchtable.exe` (and any shortcuts). |
| macOS | Drag `Patchtable.app` from *Applications* to the Trash. |
| Linux (script, archive) | `curl -fsSL https://raw.githubusercontent.com/Patchtable/Patchtable/main/install.sh \| sh -s -- --uninstall` or, in the unpacked archive, `./install.sh --uninstall` |
| Linux (packages) | `sudo apt remove patchtable` · `sudo dnf remove patchtable` · `sudo zypper remove patchtable` · `sudo pacman -R patchtable` · `flatpak uninstall net.patchtable.Patchtable` |
| Android | Long-press the app → *Uninstall* (or *Settings → Apps → Patchtable*). |

Settings and tables are not deleted along with the program; the folders are listed in the next section.

## Where is my data?

| What | Location |
|---|---|
| Settings | Windows `%APPDATA%\Patchtable\` · macOS `~/Library/Application Support/Patchtable/` · Linux `~/.config/Patchtable/` |
| Bank, recovery | Windows `%APPDATA%\Patchtable\` · macOS `~/Library/Application Support/Patchtable/` · Linux `~/.local/share/Patchtable/` |
| Tables, samples, exports (configurable) | `Documents/Patchtable` with the subfolders `Samples` and `Export` |

The environment variables `PATCHTABLE_CONFIG_DIR` and `PATCHTABLE_DATA_DIR` move the first two folders, for example for a portable installation on a USB stick.

## Troubleshooting

- **Windows: “Windows protected your PC”:** see step 4 above.
- **macOS: “cannot be opened” or “developer cannot be verified”:** see step 3 above.
- **Linux: “error while loading shared libraries”, or no window appears:** `./install.sh --check` (in the archive) names missing packages; with the one-liner, `… | sh -s -- --install-deps` helps. Very slim systems often lack `libasound2`, `libxkbcommon` or the EGL/GL libraries.
- **Linux, AppImage does not start:** FUSE 2 is missing (Ubuntu 24.04: `sudo apt install libfuse2t64`), or start it with `--appimage-extract-and-run`.
- **No sound:** *Settings → Audio*: choose a device, “Apply and restart audio”. On Linux check the audio server (PipeWire/PulseAudio with ALSA bridge).
- **Found a bug?** In Patchtable: *Help → Report a problem …* creates a report you can copy (no tables, no audio). Then open a [GitHub issue](https://github.com/Patchtable/Patchtable/issues/new/choose).

Manual: [HILFE-EN.md](HILFE-EN.md) · Linux in detail: [LINUX.md](LINUX.md) · Android: [ANDROID.md](ANDROID.md) · Building: [BUILD.md](../BUILD.md)
