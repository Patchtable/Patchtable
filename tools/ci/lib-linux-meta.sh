#!/usr/bin/env bash
# Shared helpers for AppImage and Flatpak (loaded with `source`, not called directly).
# Both packages carry the same application id; it belongs to the domain patchtable.net (written in reverse):
# shellcheck disable=SC2034
PT_APP_ID="net.patchtable.Patchtable"

# Architecture of this machine: sets PT_HOST_ARCH (x86_64|aarch64)
pt_detect_host_arch() {
  case "$(uname -m)" in
    x86_64|amd64)  PT_HOST_ARCH=x86_64 ;;
    aarch64|arm64) PT_HOST_ARCH=aarch64 ;;
    *) echo "Unbekannte Architektur: $(uname -m)" >&2; return 1 ;;
  esac
}

# architecture of the package: sets PT_ARCH (x86_64|aarch64) and PT_HOST_ARCH. Normally the machine's; for a cross-build result
# (program for aarch64 built on an x86_64 machine) set PT_ARCH=aarch64 in the environment.
pt_detect_arch() {
  pt_detect_host_arch || return 1
  case "${PT_ARCH:-$PT_HOST_ARCH}" in
    x86_64|amd64)  PT_ARCH=x86_64 ;;
    aarch64|arm64) PT_ARCH=aarch64 ;;
    *) echo "Unbekannte Architektur in PT_ARCH: ${PT_ARCH}" >&2; return 1 ;;
  esac
}

# .desktop file for the application id: icon and file name carry the id, TryExec is dropped (the path is different inside the package)
#   pt_write_desktop <source> <target> [extra lines…]
pt_write_desktop() {
  local src="$1" dst="$2"; shift 2
  sed -e "s|^Icon=.*|Icon=${PT_APP_ID}|" -e '/^TryExec=/d' -e '/^# /d' "$src" > "$dst"
  local extra; for extra in "$@"; do printf '%s\n' "$extra" >> "$dst"; done
}

# AppStream description: put version and date into the template
#   pt_write_metainfo <template> <target> <version> [date YYYY-MM-DD]
pt_write_metainfo() {
  local src="$1" dst="$2" version="$3" date="${4:-${PT_RELEASE_DATE:-$(date -u +%F)}}"
  [[ "$version" =~ ^[0-9A-Za-z.+~-]{1,40}$ ]] || { echo "Ungültige Version für die Metadaten: $version" >&2; return 1; }
  [[ "$date" =~ ^[0-9]{4}-[0-9]{2}-[0-9]{2}$ ]] || { echo "Ungültiges Datum für die Metadaten: $date" >&2; return 1; }
  sed -e "s|@VERSION@|${version}|g" -e "s|@DATE@|${date}|g" "$src" > "$dst"
}
