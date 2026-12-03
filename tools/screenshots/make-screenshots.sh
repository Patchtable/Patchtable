#!/usr/bin/env bash
# Creates the screenshots for the README and documentation (docs/images/*.png) on a virtual screen.
#
#   tools/screenshots/make-screenshots.sh [Programmdatei] [Zielordner]
#
# Default: target/release/patchtable (or target/debug/patchtable) and docs/images.
# Needs: Linux, Xvfb, ImageMagick (`import`), Python 3 with `python-xlib`, Mesa software rendering (llvmpipe).
#   Debian/Ubuntu:  sudo apt install xvfb imagemagick python3-xlib libgl1-mesa-dri libegl1 libasound2 libxkbcommon-x11-0
# The mouse targets are laid out for a 1280 x 800 window with the German interface; if the layout changes,
# the coordinates below must be adjusted. Separate settings and data folders are used (nothing
# in your user folder is changed), and a silent ALSA device instead of the sound card.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
bin="${1:-}"
if [ -z "$bin" ]; then
  for c in "$root/target/release/patchtable" "$root/target/debug/patchtable"; do [ -x "$c" ] && bin="$c" && break; done
fi
[ -x "${bin:-/nonexistent}" ] || { echo "Programmdatei nicht gefunden (cargo build --release -p pt-app) oder als Argument angeben." >&2; exit 1; }
out="${2:-$root/docs/images}"
mkdir -p "$out"
disp=":${PT_SHOT_DISPLAY:-97}"
work="$(mktemp -d)"
X() { DISPLAY="$disp" python3 "$here/xdrive.py" "$@"; }
shot() { sleep "${2:-0.8}"; DISPLAY="$disp" import -window root "$out/$1.png"; echo "  $1.png"; }
cleanup() { pkill -P $$ >/dev/null 2>&1 || true; [ -n "${app_pid:-}" ] && kill "$app_pid" 2>/dev/null || true; [ -n "${xvfb_pid:-}" ] && kill "$xvfb_pid" 2>/dev/null || true; rm -rf "$work"; }
trap cleanup EXIT

mkdir -p "$work/home" "$work/cfg" "$work/data"
cat > "$work/asound.conf" <<'EOC'
pcm.!default { type plug; slave.pcm "nullsink" }
pcm.nullsink { type null }
ctl.!default { type hw card 0 }
EOC

Xvfb "$disp" -screen 0 1280x800x24 -ac +extension XTEST >/dev/null 2>&1 & xvfb_pid=$!
sleep 2
env HOME="$work/home" ALSA_CONFIG_PATH="$work/asound.conf" PATCHTABLE_CONFIG_DIR="$work/cfg" PATCHTABLE_DATA_DIR="$work/data" \
    PT_LANG="${PT_LANG:-de}" LIBGL_ALWAYS_SOFTWARE=1 XDG_SESSION_TYPE=x11 WAYLAND_DISPLAY= DISPLAY="$disp" "$bin" >"$work/app.log" 2>&1 & app_pid=$!
sleep 10
kill -0 "$app_pid" 2>/dev/null || { echo "Patchtable ist beim Start beendet worden:"; tail -20 "$work/app.log"; exit 1; }

echo "Bildschirmfotos nach $out:"
X focus >/dev/null
shot willkommen 1                       # Willkommensfenster
X click 440 575                         # Vorlage "Erster Beat"
sleep 1.5
X click 1182 783; X click 1145 747      # Ansicht: Experte
sleep 4.5                               # Hinweisfenster ausblenden lassen
X click 1020 232; sleep 1               # Vorlagen-Galerie
X move 1150 400
shot galerie 1
X scroll 640 450 -25; sleep 0.6
X click 328 476                         # "Eurorack-Werkstatt" laden
sleep 2.5
X click 860 330                         # clear the selection (empty table area)
X key space; sleep 1; X move 860 250; sleep 5
shot tisch 0.5                          # the whole table, playback running
X click 709 480; sleep 0.8; X move 860 250; sleep 1.5
shot inspektor 1                        # puck selected, inspector open
X key ctrl+comma; sleep 1.2             # settings (Edit menu, at the very bottom) via keyboard shortcut
X click 623 184; X move 640 790
shot einstellungen 1                    # Einstellungen, Seite Netzwerk
X click 789 120; sleep 0.5              # close
X key p; sleep 5; X move 640 790
shot buehne 1                           # stage (performance view)
X key Escape; sleep 0.5
echo "Fertig."
