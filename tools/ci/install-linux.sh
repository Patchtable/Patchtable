#!/usr/bin/env bash
# Install Patchtable on Linux (Debian, Ubuntu, Arch, Fedora, openSUSE, … – any distribution with glibc 2.35 or newer).
#
#   ./install.sh                  installs to ~/.local (no administrator rights): program, icon, menu entry,
#                                 *.ptbl file association; afterwards checks the system libraries
#   PREFIX=/usr/local sudo -E ./install.sh      systemweit
#   ./install.sh --check          only check whether all required system libraries are there (installs nothing)
#   ./install.sh --install-deps   install missing libraries through the distribution's package manager (asks via sudo)
#   ./install.sh --uninstall      Patchtable wieder entfernen (nutzt dasselbe PREFIX)
#
# The program only needs the C library (glibc) and ALSA as hard dependencies; it loads windowing, graphics and keyboard at start
# (X11 and/or Wayland, EGL/GL, xkbcommon). --check tells you which packages those are on your distribution.
set -eo pipefail   # deliberately without -u: empty arrays otherwise abort in older bash versions
here="$(cd "$(dirname "$0")" && pwd)"
prefix="${PREFIX:-$HOME/.local}"
mode=install
for a in "$@"; do
  case "$a" in
    --check) mode=check ;;
    --install-deps) mode=deps ;;
    --uninstall) mode=uninstall ;;
    -h|--help) sed -n '2,13p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
    *) echo "Unbekannte Option: $a (siehe --help)" >&2; exit 2 ;;
  esac
done

# ------------------------------------------------------------------ Distribution erkennen
family=""; distro_name="unbekannt"
if [ -r /etc/os-release ]; then
  # shellcheck disable=SC1091
  . /etc/os-release
  distro_name="${PRETTY_NAME:-${NAME:-unbekannt}}"
  ids=" ${ID:-} ${ID_LIKE:-} "
  case "$ids" in
    *" arch "*|*" archlinux "*|*" manjaro "*|*" endeavouros "*|*" cachyos "*) family=pacman ;;
    *" debian "*|*" ubuntu "*) family=apt ;;
    *" fedora "*|*" rhel "*|*" centos "*) family=dnf ;;
    *" suse "*|*" opensuse "*|*" sles "*) family=zypper ;;
    *" void "*) family=xbps ;;
    *" alpine "*) family=apk ;;
  esac
fi

# ------------------------------------------------------------------ prerequisites: the C library
glibc_ok() {
  if ldd --version 2>&1 | head -n1 | grep -qi musl; then
    echo "Fehler: Dieses System nutzt musl (z. B. Alpine). Patchtable braucht glibc 2.35 oder neuer." >&2; return 1
  fi
  local v; v="$(getconf GNU_LIBC_VERSION 2>/dev/null || true)"; v="${v#* }"   # "glibc 2.36" -> "2.36"
  if [ -n "$v" ] && [ "$(printf '%s\n' 2.35 "$v" | sort -V | head -n1)" != 2.35 ]; then
    echo "Fehler: glibc $v ist zu alt, Patchtable braucht 2.35 oder neuer (Debian 12, Ubuntu 22.04, Fedora 36, openSUSE Leap 15.6, Arch …)." >&2; return 1
  fi
  return 0
}

# ------------------------------------------------------------------ Bibliotheken
# Spalten: Bibliothek | Gruppe | apt | pacman | dnf | zypper | xbps
#   group core: always required · x11 / wayland: at least one of the two groups must be complete
LIBS=(
  "libasound.so.2|core|@alsa|alsa-lib|alsa-lib|libasound2|alsa-lib"
  "libEGL.so.1|core|libegl1|libglvnd|libglvnd-egl|libEGL1|libglvnd"
  "libGL.so.1|core|libgl1|libglvnd|libglvnd-glx|libGL1|libglvnd"
  "libxkbcommon.so.0|core|libxkbcommon0|libxkbcommon|libxkbcommon|libxkbcommon0|libxkbcommon"
  "libX11.so.6|x11|libx11-6|libx11|libX11|libX11-6|libX11"
  "libX11-xcb.so.1|x11|libx11-xcb1|libx11|libX11-xcb|libX11-xcb1|libX11"
  "libxcb.so.1|x11|libxcb1|libxcb|libxcb|libxcb1|libxcb"
  "libXcursor.so.1|x11|libxcursor1|libxcursor|libXcursor|libXcursor1|libXcursor"
  "libXi.so.6|x11|libxi6|libxi|libXi|libXi6|libXi"
  "libXrender.so.1|x11|libxrender1|libxrender|libXrender|libXrender1|libXrender"
  "libxkbcommon-x11.so.0|x11|libxkbcommon-x11-0|libxkbcommon-x11|libxkbcommon-x11|libxkbcommon-x11-0|libxkbcommon-x11"
  "libwayland-client.so.0|wayland|libwayland-client0|wayland|libwayland-client|libwayland-client0|wayland"
  "libwayland-egl.so.1|wayland|libwayland-egl1|wayland|libwayland-egl|libwayland-egl1|wayland"
)

LDCACHE=""
load_cache() {
  local l; l="$(command -v ldconfig 2>/dev/null || true)"
  [ -n "$l" ] || for l in /sbin/ldconfig /usr/sbin/ldconfig; do [ -x "$l" ] && break || l=""; done
  [ -n "$l" ] && LDCACHE="$("$l" -p 2>/dev/null || true)"
  return 0
}
have_lib() {
  local so="$1" d
  if [ -n "$LDCACHE" ] && grep -q "^[[:space:]]*$so " <<<"$LDCACHE"; then return 0; fi
  for d in /lib /lib64 /usr/lib /usr/lib64 /usr/lib/x86_64-linux-gnu /usr/lib/aarch64-linux-gnu /usr/lib/*-linux-gnu /run/opengl-driver/lib; do
    [ -e "$d/$so" ] && return 0
  done
  return 1
}

col() { # package name of the distribution for line $1
  local row="$1" idx
  case "$family" in apt) idx=3 ;; pacman) idx=4 ;; dnf) idx=5 ;; zypper) idx=6 ;; xbps) idx=7 ;; *) return 0 ;; esac
  local pkg; pkg="$(cut -d'|' -f"$idx" <<<"$row")"
  if [ "$pkg" = "@alsa" ]; then # Ubuntu 24.04 and Debian 13 call it libasound2t64
    if [ "$family" = apt ] && apt-cache show libasound2t64 >/dev/null 2>&1; then pkg=libasound2t64; else pkg=libasound2; fi
  fi
  printf '%s' "$pkg"
}

missing_core=(); missing_x11=(); missing_wl=(); pkgs_core=(); pkgs_x11=(); pkgs_wl=()
scan_libs() {
  load_cache
  missing_core=(); missing_x11=(); missing_wl=(); pkgs_core=(); pkgs_x11=(); pkgs_wl=()
  local row so grp pkg
  for row in "${LIBS[@]}"; do
    so="${row%%|*}"; grp="$(cut -d'|' -f2 <<<"$row")"
    have_lib "$so" && continue
    pkg="$(col "$row")"
    case "$grp" in
      core) missing_core+=("$so"); [ -n "$pkg" ] && pkgs_core+=("$pkg") ;;
      x11) missing_x11+=("$so"); [ -n "$pkg" ] && pkgs_x11+=("$pkg") ;;
      wayland) missing_wl+=("$so"); [ -n "$pkg" ] && pkgs_wl+=("$pkg") ;;
    esac
  done
  return 0
}

# packages to install: everything missing (the libraries are small; this way it works under X11 and Wayland)
wanted_pkgs() {
  printf '%s\n' "${pkgs_core[@]}" "${pkgs_x11[@]}" "${pkgs_wl[@]}" | sed '/^$/d' | sort -u | tr '\n' ' '
}

install_cmd() { # $1 = Paketliste
  case "$family" in
    apt) echo "sudo apt-get install -y $1" ;;
    pacman) echo "sudo pacman -S --needed $1" ;;
    dnf) echo "sudo dnf install -y $1" ;;
    zypper) echo "sudo zypper install -y $1" ;;
    xbps) echo "sudo xbps-install -S $1" ;;
  esac
}

report_libs() { # return 0 = everything there, 1 = something missing
  scan_libs
  local x11_ok=0 wl_ok=0
  [ "${#missing_x11[@]}" -eq 0 ] && x11_ok=1
  [ "${#missing_wl[@]}" -eq 0 ] && wl_ok=1
  if [ "${#missing_core[@]}" -eq 0 ] && { [ $x11_ok = 1 ] || [ $wl_ok = 1 ]; }; then
    local sess=""
    [ $x11_ok = 1 ] && sess="X11"
    [ $wl_ok = 1 ] && sess="${sess:+$sess und }Wayland"
    echo "Systembibliotheken: alles da ($distro_name, $sess)."
    return 0
  fi
  echo "Systembibliotheken fehlen auf $distro_name:"
  if [ "${#missing_core[@]}" -gt 0 ]; then echo "  immer nötig:   ${missing_core[*]}"; fi
  if [ $x11_ok = 0 ] && [ $wl_ok = 0 ]; then
    echo "  X11-Sitzung:   ${missing_x11[*]}"
    echo "  Wayland-Sitzung: ${missing_wl[*]}"
    echo "  (eine der beiden Gruppen muss vollständig sein; die Pakete beider Gruppen sind klein und werden zusammen installiert)"
  fi
  if [ "$family" = apk ]; then
    echo "Alpine nutzt musl; Patchtable läuft dort nicht."
  elif [ -n "$family" ]; then
    local p; p="$(wanted_pkgs)"
    echo "Installieren mit:  $(install_cmd "$p")"
    echo "oder:              ./install.sh --install-deps"
  else
    echo "Diese Distribution kenne ich nicht: bitte die Pakete suchen, die die genannten Dateien (.so) liefern."
  fi
  return 1
}

# ------------------------------------------------------------------ Aktionen
do_install() {
  install -Dm755 "$here/patchtable"          "$prefix/bin/patchtable"
  install -Dm644 "$here/patchtable.svg"      "$prefix/share/icons/hicolor/scalable/apps/patchtable.svg"
  install -Dm644 "$here/patchtable-mime.xml" "$prefix/share/mime/packages/patchtable.xml"
  install -Dm644 "$here/patchtable.desktop"  "$prefix/share/applications/patchtable.desktop"
  # licence texts (GPL-3.0-or-later and third-party components); they are also inside the program: Help → Licences …
  for f in LICENSE THIRD-PARTY-LICENSES.txt; do
    if [ -f "$here/$f" ]; then install -Dm644 "$here/$f" "$prefix/share/licenses/patchtable/$f"; fi
  done
  # full path in the menu entry, so that it also works when $prefix/bin is not in PATH
  sed -i "s|^Exec=.*|Exec=$prefix/bin/patchtable %U|; s|^TryExec=.*|TryExec=$prefix/bin/patchtable|" "$prefix/share/applications/patchtable.desktop"
  update-mime-database "$prefix/share/mime"            2>/dev/null || true
  update-desktop-database "$prefix/share/applications" 2>/dev/null || true
  gtk-update-icon-cache -q -t "$prefix/share/icons/hicolor" 2>/dev/null || true
  xdg-mime default patchtable.desktop application/x-patchtable 2>/dev/null || true
  echo "Patchtable ist nach $prefix installiert. Start: $prefix/bin/patchtable (oder über das Anwendungsmenü)."
  case ":$PATH:" in *":$prefix/bin:"*) ;; *) echo "Hinweis: $prefix/bin liegt nicht im PATH; über das Anwendungsmenü oder mit dem vollen Pfad starten." ;; esac
  echo "Hinweis: Für die Datei-Dialoge braucht das System xdg-desktop-portal mit einem Backend (-gtk oder -kde)."
}

do_uninstall() {
  rm -f "$prefix/bin/patchtable" "$prefix/share/icons/hicolor/scalable/apps/patchtable.svg" \
        "$prefix/share/mime/packages/patchtable.xml" "$prefix/share/applications/patchtable.desktop" \
        "$prefix/share/licenses/patchtable/LICENSE" "$prefix/share/licenses/patchtable/THIRD-PARTY-LICENSES.txt"
  rmdir "$prefix/share/licenses/patchtable" 2>/dev/null || true
  update-mime-database "$prefix/share/mime"            2>/dev/null || true
  update-desktop-database "$prefix/share/applications" 2>/dev/null || true
  gtk-update-icon-cache -q -t "$prefix/share/icons/hicolor" 2>/dev/null || true
  echo "Patchtable aus $prefix entfernt. Einstellungen und Tische bleiben (~/.config/Patchtable, ~/.local/share/Patchtable)."
}

do_deps() {
  [ -n "$family" ] || { echo "Distribution unbekannt: bitte von Hand installieren (./install.sh --check zeigt, was fehlt)." >&2; exit 1; }
  [ "$family" != apk ] || { echo "Alpine (musl) wird nicht unterstützt." >&2; exit 1; }
  scan_libs
  local p; p="$(wanted_pkgs)"
  if [ -z "${p// /}" ]; then echo "Es fehlt nichts."; return 0; fi
  local cmd; cmd="$(install_cmd "$p")"
  [ "$(id -u)" = 0 ] && cmd="${cmd#sudo }"
  [ "$family" = apt ] && [ "$(id -u)" = 0 ] && apt-get update >/dev/null 2>&1 || true
  echo "Führe aus: $cmd"
  eval "$cmd"
  report_libs || true
}

case "$mode" in
  check) glibc_ok || exit 1; report_libs ;;
  deps) glibc_ok || exit 1; do_deps ;;
  uninstall) do_uninstall ;;
  install) glibc_ok || exit 1; do_install; report_libs || echo "(Das Programm ist installiert, startet aber erst, wenn die Bibliotheken da sind.)" ;;
esac
