#!/usr/bin/env bash
# Builds an .rpm from the finished program file (Fedora, RHEL and derivatives, openSUSE, Mageia …):
#   <Ausgabeordner>/patchtable-<Version>-linux-<arch>.rpm
# Call:  tools/ci/package-linux-rpm.sh <version> <path to the program file patchtable> <output folder>
# Environment (optional): PT_ARCH=aarch64 – package for an aarch64 program built on an x86_64 machine (cross build); default: the machine's architecture.
# Needs rpmbuild (Debian/Ubuntu: sudo apt install rpm). The dependencies come from the library names (soname),
# so the same entries apply to Fedora and openSUSE although the packages are named differently there.
set -euo pipefail
version="${1:?Aufruf: $0 <Version> <Programmdatei> <Ausgabeordner>}"
bin="$(readlink -f "${2:?Aufruf: $0 <Version> <Programmdatei> <Ausgabeordner>}")"
mkdir -p "${3:?Aufruf: $0 <Version> <Programmdatei> <Ausgabeordner>}"
out="$(cd "$3" && pwd)"
root="$(cd "$(dirname "$0")/../.." && pwd)"

# architecture of the package: the machine's, or PT_ARCH=aarch64|x86_64 for a program built (cross build) on another machine
case "${PT_ARCH:-$(uname -m)}" in
  x86_64|amd64)  arch=x86_64 ;;
  aarch64|arm64) arch=aarch64 ;;
  *) echo "Unbekannte Architektur: ${PT_ARCH:-$(uname -m)}" >&2; exit 1 ;;
esac
# For a cross build the spec must NOT contain "BuildArch:": rpmbuild checks it against the machine and otherwise reports
# "No compatible architectures found for build"; the architecture then comes from --target (below).
buildarch_line="BuildArch:  $arch"; [ "$arch" = "$(uname -m)" ] || buildarch_line=""
rpmver="${version/-/\~}"   # 0.2.0-beta.1 -> 0.2.0~beta.1
bits="()(64bit)"

top="$(mktemp -d)"; trap 'rm -rf "$top"' EXIT
mkdir -p "$top"/{BUILD,RPMS,SOURCES,SPECS,SRPMS,BUILDROOT} "$top/files"
install -m755 "$bin"                                     "$top/files/patchtable"
strip "$top/files/patchtable" 2>/dev/null || true
install -m644 "$root/docs/packaging/patchtable.desktop"  "$top/files/patchtable.desktop"
install -m644 "$root/docs/packaging/patchtable-mime.xml" "$top/files/patchtable-mime.xml"
install -m644 "$root/assets/icon.svg"                    "$top/files/patchtable.svg"
install -m644 "$root/LICENSE"                            "$top/files/LICENSE"
install -m644 "$root/crates/pt-app/assets/THIRD-PARTY-LICENSES.txt" "$top/files/THIRD-PARTY-LICENSES.txt"

cat > "$top/SPECS/patchtable.spec" <<SPEC
%global debug_package %{nil}
%global __os_install_post %{nil}
%global _build_id_links none
Name:       patchtable
Version:    $rpmver
Release:    1
Summary:    Virtual music table (Patchtable)
License:    GPL-3.0-or-later
URL:        https://patchtable.net
$buildarch_line
Requires:   libasound.so.2$bits
Recommends: libEGL.so.1$bits
Recommends: libGL.so.1$bits
Recommends: libxkbcommon.so.0$bits
Recommends: libxkbcommon-x11.so.0$bits
Recommends: libX11.so.6$bits
Recommends: libX11-xcb.so.1$bits
Recommends: libxcb.so.1$bits
Recommends: libXcursor.so.1$bits
Recommends: libXi.so.6$bits
Recommends: libXrender.so.1$bits
Recommends: libwayland-client.so.0$bits
Recommends: libwayland-egl.so.1$bits
Recommends: xdg-desktop-portal
Suggests:   libdbus-1.so.3$bits

%description
Place pucks on a table, connect them with cables and make music: sound sources,
effects, modulators, samples and VST3 plugins. Works completely offline,
without telemetry. Registers *.ptbl files.

%install
install -Dm755 $top/files/patchtable          %{buildroot}/usr/bin/patchtable
install -Dm644 $top/files/patchtable.desktop  %{buildroot}/usr/share/applications/patchtable.desktop
install -Dm644 $top/files/patchtable-mime.xml %{buildroot}/usr/share/mime/packages/patchtable.xml
install -Dm644 $top/files/patchtable.svg      %{buildroot}/usr/share/icons/hicolor/scalable/apps/patchtable.svg
install -Dm644 $top/files/LICENSE             %{buildroot}/usr/share/licenses/patchtable/LICENSE
install -Dm644 $top/files/THIRD-PARTY-LICENSES.txt %{buildroot}/usr/share/licenses/patchtable/THIRD-PARTY-LICENSES.txt

%files
/usr/bin/patchtable
/usr/share/applications/patchtable.desktop
/usr/share/mime/packages/patchtable.xml
/usr/share/icons/hicolor/scalable/apps/patchtable.svg
/usr/share/licenses/patchtable/LICENSE
/usr/share/licenses/patchtable/THIRD-PARTY-LICENSES.txt

%post
update-mime-database /usr/share/mime >/dev/null 2>&1 || :
update-desktop-database -q /usr/share/applications >/dev/null 2>&1 || :
gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor >/dev/null 2>&1 || :

%postun
update-mime-database /usr/share/mime >/dev/null 2>&1 || :
update-desktop-database -q /usr/share/applications >/dev/null 2>&1 || :
gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor >/dev/null 2>&1 || :
SPEC

# foreign architecture (cross build): rpmbuild then needs the target explicitly
target=(); [ "$arch" = "$(uname -m)" ] || target=(--target "${arch}-linux")
rpmbuild -bb --quiet "${target[@]}" --define "_topdir $top" --define "_rpmdir $top/RPMS" "$top/SPECS/patchtable.spec" >&2
f="$(find "$top/RPMS" -name '*.rpm' | head -n1)"
[ -n "$f" ] || { echo "rpmbuild hat keine Datei erzeugt" >&2; exit 1; }
cp "$f" "$out/patchtable-${version}-linux-${arch}.rpm"
echo "$out/patchtable-${version}-linux-${arch}.rpm"
