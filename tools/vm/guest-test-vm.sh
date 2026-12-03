#!/usr/bin/env bash
# Patchtable: set up a TEST VM (Debian, Ubuntu, Arch, Fedora, openSUSE) – run once in the guest, as a normal user:
#   bash /mnt/hgfs/austausch/guest-test-vm.sh
# Installs the VMware tools, mounts the shared folders and creates helper commands:
#   pt-install       installs the package matching the distribution from austausch/dist (.deb, .rpm or Arch package) and checks the libraries
#   pt-install-tar   unpacks the tar.gz and runs install.sh --install-deps (the way for all other distributions)
#   pt-remove        removes Patchtable again (package and tar installation)
set -euo pipefail
[ "$(id -u)" != 0 ] || { echo "Bitte als normaler Benutzer starten, nicht als root/sudo." >&2; exit 1; }
. /etc/os-release
ids=" ${ID:-} ${ID_LIKE:-} "
case "$ids" in
  *" arch "*) pm=pacman ;;
  *" debian "*|*" ubuntu "*) pm=apt ;;
  *" fedora "*|*" rhel "*) pm=dnf ;;
  *" suse "*|*" opensuse "*) pm=zypper ;;
  *) echo "Unbekannte Distribution: $PRETTY_NAME" >&2; exit 1 ;;
esac
echo "== $PRETTY_NAME (Paketmanager: $pm)"

echo "== VMware-Werkzeuge und Datei-Portal installieren"
case "$pm" in
  apt) sudo apt-get update; sudo DEBIAN_FRONTEND=noninteractive apt-get install -y open-vm-tools open-vm-tools-desktop fuse3 xdg-desktop-portal-gtk ;;
  pacman) sudo pacman -Syu --noconfirm --needed open-vm-tools gtkmm3 fuse3 xdg-desktop-portal-gtk
          sudo systemctl enable --now vmtoolsd vmware-vmblock-fuse ;;
  dnf) sudo dnf install -y open-vm-tools open-vm-tools-desktop fuse3 xdg-desktop-portal-gtk; sudo systemctl enable --now vmtoolsd ;;
  zypper) sudo zypper --non-interactive install open-vm-tools open-vm-tools-desktop fuse3 xdg-desktop-portal-gtk; sudo systemctl enable --now vmtoolsd ;;
esac

echo "== Gemeinsame Ordner einbinden (/mnt/hgfs)"
sudo mkdir -p /mnt/hgfs
if ! grep -q 'fuse.vmhgfs-fuse' /etc/fstab; then
  echo ".host:/ /mnt/hgfs fuse.vmhgfs-fuse defaults,allow_other,uid=$(id -u),gid=$(id -g),_netdev,nofail 0 0" | sudo tee -a /etc/fstab >/dev/null
fi
mountpoint -q /mnt/hgfs || sudo mount /mnt/hgfs || sudo vmhgfs-fuse .host:/ /mnt/hgfs -o allow_other,uid="$(id -u)",gid="$(id -g)" || echo "Warnung: Gemeinsame Ordner nicht eingebunden (VM neu starten und das Skript wiederholen)." >&2
ls /mnt/hgfs 2>/dev/null || true

echo "== Hilfsbefehle anlegen"
sudo tee /usr/local/bin/pt-install >/dev/null <<'PTI'
#!/usr/bin/env bash
set -euo pipefail
. /etc/os-release
ids=" ${ID:-} ${ID_LIKE:-} "
dist=/mnt/hgfs/austausch/dist
newest() { ls -t "$dist"/$1 2>/dev/null | head -n1; }
case "$ids" in
  *" arch "*)  f="$(newest 'patchtable-*-linux-x86_64.pkg.tar.zst')"; cmd=(sudo pacman -U --noconfirm) ;;
  *" debian "*|*" ubuntu "*) f="$(newest 'patchtable-*-linux-x86_64.deb')"; cmd=(sudo apt-get install -y) ;;
  *" fedora "*|*" rhel "*)   f="$(newest 'patchtable-*-linux-x86_64.rpm')"; cmd=(sudo dnf install -y) ;;
  *" suse "*|*" opensuse "*) f="$(newest 'patchtable-*-linux-x86_64.rpm')"; cmd=(sudo zypper --non-interactive --no-gpg-checks install --allow-unsigned-rpm) ;;
  *) echo "Unbekannte Distribution" >&2; exit 1 ;;
esac
[ -n "$f" ] || { echo "Kein passendes Paket in $dist (zuerst in der Build-VM: pt-build)" >&2; exit 1; }
echo "Installiere $f"
# apt needs a path with a slash; copy to the local /tmp so the package manager does not work on the shared folder
tmp="$(mktemp -d)"; cp "$f" "$tmp/"; "${cmd[@]}" "$tmp/$(basename "$f")"; rm -rf "$tmp"
echo "--- Bibliotheken prüfen"
t="$(mktemp -d)"; tar xzf "$(newest 'patchtable-*-linux-x86_64.tar.gz')" -C "$t"
chk=("$t"/patchtable-*/install.sh); "${chk[0]}" --check; rm -rf "$t"
echo "Start:  patchtable   (Konsole) oder über das Anwendungsmenü"
PTI
sudo tee /usr/local/bin/pt-install-tar >/dev/null <<'PTT'
#!/usr/bin/env bash
set -euo pipefail
dist=/mnt/hgfs/austausch/dist
f="$(ls -t "$dist"/patchtable-*-linux-x86_64.tar.gz 2>/dev/null | head -n1)"
[ -n "$f" ] || { echo "Keine tar.gz in $dist (zuerst in der Build-VM: pt-build)" >&2; exit 1; }
d="$HOME/pt-tar-test"; rm -rf "$d"; mkdir -p "$d"; tar xzf "$f" -C "$d"
cd "$d"/patchtable-*/
./install.sh --install-deps
./install.sh
echo "Start:  ~/.local/bin/patchtable"
PTT
sudo tee /usr/local/bin/pt-remove >/dev/null <<'PTR'
#!/usr/bin/env bash
set -euo pipefail
. /etc/os-release
ids=" ${ID:-} ${ID_LIKE:-} "
case "$ids" in
  *" arch "*) sudo pacman -Rns --noconfirm patchtable || true ;;
  *" debian "*|*" ubuntu "*) sudo apt-get remove -y patchtable || true ;;
  *" fedora "*|*" rhel "*) sudo dnf remove -y patchtable || true ;;
  *" suse "*|*" opensuse "*) sudo zypper --non-interactive remove patchtable || true ;;
esac
d="$(ls -d "$HOME"/pt-tar-test/patchtable-*/ 2>/dev/null | head -n1 || true)"
if [ -n "$d" ]; then "$d/install.sh" --uninstall; fi
rm -rf "$HOME/pt-tar-test"
echo "Entfernt (Einstellungen unter ~/.config/Patchtable bleiben)."
PTR
sudo chmod +x /usr/local/bin/pt-install /usr/local/bin/pt-install-tar /usr/local/bin/pt-remove

cat <<'MSG'

== Fertig. Noch zu tun:
  1. VM einmal neu starten (VMware-Werkzeuge: Zwischenablage, Fenstergröße, gemeinsame Ordner).
  2. Snapshot anlegen (VM > Snapshot > Take Snapshot), damit du jederzeit sauber von vorn testen kannst.
  3. Paket aus der Build-VM installieren:   pt-install        (Paketmanager der Distribution)
     oder das Archiv testen:                pt-install-tar    (install.sh --install-deps)
     Danach: patchtable starten, in der X11- und in der Wayland-Sitzung (Anmeldebildschirm: Zahnrad) ausprobieren.
MSG
