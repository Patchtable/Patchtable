# Patchtable installieren

Diese Anleitung gilt für **Patchtable 0.1.2 (Beta)** auf Windows, macOS, Linux und Android. English: [INSTALL.md](INSTALL.md).

Die fertigen Programme liegen bei den **[GitHub-Releases](https://github.com/Patchtable/Patchtable/releases/latest)** und auf der Download-Seite von [patchtable.net](https://patchtable.net). Wer selbst bauen möchte, findet alles in [BUILD.md](../BUILD.md) (englisch).

- [Systemvoraussetzungen](#systemvoraussetzungen)
- [Welche Datei passt zu mir?](#welche-datei-passt-zu-mir)
- [Windows](#windows)
- [macOS](#macos)
- [Linux](#linux)
- [Android](#android)
- [Prüfsumme kontrollieren](#prüfsumme-kontrollieren)
- [Aktualisieren](#aktualisieren)
- [Deinstallieren](#deinstallieren)
- [Wo liegen meine Daten?](#wo-liegen-meine-daten)
- [Wenn etwas nicht klappt](#wenn-etwas-nicht-klappt)

## Systemvoraussetzungen

| | Software | Hardware |
|---|---|---|
| **Windows** | Windows 10 oder 11, 64 Bit (x86_64; eine ARM64-Datei gibt es auch). Grafiktreiber mit OpenGL (die normalen Treiber von Intel, AMD und NVIDIA genügen). | Mehrkernprozessor (2 Kerne oder mehr), 4 GB Arbeitsspeicher empfohlen, beliebiges Audiogerät, Bildschirm ab 1280 × 800 empfohlen (das Fenster lässt sich bis 760 × 480 verkleinern). |
| **macOS** | Intel ab macOS 10.13 (High Sierra) oder Apple Silicon ab macOS 11; ein universelles Programm für beide. | wie oben; Audio über CoreAudio, MIDI über CoreMIDI. |
| **Linux** | x86_64 oder aarch64 mit **glibc 2.35 oder neuer** (Debian 12/13, Ubuntu 22.04/24.04, Fedora, openSUSE, Arch und Abkömmlinge), ALSA (`libasound.so.2`), OpenGL über libEGL/libGL, eine X11- oder Wayland-Sitzung, `xdg-desktop-portal` für die Dateidialoge. Nicht unterstützt: musl (Alpine) und 32-Bit-Systeme. | wie oben; PipeWire, PulseAudio und JACK werden über die ALSA-Schnittstelle genutzt. |
| **Android** | Android 8.0 (API 26) oder neuer, OpenGL ES 3.0. Die Oberfläche ist für Tablets ausgelegt (kürzeste Seite ab 600 dp) und läuft auch auf Chromebooks. | Tablet oder Chromebook mit Audioausgang; 64-Bit-ARM, 32-Bit-ARM, x86_64 und x86 sind in der APK enthalten. |

Weitere Hinweise: Ein festes Mindest-Prozessormodell wurde nicht gemessen; die Angaben oben sind Empfehlungen. Samples und Plugins brauchen zusätzlich Arbeitsspeicher. Das Programm ist eine einzelne Datei; Tische, Bank und Samples liegen im Benutzerordner. **VST3-Plugins** laufen auf Windows, Linux und macOS, nicht auf Android. **Internet** ist zum Spielen nicht nötig; nur die Versionsprüfung (GitHub) nutzt das Netz.

## Welche Datei passt zu mir?

Alle Dateien heißen `patchtable-<Version>-<System>-<Architektur>.<Endung>`, zum Beispiel `patchtable-0.1.2-windows-x86_64.exe`.

| System | Datei | Hinweis |
|---|---|---|
| Windows | `…-windows-x86_64.exe` oder `….zip` | Die `.exe` ist das ganze Programm (ohne Installer). Die `.zip` enthält `patchtable.exe` und die Lizenz. Für Windows on ARM: `…-windows-aarch64.exe`. |
| macOS | `…-macos-universal.dmg` oder `….zip` | `Patchtable.app` für Intel und Apple Silicon. |
| Linux | `.deb`, `.rpm`, `.pkg.tar.zst`, `.tar.gz`, `.AppImage`, `.flatpak`, `.bin` | siehe [Linux](#linux). `uname -m` zeigt deine Architektur (`x86_64` oder `aarch64`). |
| Android | `…-android-universal.apk` | Eine APK für alle Geräte. |
| alle | `SHA256SUMS` | Prüfsummen zum Kontrollieren der Downloads. |

## Windows

1. Lade `patchtable-0.1.2-windows-x86_64.exe` (oder die `.zip`) von der Download-Seite.
2. Lege die Datei in einen Ordner, in dem sie bleiben darf, zum Beispiel `C:\Programme\Patchtable` oder `C:\Users\<Name>\Patchtable`. Bei der `.zip`: Rechtsklick → *Alle extrahieren …*.
3. Starte `patchtable.exe` per Doppelklick. Optional: Rechtsklick → *An Start anheften* oder eine Verknüpfung auf den Desktop legen.
4. **SmartScreen:** Beim ersten Start kann Windows „Der Computer wurde durch Windows geschützt“ melden, weil die Datei neu und selten heruntergeladen ist. Klicke auf *Weitere Informationen* → *Trotzdem ausführen*. Wer vorher prüfen möchte, vergleicht die Prüfsumme (siehe unten).
5. **`.ptbl`-Dateien mit Patchtable öffnen:** in Patchtable unter *Einstellungen* auf „Mit dem System verknüpfen“ klicken. Das ist freiwillig und lässt sich rückgängig machen. Von Hand geht es mit der Vorlage `docs/packaging/patchtable.reg` (Pfad zur `patchtable.exe` vorher eintragen).
6. **Ton:** Patchtable nutzt WASAPI; wähle das Gerät unter *Einstellungen → Audio*.

## macOS

1. Lade `patchtable-0.1.2-macos-universal.dmg`.
2. Öffne die `.dmg` per Doppelklick und ziehe **Patchtable** in den Ordner *Programme*.
3. **Erster Start:** Das Programm ist nicht von Apple notarisiert, deshalb blockiert macOS den ersten Start („kann nicht geöffnet werden“). So gibst du es frei:
   - **macOS 14 und älter:** Rechtsklick (oder Ctrl+Klick) auf *Patchtable* → *Öffnen* → im Dialog nochmals *Öffnen*. Das genügt einmal.
   - **macOS 15 und neuer:** *Patchtable* einmal öffnen (es wird abgelehnt), dann *Systemeinstellungen → Datenschutz & Sicherheit* → ganz unten bei der Meldung zu Patchtable auf *Trotzdem öffnen*.
   - **Alternativ im Terminal** (jede Version):
     ```
     xattr -dr com.apple.quarantine /Applications/Patchtable.app
     ```
4. **Ordnerzugriff:** Greift Patchtable zum ersten Mal auf Ordner wie *Dokumente* zu (Tische, Samples), fragt macOS nach.
5. **`.ptbl`-Dateien öffnen:** Rechtsklick auf eine `.ptbl`-Datei → *Informationen* → *Öffnen mit* → Patchtable → *Alle ändern …*.

## Linux

### Der schnelle Weg: ein Befehl

Das Skript [`install.sh`](../install.sh) erkennt deine Architektur und Distribution, holt die richtige Datei aus dem **neuesten GitHub-Release**, prüft die SHA-256-Prüfsumme und installiert sie.

```
wget -qO- https://raw.githubusercontent.com/Patchtable/Patchtable/main/install.sh | sh
```

oder mit curl:

```
curl -fsSL https://raw.githubusercontent.com/Patchtable/Patchtable/main/install.sh | sh
```

Ohne Optionen wird **für den eigenen Benutzer** nach `~/.local` installiert (ohne Administratorrechte): Programm, Symbol, Menüeintrag und Zuordnung für `.ptbl`. Danach prüft das Skript, ob die Systembibliotheken vorhanden sind, und nennt fehlende Pakete samt Befehl.

Optionen (hinter `sh -s --`):

```
curl -fsSL https://raw.githubusercontent.com/Patchtable/Patchtable/main/install.sh | sh -s -- --system
```

| Option | Wirkung |
|---|---|
| `--system` | systemweit mit dem Paket der Distribution (`.deb` auf Debian/Ubuntu/Mint, `.rpm` auf Fedora/openSUSE, Paket auf Arch/Manjaro); fragt per `sudo`. Ohne passendes Paket: Archiv nach `/usr/local`. |
| `--deb`, `--rpm`, `--pacman`, `--tar`, `--appimage`, `--bin` | genau dieses Format nehmen. `--appimage` und `--bin` legen die Datei nach `~/.local/bin`. |
| `--version 0.1.2` | eine bestimmte Version statt der neuesten |
| `--install-deps` | fehlende Systembibliotheken über den Paketmanager nachinstallieren |
| `--uninstall` | Patchtable wieder entfernen (mit `--system` auch das Systempaket) |
| `--dry-run` | nur anzeigen, was passieren würde |
| `-y`, `--yes` | keine Rückfrage |

Das Skript bricht ab, wenn die Prüfsumme nicht stimmt, und installiert dann nichts. Wer ein Skript vor dem Ausführen lesen möchte (empfehlenswert), lädt es erst herunter: `wget https://raw.githubusercontent.com/Patchtable/Patchtable/main/install.sh`, liest es und startet es mit `sh install.sh`.

Danach: Patchtable im Anwendungsmenü suchen oder `patchtable` im Terminal eingeben (liegt `~/.local/bin` nicht im `PATH`, einmal `export PATH="$HOME/.local/bin:$PATH"` in die `~/.profile` schreiben und neu anmelden).

### Von Hand: die passende Datei

| Distribution | Datei | Installieren |
|---|---|---|
| Debian, Ubuntu, Linux Mint, Pop!_OS … | `patchtable-0.1.2-linux-x86_64.deb` | `sudo apt install ./patchtable-0.1.2-linux-x86_64.deb` |
| Fedora, RHEL, Rocky, Alma, Nobara | `patchtable-0.1.2-linux-x86_64.rpm` | `sudo dnf install ./patchtable-0.1.2-linux-x86_64.rpm` |
| openSUSE | `patchtable-0.1.2-linux-x86_64.rpm` | `sudo zypper install --allow-unsigned-rpm ./patchtable-0.1.2-linux-x86_64.rpm` |
| Arch, Manjaro, EndeavourOS, CachyOS | `patchtable-0.1.2-linux-x86_64.pkg.tar.zst` | `sudo pacman -U patchtable-0.1.2-linux-x86_64.pkg.tar.zst` |
| jede andere Distribution | `patchtable-0.1.2-linux-x86_64.tar.gz` | `tar xzf patchtable-0.1.2-linux-x86_64.tar.gz && cd patchtable-0.1.2-linux-x86_64 && ./install.sh` |
| ohne Installation | `patchtable-0.1.2-linux-x86_64.AppImage` | `chmod +x patchtable-0.1.2-linux-x86_64.AppImage && ./patchtable-0.1.2-linux-x86_64.AppImage` |
| Flatpak (auch ChromeOS) | `patchtable-0.1.2-linux-x86_64.flatpak` | `flatpak install --user ./patchtable-0.1.2-linux-x86_64.flatpak`, starten mit `flatpak run net.patchtable.Patchtable` |
| nur das Programm | `patchtable-0.1.2-linux-x86_64.bin` | `chmod +x patchtable-0.1.2-linux-x86_64.bin && ./patchtable-0.1.2-linux-x86_64.bin` |

Auf ARM-Rechnern (Raspberry Pi 4/5 mit 64-Bit-System, ARM-Notebooks) steht statt `x86_64` das Wort `aarch64` im Dateinamen; das Arch-Paket gibt es nur für x86_64.

Das Archiv bringt sein eigenes `install.sh` mit (`--check` prüft nur, `--install-deps` installiert fehlende Bibliotheken, `--uninstall` entfernt, `PREFIX=/usr/local sudo -E ./install.sh` installiert systemweit). Ausführlich, auch zu Bibliotheken je Distribution, AppImage ohne FUSE und Flatpak-Rechten: [LINUX.md](LINUX.md) (englisch).

### Benötigte Systembibliotheken

Auf einem normalen Desktop ist alles schon da. Fest gebunden sind nur die C-Bibliothek und ALSA (`libasound.so.2`); Grafik (EGL/GL), Tastatur (xkbcommon) und Fenstersystem (X11 oder Wayland) werden beim Start geladen. Die `.deb`-, `.rpm`- und Arch-Pakete ziehen die Bibliotheken selbst nach; beim Archiv hilft `./install.sh --install-deps`.

## Android

1. Lade `patchtable-0.1.2-android-universal.apk` auf das Tablet (oder lade sie am Rechner herunter und kopiere sie hinüber).
2. Öffne die Datei im Dateimanager oder im Browser-Download. Android fragt nach der Erlaubnis, **Apps aus dieser Quelle zu installieren** (je nach Version: *Einstellungen → Apps → Besondere App-Zugriffe → Unbekannte Apps installieren*). Erlaube es für den Browser bzw. Dateimanager, den du benutzt.
3. Tippe auf *Installieren*. Wenn „Google Play Protect“ vor einer unbekannten App warnt, ist das normal bei Apps außerhalb des Play Store; wähle *Trotzdem installieren*.
4. Starte *Patchtable* aus der App-Liste.

Per USB mit `adb` (Entwickleroptionen → USB-Debugging): `adb install -r patchtable-0.1.2-android-universal.apk`.

Die Oberfläche ist für Tablets gedacht (kürzeste Bildschirmseite ab 600 dp); auf Chromebooks läuft dieselbe APK. Ordner und Besonderheiten unter Android: [ANDROID.md](ANDROID.md) (englisch). Die Android-Fassung hat keine VST3-Plugins.

## Prüfsumme kontrollieren

Zu jedem Release gehört die Datei `SHA256SUMS`. So vergleichst du einen Download:

- **Linux, macOS:** `sha256sum -c SHA256SUMS --ignore-missing` (macOS: `shasum -a 256 -c SHA256SUMS --ignore-missing`), im Ordner mit der Datei.
- **Windows (PowerShell):** `Get-FileHash .\patchtable-0.1.2-windows-x86_64.exe -Algorithm SHA256`; der Wert muss mit der Zeile in `SHA256SUMS` übereinstimmen.

Die Pakete sind nicht von einer Zertifizierungsstelle signiert; die Prüfsumme zeigt, dass die Datei vollständig und unverändert ist. Das Linux-Skript `install.sh` prüft sie automatisch.

## Aktualisieren

- Patchtable prüft beim Start (abschaltbar), ob es eine neuere Version gibt, und zeigt einen Hinweis. Das Update stammt immer aus dem neuesten GitHub-Release des Projekts und wird nur mit gültiger Ed25519-Signatur akzeptiert.
- Die **Windows-`.exe`** und die Linux-**`.bin`** können sich nach einer Rückfrage selbst ersetzen, wenn ihr Ordner beschreibbar ist.
- **AppImage, Flatpak, Pakete, macOS und Android** aktualisierst du, indem du die neue Datei herunterlädst und wie oben installierst; Tische und Einstellungen bleiben erhalten. Unter Linux genügt es, den Einzeiler noch einmal auszuführen.

## Deinstallieren

| System | So geht es |
|---|---|
| Windows | `patchtable.exe` (und die Verknüpfungen) löschen. |
| macOS | `Patchtable.app` aus *Programme* in den Papierkorb ziehen. |
| Linux (Skript, Archiv) | `curl -fsSL https://raw.githubusercontent.com/Patchtable/Patchtable/main/install.sh \| sh -s -- --uninstall` oder im entpackten Archiv `./install.sh --uninstall` |
| Linux (Pakete) | `sudo apt remove patchtable` · `sudo dnf remove patchtable` · `sudo zypper remove patchtable` · `sudo pacman -R patchtable` · `flatpak uninstall net.patchtable.Patchtable` |
| Android | App lange antippen → *Deinstallieren* (oder *Einstellungen → Apps → Patchtable*). |

Einstellungen und Tische werden nicht mitgelöscht; die Ordner stehen im nächsten Abschnitt.

## Wo liegen meine Daten?

| Was | Ort |
|---|---|
| Einstellungen | Windows `%APPDATA%\Patchtable\` · macOS `~/Library/Application Support/Patchtable/` · Linux `~/.config/Patchtable/` |
| Bank, Wiederherstellung | Windows `%APPDATA%\Patchtable\` · macOS `~/Library/Application Support/Patchtable/` · Linux `~/.local/share/Patchtable/` |
| Tische, Samples, Exporte (einstellbar) | `Dokumente/Patchtable` mit den Unterordnern `Samples` und `Export` |

Die Umgebungsvariablen `PATCHTABLE_CONFIG_DIR` und `PATCHTABLE_DATA_DIR` verlegen die ersten beiden Ordner, zum Beispiel für eine tragbare Installation auf einem USB-Stick.

## Wenn etwas nicht klappt

- **Windows: „Der Computer wurde durch Windows geschützt“:** siehe Schritt 4 oben.
- **macOS: „kann nicht geöffnet werden“ oder „Entwickler nicht verifiziert“:** siehe Schritt 3 oben.
- **Linux: „error while loading shared libraries“ oder das Fenster öffnet sich nicht:** `./install.sh --check` (im Archiv) nennt fehlende Pakete; mit dem Einzeiler hilft `… | sh -s -- --install-deps`. Auf sehr schlanken Systemen fehlen oft `libasound2`, `libxkbcommon` oder die EGL/GL-Bibliotheken.
- **Linux, AppImage startet nicht:** FUSE 2 fehlt (Ubuntu 24.04: `sudo apt install libfuse2t64`) oder starte mit `--appimage-extract-and-run`.
- **Kein Ton:** *Einstellungen → Audio*: Gerät wählen, „Übernehmen und Audio neu starten“. Unter Linux Audio-Server prüfen (PipeWire/PulseAudio mit ALSA-Anbindung).
- **Fehler gefunden?** In Patchtable: *Hilfe → Fehler melden …* erzeugt einen Bericht zum Kopieren (ohne Tische, ohne Audio). Dann ein [GitHub-Issue](https://github.com/Patchtable/Patchtable/issues/new/choose) eröffnen.

Handbuch: [HILFE-DE.md](HILFE-DE.md) · Linux im Detail: [LINUX.md](LINUX.md) (englisch) · Android: [ANDROID.md](ANDROID.md) (englisch) · Selbst bauen: [BUILD.md](../BUILD.md) (englisch)
