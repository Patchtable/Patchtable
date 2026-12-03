#!/usr/bin/env bash
# Builds an AppImage from the finished program file (runs without installation on almost every desktop distribution):
#   <Ausgabeordner>/patchtable-<Version>-linux-<arch>.AppImage
# Call:  tools/ci/package-linux-appimage.sh <version> <path to the program file patchtable> <output folder>
# Environment (all optional):
#   APPIMAGETOOL            path to an existing appimagetool (otherwise the version from tools/ci/appimage-tools.env is downloaded and verified by SHA-256)
#   APPIMAGE_RUNTIME_FILE   local AppImage runtime (otherwise appimagetool downloads the latest one from github.com/AppImage/type2-runtime)
#   PT_APPIMAGE_TOFU=1      download even without a pinned SHA-256 (for trial runs only; the checksum is printed)
#   PT_RELEASE_DATE         date of the version for the metadata (default: today, UTC)
#   PT_ARCH=aarch64         AppImage for an aarch64 program cross-built on x86_64 (the tool keeps running on the host)
# Only the program is embedded; the C library, ALSA (libasound.so.2) and the graphics/windowing libraries come from the system,
# as with the .deb/.rpm packages (glibc 2.35 or newer). An AppImage never replaces itself; the app offers the new file for download.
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
final="$out/patchtable-${version}-linux-${arch}.AppImage"

work="$(mktemp -d)"; trap 'rm -rf "$work"' EXIT

# 1) obtain and verify appimagetool
tool="${APPIMAGETOOL:-}"
if [[ -z "$tool" ]]; then
  # shellcheck source=tools/ci/appimage-tools.env
  # shellcheck source=/dev/null
  source "$root/tools/ci/appimage-tools.env"
  tool="$work/appimagetool-$PT_HOST_ARCH.AppImage"
  url="https://github.com/AppImage/appimagetool/releases/download/${APPIMAGETOOL_VERSION}/appimagetool-${PT_HOST_ARCH}.AppImage"
  echo "Lade $url"
  curl -fsSL --proto '=https' --tlsv1.2 --retry 3 -o "$tool" "$url"
  got="$(sha256sum "$tool" | cut -d' ' -f1)"
  pin_var="APPIMAGETOOL_SHA256_${PT_HOST_ARCH}"; want="${!pin_var:-}"
  echo "SHA-256 von appimagetool-$PT_HOST_ARCH.AppImage ${APPIMAGETOOL_VERSION}: $got"
  if [[ -n "$want" ]]; then
    [[ "$got" == "$want" ]] || { echo "SHA-256 von appimagetool stimmt nicht mit tools/ci/appimage-tools.env überein (erwartet $want)." >&2; exit 1; }
  elif [[ "${PT_APPIMAGE_TOFU:-0}" == 1 ]]; then
    echo "Hinweis: keine festgenagelte SHA-256 für $PT_HOST_ARCH – appimagetool wird ungeprüft benutzt (nur Probelauf)." >&2
  else
    echo "Keine SHA-256 für appimagetool-$PT_HOST_ARCH in tools/ci/appimage-tools.env. Wert oben eintragen oder PT_APPIMAGE_TOFU=1 setzen." >&2
    exit 1
  fi
  chmod +x "$tool"
fi

# 2) AppDir aufbauen
d="$work/Patchtable.AppDir"
install -d "$d/usr/bin" "$d/usr/share/metainfo"
install -m755 "$bin" "$d/usr/bin/patchtable"
strip "$d/usr/bin/patchtable" 2>/dev/null || echo "Hinweis: strip nicht möglich, Programmdatei bleibt ungekürzt"
pt_write_desktop "$root/docs/packaging/patchtable.desktop" "$d/$PT_APP_ID.desktop" "X-AppImage-Name=Patchtable" "X-AppImage-Version=$version"
install -m644 "$root/assets/icon.svg" "$d/$PT_APP_ID.svg"
ln -s "$PT_APP_ID.svg" "$d/.DirIcon"
pt_write_metainfo "$root/docs/packaging/flatpak/$PT_APP_ID.metainfo.xml" "$d/usr/share/metainfo/$PT_APP_ID.metainfo.xml" "$version"
install -m644 "$root/LICENSE" "$d/LICENSE"
install -m644 "$root/crates/pt-app/assets/THIRD-PARTY-LICENSES.txt" "$d/THIRD-PARTY-LICENSES.txt"
cat > "$d/AppRun" <<'RUN'
#!/bin/sh
HERE="$(dirname "$(readlink -f "$0")")"
exec "$HERE/usr/bin/patchtable" "$@"
RUN
chmod 755 "$d/AppRun"

# 3) assemble (--appimage-extract-and-run: also works without FUSE, e.g. on build servers and in containers)
rt=()
[[ -n "${APPIMAGE_RUNTIME_FILE:-}" ]] && rt=(--runtime-file "$APPIMAGE_RUNTIME_FILE")
ARCH="$arch" "$tool" --appimage-extract-and-run --no-appstream "${rt[@]}" "$d" "$work/out.AppImage" >&2
[[ -s "$work/out.AppImage" ]] || { echo "appimagetool hat keine Datei erzeugt" >&2; exit 1; }
chmod 755 "$work/out.AppImage"

# 4) spot check: unpack the content (without FUSE) and check that the program is inside. For a foreign architecture (cross build) the
#    file cannot be run here; then only check that it is an ELF file with the AppImage marker (bytes 8 to 10: "AI" and type 2).
if [[ "$arch" == "$PT_HOST_ARCH" ]]; then
  ( cd "$work" && ./out.AppImage --appimage-extract >/dev/null 2>&1 ) || { echo "Das fertige AppImage lässt sich nicht entpacken" >&2; exit 1; }
  [[ -x "$work/squashfs-root/usr/bin/patchtable" && -x "$work/squashfs-root/AppRun" ]] || { echo "Im AppImage fehlen AppRun oder usr/bin/patchtable" >&2; exit 1; }
else
  [[ "$(head -c 4 "$work/out.AppImage" | od -An -tx1 | tr -d ' \n')" == '7f454c46' ]] || { echo "Das AppImage ist keine ELF-Datei" >&2; exit 1; }
  [[ "$(dd if="$work/out.AppImage" bs=1 skip=8 count=3 2>/dev/null | od -An -tx1 | tr -d ' \n')" == '414902' ]] || { echo "Das AppImage trägt die Kennung 'AI' Typ 2 nicht" >&2; exit 1; }
  echo "Hinweis: AppImage für $arch auf einem $PT_HOST_ARCH-Rechner gebaut; Inhalt nicht ausgeführt." >&2
fi

mkdir -p "$out"
cp "$work/out.AppImage" "$final"
echo "$final"
