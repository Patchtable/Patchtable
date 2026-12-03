#!/usr/bin/env bash
# Packs the Linux program file into <output folder>/patchtable-<version>-linux-<arch>.tar.gz
# Inhalt: patchtable, patchtable.desktop, patchtable-mime.xml, patchtable.svg (Symbol), LICENSE, THIRD-PARTY-LICENSES.txt, install.sh
# Call:  tools/ci/package-linux.sh <version> <path to the program file patchtable> <output folder>
# Environment (optional): PT_ARCH=aarch64 – package for an aarch64 program built on an x86_64 machine (cross build); default: the machine's architecture.
set -euo pipefail
version="${1:?Aufruf: $0 <Version> <Programmdatei> <Ausgabeordner>}"
bin="${2:?Aufruf: $0 <Version> <Programmdatei> <Ausgabeordner>}"
out="${3:?Aufruf: $0 <Version> <Programmdatei> <Ausgabeordner>}"
root="$(cd "$(dirname "$0")/../.." && pwd)"

# architecture of the package: the machine's, or PT_ARCH=aarch64|x86_64 for a program built (cross build) on another machine
case "${PT_ARCH:-$(uname -m)}" in
  x86_64|amd64)  arch=x86_64 ;;
  aarch64|arm64) arch=aarch64 ;;
  *) echo "Unbekannte Architektur: ${PT_ARCH:-$(uname -m)}" >&2; exit 1 ;;
esac

name="patchtable-${version}-linux-${arch}"
stage="$(mktemp -d)"
trap 'rm -rf "$stage"' EXIT
d="$stage/$name"
mkdir -p "$d" "$out"

install -m755 "$bin" "$d/patchtable"
strip "$d/patchtable" 2>/dev/null || echo "Hinweis: strip nicht möglich, Programmdatei bleibt ungekürzt"
install -m644 "$root/docs/packaging/patchtable.desktop"  "$d/patchtable.desktop"
install -m644 "$root/docs/packaging/patchtable-mime.xml" "$d/patchtable-mime.xml"
install -m644 "$root/assets/icon.svg"                    "$d/patchtable.svg"
install -m644 "$root/LICENSE"                            "$d/LICENSE"
install -m644 "$root/crates/pt-app/assets/THIRD-PARTY-LICENSES.txt" "$d/THIRD-PARTY-LICENSES.txt"
install -m755 "$root/tools/ci/install-linux.sh"          "$d/install.sh"

tar --sort=name --owner=0 --group=0 --numeric-owner -C "$stage" -czf "$out/$name.tar.gz" "$name"
echo "$out/$name.tar.gz"
