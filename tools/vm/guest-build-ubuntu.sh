#!/usr/bin/env bash
# Patchtable: setup of the BUILD VM (Ubuntu 22.04 LTS) – run once in the guest, as a normal user (not with sudo):
#   bash /mnt/hgfs/austausch/guest-build-ubuntu.sh
# Installs compilers, libraries, Rust, packaging tools (dpkg-deb, rpm, docker for the Arch package, flatpak-builder), the cross compiler
# for aarch64 (ARM 64 bit) and VMware tools, mounts the shared folders and creates the command  pt-build : fetch the source from the
# Windows machine, build for x86_64 AND aarch64, create all Linux files (tar.gz, .deb, .rpm, Arch, .bin, AppImage, Flatpak),
# put the result in austausch/dist (the test VMs and tools\build-all.ps1 pick it up from there).
# The aarch64 files are produced by cross-building on this x86_64 machine (not executable here; Flatpak for aarch64 runs through emulation with qemu-user-static).
set -euo pipefail
[ "$(id -u)" != 0 ] || { echo "Bitte als normaler Benutzer starten, nicht als root/sudo (das Skript fragt selbst nach dem Passwort)." >&2; exit 1; }
. /etc/os-release
if [ "${VERSION_ID:-}" != "22.04" ]; then
  echo "Hinweis: Das ist $PRETTY_NAME. Für Pakete, die überall laufen, soll die Build-VM Ubuntu 22.04 sein (älteste glibc)." >&2
  read -r -p "Trotzdem weitermachen? [j/N] " a; [ "$a" = j ] || [ "$a" = J ] || exit 1
fi
[ "$(uname -m)" = x86_64 ] || { echo "Diese Build-VM ist für x86_64 gedacht (aarch64 entsteht per Kreuzbau)." >&2; exit 1; }

echo "== Pakete installieren"
sudo apt-get update
sudo DEBIAN_FRONTEND=noninteractive apt-get install -y \
  build-essential curl git pkg-config rsync shellcheck \
  libasound2-dev libx11-dev libxkbcommon-dev libwayland-dev libxcb1-dev libgl1-mesa-dev libssl-dev libudev-dev \
  rpm docker.io fuse3 open-vm-tools open-vm-tools-desktop xdg-desktop-portal-gtk \
  flatpak flatpak-builder qemu-user-static binfmt-support gcc-aarch64-linux-gnu binutils-aarch64-linux-gnu
sudo usermod -aG docker "$USER" || true
# enable ARM emulation for the aarch64 Flatpak (qemu-user-static registers itself on installation; otherwise do it afterwards)
[ -e /proc/sys/fs/binfmt_misc/qemu-aarch64 ] || { sudo systemctl restart systemd-binfmt 2>/dev/null || sudo update-binfmts --enable qemu-aarch64 2>/dev/null || true; }
[ -e /proc/sys/fs/binfmt_misc/qemu-aarch64 ] || echo "Warnung: ARM-Emulation (binfmt qemu-aarch64) ist nicht aktiv – das aarch64-Flatpak wird dann nicht gebaut. VM neu starten und das Skript wiederholen." >&2

echo "== Kreuzbau für aarch64 vorbereiten (ARM-64-Bibliotheken über Multiarch)"
if [ "${VERSION_ID:-}" = "22.04" ] && [ -f /etc/apt/sources.list ]; then
  if ! grep -q 'ports.ubuntu.com' /etc/apt/sources.list.d/pt-arm64.list 2>/dev/null; then
    sudo dpkg --add-architecture arm64
    # restrict existing sources to amd64, ARM packages come from ports.ubuntu.com
    sudo cp -n /etc/apt/sources.list /etc/apt/sources.list.pt-backup
    sudo sed -i -E '/^(deb|deb-src) +[^[]/ s/^(deb|deb-src) +/\1 [arch=amd64] /' /etc/apt/sources.list
    sudo tee /etc/apt/sources.list.d/pt-arm64.list >/dev/null <<'ARM'
deb [arch=arm64] http://ports.ubuntu.com/ubuntu-ports jammy main restricted universe multiverse
deb [arch=arm64] http://ports.ubuntu.com/ubuntu-ports jammy-updates main restricted universe multiverse
deb [arch=arm64] http://ports.ubuntu.com/ubuntu-ports jammy-security main restricted universe multiverse
ARM
    sudo apt-get update
  fi
  sudo DEBIAN_FRONTEND=noninteractive apt-get install -y libasound2-dev:arm64 || echo "Warnung: ARM-64-Bibliotheken nicht installiert – pt-build baut dann nur x86_64." >&2
else
  echo "Hinweis: Kreuzbau für aarch64 ist nur für Ubuntu 22.04 vorbereitet; pt-build baut hier nur x86_64." >&2
fi

echo "== Gemeinsame Ordner einbinden (/mnt/hgfs)"
sudo mkdir -p /mnt/hgfs
if ! grep -q 'fuse.vmhgfs-fuse' /etc/fstab; then
  echo ".host:/ /mnt/hgfs fuse.vmhgfs-fuse defaults,allow_other,uid=$(id -u),gid=$(id -g),_netdev,nofail 0 0" | sudo tee -a /etc/fstab >/dev/null
fi
mountpoint -q /mnt/hgfs || sudo mount /mnt/hgfs || sudo vmhgfs-fuse .host:/ /mnt/hgfs -o allow_other,uid="$(id -u)",gid="$(id -g)" || echo "Warnung: Gemeinsame Ordner nicht eingebunden (VMware Tools laufen? VM neu starten und das Skript wiederholen)." >&2
ls /mnt/hgfs 2>/dev/null || true

echo "== Rust installieren"
if ! command -v rustup >/dev/null 2>&1 && [ ! -x "$HOME/.cargo/bin/rustup" ]; then
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain stable
fi
# shellcheck disable=SC1091
. "$HOME/.cargo/env"
rustup update stable
rustup target add aarch64-unknown-linux-gnu
rustc -V
echo "Patchtable braucht Rust 1.95 oder neuer."

echo "== Hilfsbefehl pt-build anlegen"
mkdir -p "$HOME/.local/bin"
cat > "$HOME/.local/bin/pt-build" <<'BUILD'
#!/usr/bin/env bash
# pt-build [version]   – fetch the source, build for x86_64 and aarch64, create all Linux files, put them in /mnt/hgfs/austausch/dist
#   PT_TEST=1 pt-build      runs  cargo test --workspace  first
#   PT_AARCH64=0 pt-build   x86_64 only (no cross-build for ARM 64 bit)
set -euo pipefail
# shellcheck disable=SC1091
. "$HOME/.cargo/env"
SRC=/mnt/hgfs/quellcode
SHARE=/mnt/hgfs/austausch
WORK="$HOME/Patchtable-Rust"
[ -d "$SRC" ] || { echo "Der gemeinsame Ordner 'quellcode' fehlt (VM-Einstellungen > Options > Shared Folders, oder setup-vmware.ps1 mit -SourceDir erneut ausführen)." >&2; exit 1; }
[ -d "$SHARE" ] || { echo "Der gemeinsame Ordner 'austausch' fehlt." >&2; exit 1; }
mkdir -p "$WORK"
# target/ is kept (fast follow-up builds); the working copy lives in the Linux file system, not in the shared folder (that one is slow)
rsync -a --delete --exclude target --exclude .git --exclude dist --exclude out "$SRC"/ "$WORK"/
cd "$WORK"
version="${1:-$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n1)}"
echo "== Version $version"
FAILED=()
# Soft step: a failure is remembered and reported at the end, the remaining steps keep running
# The output of every soft step is also saved in $LOGDIR; at the end the last lines of the failed steps are shown.
LOGDIR="$WORK/logs"; rm -rf "$LOGDIR"; mkdir -p "$LOGDIR"; LOGS=()
soft() {
  local what="$1"; shift
  local log; log="$LOGDIR/$(printf '%s' "$what" | tr -c 'A-Za-z0-9' _).log"
  local rc
  set +e; "$@" 2>&1 | tee "$log"; rc=${PIPESTATUS[0]}; set -e   # show the output live and record it; rc = result of the command, not of tee
  if [ "$rc" -ne 0 ]; then echo "WARNUNG: $what nicht gebaut (Code $rc)" >&2; FAILED+=("$what"); LOGS+=("$what|$log"); fi
}
glibc_check() { # <objdump> <Programmdatei>
  local max; max="$("$1" -T "$2" | grep -o 'GLIBC_[0-9.]*' | sed 's/GLIBC_//' | sort -V | tail -n1)"
  echo "Höchste verlangte glibc-Version: $max (Ziel: 2.35 oder niedriger)"
  [ "$(printf '%s\n' "$max" 2.35 | sort -V | tail -n1)" = 2.35 ] || { echo "FEHLER: zu neue glibc – ist das wirklich Ubuntu 22.04?" >&2; exit 1; }
}

if [ "${PT_TEST:-0}" = 1 ]; then cargo test --workspace --locked; fi
rm -rf out; mkdir out

# ---------------------------------------------------------------- x86_64 (nativ)
echo "== x86_64 bauen"
cargo build --release -p pt-app --locked
glibc_check objdump target/release/patchtable
bash tools/ci/package-linux.sh     "$version" target/release/patchtable out
bash tools/ci/package-linux-deb.sh "$version" target/release/patchtable out
soft ".rpm (x86_64)"      bash tools/ci/package-linux-rpm.sh "$version" target/release/patchtable out
install -m755 target/release/patchtable "out/patchtable-$version-linux-x86_64.bin"; strip "out/patchtable-$version-linux-x86_64.bin" || true
soft "AppImage (x86_64)"  bash tools/ci/package-linux-appimage.sh "$version" target/release/patchtable out
soft "Flatpak (x86_64)"   bash tools/ci/package-linux-flatpak.sh  "$version" target/release/patchtable out
dk=""
if command -v docker >/dev/null 2>&1; then
  if docker info >/dev/null 2>&1; then dk=docker
  elif sudo docker info >/dev/null 2>&1; then dk="sudo docker"   # the docker group takes effect only after logging in again; until then use sudo (asks for the password if needed)
  fi
fi
if [ -n "$dk" ]; then
  PT_DOCKER="$dk" soft "Arch-Paket (x86_64)" bash tools/ci/package-linux-arch.sh "$version" "out/patchtable-$version-linux-x86_64.tar.gz" out
else
  echo "WARNUNG: docker ist nicht nutzbar – das Arch-Paket fehlt. Prüfen:  sudo systemctl status docker  und  sudo docker run --rm hello-world" >&2
  FAILED+=("Arch-Paket (x86_64)")
fi

# ---------------------------------------------------------------- aarch64 (Kreuzbau)
T=aarch64-unknown-linux-gnu
if [ "${PT_AARCH64:-1}" = 1 ] && command -v aarch64-linux-gnu-gcc >/dev/null 2>&1 && rustup target list --installed | grep -q "^$T$" && [ -e /usr/lib/aarch64-linux-gnu/libasound.so ]; then
  echo "== aarch64 bauen (Kreuzbau)"
  export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=aarch64-linux-gnu-gcc
  export CC_aarch64_unknown_linux_gnu=aarch64-linux-gnu-gcc
  export AR_aarch64_unknown_linux_gnu=aarch64-linux-gnu-ar
  export PKG_CONFIG_ALLOW_CROSS=1
  export PKG_CONFIG_LIBDIR_aarch64_unknown_linux_gnu=/usr/lib/aarch64-linux-gnu/pkgconfig:/usr/share/pkgconfig
  if cargo build --release -p pt-app --locked --target "$T"; then
    arm=target/$T/release/patchtable
    aarch64-linux-gnu-strip "$arm" || true
    glibc_check aarch64-linux-gnu-objdump "$arm"
    export PT_ARCH=aarch64     # the package scripts name the files accordingly (otherwise they would take the architecture of this machine)
    bash tools/ci/package-linux.sh     "$version" "$arm" out
    bash tools/ci/package-linux-deb.sh "$version" "$arm" out
    soft ".rpm (aarch64)"     bash tools/ci/package-linux-rpm.sh "$version" "$arm" out
    install -m755 "$arm" "out/patchtable-$version-linux-aarch64.bin"
    soft "AppImage (aarch64)" bash tools/ci/package-linux-appimage.sh "$version" "$arm" out
    # Flatpak for ARM runs through emulation (qemu-user-static); downloads runtime + SDK for aarch64 the first time (~1 GB) and takes
    soft "Flatpak (aarch64)"  bash tools/ci/package-linux-flatpak.sh  "$version" "$arm" out
    unset PT_ARCH
  else
    echo "WARNUNG: aarch64-Kreuzbau fehlgeschlagen – die Meldungen darüber weitergeben" >&2
    FAILED+=("aarch64 (alles)")
  fi
else
  echo "Hinweis: aarch64 wird übersprungen (PT_AARCH64=0, oder Kreuz-Compiler/ARM-Bibliotheken fehlen: guest-build-ubuntu.sh noch einmal ausführen)."
  FAILED+=("aarch64 (übersprungen)")
fi

mkdir -p "$SHARE/dist"
cp -v out/patchtable-"$version"-linux-* "$SHARE/dist/"
( cd "$SHARE/dist" && sha256sum patchtable-"$version"-linux-* > "SHA256SUMS-linux-$version" )
echo
echo "== Fertig: $SHARE/dist  (unter Windows: <VM-Ordner>\\Austausch\\dist)"
ls -l out
if [ "${#FAILED[@]}" -gt 0 ]; then
  echo "== Nicht gebaut oder übersprungen:" >&2
  printf '   - %s\n' "${FAILED[@]}" >&2
fi
if [ "${#LOGS[@]}" -gt 0 ]; then
  mkdir -p "$SHARE/dist/logs-linux-$version"; cp -f "$LOGDIR"/*.log "$SHARE/dist/logs-linux-$version/" 2>/dev/null || true
  for e in "${LOGS[@]}"; do
    echo >&2; echo "---- ${e%%|*}: letzte Zeilen (alles in Austausch\\dist\\logs-linux-$version) ----" >&2
    tail -n 12 "${e#*|}" >&2
  done
fi
BUILD
chmod +x "$HOME/.local/bin/pt-build"
case ":$PATH:" in *":$HOME/.local/bin:"*) ;; *) echo 'export PATH="$HOME/.local/bin:$PATH"' >> "$HOME/.profile" ;; esac

cat <<'MSG'

== Fertig. Noch zu tun:
  1. Einmal ab- und wieder anmelden (oder die VM neu starten): damit docker (Arch-Paket) und der PATH greifen.
  2. Bauen und paketieren:   pt-build
     (mit Tests:             PT_TEST=1 pt-build      nur x86_64: PT_AARCH64=0 pt-build)
  3. Die Dateien liegen danach unter Windows im Ordner Austausch\dist; die Test-VMs installieren sie mit  pt-install.
     tools\build-all.ps1 sammelt sie von dort zusammen mit den Windows- und Android-Dateien in dist\<Version>.
  Tipp: Jetzt einen Snapshot der VM anlegen (VM > Snapshot > Take Snapshot).
MSG
