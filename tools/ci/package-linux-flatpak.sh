#!/usr/bin/env bash
# Builds a Flatpak bundle (a single .flatpak file for flatpak install) from the finished executable:
#   <Ausgabeordner>/patchtable-<Version>-linux-<arch>.flatpak
# Usage:  tools/ci/package-linux-flatpak.sh <version> <path to the patchtable executable> <output folder>
# Requirements: flatpak and flatpak-builder (Debian/Ubuntu: sudo apt install flatpak flatpak-builder). The runtime
# (org.freedesktop.Platform 25.08) is downloaded from Flathub on the first run (network needed).
# Manifest: docs/packaging/flatpak/net.patchtable.Patchtable.yml – it is built from the finished executable, not from the source.
# Install:  flatpak install --user patchtable-<version>-linux-<arch>.flatpak   (flatpak fetches the runtime from Flathub afterwards)
# Environment (optional): PT_RELEASE_DATE for the metadata (default: today, UTC); PT_ARCH=aarch64 for an aarch64 executable built on x86_64
#   (cross-build, only with qemu-user-static/binfmt_misc, see below; the script then additionally downloads runtime and SDK for aarch64, about 1 GB).
set -euo pipefail
version="${1:?Aufruf: $0 <Version> <Programmdatei> <Ausgabeordner>}"
bin="$(readlink -f "${2:?Aufruf: $0 <Version> <Programmdatei> <Ausgabeordner>}")"
mkdir -p "${3:?Aufruf: $0 <Version> <Programmdatei> <Ausgabeordner>}"
out="$(cd "$3" && pwd)"
root="$(cd "$(dirname "$0")/../.." && pwd)"
# shellcheck source=tools/ci/lib-linux-meta.sh
source "$root/tools/ci/lib-linux-meta.sh"
pt_detect_arch
arch="$PT_ARCH"
# Foreign architecture (e.g. aarch64 on an x86_64 machine): flatpak-builder runs programs of the runtime during the build,
# which works only with emulation (qemu-user-static + binfmt_misc; Debian/Ubuntu: sudo apt install qemu-user-static binfmt-support).
cross=0
if [[ "$arch" != "$PT_HOST_ARCH" ]]; then
  cross=1
  binfmt="${PT_BINFMT_DIR:-/proc/sys/fs/binfmt_misc}/qemu-$arch"
  if [[ ! -e "$binfmt" ]] || ! grep -q '^enabled' "$binfmt" 2>/dev/null; then
    echo "Flatpak für $arch auf einem $PT_HOST_ARCH-Rechner braucht Emulation (qemu-user-static mit binfmt_misc), die hier nicht eingerichtet ist ($binfmt fehlt oder ist aus)." >&2
    echo "Debian/Ubuntu:  sudo apt install qemu-user-static binfmt-support   (danach gegebenenfalls  sudo systemctl restart systemd-binfmt)" >&2
    exit 1
  fi
fi
for t in flatpak flatpak-builder; do
  command -v "$t" >/dev/null 2>&1 || { echo "$t fehlt (Debian/Ubuntu: sudo apt install flatpak flatpak-builder)." >&2; exit 1; }
done

work="$(mktemp -d)"; trap 'rm -rf "$work"' EXIT
src="$work/src"; mkdir -p "$src"
install -m755 "$bin" "$src/patchtable"
strip "$src/patchtable" 2>/dev/null || echo "Hinweis: strip nicht möglich, Programmdatei bleibt ungekürzt"
cp "$root/docs/packaging/flatpak/$PT_APP_ID.yml" "$src/$PT_APP_ID.yml"
pt_write_desktop "$root/docs/packaging/patchtable.desktop" "$src/$PT_APP_ID.desktop"
pt_write_metainfo "$root/docs/packaging/flatpak/$PT_APP_ID.metainfo.xml" "$src/$PT_APP_ID.metainfo.xml" "$version"
install -m644 "$root/assets/icon.svg" "$src/$PT_APP_ID.svg"
install -m644 "$root/docs/packaging/patchtable-mime.xml" "$src/$PT_APP_ID.xml"
install -m644 "$root/LICENSE" "$src/LICENSE"
install -m644 "$root/crates/pt-app/assets/THIRD-PARTY-LICENSES.txt" "$src/THIRD-PARTY-LICENSES.txt"

# Flathub as the source of the runtime (per user, needs no privileges)
flatpak remote-add --user --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo
# fetch runtime and SDK of the target architecture beforehand (for a foreign architecture this is not the flatpak default)
if [[ $cross == 1 ]]; then
  rv="$(sed -n "s/^runtime-version: *['\"]\{0,1\}\([^'\" ]*\).*/\1/p" "$src/$PT_APP_ID.yml" | head -n1)"
  [[ -n "$rv" ]] || { echo "runtime-version im Manifest nicht gefunden" >&2; exit 1; }
  flatpak install --user -y --noninteractive --arch="$arch" flathub "org.freedesktop.Platform//$rv" "org.freedesktop.Sdk//$rv" >&2
fi
# --disable-rofiles-fuse: build servers and containers often have no FUSE
flatpak-builder --user --force-clean --disable-rofiles-fuse --default-branch=stable --arch="$arch" \
  --install-deps-from=flathub --repo="$work/repo" "$work/build" "$src/$PT_APP_ID.yml" >&2

final="$out/patchtable-${version}-linux-${arch}.flatpak"
flatpak build-bundle --arch="$arch" "$work/repo" "$final" "$PT_APP_ID" stable --runtime-repo=https://dl.flathub.org/repo/flathub.flatpakrepo >&2
[[ -s "$final" ]] || { echo "flatpak build-bundle hat keine Datei erzeugt" >&2; exit 1; }
echo "$final"
