#!/usr/bin/env bash
# Tests the install script install.sh against a local mock server (no internet, nothing is installed system-wide).
#   bash tests/install-sh-test.sh
# Needs: bash, python3, tar, sha256sum; optional shellcheck and dash.
set -u
here="$(cd "$(dirname "$0")/.." && pwd)"
INSTALL="$here/install.sh"
work="$(mktemp -d)"
server_pid=""
fails=0; passes=0
cleanup() { [ -n "$server_pid" ] && kill "$server_pid" 2>/dev/null; rm -rf "$work"; }
trap cleanup EXIT

ok()   { passes=$((passes+1)); echo "  ok   $1"; }
fail() { fails=$((fails+1));   echo "  FAIL $1"; }
check() { # check "name" command...
  local name="$1"; shift
  if "$@" >/dev/null 2>&1; then ok "$name"; else fail "$name"; fi
}

# ---------------------------------------------------------------- build the mock release
V=0.1.1
root="$work/srv"; rel="$root/dl/v$V"
mkdir -p "$root/api/releases" "$rel" "$work/pkg/patchtable-$V-linux-x86_64" "$work/pkg/patchtable-$V-linux-aarch64"
for arch in x86_64 aarch64; do
  d="$work/pkg/patchtable-$V-linux-$arch"
  printf '#!/bin/sh\necho patchtable-fake %s\n' "$arch" > "$d/patchtable"; chmod +x "$d/patchtable"
  echo '<svg xmlns="http://www.w3.org/2000/svg"/>' > "$d/patchtable.svg"
  echo '<mime-info xmlns="http://www.freedesktop.org/standards/shared-mime-info"/>' > "$d/patchtable-mime.xml"
  printf '[Desktop Entry]\nType=Application\nName=Patchtable\nExec=patchtable\n' > "$d/patchtable.desktop"
  echo GPL > "$d/LICENSE"; echo third > "$d/THIRD-PARTY-LICENSES.txt"
  cp "$here/tools/ci/install-linux.sh" "$d/install.sh"
  tar czf "$rel/patchtable-$V-linux-$arch.tar.gz" -C "$work/pkg" "patchtable-$V-linux-$arch"
  echo fake-appimage > "$rel/patchtable-$V-linux-$arch.AppImage"
  echo fake-bin      > "$rel/patchtable-$V-linux-$arch.bin"
  echo fake-deb      > "$rel/patchtable-$V-linux-$arch.deb"
  echo fake-rpm      > "$rel/patchtable-$V-linux-$arch.rpm"
done
echo fake-arch > "$rel/patchtable-$V-linux-x86_64.pkg.tar.zst"
echo fake-win  > "$rel/patchtable-$V-windows-x86_64.exe"
( cd "$rel" && sha256sum patchtable-* > SHA256SUMS )
printf '{ "tag_name": "v%s", "name": "Patchtable %s", "prerelease": false }\n' "$V" "$V" > "$root/api/releases/latest"
mkdir -p "$root/latest"; ln -s "$rel" "$root/latest/download"

# variant with a wrong checksum
bad="$root/dl/v9.9.9"; mkdir -p "$bad"
cp "$rel/patchtable-$V-linux-x86_64.tar.gz" "$bad/patchtable-9.9.9-linux-x86_64.tar.gz"
printf '%064d  patchtable-9.9.9-linux-x86_64.tar.gz\n' 0 > "$bad/SHA256SUMS"

port=$(python3 - <<'PY'
import socket
s = socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1]); s.close()
PY
)
( cd "$root" && exec python3 -m http.server "$port" --bind 127.0.0.1 >/dev/null 2>&1 ) &
server_pid=$!
for _ in $(seq 1 50); do python3 - "$port" <<'PY' 2>/dev/null && break || sleep 0.1
import socket, sys
socket.create_connection(("127.0.0.1", int(sys.argv[1])), timeout=0.5).close()
PY
done

export PT_API_BASE="http://127.0.0.1:$port/api"
export PT_DOWNLOAD_BASE="http://127.0.0.1:$port/dl"
export PT_LATEST_BASE="http://127.0.0.1:$port/latest/download"
export PT_LANG=de

osrel() { printf 'ID=%s\nID_LIKE="%s"\nPRETTY_NAME="Test %s"\n' "$1" "$2" "$1" > "$work/os-release-$1"; echo "$work/os-release-$1"; }
debian_os=$(osrel debian ""); ubuntu_os=$(osrel ubuntu debian); fedora_os=$(osrel fedora ""); suse_os=$(osrel opensuse-tumbleweed "opensuse suse")
arch_os=$(osrel arch ""); manjaro_os=$(osrel manjaro arch); alpine_os=$(osrel alpine ""); mint_os=$(osrel linuxmint "ubuntu debian")

echo "== Syntax"
check "sh -n"                 sh -n "$INSTALL"
if command -v dash >/dev/null; then check "dash -n" dash -n "$INSTALL"; fi
if command -v shellcheck >/dev/null; then check "shellcheck -s sh" shellcheck -s sh "$INSTALL"; fi
check "--help"                sh "$INSTALL" --help
check "unbekannte Option scheitert" bash -c "! sh '$INSTALL' --gibtsnicht"

echo "== Probelauf (Formatwahl je Distribution)"
dry() { PT_OS_RELEASE="$1" PT_ARCH="${PT_ARCH_T:-x86_64}" sh "$INSTALL" --dry-run --yes "${@:2}" 2>&1; }
out=$(dry "$debian_os" --system);   case "$out" in *"$V-linux-x86_64.deb"*) ok "Debian --system -> .deb";; *) fail "Debian --system -> .deb"; echo "$out";; esac
out=$(dry "$mint_os" --system);     case "$out" in *".deb"*) ok "Linux Mint (ID_LIKE ubuntu debian) -> .deb";; *) fail "Mint -> .deb"; echo "$out";; esac
out=$(dry "$fedora_os" --system);   case "$out" in *".rpm"*) ok "Fedora --system -> .rpm";; *) fail "Fedora -> .rpm"; echo "$out";; esac
out=$(dry "$suse_os" --system);     case "$out" in *".rpm"*) ok "openSUSE --system -> .rpm";; *) fail "openSUSE -> .rpm"; echo "$out";; esac
out=$(dry "$arch_os" --system);     case "$out" in *".pkg.tar.zst"*) ok "Arch --system -> pkg.tar.zst";; *) fail "Arch -> pkg.tar.zst"; echo "$out";; esac
out=$(dry "$manjaro_os" --system);  case "$out" in *".pkg.tar.zst"*) ok "Manjaro --system -> pkg.tar.zst";; *) fail "Manjaro -> pkg.tar.zst"; echo "$out";; esac
out=$(PT_ARCH_T=aarch64 dry "$arch_os" --system); case "$out" in *"aarch64.tar.gz"*) ok "Arch aarch64: Rueckfall auf Archiv";; *) fail "Arch aarch64 Rueckfall"; echo "$out";; esac
out=$(dry "$debian_os");            case "$out" in *"tar.gz"*) ok "ohne --system -> Archiv";; *) fail "ohne --system -> Archiv"; echo "$out";; esac
out=$(dry "$debian_os" --appimage); case "$out" in *".AppImage"*) ok "--appimage";; *) fail "--appimage"; echo "$out";; esac
out=$(dry "$debian_os" --bin);      case "$out" in *".bin"*) ok "--bin";; *) fail "--bin"; echo "$out";; esac
out=$(dry "$debian_os" --version 0.1.1); case "$out" in *"Patchtable 0.1.1"*) ok "--version 0.1.1";; *) fail "--version"; echo "$out";; esac
out=$(PT_API_BASE="http://127.0.0.1:1/none" dry "$debian_os"); case "$out" in *"Patchtable 0.1.1"*) ok "Rueckfall auf latest/download, wenn die API nicht antwortet";; *) fail "API-Rueckfall"; echo "$out";; esac
out=$(PT_LANG=en dry "$debian_os"); case "$out" in *"Target:"*) ok "englische Ausgabe (PT_LANG=en)";; *) fail "englische Ausgabe"; echo "$out";; esac

echo "== Fehlerfaelle"
check "Alpine wird abgelehnt"           bash -c "! PT_OS_RELEASE='$alpine_os' sh '$INSTALL' --dry-run --yes"
check "32-Bit wird abgelehnt"           bash -c "! PT_ARCH=i686 PT_OS_RELEASE='$debian_os' sh '$INSTALL' --dry-run --yes"
check "unbekannte Version scheitert"    bash -c "! PT_OS_RELEASE='$debian_os' sh '$INSTALL' --dry-run --yes --version 7.7.7"
check "falsche Pruefsumme scheitert"    bash -c "! PT_PREFIX='$work/badprefix' PT_OS_RELEASE='$debian_os' PT_ARCH=x86_64 sh '$INSTALL' --yes --version 9.9.9"
check "bei falscher Pruefsumme wurde nichts installiert" test ! -e "$work/badprefix/bin/patchtable"

echo "== Benutzer-Installation (Archiv, echter Ablauf gegen den Schein-Server)"
prefix="$work/prefix"
PT_PREFIX="$prefix" PT_OS_RELEASE="$debian_os" PT_ARCH=x86_64 sh "$INSTALL" --yes </dev/null > "$work/inst.log" 2>&1; rc=$?
[ $rc -eq 0 ] && ok "Installation endet mit 0" || { fail "Installation endet mit 0 (rc=$rc)"; cat "$work/inst.log"; }
check "Programm liegt in bin/"          test -x "$prefix/bin/patchtable"
check "Programm laeuft"                 test "$("$prefix/bin/patchtable")" = "patchtable-fake x86_64"
check "Symbol installiert"              test -f "$prefix/share/icons/hicolor/scalable/apps/patchtable.svg"
check "Menueeintrag installiert"        test -f "$prefix/share/applications/patchtable.desktop"
check "MIME-Typ installiert"            test -f "$prefix/share/mime/packages/patchtable.xml"
check "Lizenz installiert"              test -f "$prefix/share/licenses/patchtable/LICENSE"
check "Pruefsumme wurde gemeldet"       grep -q "SHA-256" "$work/inst.log"
PT_PREFIX="$prefix" sh "$INSTALL" --uninstall --yes >/dev/null 2>&1 </dev/null
check "Entfernen loescht das Programm"  test ! -e "$prefix/bin/patchtable"
check "Entfernen loescht den Menueeintrag" test ! -e "$prefix/share/applications/patchtable.desktop"

echo "== AppImage / bin (HOME umgelenkt)"
H="$work/home"; mkdir -p "$H"
HOME="$H" PT_OS_RELEASE="$debian_os" PT_ARCH=x86_64 sh "$INSTALL" --yes --appimage </dev/null >/dev/null 2>&1
check "AppImage ausfuehrbar abgelegt"   test -x "$H/.local/bin/patchtable.AppImage"
HOME="$H" PT_OS_RELEASE="$debian_os" PT_ARCH=x86_64 sh "$INSTALL" --yes --bin </dev/null >/dev/null 2>&1
check ".bin ausfuehrbar abgelegt"       test -x "$H/.local/bin/patchtable"
HOME="$H" PT_PREFIX="$H/.local" sh "$INSTALL" --uninstall --yes >/dev/null 2>&1 </dev/null
check "Entfernen loescht AppImage und bin" bash -c "test ! -e '$H/.local/bin/patchtable.AppImage' && test ! -e '$H/.local/bin/patchtable'"

echo "== Aufruf wie im README (Skript ueber stdin: wget -qO- ... | sh)"
cat "$INSTALL" | PT_PREFIX="$work/prefix2" PT_OS_RELEASE="$debian_os" PT_ARCH=x86_64 sh -s -- --yes >/dev/null 2>&1
check "Pipe-Installation funktioniert"  test -x "$work/prefix2/bin/patchtable"
check "Pipe mit Optionen (sh -s --)"    bash -c "cat '$INSTALL' | PT_OS_RELEASE='$debian_os' PT_ARCH=x86_64 sh -s -- --dry-run --yes"
if command -v dash >/dev/null; then
  cat "$INSTALL" | PT_PREFIX="$work/prefix3" PT_OS_RELEASE="$debian_os" PT_ARCH=x86_64 dash -s -- --yes >/dev/null 2>&1
  check "Pipe-Installation mit dash"    test -x "$work/prefix3/bin/patchtable"
fi

echo
echo "Ergebnis: $passes bestanden, $fails fehlgeschlagen"
[ "$fails" -eq 0 ]
