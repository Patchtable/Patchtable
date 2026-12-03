#!/bin/sh
# Patchtable – installer for Linux (Debian, Ubuntu, Fedora, openSUSE, Arch and derivatives; x86_64 and aarch64).
#
# Fetches the latest release file from GitHub, verifies the SHA-256 checksum and installs it:
#
#   wget -qO- https://raw.githubusercontent.com/Patchtable/Patchtable/main/install.sh | sh
#   curl -fsSL https://raw.githubusercontent.com/Patchtable/Patchtable/main/install.sh | sh
#
# With options (after `sh -s --`):
#
#   curl -fsSL https://raw.githubusercontent.com/Patchtable/Patchtable/main/install.sh | sh -s -- --system
#
# Optionen:
#   (none)            for the current user into ~/.local (no administrator rights): program, icon, menu entry,
#                     *.ptbl file association; afterwards checks the system libraries
#   --system          system-wide with the distribution's package format (.deb, .rpm, Arch package; needs sudo/root);
#                     without a matching package: archive to /usr/local
#   --deb | --rpm | --pacman | --tar | --appimage | --bin
#                     use exactly this format (--appimage and --bin end up in ~/.local/bin)
#   --version X       version X instead of the latest (e.g. 0.1.1)
#   --install-deps    install missing system libraries through the package manager (archive only)
#   --uninstall       remove Patchtable again (user installation; with --system also the system package)
#   --yes, -y         no confirmation prompt
#   --dry-run         only show what would happen (nothing is downloaded except the checksums)
#   --help, -h        show this help
#
# Environment variables (mainly for tests): PT_PREFIX (target folder of the user installation, default ~/.local),
#   PT_API_BASE, PT_DOWNLOAD_BASE, PT_LATEST_BASE (redirect sources), PT_OS_RELEASE (path instead of /etc/os-release),
#   PT_ARCH (architecture instead of `uname -m`), PT_LANG (de or en), PT_SKIP_VERIFY=1 (skip the checksum check, not recommended).
#
# Only files that really exist in the GitHub release are found (file names patchtable-<version>-linux-<arch>.<extension>,
# checksums in SHA256SUMS). The script is POSIX-sh compatible and also runs with dash.
set -eu

REPO="${PT_REPO:-Patchtable/Patchtable}"
API_BASE="${PT_API_BASE:-https://api.github.com/repos/$REPO}"
DL_BASE="${PT_DOWNLOAD_BASE:-https://github.com/$REPO/releases/download}"
LATEST_BASE="${PT_LATEST_BASE:-https://github.com/$REPO/releases/latest/download}"
OS_RELEASE="${PT_OS_RELEASE:-/etc/os-release}"

case "${PT_LANG:-${LC_ALL:-${LC_MESSAGES:-${LANG:-}}}}" in
  de*) L=de ;;
  *) L=en ;;
esac

say() { if [ "$L" = de ]; then printf '%s\n' "$1"; else printf '%s\n' "$2"; fi; }
warn() { if [ "$L" = de ]; then printf 'Hinweis: %s\n' "$1" >&2; else printf 'Note: %s\n' "$2" >&2; fi; }
die() {
  if [ "$L" = de ]; then printf 'Fehler: %s\n' "$1" >&2; else printf 'Error: %s\n' "$2" >&2; fi
  exit 1
}

usage() {
  cat <<'EOT'
Patchtable - Installer fuer Linux / Installer for Linux

  wget -qO- https://raw.githubusercontent.com/Patchtable/Patchtable/main/install.sh | sh
  curl -fsSL https://raw.githubusercontent.com/Patchtable/Patchtable/main/install.sh | sh -s -- [OPTIONEN]

  (ohne)          fuer den eigenen Benutzer nach ~/.local, ohne Administratorrechte / per user, no root needed
  --system        systemweit mit dem Paket der Distribution (.deb/.rpm/Arch), sonst /usr/local (sudo)
  --deb --rpm --pacman --tar --appimage --bin
                  genau dieses Format nehmen / use exactly this format
  --version X     Version X statt der neuesten (z. B. 0.1.1) / version X instead of the latest
  --install-deps  fehlende Systembibliotheken nachinstallieren (Archiv) / install missing system libraries (archive)
  --uninstall     Patchtable entfernen (Einstellungen und Tische bleiben) / remove Patchtable (settings and tables stay)
  -y, --yes       keine Rueckfrage / no confirmation prompt
  --dry-run       nur anzeigen, was passieren wuerde / only show what would happen
  -h, --help      diese Hilfe / this help

Umgebung / environment: PT_PREFIX, PT_LANG (de|en), PT_ARCH, PT_OS_RELEASE, PT_API_BASE, PT_DOWNLOAD_BASE,
  PT_LATEST_BASE, PT_SKIP_VERIFY=1 (nicht empfohlen / not recommended)
EOT
}

TMP=""
cleanup() { if [ -n "$TMP" ] && [ -d "$TMP" ]; then rm -rf "$TMP"; fi; }

# ------------------------------------------------------------------ Hilfsfunktionen
have() { command -v "$1" >/dev/null 2>&1; }

fetch() { # $1 = URL, $2 = Zieldatei
  if have curl; then
    curl -fsSL --retry 2 -o "$2" "$1" </dev/null
  elif have wget; then
    wget -q -O "$2" "$1" </dev/null
  else
    die "Weder curl noch wget gefunden." "Neither curl nor wget found."
  fi
}

run_priv() { # run a command with administrator rights
  if [ "$(id -u)" = 0 ]; then
    "$@" </dev/null
  elif have sudo; then
    sudo "$@" </dev/null
  else
    die "Für --system werden Administratorrechte gebraucht (sudo ist nicht installiert; als root ausführen)." \
        "--system needs administrator rights (sudo is not installed; run as root)."
  fi
}

sha256_of() {
  if have sha256sum; then sha256sum "$1" | cut -d' ' -f1
  elif have shasum; then shasum -a 256 "$1" | cut -d' ' -f1
  else printf ''; fi
}

# lines of SHA256SUMS: "<hash>  <file>" or "<hash> *<file>"
sums_names() { awk '{ f = $2; sub(/^\*/, "", f); print f }' "$TMP/SHA256SUMS"; }

pick() { # $1 = extension (regex), prints the file name (empty if there is none)
  sums_names | grep -E "^patchtable-[0-9][0-9A-Za-z.+_-]*-linux-${ARCH}\\.$1\$" | head -n 1 || true
}

# ------------------------------------------------------------------ Voraussetzungen
detect_arch() {
  raw="${PT_ARCH:-$(uname -m)}"
  case "$raw" in
    x86_64|amd64) ARCH=x86_64 ;;
    aarch64|arm64) ARCH=aarch64 ;;
    *) die "Architektur $raw wird nicht unterstützt (nur x86_64 und aarch64; 32-Bit-Systeme gibt es nicht)." \
           "Architecture $raw is not supported (x86_64 and aarch64 only; there are no 32-bit builds)." ;;
  esac
}

detect_family() {
  FAMILY=""; OS_NAME="?"
  if [ -r "$OS_RELEASE" ]; then
    # shellcheck disable=SC1090
    ids=$( . "$OS_RELEASE" >/dev/null 2>&1; printf ' %s %s ' "${ID:-}" "${ID_LIKE:-}" ) || ids=""
    # shellcheck disable=SC1090
    OS_NAME=$( . "$OS_RELEASE" >/dev/null 2>&1; printf '%s' "${PRETTY_NAME:-${NAME:-?}}" ) || OS_NAME="?"
    case "$ids" in
      *" arch "*|*" archlinux "*|*" manjaro "*|*" endeavouros "*|*" cachyos "*) FAMILY=pacman ;;
      *" debian "*|*" ubuntu "*) FAMILY=apt ;;
      *" fedora "*|*" rhel "*|*" centos "*) FAMILY=dnf ;;
      *" suse "*|*" opensuse "*|*" sles "*) FAMILY=zypper ;;
      *" alpine "*) FAMILY=apk ;;
    esac
  fi
  if [ "$FAMILY" = apk ]; then
    die "Alpine (musl) wird nicht unterstützt; Patchtable braucht glibc 2.35 oder neuer." \
        "Alpine (musl) is not supported; Patchtable needs glibc 2.35 or newer."
  fi
}

# ------------------------------------------------------------------ Entfernen
uninstall() {
  prefix="${PT_PREFIX:-$HOME/.local}"
  say "Entferne Patchtable aus $prefix …" "Removing Patchtable from $prefix …"
  if [ "$DRY" = 1 ]; then say "(Probelauf: nichts wird gelöscht)" "(dry run: nothing is deleted)"; else
    rm -f "$prefix/bin/patchtable" "$prefix/bin/patchtable.AppImage" \
          "$prefix/share/icons/hicolor/scalable/apps/patchtable.svg" \
          "$prefix/share/mime/packages/patchtable.xml" \
          "$prefix/share/applications/patchtable.desktop" \
          "$prefix/share/licenses/patchtable/LICENSE" "$prefix/share/licenses/patchtable/THIRD-PARTY-LICENSES.txt"
    rmdir "$prefix/share/licenses/patchtable" 2>/dev/null || true
    if have update-mime-database; then update-mime-database "$prefix/share/mime" 2>/dev/null || true; fi
    if have update-desktop-database; then update-desktop-database "$prefix/share/applications" 2>/dev/null || true; fi
  fi
  if [ "$SYSTEM" = 1 ]; then
    detect_family
    case "$FAMILY" in
      apt) if have dpkg && dpkg -s patchtable >/dev/null 2>&1; then
             if [ "$DRY" = 1 ]; then echo "apt-get remove -y patchtable"; else run_priv apt-get remove -y patchtable; fi
           fi ;;
      dnf) if have rpm && rpm -q patchtable >/dev/null 2>&1; then
             if [ "$DRY" = 1 ]; then echo "dnf remove -y patchtable"; else run_priv dnf remove -y patchtable; fi
           fi ;;
      zypper) if have rpm && rpm -q patchtable >/dev/null 2>&1; then
             if [ "$DRY" = 1 ]; then echo "zypper --non-interactive remove patchtable"; else run_priv zypper --non-interactive remove patchtable; fi
           fi ;;
      pacman) if have pacman && pacman -Q patchtable >/dev/null 2>&1; then
             if [ "$DRY" = 1 ]; then echo "pacman -R --noconfirm patchtable"; else run_priv pacman -R --noconfirm patchtable; fi
           fi ;;
    esac
    if [ -e /usr/local/bin/patchtable ]; then
      if [ "$DRY" = 1 ]; then echo "rm /usr/local/bin/patchtable (+ Menüeintrag, Symbol)"; else
        run_priv rm -f /usr/local/bin/patchtable /usr/local/share/applications/patchtable.desktop \
                       /usr/local/share/icons/hicolor/scalable/apps/patchtable.svg /usr/local/share/mime/packages/patchtable.xml
      fi
    fi
  fi
  say "Einstellungen und Tische bleiben erhalten (~/.config/Patchtable, ~/.local/share/Patchtable)." \
      "Settings and tables are kept (~/.config/Patchtable, ~/.local/share/Patchtable)."
}

# ------------------------------------------------------------------ Hauptablauf
main() {
  SYSTEM=0; FORMAT=""; WANT_VERSION=""; DEPS=0; DO_UNINSTALL=0; ASSUME_YES=0; DRY=0
  while [ $# -gt 0 ]; do
    case "$1" in
      --system) SYSTEM=1 ;;
      --user) SYSTEM=0 ;;
      --deb) FORMAT=deb ;;
      --rpm) FORMAT=rpm ;;
      --pacman|--arch) FORMAT='pkg\.tar\.zst' ;;
      --tar|--archive) FORMAT='tar\.gz' ;;
      --appimage) FORMAT=AppImage ;;
      --bin) FORMAT=bin ;;
      --version=*) WANT_VERSION="${1#--version=}" ;;
      --version) shift; [ $# -gt 0 ] || die "--version braucht eine Versionsnummer." "--version needs a version number."; WANT_VERSION="$1" ;;
      --install-deps) DEPS=1 ;;
      --uninstall) DO_UNINSTALL=1 ;;
      -y|--yes) ASSUME_YES=1 ;;
      --dry-run) DRY=1 ;;
      -h|--help) usage; exit 0 ;;
      *) die "Unbekannte Option: $1 (siehe --help)" "Unknown option: $1 (see --help)" ;;
    esac
    shift
  done
  WANT_VERSION="${WANT_VERSION#v}"

  [ "$(uname -s 2>/dev/null || echo Linux)" = Linux ] || die "Dieses Skript ist nur für Linux (macOS und Windows: siehe docs/INSTALL.de.md)." \
                                                              "This script is for Linux only (macOS and Windows: see docs/INSTALL.md)."

  if [ "$DO_UNINSTALL" = 1 ]; then uninstall; return 0; fi

  if [ "$(id -u)" = 0 ] && [ "$SYSTEM" = 0 ]; then
    warn "Du bist root: die Benutzer-Installation landet in $HOME/.local von root. Für alle Benutzer besser --system nehmen." \
         "You are root: the per-user install goes to root's $HOME/.local. For all users use --system instead."
  fi

  detect_arch
  detect_family
  TMP=$(mktemp -d 2>/dev/null || mktemp -d -t patchtable)
  trap cleanup EXIT INT TERM HUP
  chmod 755 "$TMP"

  say "System: $OS_NAME, $ARCH" "System: $OS_NAME, $ARCH"

  # ---- determine version and source
  BASE=""
  if [ -n "$WANT_VERSION" ]; then
    BASE="$DL_BASE/v$WANT_VERSION"
  else
    tag=""
    if fetch "$API_BASE/releases/latest" "$TMP/latest.json" 2>/dev/null; then
      tag=$(sed -n 's/.*"tag_name"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' "$TMP/latest.json" | head -n 1)
    fi
    if [ -n "$tag" ]; then
      BASE="$DL_BASE/$tag"
    else
      warn "Die GitHub-Schnittstelle antwortet nicht; nehme den Link "latest release"." \
           "The GitHub API does not answer; using the 'latest release' link."
      BASE="$LATEST_BASE"
    fi
  fi

  if ! fetch "$BASE/SHA256SUMS" "$TMP/SHA256SUMS" 2>/dev/null; then
    die "Die Prüfsummendatei SHA256SUMS ist im Release nicht zu finden ($BASE/SHA256SUMS). Gibt es dieses Release (schon) und ist es veröffentlicht?" \
        "The checksum file SHA256SUMS was not found in the release ($BASE/SHA256SUMS). Does this release exist and is it published?"
  fi

  # ---- choose format
  if [ -z "$FORMAT" ]; then
    if [ "$SYSTEM" = 1 ]; then
      case "$FAMILY" in
        apt) FORMAT=deb ;;
        dnf|zypper) FORMAT=rpm ;;
        pacman) FORMAT='pkg\.tar\.zst' ;;
        *) FORMAT='tar\.gz' ;;
      esac
    else
      FORMAT='tar\.gz'
    fi
  fi
  FILE=$(pick "$FORMAT")
  if [ -z "$FILE" ] && [ "$FORMAT" = 'pkg\.tar\.zst' ]; then
    warn "Es gibt für $ARCH kein Arch-Paket; nehme das Archiv." "There is no Arch package for $ARCH; using the archive."
    FORMAT='tar\.gz'; FILE=$(pick "$FORMAT")
  fi
  if [ -z "$FILE" ]; then
    avail=$(sums_names | grep -E "-linux-${ARCH}\\." | tr '\n' ' ' || true)
    die "Im Release gibt es keine passende Linux-Datei für $ARCH im gewünschten Format. Vorhanden: ${avail:-keine}" \
        "The release has no matching Linux file for $ARCH in the requested format. Available: ${avail:-none}"
  fi
  VERSION=${FILE#patchtable-}; VERSION=${VERSION%%-linux-*}

  say "Patchtable $VERSION: $FILE" "Patchtable $VERSION: $FILE"
  case "$FORMAT" in
    deb|rpm|'pkg\.tar\.zst') how=$(if [ "$L" = de ]; then echo "systemweit mit dem Paketmanager (sudo)"; else echo "system-wide with the package manager (sudo)"; fi) ;;
    'tar\.gz') if [ "$SYSTEM" = 1 ]; then how="/usr/local (sudo)"; else how="${PT_PREFIX:-$HOME/.local}"; fi ;;
    AppImage|bin) how="$HOME/.local/bin" ;;
  esac
  say "Ziel: $how" "Target: $how"

  if [ "$DRY" = 1 ]; then
    say "Probelauf: es wird nichts heruntergeladen oder installiert. Quelle: $BASE/$FILE" \
        "Dry run: nothing is downloaded or installed. Source: $BASE/$FILE"
    return 0
  fi

  if [ "$ASSUME_YES" = 0 ] && ( : </dev/tty ) 2>/dev/null; then
    if [ "$L" = de ]; then printf 'Fortfahren? [J/n] ' > /dev/tty; else printf 'Continue? [Y/n] ' > /dev/tty; fi
    answer=""; read -r answer < /dev/tty || answer=""
    case "$answer" in n|N|nein|Nein|no|No) die "Abgebrochen." "Cancelled." ;; esac
  fi

  # ---- download and verify
  say "Lade $FILE herunter …" "Downloading $FILE …"
  fetch "$BASE/$FILE" "$TMP/$FILE" || die "Download fehlgeschlagen: $BASE/$FILE" "Download failed: $BASE/$FILE"
  if [ "${PT_SKIP_VERIFY:-0}" = 1 ]; then
    warn "Prüfsumme wird NICHT geprüft (PT_SKIP_VERIFY=1)." "Checksum is NOT verified (PT_SKIP_VERIFY=1)."
  else
    expected=$(awk -v f="$FILE" '{ n = $2; sub(/^\*/, "", n); if (n == f) print $1 }' "$TMP/SHA256SUMS" | head -n 1)
    actual=$(sha256_of "$TMP/$FILE")
    [ -n "$expected" ] || die "$FILE steht nicht in SHA256SUMS." "$FILE is not listed in SHA256SUMS."
    [ -n "$actual" ] || die "Weder sha256sum noch shasum gefunden; Prüfsumme kann nicht geprüft werden." "Neither sha256sum nor shasum found; cannot verify the checksum."
    if [ "$(printf '%s' "$expected" | tr 'A-F' 'a-f')" != "$(printf '%s' "$actual" | tr 'A-F' 'a-f')" ]; then
      die "Prüfsumme stimmt nicht (erwartet $expected, erhalten $actual). Datei wird nicht installiert." \
          "Checksum mismatch (expected $expected, got $actual). Not installing."
    fi
    say "Prüfsumme (SHA-256) stimmt." "Checksum (SHA-256) matches."
  fi

  # ---- Installieren
  case "$FORMAT" in
    deb)
      if have apt-get; then run_priv apt-get install -y "$TMP/$FILE"
      elif have dpkg; then
        warn "apt-get fehlt; dpkg löst Abhängigkeiten nicht auf." "apt-get is missing; dpkg does not resolve dependencies."
        run_priv dpkg -i "$TMP/$FILE"
      else die "Weder apt-get noch dpkg gefunden." "Neither apt-get nor dpkg found."; fi ;;
    rpm)
      if have dnf; then run_priv dnf install -y "$TMP/$FILE"
      elif have zypper; then run_priv zypper --non-interactive install --allow-unsigned-rpm "$TMP/$FILE"
      elif have rpm; then run_priv rpm -U "$TMP/$FILE"
      else die "Weder dnf, zypper noch rpm gefunden." "None of dnf, zypper or rpm found."; fi ;;
    'pkg\.tar\.zst')
      have pacman || die "pacman nicht gefunden." "pacman not found."
      run_priv pacman -U --noconfirm "$TMP/$FILE" ;;
    AppImage)
      mkdir -p "$HOME/.local/bin"
      cp "$TMP/$FILE" "$HOME/.local/bin/patchtable.AppImage"; chmod 755 "$HOME/.local/bin/patchtable.AppImage"
      say "AppImage liegt unter $HOME/.local/bin/patchtable.AppImage (ohne Menüeintrag; es aktualisiert sich nicht selbst)." \
          "AppImage is at $HOME/.local/bin/patchtable.AppImage (no menu entry; it does not update itself)." ;;
    bin)
      mkdir -p "$HOME/.local/bin"
      cp "$TMP/$FILE" "$HOME/.local/bin/patchtable"; chmod 755 "$HOME/.local/bin/patchtable"
      say "Programm liegt unter $HOME/.local/bin/patchtable (ohne Menüeintrag; es kann sich selbst aktualisieren)." \
          "Program is at $HOME/.local/bin/patchtable (no menu entry; it can update itself)." ;;
    'tar\.gz')
      have tar || die "tar nicht gefunden." "tar not found."
      have bash || die "Das Installationsskript im Archiv braucht bash." "The installer inside the archive needs bash."
      mkdir -p "$TMP/x"
      tar xzf "$TMP/$FILE" -C "$TMP/x"
      dir=$(find "$TMP/x" -maxdepth 2 -name install.sh -print | head -n 1)
      [ -n "$dir" ] || die "Im Archiv fehlt install.sh." "install.sh is missing in the archive."
      dir=$(dirname "$dir")
      if [ "$SYSTEM" = 1 ]; then
        run_priv env PREFIX=/usr/local bash "$dir/install.sh"
        if [ "$DEPS" = 1 ]; then run_priv env PREFIX=/usr/local bash "$dir/install.sh" --install-deps; fi
      else
        PREFIX="${PT_PREFIX:-$HOME/.local}" bash "$dir/install.sh" </dev/null
        if [ "$DEPS" = 1 ]; then PREFIX="${PT_PREFIX:-$HOME/.local}" bash "$dir/install.sh" --install-deps; fi
      fi ;;
  esac

  say "Fertig. Patchtable $VERSION ist installiert." "Done. Patchtable $VERSION is installed."
  if [ "$FORMAT" = 'tar\.gz' ] && [ "$DEPS" = 0 ]; then
    say "Fehlen Systembibliotheken, nennt die Ausgabe oben die Pakete; mit --install-deps richtet das Skript sie ein." \
        "If system libraries are missing, the output above names the packages; --install-deps installs them."
  fi
}

# The whole file is read first, then executed (important with `wget … | sh`: an aborted download executes nothing half-finished).
main "$@"
