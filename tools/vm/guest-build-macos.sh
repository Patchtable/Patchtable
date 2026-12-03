#!/usr/bin/env bash
# Patchtable: build macOS (in the macOS VM or on a real Mac) – universal Patchtable.app, .zip and .dmg.
#   bash guest-build-macos.sh [Quelltextordner] [Version]
# Without an argument the script looks for the source in the shared folders of the VM ("/Volumes/VMware Shared Folders/quellcode")
# and from the folder the script lives in (tools/vm -> two levels up). Runs with the bundled bash 3.2.
# Result: ~/Patchtable-dist  (and, if present, <shared folder>/austausch/dist)
# The build messages are also written to ~/Patchtable-build.log – pass this file on in case of errors.
set -euo pipefail
[ "$(uname -s)" = Darwin ] || { echo "Dieses Skript ist für macOS." >&2; exit 1; }
[ "$(id -u)" != 0 ] || { echo "Bitte nicht als root/sudo starten." >&2; exit 1; }
LOG="$HOME/Patchtable-build.log"
exec > >(tee "$LOG") 2>&1
echo "== Patchtable macOS-Bau  ($(sw_vers -productName) $(sw_vers -productVersion), $(uname -m))"

# ---- 1. Xcode Command Line Tools (compiler, linker, SDK; full Xcode is not needed)
if ! xcode-select -p >/dev/null 2>&1 || ! command -v clang >/dev/null 2>&1; then
  echo "Die Xcode Command Line Tools fehlen. Es öffnet sich gleich ein Fenster: auf 'Installieren' klicken, warten (ein paar GB),"
  echo "danach dieses Skript noch einmal starten."
  xcode-select --install || true
  exit 1
fi
echo "Xcode Command Line Tools: $(xcode-select -p)"

# ---- 2. Quelltext finden
SRC="${1:-}"
if [ -z "$SRC" ]; then
  here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
  for c in "/Volumes/VMware Shared Folders/quellcode" "$HOME/Patchtable-Rust-src" "$here/../.."; do
    if [ -f "$c/Cargo.toml" ] && [ -d "$c/crates" ]; then SRC="$(cd "$c" && pwd)"; break; fi
  done
fi
[ -n "$SRC" ] && [ -f "$SRC/Cargo.toml" ] || {
  echo "Quelltext nicht gefunden. Aufruf:  bash guest-build-macos.sh /Pfad/zu/Patchtable-Rust" >&2
  echo "  (Die VMware-Ordner 'quellcode' und 'austausch' erscheinen unter /Volumes/VMware Shared Folders/, wenn die VMware-Werkzeuge" >&2
  echo "   im Gast laufen und VM > Settings > Options > Shared Folders auf 'Always enabled' steht. Ersatz: siehe ERSTE-SCHRITTE.md.)" >&2
  exit 1
}
echo "Quelltext: $SRC"
WORK="$HOME/Patchtable-Rust"
mkdir -p "$WORK"
# working copy in the local file system (shared folders are slow); target/ is kept for fast follow-up builds
rsync -a --delete --exclude /target --exclude /.git --exclude /out --exclude /dist --exclude /build-macos "$SRC"/ "$WORK"/
cd "$WORK"
version="${2:-$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n1)}"
echo "== Version $version"

# ---- 3. Rust
if ! command -v rustup >/dev/null 2>&1 && [ ! -x "$HOME/.cargo/bin/rustup" ]; then
  echo "== Rust installieren"
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain stable
fi
# shellcheck disable=SC1091
. "$HOME/.cargo/env"
rustup update stable
rustup target add x86_64-apple-darwin aarch64-apple-darwin
rustc -V
echo "Patchtable braucht Rust 1.95 oder neuer."

# ---- 4. Type check of the macOS branch, then build (the macOS branch of pt-vst has never been built on a Mac)
echo "== cargo check -p pt-vst"
cargo check -p pt-vst
# Minimum version: Intel part MACOS_MIN_VERSION (default 10.13), Apple Silicon technically starts at 11.0. If the file does not run on an old Mac,
# rebuild with  MACOS_MIN_VERSION=11.0 bash guest-build-macos.sh . The VM is an Intel Mac; the Apple Silicon part is produced by cross-building and
# cannot be run here (can only be checked on a real Apple Silicon Mac).
export MACOS_MIN_VERSION="${MACOS_MIN_VERSION:-10.13}"
echo "== Bauen für x86_64-apple-darwin (Mindestversion $MACOS_MIN_VERSION)"
MACOSX_DEPLOYMENT_TARGET="$MACOS_MIN_VERSION" cargo build --release -p pt-app --locked --target x86_64-apple-darwin
echo "== Bauen für aarch64-apple-darwin (Mindestversion 11.0)"
MACOSX_DEPLOYMENT_TARGET=11.0 cargo build --release -p pt-app --locked --target aarch64-apple-darwin

# ---- 5. App bundle, ZIP and DMG (ad-hoc signed; Developer ID and notarisation only with the environment variables from package-macos.sh)
rm -rf out; mkdir out
bash tools/ci/package-macos.sh "$version" out

# ---- 6. Store result
DIST="$HOME/Patchtable-dist"
mkdir -p "$DIST"
cp -v out/patchtable-"$version"-macos-universal.* "$DIST"/
( cd "$DIST" && shasum -a 256 patchtable-"$version"-macos-universal.* > "SHA256SUMS-macos-$version" )
SHARE="/Volumes/VMware Shared Folders/austausch"
if [ -d "$SHARE" ]; then
  mkdir -p "$SHARE/dist"
  cp -v "$DIST"/patchtable-"$version"-macos-universal.* "$DIST/SHA256SUMS-macos-$version" "$SHARE/dist/"
  echo "Kopie liegt unter Windows in <VM-Ordner>\\Austausch\\dist"
fi
echo
echo "== Fertig: $DIST"
echo "Ausprobieren:  open \"$DIST\"   (DMG öffnen, Patchtable in 'Programme' ziehen, beim ersten Start Rechtsklick > Öffnen)"
echo "Bei Fehlern bitte $LOG weitergeben."
