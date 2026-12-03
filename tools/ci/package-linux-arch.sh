#!/usr/bin/env bash
# Builds an Arch package from the finished Linux tar.gz (Arch, Manjaro, EndeavourOS, CachyOS …):
#   <Ausgabeordner>/patchtable-<Version>-linux-x86_64.pkg.tar.zst
# Call:  tools/ci/package-linux-arch.sh <version> <path to patchtable-<version>-linux-x86_64.tar.gz> <output folder>
# makepkg runs in an Arch container (docker needed; on an Arch system without docker directly). Source of the package: docs/packaging/arch/PKGBUILD.
set -euo pipefail
version="${1:?Aufruf: $0 <Version> <tar.gz> <Ausgabeordner>}"
tgz="$(readlink -f "${2:?Aufruf: $0 <Version> <tar.gz> <Ausgabeordner>}")"
mkdir -p "${3:?Aufruf: $0 <Version> <tar.gz> <Ausgabeordner>}"
out="$(cd "$3" && pwd)"
root="$(cd "$(dirname "$0")/../.." && pwd)"
[ "$(uname -m)" = x86_64 ] || { echo "Das Arch-Paket wird nur für x86_64 gebaut." >&2; exit 1; }

work="$(mktemp -d)"; trap 'rm -rf "$work"' EXIT
chmod 755 "$work"
cp "$root/docs/packaging/arch/PKGBUILD" "$work/PKGBUILD"
cp "$tgz" "$work/$(basename "$tgz")"
chmod 644 "$work/PKGBUILD" "$work/$(basename "$tgz")"

tgzname="$(basename "$tgz")"
inner="set -euo pipefail
useradd -m builder 2>/dev/null || true
chown -R builder /work
cd /work
trap 'chown -R \"\$HOSTUID\" /work' EXIT
su builder -c \"PT_VERSION='$version' PT_LOCAL_TARBALL='$tgzname' makepkg --nodeps --noconfirm --nocolor\""

if command -v makepkg >/dev/null 2>&1 && [ "$(id -u)" != 0 ]; then
  (cd "$work" && PT_VERSION="$version" PT_LOCAL_TARBALL="$tgzname" makepkg --nodeps --noconfirm --nocolor >&2)
else
  # PT_DOCKER may be e.g. "sudo docker" (if the user is not yet in the docker group)
  dk="${PT_DOCKER:-docker}"
  command -v "${dk##* }" >/dev/null 2>&1 || { echo "Weder makepkg noch docker gefunden." >&2; exit 1; }
  # shellcheck disable=SC2086
  $dk run --rm -e HOSTUID="$(id -u)" -v "$work:/work" archlinux:base-devel bash -c "$inner" >&2
fi

f="$(find "$work" -maxdepth 2 -name '*.pkg.tar.zst' | head -n1)"
[ -n "$f" ] || { echo "makepkg hat kein Paket erzeugt" >&2; exit 1; }
cp "$f" "$out/patchtable-${version}-linux-x86_64.pkg.tar.zst"
echo "$out/patchtable-${version}-linux-x86_64.pkg.tar.zst"
