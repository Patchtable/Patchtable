#!/usr/bin/env bash
# Builds a .deb from the finished program file (Debian, Ubuntu, Linux Mint, Pop!_OS, Raspberry Pi OS …):
#   <Ausgabeordner>/patchtable-<Version>-linux-<arch>.deb
# Call:  tools/ci/package-linux-deb.sh <version> <path to the program file patchtable> <output folder>
# Environment (optional): PT_ARCH=aarch64 – package for an aarch64 program built on an x86_64 machine (cross build); default: the machine's architecture.
# Needs only dpkg-deb (present on every Debian/Ubuntu and on the GitHub runners).
set -euo pipefail
version="${1:?Aufruf: $0 <Version> <Programmdatei> <Ausgabeordner>}"
bin="${2:?Aufruf: $0 <Version> <Programmdatei> <Ausgabeordner>}"
out="${3:?Aufruf: $0 <Version> <Programmdatei> <Ausgabeordner>}"
root="$(cd "$(dirname "$0")/../.." && pwd)"

# architecture of the package: the machine's, or PT_ARCH=aarch64|x86_64 for a program built (cross build) on another machine
case "${PT_ARCH:-$(uname -m)}" in
  x86_64|amd64)  arch=x86_64;  debarch=amd64 ;;
  aarch64|arm64) arch=aarch64; debarch=arm64 ;;
  *) echo "Unbekannte Architektur: ${PT_ARCH:-$(uname -m)}" >&2; exit 1 ;;
esac
debver="${version/-/\~}"   # 0.2.0-beta.1 -> 0.2.0~beta.1 (pre-releases sort before the final version)

stage="$(mktemp -d)"; trap 'rm -rf "$stage"' EXIT
d="$stage/pkg"
install -d -m755 "$d/DEBIAN" "$out"
install -Dm755 "$bin"                                     "$d/usr/bin/patchtable"
strip "$d/usr/bin/patchtable" 2>/dev/null || true
install -Dm644 "$root/docs/packaging/patchtable.desktop"  "$d/usr/share/applications/patchtable.desktop"
install -Dm644 "$root/docs/packaging/patchtable-mime.xml" "$d/usr/share/mime/packages/patchtable.xml"
install -Dm644 "$root/assets/icon.svg"                    "$d/usr/share/icons/hicolor/scalable/apps/patchtable.svg"
install -Dm644 "$root/LICENSE"                            "$d/usr/share/doc/patchtable/copyright"
install -Dm644 "$root/crates/pt-app/assets/THIRD-PARTY-LICENSES.txt" "$d/usr/share/doc/patchtable/THIRD-PARTY-LICENSES.txt"
size="$(du -sk "$d/usr" | cut -f1)"

# Depends: only the C library and ALSA (hard dependency). Ubuntu 24.04 and Debian 13 call ALSA libasound2t64, older ones libasound2.
# Recommends: windowing, graphics, keyboard (the program loads them only at start); apt installs recommendations by default.
cat > "$d/DEBIAN/control" <<CONTROL
Package: patchtable
Version: $debver
Architecture: $debarch
Maintainer: Patchtable.net <noreply@patchtable.net>
Installed-Size: $size
Section: sound
Priority: optional
Homepage: https://patchtable.net
Depends: libc6 (>= 2.35), libgcc-s1, libasound2t64 | libasound2
Recommends: libegl1, libgl1, libxkbcommon0, libxkbcommon-x11-0, libx11-6, libx11-xcb1, libxcb1, libxcursor1, libxi6, libxrender1, libwayland-client0, libwayland-egl1, xdg-desktop-portal, xdg-desktop-portal-gtk | xdg-desktop-portal-kde | xdg-desktop-portal-gnome | xdg-desktop-portal-wlr
Suggests: libdbus-1-3
Description: Virtual music table (Patchtable)
 Place pucks on a table, connect them with cables and make music:
 sound sources, effects, modulators, samples and VST3 plugins.
 Works completely offline, without telemetry.
 Files: *.ptbl are registered.
CONTROL

# menu, MIME types and icons are updated by dpkg through the triggers of desktop-file-utils, shared-mime-info and gtk-update-icon-cache.
find "$d" -type d -exec chmod 755 {} +
dpkg-deb --root-owner-group -Zxz -b "$d" "$out/patchtable-${version}-linux-${arch}.deb" >/dev/null
echo "$out/patchtable-${version}-linux-${arch}.deb"
