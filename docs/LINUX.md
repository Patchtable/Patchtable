# Patchtable on Linux

Patchtable runs on **any x86_64 or aarch64 Linux distribution with glibc 2.35 or newer**: Debian 12 and 13, Ubuntu 22.04 and 24.04 (and Mint, Pop!_OS, elementary), Arch Linux (and Manjaro, EndeavourOS, CachyOS), Fedora 36 and newer (and Nobara, RHEL 9 and derivatives), openSUSE Tumbleweed and Leap 15.6, Void (glibc), NixOS (with `nix-ld`). **Not** supported: distributions with musl (Alpine) and 32-bit systems. ARM (aarch64: Raspberry Pi 4/5 with a 64-bit system, Apple silicon VMs, ARM notebooks) has its own files with `aarch64` in the name (64 bit only; 32-bit ARM is not built, but the source can be compiled there yourself, see BUILD.md). The ARM files are new and have not yet been tried on real ARM hardware.

## Which file?

For every version there are several Linux files on the download page (patchtable.net) and in the GitHub releases, one set per architecture (`x86_64` or `aarch64`; `uname -m` shows yours). Take the one that fits your distribution; the archive always works. On ARM machines the name contains `aarch64` instead of `x86_64`.

| Distribution | File | Install |
|---|---|---|
| Debian, Ubuntu, Linux Mint, Pop!_OS, Raspberry Pi OS desktop … | `patchtable-<version>-linux-x86_64.deb` | `sudo apt install ./patchtable-<version>-linux-x86_64.deb` |
| Fedora, openSUSE, RHEL, Rocky, Alma, Nobara … | `patchtable-<version>-linux-x86_64.rpm` | Fedora: `sudo dnf install ./patchtable-….rpm` · openSUSE: `sudo zypper install --allow-unsigned-rpm ./patchtable-….rpm` |
| Arch Linux, Manjaro, EndeavourOS, CachyOS … | `patchtable-<version>-linux-x86_64.pkg.tar.zst` | `sudo pacman -U patchtable-….pkg.tar.zst` |
| all others (and anyone who does not want to install anything) | `patchtable-<version>-linux-x86_64.tar.gz` | `tar xzf patchtable-….tar.gz && cd patchtable-<version>-linux-x86_64 && ./install.sh` |
| any desktop distribution, without installing | `patchtable-<version>-linux-<arch>.AppImage` | `chmod +x patchtable-….AppImage && ./patchtable-….AppImage` |
| any distribution with Flatpak, also ChromeOS | `patchtable-<version>-linux-<arch>.flatpak` | `flatpak install --user ./patchtable-….flatpak`, start with `flatpak run net.patchtable.Patchtable` |
| single program file (updates itself) | `patchtable-<version>-linux-<arch>.bin` | `chmod +x patchtable-….bin && ./patchtable-….bin` |

The `.deb` and `.rpm` files exist for both architectures, the Arch package only for x86_64.

The packages (.deb, .rpm, Arch) are not signed; check the file against the checksum (`sha256sum -c SHA256SUMS --ignore-missing`). They pull in the required system libraries through the package manager. Uninstall: `sudo apt remove patchtable`, `sudo dnf remove patchtable`, `sudo zypper remove patchtable` or `sudo pacman -R patchtable`.

## AppImage, Flatpak and the single file

- **AppImage:** one file that runs without installation. It brings the program, icon and menu data; the graphics, windowing and ALSA libraries come from the system as with the other packages (see below), so the AppImage is not more independent than the tar.gz, only more convenient. If `chmod` and double-click do not work: `./patchtable-….AppImage --appimage-extract-and-run` (needed on systems without FUSE 2, e.g. Ubuntu 24.04 with `libfuse2t64` installed afterwards). An AppImage **never replaces itself**: when a new version exists the app shows a notice, and you download the new file yourself.
- **Flatpak:** runs in a sandbox with the permissions window (Wayland/X11), sound, graphics, MIDI devices (`--device=all`), network, the folders Documents/Music/Downloads and `~/.vst3` (read only). Your own folders for samples or VST3 outside of those are made available with `flatpak override --user --filesystem=<folder> net.patchtable.Patchtable`. No self-update here either; it is a bundle to install from the file, not an entry on Flathub. `flatpak install` fetches the runtime (`org.freedesktop.Platform` 25.08) by itself when needed.
- **Single file `.bin`:** the bare program and nothing else. Only it (and the Windows `.exe`) can replace itself with a new version if the folder is writable.

### ChromeOS (Chromebook)

Patchtable is available for Chromebooks in two ways: as an **Android app** (the APK or the Play Store, uses the touch interface, see [ANDROID.md](ANDROID.md); the manifest does not require a touchscreen) or as a **Linux program** in the Linux environment (Crostini: *Settings → Developers → Linux development environment*; it is Debian 12 or 13, so the `.deb` for `x86_64` or `aarch64`, depending on the device). The Linux version in Crostini has no direct access to audio hardware other than what ChromeOS passes through, and no MIDI over USB; for music on a Chromebook the Android version is the first choice. Both are **not tested on real hardware**.

## The archive with `install.sh`

`install.sh` installs into `~/.local` without administrator rights (program, icon, menu entry, file association for `*.ptbl`). It detects the distribution and checks the system libraries:

```
./install.sh                 # install (into ~/.local) and check libraries
./install.sh --check         # only check, installs nothing
./install.sh --install-deps  # install missing libraries through the package manager (asks via sudo)
./install.sh --uninstall     # remove again
PREFIX=/usr/local sudo -E ./install.sh   # system-wide
```

If something is missing, it names the file and the distribution's package together with a ready-made command, for example `sudo pacman -S --needed libglvnd libx11 wayland`.

## What the program needs

Only **ALSA** (`libasound.so.2`) and the C library are linked at build time. Everything else is loaded at start:

| Purpose | Library | Debian / Ubuntu | Arch | Fedora | openSUSE |
|---|---|---|---|---|---|
| Sound | `libasound.so.2` | `libasound2` (24.04 and Debian 13: `libasound2t64`) | `alsa-lib` | `alsa-lib` | `libasound2` |
| Graphics | `libEGL.so.1`, `libGL.so.1` | `libegl1`, `libgl1` | `libglvnd` | `libglvnd-egl`, `libglvnd-glx` | `libEGL1`, `libGL1` |
| Keyboard | `libxkbcommon.so.0` | `libxkbcommon0` | `libxkbcommon` | `libxkbcommon` | `libxkbcommon0` |
| X11 session | `libX11`, `libX11-xcb`, `libxcb`, `libXcursor`, `libXi`, `libXrender`, `libxkbcommon-x11` | `libx11-6`, `libx11-xcb1`, `libxcb1`, `libxcursor1`, `libxi6`, `libxrender1`, `libxkbcommon-x11-0` | `libx11`, `libxcb`, `libxcursor`, `libxi`, `libxrender`, `libxkbcommon-x11` | `libX11`, `libX11-xcb`, `libxcb`, `libXcursor`, `libXi`, `libXrender`, `libxkbcommon-x11` | `libX11-6`, `libX11-xcb1`, `libxcb1`, `libXcursor1`, `libXi6`, `libXrender1`, `libxkbcommon-x11-0` |
| Wayland session | `libwayland-client.so.0`, `libwayland-egl.so.1` | `libwayland-client0`, `libwayland-egl1` | `wayland` | `libwayland-client`, `libwayland-egl` | `libwayland-client0`, `libwayland-egl1` |
| File dialogs | `xdg-desktop-portal` plus a backend | `xdg-desktop-portal-gtk` or `-kde` | `xdg-desktop-portal-gtk` or `-kde` | `xdg-desktop-portal-gtk` or `-kde` | `xdg-desktop-portal-gtk` or `-kde` |

One of the two groups "X11" or "Wayland" must be complete; on a normal desktop everything is already there.

**Sound:** PipeWire, PulseAudio and JACK are addressed through the ALSA interface. Arch: `pipewire-alsa` (and `pipewire-jack` for JACK programs); Debian/Ubuntu: `pipewire-audio` or `pipewire-alsa`. Without a running audio server Patchtable uses ALSA directly.

**Network:** Patchtable works offline. Only the version check (GitHub) goes onto the network.

## Building it yourself

See [BUILD.md](../BUILD.md), section "Linux": package lists for Debian/Ubuntu, Arch, Fedora and openSUSE. Building your own packages:

```
tools/ci/package-linux.sh   <version> target/release/patchtable out     # tar.gz with install.sh
tools/ci/package-linux-deb.sh <version> target/release/patchtable out   # .deb (needs dpkg-deb)
tools/ci/package-linux-rpm.sh <version> target/release/patchtable out   # .rpm (needs rpmbuild)
tools/ci/package-linux-arch.sh <version> out/patchtable-<version>-linux-x86_64.tar.gz out   # Arch package (docker or makepkg)
tools/ci/package-linux-appimage.sh <version> target/release/patchtable out   # AppImage (downloads appimagetool according to tools/ci/appimage-tools.env)
tools/ci/package-linux-flatpak.sh <version> target/release/patchtable out    # Flatpak bundle (needs flatpak and flatpak-builder)
# Flatpak for aarch64 on x86_64 (cross build, with emulation): PT_ARCH=aarch64 tools/ci/package-linux-flatpak.sh <version> <aarch64 program> out  (needs qemu-user-static + binfmt-support)
```

For the **AUR** a ready-made template is in `docs/packaging/arch/PKGBUILD` (package `patchtable-bin`, downloads the archive from the GitHub release).

## Why glibc 2.35?

A program runs on every distribution whose C library is at least as new as the one it was linked against. The release build is therefore done on Ubuntu 22.04 (glibc 2.35) and should be aborted if the result requires a newer version. Debian 11 (glibc 2.31) and Ubuntu 20.04 are thereby excluded; both are no longer maintained or at the end of their lifetime.

## Tested?

`install.sh` (distribution detection, package names, removal), the `.deb` (installed, removed) and the `.rpm` (metadata, dependencies) were checked locally on Ubuntu 24.04. The test VMs set up by `tools/vm/guest-test-vm.sh` (Debian, Ubuntu, Arch, Fedora, openSUSE) install the matching package from the release folder with `pt-install` and check that all libraries resolve; no window is opened. The Arch package and the packages for Fedora, openSUSE and Arch have not been installed on those systems by the maintainers yet.

## Building and testing in VMware Workstation (Windows PC)

`tools\vm\setup-vmware.cmd` (or `powershell -ExecutionPolicy Bypass -File tools\vm\setup-vmware.ps1`) downloads the ISOs
(Ubuntu 22.04, Arch, Debian 12, Fedora; with `-Alle` also openSUSE) with checksum verification, creates the VMs together with the
exchange folder and copies `guest-build-ubuntu.sh` / `guest-test-vm.sh` to `Austausch\`. With `-DryRun` it only
shows what would happen. The steps inside the guest are then in `Austausch\ERSTE-SCHRITTE.md`.
