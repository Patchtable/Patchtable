# Patchtable (Rust) – Benutzerhandbuch

Dieses Handbuch beschreibt Patchtable Version 0.1.2 so, wie es im Programm vorhanden ist. Was noch fehlt, steht als **geplant** dabei (Zusammenfassung im letzten Kapitel). Die englische Fassung ist [HILFE-EN.md](HILFE-EN.md). Im Programm selbst öffnet `F1` (oder `H`, `?`) die Kurzhilfe, `Strg+K` die Befehlspalette.

Hinweis: Die Oberfläche wurde unter Linux (X11, virtueller Bildschirm, ohne Audiogerät) gestartet und per Bildschirmfoto geprüft; auf Windows und macOS lief sie noch nicht. Namen von Knöpfen und Menüpunkten sind dem Programmtext entnommen; Anordnung und Aussehen können im Detail abweichen.

## Inhalt

1. [Die Grundidee](#1-die-grundidee)
2. [Erste Schritte](#2-erste-schritte)
3. [Aufbau der Oberfläche](#3-aufbau-der-oberfläche)
4. [Den Tisch bedienen](#4-den-tisch-bedienen)
5. [Ansichtsstufen](#5-ansichtsstufen)
6. [Die Pucks](#6-die-pucks)
7. [Klangvarianten](#7-klangvarianten)
8. [Muster, Noten, Hüllkurve](#8-muster-noten-hüllkurve)
9. [Verkabelung](#9-verkabelung)
10. [Tonart, Skala, Akkordfolge, Groove](#10-tonart-skala-akkordfolge-groove)
11. [Szenen, Song, Bewegungen, Bank, Mixer, Bühne](#11-szenen-song-bewegungen-bank-mixer-bühne)
12. [Sampler und VST3-Puck](#12-sampler-und-vst3-puck)
13. [MIDI](#13-midi)
14. [Aufnehmen und Exportieren](#14-aufnehmen-und-exportieren)
15. [Menüs](#15-menüs)
16. [Einstellungen](#16-einstellungen)
17. [Speichern, Dateien, Wiederherstellung](#17-speichern-dateien-wiederherstellung)
18. [Lektionen, Rundgang, Abzeichen](#18-lektionen-rundgang-abzeichen)
19. [Offline](#19-offline)
20. [Tastenkürzel](#20-tastenkürzel)
21. [Probleme und Lösungen](#21-probleme-und-lösungen)
22. [Geplant (noch nicht vorhanden)](#22-geplant-noch-nicht-vorhanden)

---

## 1. Die Grundidee

Patchtable ist ein Klangtisch. Auf einem unendlichen, zoombaren Tisch liegen **Pucks** (runde Module). Es gibt vier Arten:

- **Quellen** erzeugen Klang (Kick, Bass, Pad, Sampler, VST-Instrument …),
- **Effekte** formen ihn (Filter, Delay, Hall, Verzerrung …),
- **Modulatoren** bewegen die Regler anderer Pucks (LFO, Hüllkurve, Zufall …),
- **Slaves** mischen mehrere Pucks vorab zusammen; der **Master** in der Mitte bestimmt Tempo, Gesamtlautstärke und Swing.

Die Pucks verbinden sich **von selbst**: Eine Quelle schickt ihr Signal zum nächsten Effekt in Reichweite (der gestrichelte Kreis um den ausgewählten Puck), sonst direkt zum Master. Effekte lassen sich verketten (Arp → Delay → Hall). Ein Modulator wirkt auf den nächstgelegenen Puck. Wer mehr Kontrolle will, legt Kabel selbst (Kapitel 9).

Jeder Puck hat drei Regler **a**, **b**, **c**: a am **Rand** (Hauptregler), b am **Außenring** (Zweitregler), c im Inspector (dritter Regler, oft die Klangvariante). Im Inspector stehen die Hauptregler a, b und – wo c stufenlos ist – c als Reihe von **Drehreglern** (ziehen, Mausrad oder Pfeiltasten; mit Finger ≥ 44 pt), der Pegel und weitere Einstellungen als Schieber. Bereiche haben klickbare Köpfe (Enter/Leertaste klappt auf und zu). Rhythmus-Pucks tragen außerdem einen **Step-Ring** aus Punkten, den man anklickt.

## 2. Erste Schritte

**Systemvoraussetzungen.** *Windows:* 10 oder 11, 64 Bit (x86_64; ARM64 vorhanden). *macOS:* Intel ab 10.13, Apple Silicon ab 11. *Linux:* x86_64 oder aarch64 mit glibc 2.35 oder neuer, ALSA, OpenGL (EGL/GL) und eine X11- oder Wayland-Sitzung. *Android:* 8.0 (API 26) oder neuer mit OpenGL ES 3.0, Oberfläche für Tablets (kürzeste Bildschirmseite ab 600 dp) und Chromebooks. Fenstergröße mindestens 760 × 480, empfohlen 1280 × 800 oder mehr; ein Audio-Ausgabegerät mit Systemtreiber genügt. Empfohlen: Mehrkernprozessor und 4 GB Arbeitsspeicher oder mehr (Grenzwerte gemessen sind sie nicht). Internet ist nicht nötig. Die Download-Seite führt die Voraussetzungen im Detail auf.

1. **Starten.** Beim ersten Start erscheint das Fenster „Willkommen bei Patchtable“. Wähle Sprache (Automatisch, Deutsch, English) und Ansicht (Einsteiger, Fortgeschritten, Experte). Dann:
   - **Leerer Tisch**,
   - **Idee (Zufallstisch)**: baut einen kleinen, stimmigen Tisch in der gewählten Tonart (Datei → „Idee: Zufallstisch“; ab Fortgeschritten auch „Idee mit Startwert …“: derselbe Startwert baut in derselben Tonart und Skala immer denselben Tisch),
   - **Rundgang starten**: sieben kurze Schritte,
   - **Lektionen**: geführtes Lernen (Kapitel 18),
   - **Vorlagen**: die ersten sechs Vorlagen deiner Ansichtsstufe als Knöpfe (z. B. Erster Beat) und **Alle Vorlagen …** für die Galerie (Kapitel 3),
   - **Zuletzt geöffnet**: bis zu fünf Dateien, ein Klick öffnet sie,
   Das Fenster erreichst du später über Hilfe → Willkommen; `Esc` schließt es.
2. **Ton prüfen.** Drücke die Leertaste. Klingt nichts, öffne Einstellungen (`Strg+,`) → Audio (Kapitel 16 und 21).
3. **Einen Beat bauen.**
   - Ziehe aus der Leiste unten einen **Kick** auf den Tisch (oder klicke ihn an; er landet an einem freien Platz).
   - Klicke den Kick auf dem Tisch an: rechts öffnet sich der Inspector. Klicke Punkte im Step-Ring (auf dem Puck oder im Inspector), um Schritte zu setzen; Ziehen über mehrere Punkte zeichnet ein Muster.
   - Lege eine **Hat** und eine **Snare** dazu. Mit „Würfeln“ (⚄) im Inspector entsteht ein zufälliges Muster.
   - Ziehe am **Rand** eines Pucks, um den Hauptregler zu drehen, am **Außenring** für den zweiten.
4. **Melodie.** Lege einen **Bass** und einen **Arp** auf den Tisch. Beide folgen Tonart und Skala (Werkzeugleiste oben). Schiebe einen **Delay** oder **Reverb** in ihre Nähe: Die Linie ändert sich, die Kabel folgen automatisch.
5. **Speichern.** `Strg+S` fragt beim ersten Mal nach Ort und Namen und schreibt eine `.ptbl`-Datei.

## 3. Aufbau der Oberfläche

```
+--------------------------------------------------------------------------+
| Menüleiste: Datei  Bearbeiten  Ansicht  Tisch  Hilfe                                 |
+--------------------------------------------------------------------------+
| Werkzeugleiste: Start/Pause, Anfang, Aufnahme | Tempo, Tap | Tonart, Skala,  |
|   Akkordfolge | Rückgängig, Wiederholen, Kabel, Bank, Mixer, Alles | Lautstärke  … |
+--------+-----------------------------------------------+-----------------+
| Bank   |                                               | Seitenleiste:   |
| (links,|                  T I S C H                    | Inspector,      |
| ab     |                                               | Mixer, Szenen,  |
| Fortg.)|                                               | Bewegung, MIDI, |
|        |                                               | Lektionen,      |
|        |                                               | Verlauf         |
+--------+-----------------------------------------------+-----------------+
| Puck-Leiste: Quellen | Klang | Raum | Modulation                          |
+--------------------------------------------------------------------------+
| Statusleiste: Audio, CPU, Latenz, Warnungen              Ansicht: Stufe  |
+--------------------------------------------------------------------------+
```

- **Menüleiste:** Kapitel 15. Rechts oben stehen ein Lade-Kreis (Hintergrundauftrag läuft), ein `?`-Knopf (Tastenkürzel) und der Name des Tisches.
- **Werkzeugleiste:** eine Zeile: ▶/▮▮ Start und Pause, |◀ zum Anfang, ● WAV-Aufnahme; Tempo (70–180 BPM) mit „Tap“; Tonart, Skala, Akkordfolge; Rückgängig und Wiederholen; „Kabel“ (Kabel-Modus), „Bank“, „Mixer“ (je nach Stufe), „Alles“ (alles zeigen), Seitenleiste ein/aus; Gesamtlautstärke mit zwei Pegelbalken. Wird das Fenster zu schmal, wandern Bereiche in das Menü **…** am Ende der Zeile (zuerst Rückgängig/Wiederholen, dann die Ansichts-Knöpfe, dann die Lautstärke) – die Leiste bricht nie um. Der **Lautstärkeregler** gilt für alle Tische und Szenen: Vorlagen, geladene Tische und Szenenwechsel ändern ihn nicht, und der Wert wird mit dem Programm gespeichert.
- **Statusleiste** ganz unten: gelbes ⚠ „Kein Audio-Gerät“ bei Audio-Fehlern (die Anzeige läuft ohne Ton weiter), CPU-Auslastung, Grundlatenz des Audio-Puffers („Latenz ≈ n ms“), Warnungen „Last zu hoch“ bzw. „Viele Pucks“, bei Mustern verschiedener Länge ein ⟳ mit der Zeit, nach der alle Muster gemeinsam von vorn beginnen; rechts die Auswahl der **Ansicht-Stufe**.
- **Tisch:** die Arbeitsfläche. Ist er leer, steht dort ein Hinweis.
- **Einklappen:** Seitenleiste und Puck-Leiste lassen sich über den Pfeil am Rand ein- und ausklappen (auf schmalen Fenstern unter etwa 1000 Punkten ist die Seitenleiste zunächst zu). Ist die Puck-Leiste breiter als das Fenster, blättern Mausrad, Wischen oder die Pfeile an den Rändern.
- **Aussehen:** Die Akzentfarbe folgt dem gewählten Puck; Hell/Dunkel stellt man unter Einstellungen → Aussehen ein. Auf Tablets sind alle Knöpfe mindestens 44 Punkte groß; „Weniger Bewegung“ schaltet die Animationen ab.
- **Puck-Leiste** unten mit vier Reitern: **Quellen**, **Klang** (Filter, Verzerrung, Dynamik, Slave), **Raum** (Echo, Hall, Chorus & Co.), **Modulation**. Gezeigt wird, was die Ansichtsstufe erlaubt. Pucks anklicken oder auf den Tisch ziehen.
- **Seitenleiste** rechts: Am Rand sitzt eine Symbolleiste (Tooltip = Name). Oben die Arbeitsbereiche – **Puck** (Inspector), **Mixer**, **Szenen** (mit Song), **Bewegung**, **MIDI** –, darunter **Lektionen** und **Verlauf** (Kapitel 5 zeigt, ab welcher Stufe); der Pfeil ganz unten klappt die Seitenleiste ein. Der Bereich **Puck** zeigt oben eine Kopfzeile mit Name und den Schnellaktionen (auf Tablets und niedrigen Fenstern scrollt sie mit, damit mehr Platz für die Regler bleibt – fest bleiben dann nur die Unterreiter) (Stumm, Bypass, Solo, Duplizieren, In die Bank) und darunter die Unterreiter **Klang** (Regler, Pegel, Hüllkurve, Sample/VST), **Rhythmus** (Step-Raster, Noten, Schritt-Eigenschaften), **Ausgang** (bei Modulatoren **Moduliert**) und **Mehr** (Eigenschaften); nur was für den Puck und die Stufe gilt, wird gezeigt. Ohne Auswahl zeigt er Tischname, Anzahl Pucks und die Vorlagen-Galerie, bei Mehrfachauswahl Duplizieren, Stumm, Löschen, In die Bank.
- **Bank** links (ab Fortgeschritten, Taste `B`): abgelegte Pucks-Gruppen.
- **Meldungen** erscheinen als farbige Hinweise unten rechts und verschwinden nach einigen Sekunden.
- **Vorlagen-Galerie** (Datei → Vorlage laden …): 25 Vorlagen und der *Leere Tisch*, nach Ansichtsstufe in drei Abschnitten, alle Karten gleich groß (die Beschreibung ist auf drei Zeilen gekürzt, der volle Text steht im Tooltip). Eine Vorlage ersetzt den aktuellen Tisch (ungespeicherte Änderungen werden vorher abgefragt). Die Stufe einer Vorlage ist die Ansicht, in der alles darin bedienbar ist – sie löst nie den Hinweis „Ansicht umstellen?“ aus.
  - **Einsteiger** (nur Einsteiger-Pucks, ohne Namen und Gruppen, mit den ursprünglichen Klangvarianten): *Erster Beat*, *Beat und Bass*, *Pad und Arpeggio*, *Chill-Akkorde*, *Arpeggio im Echo*, *Dreckiger Bass*, *Sonnenaufgang*.
  - **Fortgeschritten** (Stile mit Klangvarianten, Gruppen, Sidechain und Effektketten): *Techno-Starter*, *House (Sidechain, FM, Stutter)*, *Lo-fi*, *Dub*, *Drum and Bass*, *Synthwave*, *Trap*, *Funk und Disco*, *Chiptune*.
  - **Experte** (Eurorack-Module, Modulator-Ziele, Ducking, Polyrhythmen): *Ambient-Fläche*, *Electro*, *Minimal*, *Eurorack-Werkstatt* (von Hand verkabelt), *Generative Maschine*, *Polyrhythmen*, *Glitch*, *Dub-Techno*, *Resonanz-Labor*.
  - Alle Tische sind so gebaut, dass die automatische Verkabelung stimmt: Schlagzeug liegt links, die Melodie-Reihen rechts, Effekte weiter innen als ihre Quelle, Modulatoren direkt neben ihrem Ziel.

## 4. Den Tisch bedienen

### Maus

| Aktion | Wirkung |
|---|---|
| Puck aus der Leiste auf den Tisch ziehen (oder anklicken) | Puck anlegen; beim Ziehen zeigt der Tisch schon eine halbtransparente **Vorschau** an der Zeigerstelle: Puck in Originalgröße mit Reglerbögen, den gestrichelten **Reichweiten-Kreis**, die Verbindung, die der Puck bekäme, und Pucks, die dann zu ihm umschwenken. Er landet genau dort (bei Fingerbedienung steht der Name über dem Kreis, weil der Finger den Puck verdeckt) |
| Puck am **Körper** ziehen | verschieben (bei Auswahl: alle gewählten gemeinsam; der Master bleibt stehen) |
| Am **Rand** des Pucks ziehen | Hauptregler (a) |
| Am **Außenring** ziehen | Zweitregler (b) |
| **Mausrad** über einem Puck | Hauptregler, über dem Außenring Zweitregler; `Umschalt` = fein |
| Klick auf einen **Punkt des Step-Rings** | Schritt ein/aus; Ziehen über mehrere Punkte zeichnet |
| Klick auf einen **Takt-Reiter** unter dem Ring | zeigt diesen Takt eines langen Musters |
| Kurz über dem Puck verweilen: **Knopfleiste** | **S** Solo (Quellen), **M** Stumm, **B** Bypass (Effekte), **✕** Löschen (nicht beim Master) |
| **Rechtsklick** auf einen Puck (ohne Ziehen) | Puck löschen (Master bleibt); Rückgängig holt ihn zurück |
| Auf **leerer Fläche** ziehen | Auswahlrahmen; `Umschalt` oder `Strg` fügt hinzu |
| Klick auf Puck mit `Umschalt` oder `Strg` | Auswahl erweitern oder verkleinern |
| **Rechte** oder **mittlere** Maustaste ziehen, oder `Leertaste` + Ziehen | Tisch verschieben |
| Mausrad auf leerer Fläche, `Strg`+Mausrad (überall), `+` und `-` | zoomen (um den Mauszeiger) |
| Puck (oder Auswahl) aus dem Tisch auf die Leiste ziehen | löschen; bei geöffneter Bank (ab Fortgeschritten): Kopie in die Bank |
| **Buchse** unter einem Puck ziehen (Kabel-Modus) | Kabel legen (Kapitel 9) |
| Audiodatei auf einen Sample-/Slicer-/Granular-Puck ziehen | Sample zuweisen (Kapitel 12) |
| `.ptbl`- oder `.json`-Datei auf das Fenster ziehen | Tisch öffnen |

### Touch (Tablets)

Auf Touch-Bildschirmen (Android-Tablets, Windows-Touch) werden die Griffe größer; sobald ein Finger benutzt wurde, erscheint unten links der Knopf **Mehrfachauswahl** (ersetzt die Umschalttaste: Antippen wählt mehrere Pucks).

| Geste | Wirkung |
|---|---|
| Ein Finger auf leerer Fläche ziehen | Tisch verschieben |
| Finger auf leerer Fläche **lang halten** (ca. ½ s, ohne zu wischen; ein Ring zeigt den Fortschritt) | Auswahlrahmen aufziehen |
| **Zwei Finger**, auseinander/zusammen | zoomen; Verschieben mit zwei Fingern bewegt den Tisch |
| Zwei Finger **über einem Puck**: **drehen** | Hauptregler (a) |
| Zwei Finger über einem Puck: **spreizen** oder zusammenführen | Zweitregler (b) |
| **Lang halten** auf der Buchse eines Pucks | entfernt die eigenen Kabel dieses Pucks |
| Kabel ziehen | das Kabelende liegt über dem Finger, damit man es sieht |
| In der **Bank** schnell nach links wischen | Eintrag entfernen („Rückgängig“ holt ihn zurück) |

Eine Zwei-Finger-Geste ist ein Rückgängig-Schritt.

### Tastaturmodus für Kabel (`V`)

Mit gewähltem Puck legst du Kabel ganz ohne Maus: `V` startet den Modus (ab Fortgeschritten), **Pfeile** oder `Tab` wählen das Ziel (Nachbarpucks, Master, Auto), `Eingabe` verbindet, `+` legt ein zusätzliches Kabel an, `Entf` entfernt ein eigenes Kabel zum gewählten Ziel, `Esc` bricht ab. Jeder Schritt wird angesagt (Meldungsleiste und Bildschirmleser); am Tisch erscheint ein Vorschaukabel.

### Bildschirmleser und Tastatur

Jeder Puck ist für Bildschirmleser ein eigenes Element mit Name, Typ, Reglerwerten, Ziel und Auswahlzustand; der Tisch hat eine Zusammenfassung (Zahl der Pucks, Tempo, Tonart, gewählter Puck). Die Taste `I` sagt den Stand an und zeigt ihn als Text; alle Meldungen laufen zusätzlich über eine Live-Region. Die Tab-Reihenfolge geht über die Pucks (nach Position) und dann durch die Seitenleiste. Tastenkürzel gelten auch dann weiter, wenn ein Knopf den Fokus hat (nicht bei Texteingabe; Leertaste, Eingabe, Tab und Pfeile gehören dann dem Knopf). `Esc` schließt das oberste Dialogfenster. Mit einem echten Bildschirmleser (Orca, NVDA) wurde das noch nicht geprüft.

### Auswahl

Ein Klick wählt einen Puck, ein Rahmen mehrere, `Strg+A` alle, `Esc` hebt die Auswahl auf, `Tab` und `Umschalt+Tab` wandern durch die Pucks. Pfeiltasten verschieben die Auswahl (10 Einheiten, mit `Umschalt` 50, mit `Alt` 2); ohne Auswahl verschieben sie den Tisch. `F` fliegt zum gewählten Puck, `0` zeigt alles. Kopieren, Ausschneiden, Einfügen und Duplizieren (`Strg+C`, `X`, `V`, `D`) arbeiten mit der ganzen Auswahl; Kabel innerhalb der Auswahl bleiben erhalten.

Die vollständige Tastenliste steht in Kapitel 20 und im Programm unter Hilfe → Tastenkürzel (`?`).

## 5. Ansichtsstufen

Die Stufe ändert nur, was die Oberfläche anbietet – nie die Daten. Pucks und Einstellungen oberhalb der gewählten Stufe bleiben auf dem Tisch und klingen weiter. Die Stufe wählst du im Willkommensfenster, in der Werkzeugleiste, unter Ansicht → Ansicht-Stufe, in den Einstellungen oder per Befehlspalette. Lädst du einen Tisch, der Funktionen oberhalb der gewählten Stufe nutzt (Pucktypen, Experten-Eigenschaften, manuelle Kabel), erscheint oben die Leiste „Diese Szene nutzt Funktionen ab „…“ – Ansicht umstellen?“ mit **Umstellen** und ✕; sie kommt je Tischinhalt nur einmal und nicht in Lektionen.

| Stufe | Pucks in der Leiste | Weitere Bedienung |
|---|---|---|
| **Einsteiger** | Kick, Snare, Hat, Bass, Arp, Pad, Chord · Filter, Delay, Reverb, Dist · LFO | Regler a/b/c, Pegel, Muster (Würfeln, Leeren, Länge, Swing), Stumm, Solo, Bypass, Duplizieren; Tonart, Skala, Akkordfolge-Auswahl; Datei, Vorlagen, WAV und Loop exportieren, WAV-Aufnahme; Szenen per Tastatur |
| **Fortgeschritten** | zusätzlich Noise, Fat, FM, Wave, Perc, Pluck, Modal, Granular, Slicer, Sample, VST · Auto-Wah, Ping-Pong, Pitch, Chorus, Flanger, Phaser, Tremolo, Crush, Stutter, Sidechain, Comp, Slave · Env, Random | Mixer mit Limiter, Szenen-Reiter mit Song, Bewegung, MIDI-Reiter (Spielhilfen, Zuweisungen), Verlauf, Bank, Kabel-Modus (`K`), Akkordfolge und Groove im Tisch-Menü, Notenrolle, Hüllkurve, Schritt-Eigenschaften (Chance, Ratchets, Halten, Slide, Akzent), Eigenschaften (Name, Farbe, Gruppe, Klangvarianten und Zusatzregler), Befehlspalette, Stems exportieren, Wiederherstellungspunkte, Noten aufnehmen |
| **Experte** | zusätzlich Reso, Ring, LPG, Shift, Tape, Shimmer, Formant · Step CV, Follow, Gate, Touch | Mikro-Timing je Schritt, MIDI-Kanal je Puck, Mod-Matrix-Ziel, Sidechain-Auslöser, Ducking, MIDI-Tasten-Aktionen, MIDI-Datei exportieren, Notizen zum Tisch |

Tasten ausgeblendeter Funktionen (z. B. `K`, `B`, `A`) tun in einer niedrigeren Stufe nichts.

## 6. Die Pucks

Reglerbezeichnungen stehen im Inspector. In Klammern: ab welcher Stufe der Puck in der Leiste liegt (E = Einsteiger, F = Fortgeschritten, X = Experte).

### Master

| Regler | a | b | c |
|---|---|---|---|
| **MASTER** | Tempo (70–180 BPM) | Volumen | Swing |

### Quellen

| Puck | Klang | a | b | c | Stufe |
|---|---|---|---|---|---|
| KICK | Bassdrum | Schläge | Tiefe/Decay | Klangvariante | E |
| SNARE | Snare, Clap | Schläge | Decay | Klangvariante | E |
| HAT | Hi-Hat | Schläge | Offen | Klangvariante | E |
| PERC | Tom, Rimshot, Cowbell, offenes Hat, Clave, Conga, Bongo, Tamburin, Woodblock | Schläge | Stimmung | Instrument | F |
| NOISE | Rauschen: Hits, Sweeps, Risers, Knistern, Wind | Schläge | Klang | Klangvariante | F |
| BASS | monophoner Bass | Noten | Cutoff | Wellenform (Klangvariante) | E |
| FAT | fetter Unisono-Synth | Grundton | Verstimmung | Cutoff | F |
| ARP | Arpeggio auf der Tonleiter | Grundton | Dichte | Wellenform (Klangvariante) | E |
| PAD | Flächenklang (Akkord) | Grundton | Helligkeit | Klang | E |
| CHORD | Akkord-Stabs auf der Tonleiter | Grundton | Akkord | Rhythmus | E |
| FM | FM-Synthese (Glocken, E-Piano, Bässe) | Grundton | Index | Verhältnis | F |
| WAVE | Wavetable mit stufenlosem Morph | Grundton | Morph | Tabelle | F |
| PLUCK | gezupfte Saite (Karplus-Strong) | Grundton | Abklingen | Helligkeit (plus Variante) | F |
| MODAL | Marimba, Glocke, Glas, Röhre durch Teiltöne | Grundton | Abklingen | Material (Klangvariante) | F |
| GRANULAR | Wolke aus Sample-Körnern | Position | Korngröße | Dichte | F |
| SLICE | Sample-Slicer | Teile | Tonhöhe | Länge | F |
| SAMPLE | spielt eine Audiodatei im Takt | Schläge | Start/Tonhöhe | Modus | F |
| VST | VST3-Instrument | Grundton | Dichte | – | F |

Hinweise: „Schläge“ legt fest, wie viele Schritte des Rings belegt sind (gleichmäßig verteilt, solange du das Muster nicht von Hand änderst). „Grundton“ und „Noten“ wählen die Stufe der Tonleiter. Melodiequellen folgen Tonart, Skala und Akkordfolge (abschaltbar je Puck mit „folgt der Akkordfolge“). Der Pad braucht keinen Step-Ring: er hält einen Akkord pro Takt.

### Effekte

| Puck | Wirkung | a | b | c | Stufe |
|---|---|---|---|---|---|
| FILTER | Tief-, Hoch- oder Bandpass (SVF und Moog-Leiter) | Cutoff | Resonanz | Typ | E |
| AUTO-WAH | Filter, das von allein wandert | Rate | Tiefe | Grundfrequenz | F |
| FORMANT | Vokalfilter A–E–I–O–U | Vokal | Schärfe | Mix | X |
| LPG | Low-Pass-Gate | Empfindlichkeit | Zerfall | Charakter | X |
| RESO | Resonator: macht aus Rauschen tonale Klänge | Grundton | Abklingen | Mix | X |
| DIST | Verzerrung (Weich, Hart, Wavefolder, Chebyshev) | Drive | Ton | Typ | E |
| CRUSH | Bitcrusher mit Downsampling | Bits | Downsample | Mix | F |
| RING | Ringmodulator | Frequenz | Mix | Träger | X |
| SHIFT | Frequenzschieber | Verschiebung | Mix | Rückkopplung | X |
| PITCH | Tonhöhe bis ±1 Oktave (Harmonizer mit Mix) | Tonhöhe | Mix | Fein | F |
| COMP | Kompressor | Schwelle | Ratio | Makeup | F |
| SIDECHAIN | pumpt im Takt der Kick(s) | Tiefe | Release | – | F |
| DELAY | tempo-synchrones Echo | Zeit | Feedback | – | E |
| PING-PONG | Echo zwischen links und rechts | Zeit | Feedback | Mix | F |
| TAPE | Band-Echo mit Alterung | Zeit | Feedback | Alter | X |
| STUTTER | Beat-Repeat | Schnipsel | Häufigkeit | Dauer | F |
| REVERB | Hall (Dattorro-Platte) | Anteil | Dämpfung | – | E |
| SHIMMER | Hall mit Oktave in der Rückführung | Mix | Shimmer | Intervall | X |
| CHORUS | verdoppelt und verstimmt leicht | Rate | Tiefe | Mix | F |
| FLANGER | Düsenklang | Rate | Feedback | Mix | F |
| PHASER | wandernde Kerben | Rate | Tiefe | Mix | F |
| TREMOLO | Tremolo und Auto-Pan | Rate | Tiefe | Auto-Pan | F |

Das Delay (und Ping-Pong, Tape) rastet auf Notenwerte ein (1/16, 1/8, punktiert 1/8, 1/4, punktiert 1/4, 1/2). **Bypass** (nur Effekte) lässt das Signal am Effekt vorbeilaufen; **Stumm** macht alles unhörbar, was nur durch diesen Puck läuft, ohne die Kabel zu ändern.

### Modulatoren

Ein Modulator bewegt einen Regler des Ziel-Pucks (das ist der nächstgelegene, oder das Kabelziel). Welchen Regler, bestimmt ab Experte der Eintrag „Ziel-Regler“ (Mod-Matrix) im Inspector.

| Puck | Wirkung | a | b | c | Stufe |
|---|---|---|---|---|---|
| LFO | periodische Bewegung (Sinus, Dreieck, Säge, Rechteck, Sample & Hold; wahlweise mit dem Takt synchron) | Rate | Tiefe | – | E |
| ENV | Hüllkurve, öffnet bei jedem Schlag der Quellen im Ziel | Abfall | Tiefe | Anstieg | F |
| RANDOM | Zufall (Sample & Hold) alle paar Schritte | Rate | Tiefe | Glätte | F |
| STEP CV | Schritt-Sequenzer: ein Wert je Schritt | Tiefe | Gleiten | Bereich | X |
| FOLLOW | folgt der Lautstärke der Quellen im Ziel | Reaktion | Tiefe | Empfindlichkeit | X |
| GATE | lässt Schritte des Ziels aus (Wahrscheinlichkeit, Teiler) | Wahrscheinlichkeit | Teiler | Versatz | X |
| TOUCH | Aftertouch/MPE-Druck des Keyboards als Modulation | Tiefe | Reaktion | Quelle | X |

### Slave

| Puck | Wirkung | a | b | Stufe |
|---|---|---|---|---|
| SLAVE | Untermischung: Lautstärke und Stumm für alles, was daran hängt | Lautstärke | Panorama | F |

Jeder Slave hat eine **Taste** 2–9 (im Inspector wählbar). `Strg` plus diese Zifferntaste schaltet ihn stumm; `Strg+1` schaltet den Master stumm. Höchstens acht Slaves.

## 7. Klangvarianten

Viele Quellen haben mehrere Klangvarianten. Im Inspector wählst du die Variante im Auswahlfeld **Klangvariante**; darunter erscheint, wo die Variante es vorsieht, ein Regler für den Charakter innerhalb der Variante (je nach Variante *Obertonanteil*, *Pulsbreite*, *Verstimmung*, *Resonanz*, *FM-Index*, *Breite*, *Länge*, *Helligkeit*, *Tremolotiefe* oder *Schwebung*; Spalte „Rest von c“ der Engine-Tabelle in STATUS.md). Intern teilt der Regler c den Bereich 0…1 in gleich breite Bänder (eine Variante je Band); die Auswahl im Feld setzt c auf die Mitte des Bandes. Bei **FAT** und **CHORD** bedeutet c etwas anderes (Cutoff bzw. Rhythmus); dort wählst du die Variante im Inspector-Bereich „Eigenschaften“ (ab Fortgeschritten).

Die Anzeige neben dem c-Regler im Tisch und im Inspector nennt immer den Namen der Variante; bei **FILTER** sind es die sechs Typen (SVF und Leiter, je Tief-, Hoch-, Bandpass), bei **SAMPLE** die sechs Modi.

| Quelle | Varianten (vor „‖“: über das c-Band erreichbar; nach „‖“: nur im Auswahlfeld wählbar) |
|---|---|
| KICK (14) | 808-Sub · 909 · Techno-Punch · Akustik · Hardkick · Sub-Boom · Lo-Fi · Elektro-Tight ‖ Gabber · Trap-808 · Hip-Hop-Boom · Click-Kick · Dub-Kick · Rumble-Kick |
| SNARE (14) | Analog · 808 · 909 · Clap · Rimshot · Akustik · Gated · Lo-Fi ‖ Trap-Snare · Brush · Cross-Stick · Reverse-Snare · Industrial · Piccolo |
| HAT (13) | 808 (metallisch) · 909 (metallisch) · Rausch-Hat · Trap-Tick · Shaker · Ride · Lo-Fi · Pedal-Chick ‖ Tight-Closed · Open-Sizzle · Cabasa · Ride-Bell · Gate-Hat |
| PERC (16) | Tom · Rimshot · Cowbell · Offenes Hat · Clave · Conga · Bongo · Tamburin · Woodblock ‖ Agogo · Triangle · Guiro · Taiko · Timbales · Fingerschnipser · Wassertropfen |
| NOISE (14) | Weiß · Bandpass (klassisch) · Rosa · Braun · Sweep auf · Sweep ab · Riser · Vinyl-Knistern · Wind ‖ Crash · Zap · Rumble · Dampf · Radio-Statik |
| BASS (14) | Sub-Sinus · Sägezahn + Sub · Rechteck + Sub · Reese · Acid (303) · FM-Bass · Saw-Stack · Pluck-Bass ‖ Sub-Reese · Wobble · Donk · Moog-Leiter · Funk-Slap · Detune-Rechteck |
| ARP (14) | PWM-Puls · Rechteck + Saw · Saw-Detune · Supersaw-Pluck · Glocken-Arp · Dreieck · Sinus · Chip ‖ FM-Pluck · Orgel · Sync-Lead · Marimba · Vokal (Formanten) · E-Piano |
| PAD (10) | Warm-Drone · Strings-Ensemble · Analog · Chor (Formanten) · Glas ‖ Eis · Abgrund · Sweep · Tape-Strings · Morph |
| FM (14) | Sub-Bass (1:0,5) · E-Piano (1:1) · Orgel (1:1,5) · Flöte (1:2) · Glocke (1:3) · Marimba (1:4) · Metall (1:5) · Glas/Gong (1:7) ‖ DX-Bass (1:1) · Wurli (Rohrblatt-Piano) · Brass (Blech) · Bell-Pad (weich) · Clav (funky) · Slap-Bass (FM) |
| FAT (8) | Supersaw (7) · Klassisch (5 Sägen) · Hoover · Pulse-Stack (PWM) ‖ Trance-Lead · Growl · Hyper-Detune · Reese-Stack |
| WAVE (9) | Klassik · Orgel · Vokal · Glas · Digital ‖ Vokal 2 · Sync · Resonanz · Rohrblatt |
| PLUCK (10) | Nylon-Gitarre · Harfe · Stahlsaite · Gedämpft (Palm-Mute) · Kalimba · Sitar ‖ Banjo · E-Gitarre (clean) · Cembalo · Koto |
| MODAL (14) | Marimba · Vibraphon · Glocke · Glas · Röhre (Chime) · Steeldrum · Gong · Xylophon ‖ Röhrenglocken · Spieluhr · Klangschale · Gamelan (Saron) · Triangel · Handpan |
| CHORD (8) | Stab · Orgel · Keys (FM-E-Piano) · Super (3 Sägen) ‖ Pluck (Zupf-Synth) · Pad (weich) · Brass-Stab · Chor (Aah) |

Neue Varianten (nach „‖“) wählst du nur im Auswahlfeld **Klangvariante**; der Regler c bleibt dabei der Charakter-Regler der Variante. Dadurch bleiben gespeicherte Szenen und Bewegungsspuren auf c unverändert. Bei WAVE sind die Tabellen 0–4 (Klassik … Digital) über c erreichbar, Tabellen 5–8 über das Auswahlfeld.

Weitere Varianten über c bei Effekten: **DIST** Weich · Hart · Wavefolder · Chebyshev (bei Chebyshev bedeutet Drive die Obertonmenge); **RING** Sinus · Dreieck · Rechteck · Säge; **LPG** nur Lautstärke · beides · nur Filter; **SHIMMER** Intervall +12 · +19 · +24 · −12 Halbtöne. **FILTER**: Die Engine kennt sechs Zonen von c (Grenzen bei 0,18 · 0,34 · 0,50 · 0,67 · 0,84): SVF-Tiefpass, SVF-Hochpass, SVF-Bandpass, Leiter-Tiefpass, Leiter-Hochpass, Leiter-Bandpass.

Neue Effektvarianten (Inspector → Klang → *Variante*, Reiter *Mehr* für Feinregler): **FILTER** Kerbe · Spitze · Kamm (+/−) · Tiefpass 24 dB; **DIST** Röhre · Gleichrichter · Band-Sättigung · Dreieck-Faltung; **DELAY** Tape-Echo · Dub · Ducked · Punktiert; **HALL/SHIMMER** Räume Studio · Ambient · Dunkler Saal · Tunnel, Shimmer-Intervalle +7 · +17 · −5 · −24; **RESO** Quinten · Dur · Moll · Trommelfell; **FORMANT** Bass · Zwerg; **PHASER** bis 12 Stufen; **CHORUS** 6 Stimmen; **TREMOLO** Säge ab · Säge auf · Puls · Zufall; **FLANGER** Dreieck; **AUTOFILTER** Kerbe · Spitze; **CRUSH** Dither · Weich · µ-Law; **LFO** Zufall weich · Treppe · Exponential · Dreieck schief; **GRANULAR**-Fenster Blackman · Gauß schmal · Asymmetrisch · Rechteck. Ohne Auswahl klingen alle Effekte wie bisher.

### Zusatzregler (Inspector → Eigenschaften, ab Fortgeschritten)

- **Schlagzeug und Rauschen** (Kick, Snare, Hat, Perc, Noise): *Kit* (sauber / klar / warm / Lo-Fi), *Sättigung*, *Humanize*, *Abklingen*, *Stereobreite*, *Stimmung* (±12 Halbtöne), *Panorama*, *Länge*.
- **FAT und PAD:** *Unisono-Breite*. **CHORD:** *Stimmlage* (Führung / Drop 2 / weit) und *Akkord fest* (sonst über b).
- Weitere Optionen (z. B. Hall-Raum, Delay-Modus) kennt die Engine und liest sie aus der Datei, bietet dafür aber noch keine Regler (**geplant**).

## 8. Muster, Noten, Hüllkurve

Im Inspector (Bereich **Rhythmus**, bei Pucks mit Step-Ring):

- **Step-Raster** mit allen Schritten; die Wiedergabeposition ist weiß umrandet, der gewählte Schritt blau.
- ⚄ **Würfeln** (zufälliges Muster), ◀ ▶ **Verschieben**, **Leeren**, **Automatisch** (zurück zum Muster aus dem Regler „Schläge“).
- **Länge** 2 bis 64 Schritte; bei Mehrtakt-Mustern läuft jeder Puck seine eigene Länge, mehrere Pucks können gegeneinander laufen (Polyrhythmik).
- **eigener Swing:** ein Puck kann einen eigenen Swing statt des Master-Swings haben.
- **folgt der Akkordfolge** (ab Fortgeschritten).

Bereich **Noten** (ab Fortgeschritten, bei Melodiequellen): Notenrolle mit der Tonhöhe je Schritt; Klicken und Ziehen setzt Noten (setzt den Schritt gleich mit ein). „Noten zurücksetzen“ und ⚄ „Zufällige Melodie“. Beim **Slicer** bedeutet der Wert je Schritt die Nummer des Teils.

Bereich **Hüllkurve** (ab Fortgeschritten, bei Quellen mit Hüllkurve): Attack, Decay, Sustain, Release mit Kurvenbild; „Standard-Hüllkurve“ setzt zurück.

Bereich **Schritt-Eigenschaften** (ab Fortgeschritten): für den gewählten Schritt *Chance* (0–100 %), *Ratchets* (Wiederholungen im Schritt), *Halten* (Notenlänge in Schritten), *Slide* (Bindebogen, bei einstimmigen Quellen), *Akzent*; ab Experte *Mikro-Timing* (Versatz in Prozent eines Schritts). „Chance/Ratchets leeren“ und „Halten/Slide/Akzent leeren“ setzen zurück.

Bereich **Eigenschaften** (ab Fortgeschritten): *Name*, *Farbe*, *Gruppe* (1–8, für den Stem-Export), Klangvariante und Zusatzregler; ab Experte *MIDI-Kanal* (Alle oder 1–16), bei Modulatoren *Ziel-Regler*, bei Sidechain der *Auslöser*, bei Quellen und Effekten *Ducking durch* (eine Quelle, deren Schläge diesen Puck leiser machen, mit *Tiefe*).

## 9. Verkabelung

- **Automatisch (Nähe):** Quelle und Effekt schicken ihr Signal zum nächsten Effekt in Reichweite, sonst zum Master. Ein Modulator wirkt auf den nächstgelegenen Puck. Kreise sind nicht möglich.
- **Von Hand:** Der **Kabel-Modus** (Taste `K` oder Knopf „Kabel“, ab Fortgeschritten) blendet unter jeder Quelle und jedem Effekt eine **Buchse** ein. Ziehe sie auf einen Effekt, Slave oder den Master: Es entsteht ein festes Kabel, unabhängig von der Entfernung. Mit `Umschalt`/`Strg` beim Loslassen kommt ein **weiteres Kabel** dazu (oder fällt weg, wenn es schon da ist). Rechtsklick auf die Buchse entfernt alle Kabel dieses Pucks.
- **Im Inspector:** Bereich **Ausgang** (bei Modulatoren **Moduliert**): „Ziel“ = Automatisch, Master, ein Puck, bei Modulatoren auch „Kein Ziel“; im Kabel-Modus außerdem „Weiteres Kabel …“ und die Liste der zusätzlichen Kabel.
- **Eigene Kabel entfernen** (Menü Tisch) kehrt zur automatischen Verbindung zurück.
- Im Kabel-Modus gilt nur, was gesteckt wurde; ein Puck ohne Kabel hat dann kein Ziel nach Nähe-Regel.

## 10. Tonart, Skala, Akkordfolge, Groove

- **Tonart** (C bis H/B) und **Skala** wählst du in der Werkzeugleiste oder im Menü Tisch → „Tonart und Skala …“. Skalen: Moll-Pentatonik, Dur-Pentatonik, Natürlich Moll, Dur, Dorisch, Phrygisch.
- **Akkordfolge** (Werkzeugleiste, Tisch → Akkordfolge …): Aus, I–V–VI–IV, VI–IV–I–V, I–VI–IV–V, i–VI–III–VII, i–VII–VI–V, II–V–I–I oder „Eigene …“ (bis acht Akkorde, Stufen I–VII, je ein Akkord pro Takt). Melodiequellen folgen ihr, außer Pucks mit abgeschaltetem „folgt der Akkordfolge“.
- **Groove** (ab Fortgeschritten, Tisch → Groove …): Aus (nur Swing), MPC 54 %, 58 %, 62 %, 66 %, Shuffle (Triole), Locker (Dilla-artig), Humanize (fester Zufall), mit Stärke. Der Groove verschiebt Schläge minimal; er gilt auch im Export.
- **Swing** stellt der Master-Puck (Regler c); einzelne Pucks können einen eigenen Swing haben.

## 11. Szenen, Song, Bewegungen, Bank, Mixer, Bühne

### Szenen und Song
Acht Szenen speichern Reglerstände, Stumm- und Bypass-Zustand und Muster. Tasten: `1`…`8` rufen eine Szene ab, `Umschalt+1`…`8` speichern. Im Reiter **Szenen** (ab Fortgeschritten): jede Szene hat „Speichern“, Klick ruft sie ab, Doppelklick benennt um, ✕ leert sie; **Überblenden** sofort oder über einige Takte (die Regler gleiten). Der **Song** (ab Fortgeschritten) reiht Szenen mit Längen (Takte) hintereinander, optional als Schleife; „Song abspielen“ startet ihn, „Song aufnehmen“ (darunter) spielt ihn von vorn und nimmt ihn zugleich als WAV auf. Ohne Haken bei „Schleife“ hält die Wiedergabe nach dem letzten Takt von selbst an und springt zum Anfang; eine laufende WAV-Aufnahme, Notenaufnahme oder Bewegungsaufnahme wird dabei beendet (die WAV-Datei wird gespeichert). Mit Schleife läuft die Aufnahme, bis du „Song-Aufnahme stoppen“ drückst.

### Bewegungen
**Bewegung aufnehmen** (`A`, ab Fortgeschritten; oder Reiter Bewegung → „● Aufnehmen“): Drehe während der Aufnahme an Reglern; nach der gewählten Länge (1–8 Takte) werden die Bewegungen als Schleife weitergespielt. In der Liste schaltet das Häkchen eine Bewegung an oder aus, ✕ löscht sie; ein Klick auf den Namen öffnet den **Kurven-Editor**: Klick fügt einen Punkt ein, Ziehen verschiebt, Rechtsklick löscht. Von Bewegungen gesteuerte Regler wirken beim Szenen-Abruf nicht mit.

### Bank
Die **Bank** (links, `B`, ab Fortgeschritten) legt Pucks samt Einstellungen ab: Pucks wählen und im Inspector „In die Bank“ (oder Menü Tisch → Auswahl in die Bank). Einträge ziehst du auf den Tisch zum Einsetzen; Rechtsklick auf einen Eintrag: umbenennen, eine Gruppe vergeben, „Mit Auswahl überschreiben“ oder entfernen. Suchfeld und Gruppenfilter; höchstens 48 Einträge. Unten **Exportieren** (alle Einträge als `patchtable-bank-<Datum>.json`) und **Importieren** (fügt hinzu; Gleiches und Ungültiges wird übersprungen). Das Dateiformat ist JSON (Puck-Pakete im Szenenformat v4); Einträge mit Sample oder VST sind nicht teilbar und fehlen im Export. Die Bank wird im Datenordner gespeichert und gilt für alle Tische.

### Mixer
Reiter **Mixer** (ab Fortgeschritten): Lautheit (LUFS, kurzzeitig) und Spitze, Begrenzer am Ausgang (ab Fortgeschritten), je Kanal Farbpunkt, **M** (Stumm), **S** (Solo, nur Quellen), Pegelregler und Pegelbalken; der Master-Kanal steht am Ende.

### Verlauf
Rückgängig/Wiederholen (`Strg+Z`, `Strg+Y`) merkt sich bis zu 100 Schritte; zusammengehörige Änderungen (eine Mausgeste, ein Mausrad-Lauf, Reglerfahrten) sind ein Schritt. Der Reiter **Verlauf** (ab Fortgeschritten, auch `Strg+Alt+Z`) listet die Schritte; ein Klick springt zu diesem Stand.

### Bühne
**Bühne** (Taste `P`, Ansicht → Bühne): eine Performance-Ansicht mit großen Szenen-Knöpfen (nur belegte Szenen), Start/Pause, Tempo, Takt und je Kanal Pegelregler und Stumm. `Esc` schließt sie.

## 12. Sampler und VST3-Puck

### Sample, Slicer, Granular
Diese drei Pucks spielen Audiodateien. Im Inspector (Bereiche **Sample**, bei Granular zusätzlich **Granular**):

- **Datei wählen …** oder eine Audiodatei auf den Puck ziehen. Lesbar sind WAV, AIFF, FLAC, MP3, OGG/Vorbis und AAC/M4A, bis 10 Minuten, Mono oder Stereo (Mehrkanal wird auf Stereo gemischt).
- Eingebaute Klänge zum Anklicken: *clap*, *rim*, *tom*, *chime*, *kit* (nur Sample/Slicer/Granular starten mit clap bzw. kit). Eigene Samples erscheinen unter „Eigene Samples“. Eine Wellenform zeigt das Sample, darunter Name, Abtastrate und Länge.
- **SAMPLE:** a = Schläge, b = Start/Tonhöhe (Tonhöhe ±24 Halbtöne), c = Modus. Die Engine kennt sechs Modi in sechs Bändern von c: **Ein-Schuss, Schleife, Gate** (klingt solange der Schritt gehalten wird), **Rückwärts, Ping-Pong, Zufallsstart**. Die Tonhöhe folgt den Schritten nur, wenn für den Schritt eine Notenstufe gesetzt ist (oder beim MIDI-Spiel).
- **SLICE:** a = Teile (2–16), b = Tonhöhe (±12 Halbtöne), c = Länge des Teils (8–100 %). Die Teilnummer je Schritt setzt du in der Notenrolle; ohne Wert laufen die Teile der Reihe nach. Mit MIDI: Taste ab C2 = Teil 0, 1, 2 …
- **GRANULAR:** a = Position im Sample, b = Korngröße (15–400 ms), c = Dichte (2–60 Körner/s); im Bereich **Granular** *Tonhöhe* (±24 Halbtöne) und *Streuung*.
- Die **Hüllkurve** (Unterbereich „Hüllkurve“ im Bereich „Sample“) bestimmt Anstieg und Ausklang; ohne eigene Hüllkurve gibt es einen kurzen Anstieg (2 ms) und Ausklang (30 ms) gegen Knacken. Mit „Eigene Hüllkurve“ startest du genau bei diesen Werten; sie bleibt beim Speichern und Laden erhalten.
- Samples werden **im Tisch gespeichert** (`.ptbl`). Tische tauschst du als Datei; ein Tisch mit eigenen Samples ist entsprechend größer.

**Wellenform und Bearbeiten.** Die Wellenform lässt sich vergrößern und verkleinern. Darauf ziehst du die Punkte **Start** und **Ende** sowie bei Schleifenmodi **Schleifenstart** und **Schleifenende**; beim Slicer ziehst du die Teilungsmarken, ein Klick auf einen Teil spielt ihn, **Schleife suchen** schlägt Schleifenpunkte mit gleichem Umfeld vor. **Bearbeiten** bietet Alles/Auswahl (Bereich), **Normalisieren**, **Kürzen** (auf den Bereich), **Umkehren**; „Bearbeitung zurücknehmen“ macht den letzten Schritt rückgängig (eigener Stapel – die Sample-Daten liegen nicht im Verlauf). Teilen mehrere Pucks dasselbe Sample, wirkt eine Änderung auf alle (ein Hinweis nennt die Zahl). **Vorhören** spielt den Puck über die Engine an (gedrückt halten für Gate- und Schleifenmodi). Der Bereich **Einstellungen** enthält alle Feinwerte von Sample (`sm_*`), Slicer (`sl_*`) und Granular (`gr_*`): Start, Ende, Schleife, Richtung, Tonhöhe, Abspielart, Pegel, Panorama u. a.

### VST3
Der **VST**-Puck spielt die Noten seines Step-Rings (und MIDI-Spiel) in einem **VST3-Instrument**. Im Inspector, Bereich **VST3-Plugin**:

1. **Suche**: durchsucht die Standardordner (Windows `%CommonProgramFiles%\VST3`, `%LOCALAPPDATA%\Programs\Common\VST3`; macOS `/Library/Audio/Plug-Ins/VST3`, `~/Library/Audio/Plug-Ins/VST3`; Linux `~/.vst3`, `/usr/lib/vst3`, `/usr/local/lib/vst3`) und die in den Einstellungen unter „Pfade“ eingetragenen Ordner – in einem **eigenen Prozess** (die App startet sich dafür selbst im Scanner-Modus; ein abstürzendes Plugin reißt die App nicht mit) und mit Fortschrittsanzeige. Das Ergebnis wird zwischengespeichert. Alternativ **Datei wählen …** für eine einzelne `.vst3`.
2. Aus der Liste (Filter nach Name oder Hersteller; „Auch Effekte“ blendet Effekt-Plugins ein, sie bekommen aber Stille am Eingang) ein Plugin anklicken: Es lädt im Hintergrund; der Ladezustand steht darüber („Plugin wird geladen …“, „Plugin geladen“, „Laden fehlgeschlagen“ mit Grund).
3. **Regler zuordnen**: Wähle, welche Parameter die Regler a, b und c des Pucks steuern.
4. Die **Parameter** des laufenden Plugins erscheinen als Liste mit Schiebern (mit Suchfeld, „Auf Standardwert“, bis zu 64, nicht schreibgeschützte). Der **Plugin-Zustand** wird beim Speichern im Tisch abgelegt; „Zustand übernehmen“ schreibt ihn sofort, **Zustand sichern …** und **Zustand laden …** speichern ihn in eine Datei bzw. lesen ihn von dort.
5. **Editor öffnen**: öffnet die eigene Oberfläche des Plugins in einem eigenen Fenster. Das gibt es unter Windows und Linux/X11; unter macOS steht dort „Editor öffnet in einem eigenen Fenster – nicht verfügbar in dieser Version“. Bedienen kannst du das Plugin dann weiter über die Parameterliste. Plugins ohne eigene Oberfläche melden das.

Grenzen: ein Absturz eines Plugins während des Spielens kann das Programm mitreißen; keine Latenzkompensation, keine Aux-Busse. Das Tonhöhenrad (Kanal) wird über den MIDI-Controller 129 an das Plugin gegeben (Bereich ±2 Halbtöne, wie im VST3-Standard), MPE je Note nicht. **Tische mit VST-Pucks lassen sich nicht als JSON-v4-Datei weitergeben (das Plugin selbst liegt nie in der Datei).**

## 13. MIDI

### Eingänge
Einstellungen → MIDI: Eingänge ankreuzen („Neu suchen“ nach dem Anstecken). Nicht angeschlossene, aber eingetragene Geräte werden grau geführt und alle paar Sekunden neu verbunden. Ohne Audio-Gerät ist MIDI aus.

### Reiter MIDI (ab Fortgeschritten)
- **Computer-Klavier** (A W S E D F T G Z H U J, eine Oktave ab C4): spielt den gewählten Puck oder ein festes Ziel (Auswahlfeld). Die Buchstabentasten gehören dann dem Klavier; Kürzel wie `M` oder `S` ruhen. Das Klavier läuft durch dieselben Spielhilfen wie ein MIDI-Keyboard.
- **Spielhilfen:** *Modus* **Normal**, **Halten** (Töne bleiben) oder **Arpeggio** (Takt 1/8, 1/16, 1/32; Richtung aufwärts, abwärts, auf und ab, zufällig); **Akkord**-Modus (Aus, Dreiklang, Septakkord, Sus2, Sus4, Quinte, Oktave – leitereigen aus Tonart und Skala); der Name der gehaltenen Akkorde wird angezeigt.
- **Noten aufnehmen** (Tisch-Menü, Befehlspalette, Reiter MIDI; ab Fortgeschritten): Bei laufendem Takt landen gespielte Töne auf dem klingenden Schritt des gewählten Pucks (optional „Muster zuerst leeren“); bei stehendem Takt ist es eine **Schritt-Eingabe** (→ Pause, ← zurück, `Esc` beendet; der nächste Schritt wird in der Seitenleiste angezeigt, noch nicht am Puck). Schlagzeug-Anschläge schalten Schritte ein, Akzent ab Anschlagstärke 100. Die ganze Aufnahme ist ein Verlaufsschritt.
- **Regler-Zuweisungen:** Puck, Regler (Hauptregler, Zweiter, Dritter, Pegel), Kanal und CC wählen und **Zuweisen**, oder **Lernen** drücken und am Controller drehen. Zuordnungen werden mit dem Tisch gespeichert; ✕ entfernt sie.
- **Tasten-Aktionen** (ab Experte): Note oder CC einer Aktion zuordnen (Start/Pause, Zum Anfang, Szene n, Nächste/Vorige Szene, Stumm, Solo, Master stumm/Slave n stumm, Rückgängig, Wiederholen, Aufnahme, Tempo tippen, Tonart, Begrenzer), ebenfalls mit **Lernen**.
- **Folge-Regler:** Ein CC dreht den jeweils gewählten Puck (Hauptregler, Zweiter, Dritter, Pegel); Einstellung je CC ein/aus.
- **MIDI-Takt folgen / senden**, **Programmwechsel ruft Szenen ab** (Programm 0–7).
- Kanal 10 spielt wie General-MIDI-Schlagzeug auf den ersten passenden Puck bzw. den gewählten. Der **MIDI-Kanal** eines Pucks lässt sich ab Experte setzen. Aftertouch und CC 74 steuern TOUCH.
- **Noten ausgeben** (Einstellungen → MIDI): schickt die Muster der Pucks als MIDI-Noten im Takt der Engine an den gewählten MIDI-Ausgang (gleiche Berechnung wie der MIDI-Dateiexport: Swing, Groove, Wahrscheinlichkeit, Ratchets, GATE, Stumm). Der Ablauf wird bei jeder Änderung neu aufgebaut. **MIDI-Takt senden** sendet die Uhr an denselben Ausgang.
- **Tonart per Taste:** Tasten unter einer wählbaren Note (oder alle Noten eines gewählten Kanals) wechseln die Tonart des Tisches, statt Töne zu spielen; auf Wunsch erst am nächsten Taktanfang.
- *Tonhöhenrad-Bereich:* ±1…48 Halbtöne (Vorgabe 2). Das Rad biegt Bass, Arp, Pad, FM, Fat, Wave, Pluck, Modal, Chord sowie Sample, Slicer und Granular (nicht die Drums). MPE-Controller werden an ihrer MPE-Konfiguration erkannt: Bend, Druck und Slide (CC 74) gelten dann je Note (Bereich ±48 Halbtöne oder wie vom Controller gemeldet); der Master-Kanal nutzt den eingestellten Bereich. Bei den melodischen Quellen hebt Aftertouch den Pegel (bis +3,5 dB) und Slide öffnet die Höhen. Beim VST-Puck wird nur das Kanal-Rad an das Plugin gegeben. *MPE:* Automatisch (Vorgabe: sobald der Controller MPE einschaltet), An (immer; Master-Kanal 1, Mitglieder 2–15) oder Aus (Bend, Druck und Slide gelten je Kanal).

## 14. Aufnehmen und Exportieren

**WAV-Aufnahme live** (`R` oder ●): schreibt den Ausgang als 32-Bit-Float-WAV in den Export-Ordner (Einstellungen → Pfade, Vorgabe `Dokumente/Patchtable/Export`), Dateiname aus Tischname und Zeitstempel; startet den Takt, falls er steht. Nochmal `R` beendet. Ist der Tisch teilbar (keine Sampler-/VST-Pucks), hängt Patchtable den Tisch vom Beginn der Aufnahme als eigenen Block `sona` hinter die Audiodaten der WAV-Datei (Player und DAWs überspringen ihn). Eine solche WAV-Datei lässt sich mit Datei → Öffnen oder per Ziehen ins Fenster (wenn sie nicht auf einen Sample-Puck fällt) wieder als Tisch laden.

**Exportieren** (Datei → Exportieren): rechnet den Tisch offline und deterministisch (gleiche Szene ergibt gleiche Datei). Reiter im Export-Fenster:

| Art | Inhalt | Optionen |
|---|---|---|
| **WAV** | Mix | Takte (1–64), Nachklang (0–12 s), Bit-Tiefe (16, 24, 32 float), Abtastrate (44100, 48000, 96000), „Auf −1 dBFS normalisieren“ |
| **Loop** (nahtlos) | die Takte, Nachklang zurückgefaltet, mit Schleifen-Marken | wie WAV (ohne Nachklang) |
| **Stems** (ab Fortgeschritten) | je Puck eine Datei, dazu `mix.wav` und `info.txt` | zusätzlich „Pro Gruppe statt pro Puck“, „Als ZIP packen“, „Effekt-Returns mitschreiben“ (die Quellen werden trocken geschrieben, dazu je Effekt ein Return-Stem `returns-NN-<name>.wav` mit nur dem Effektanteil; Quellen plus Returns ergeben die Gesamtmischung; dauert länger, ein Durchlauf je Effekt); Ziel ist ein Ordner |
| **MIDI** (ab Experte) | Muster als Standard-MIDI-Datei (Typ 1, Schlagzeug auf Kanal 10, Swing und Groove, Akzent, Halten, Ratchets, Akkordfolge, Wahrscheinlichkeit, GATE) | Takte (1–64) |

Vorgaben: 8 Takte, 4 s Nachklang, 24 Bit, 48000 Hz, normalisieren an. Das Ergebnis zeigt Dauer und Lautheit (LUFS). *Noch nicht im Fenster (Engine kann es):* Mehrkanal-WAV, Pegelangleichung auf LUFS.

## 15. Menüs

**Datei**
- Neu (`Strg+N`), Öffnen … (`Strg+O`), Zuletzt geöffnet (Liste, bis 12 Einträge)
- Speichern (`Strg+S`), Speichern unter … (`Strg+Umschalt+S`)
- Vorlage laden … (Galerie), Idee: Zufallstisch, Idee mit Startwert … (ab Fortgeschritten)
- Exportieren: WAV …, Stems … (ab Fortgeschritten), Loop (nahtlos) …, MIDI-Datei … (ab Experte)
- Wiederherstellungspunkte … (ab Fortgeschritten), Fehlende Dateien prüfen …
- Beenden (`Strg+Q`)

**Bearbeiten:** Rückgängig (`Strg+Z`), Wiederholen (`Strg+Y`), Ausschneiden, Kopieren, Einfügen, Duplizieren, Alles auswählen, Löschen (`Entf`); ab Fortgeschritten Verlauf (`Strg+Alt+Z`) und Befehlspalette … (`Strg+K`); ganz unten Einstellungen … (`Strg+,`).

**Ansicht:** Vollbild (`F11`), Alles zeigen (`0`), Vergrößern (`+`), Verkleinern (`-`), Fenstergröße (1280 × 800, 1500 × 900, 1920 × 1080), Oberflächen-Zoom (80–200 %), Ansicht-Stufe, Mixer, Bank, Bühne, Hilfetexte (Haken), Hinweise auf dem Tisch (Haken).

**Tisch:** Tonart und Skala …; ab Fortgeschritten Akkordfolge …, Groove …, Szenen, Bewegungen; ab Experte Notizen zum Tisch …; Kabel-Modus (`K`), Eigene Kabel entfernen, Auswahl in die Bank, Noten aufnehmen (MIDI/Klavier).


**Hilfe:** Hilfe und Hilfetexte (`F1`), Tastenkürzel (`?`), Lektionen, Rundgang, Willkommen, Audio-Latenz prüfen … (öffnet Einstellungen → Audio), Fehler melden … (Bericht zum Kopieren, den du in ein GitHub-Issue einfügen kannst; enthält weder Tisch noch Audio, gesendet wird nichts von selbst), Webseite (Untermenü; öffnet im Standardbrowser nur Nachschlageseiten, die App selbst braucht sie nicht: Download und neue Versionen, Änderungen, Lernen (Lehrgang), Kontakt), Über Patchtable, Lizenzen … (Lizenz von Patchtable, GNU GPL 3 oder später, und die Lizenzen der enthaltenen Fremdkomponenten; mit Knopf zum Quellcode auf GitHub).

**Befehlspalette** (`Strg+K`): Suchfeld; alle Wörter müssen im Befehl vorkommen; Pfeiltasten und `Enter`. Enthält nur Befehle der gewählten Stufe, dazu jede Szene (abrufen/speichern) und jede Vorlage.

**Vollbild und Fenster:** `F11` schaltet Vollbild um; Einstellungen → Aussehen → „Beim Start“ (Fenster, Maximiert, Vollbild). Position und Größe des Fensters werden gemerkt.

**Eigene Fensterleiste:** Patchtable zeichnet seinen Fensterrahmen selbst. Die Menüleiste ist die Titelleiste: Ziehen an einer freien Stelle verschiebt das Fenster, Doppelklick maximiert oder stellt wieder her. Rechts neben dem `?` stehen die Knöpfe Minimieren, Maximieren/Wiederherstellen und Schließen (Schließen fragt bei ungesicherten Änderungen nach). Skalieren geht an allen Rändern und Ecken. Wer den Rahmen des Betriebssystems lieber hat, schaltet ihn in Einstellungen → Aussehen → „Rahmen des Betriebssystems verwenden“ ein (gilt ab dem nächsten Start). Auf Android gibt es keine Fenster, dort entfällt das.

## 16. Einstellungen

`Strg+,` oder Menü Bearbeiten → Einstellungen …. Sechs Reiter (Audio, MIDI, Pfade, Aussehen, Netzwerk, Speichern):

- **Audio:** *Audio-System* (Host, z. B. WASAPI, CoreAudio, ALSA), *Ausgabegerät*, *Abtastrate*, *Puffergröße* (64–2048; „Standard“ = Vorgabe des Geräts), *Audio-Threads* (Automatisch oder 1–8 Rechenkerne für die Klangberechnung – bei großen Tischen hilft das gegen Aussetzer, der Klang ist unabhängig von der Zahl identisch; Automatisch ist auf Android 1), *Klangqualität* (*Hoch* = volle Qualität und Vorgabe am Computer; *Ausgewogen* = Vorgabe auf Android, Hall mit einfacherer Abtastung und ruhigerer Modulation – kaum hörbar, spürbar weniger Last; *Sparsam* = zusätzlich einfachere Interpolation im Hall-Tank, für schwache Tablets und große Tische), „Übernehmen und Audio neu starten“; *Begrenzer am Ausgang*; *Gesamtlautstärke*; Anzeige von Aussetzern (Xruns), Auslastung und gezeichneten Bildern je Sekunde. Kleine Puffer geben geringe Verzögerung, aber Knackser bei schwachen Rechnern.
- **MIDI:** Eingänge (Liste, „Neu suchen“, Gerätename von Hand eintragen), Regler-Folge (Eigene Zuweisungen, Folgt der Auswahl, Beides), MIDI-Takt folgen und senden, **Noten ausgeben** mit **MIDI-Ausgang** (Auswahl oder „erster vorhandener“), **Tonart per Taste** (Aus, „Tasten unter C1/C2/C3/C4“ oder ein Kanal 1–16; optional erst am nächsten Taktanfang), Programmwechsel ruft Szenen ab, Computer-Klavier, Tonhöhenrad-Bereich (derzeit ohne Wirkung).
- **Pfade:** Ordner für **Tische**, **Samples**, **Exporte** (leer = `Dokumente/Patchtable` bzw. `Samples` und `Export` darin); **VST3-Suchordner** zusätzlich zu den üblichen.
- **Aussehen:** *Sprache* (Automatisch, Deutsch, English), *Farbschema* (Dunkel, Hell), *Oberflächen-Größe* (0,6–2,5), *Ansicht* (Stufe), *Beim Start* (Fenster, Maximiert, Vollbild), „Hilfetexte beim Überfahren zeigen“, „Hinweise auf dem Tisch zeigen“, „Nur ein Fenster“ (Dateien öffnen im laufenden Patchtable; gilt ab dem nächsten Start), „Rahmen des Betriebssystems verwenden“ (statt der eigenen Titelleiste; gilt ab dem nächsten Start), „Weniger Bewegung (keine Flüge und Blitze)“. Die Größe ändert auch Schrift und Symbole.
- **Netzwerk:** Programmversion (Prüfung beim Start, Selbstaktualisierung); Einzelheiten in Kapitel 19.
- **Speichern:** Wiederherstellung nach Absturz, automatische Wiederherstellungspunkte (Abstand 10–3600 s, Vorgabe 60), Anzahl der Punkte (1–200, Vorgabe 20), „Autospeichern schreibt in die Datei selbst“, „Beim Speichern eine Sicherungskopie (.bak) anlegen“; darunter die Orte von `settings.json` und Datenordner.

Die Einstellungen liegen in `settings.json` (Linux `~/.config/Patchtable/`, Windows `%APPDATA%\Patchtable\`, macOS `~/Library/Application Support/Patchtable/`). Eine kaputte Datei wird zur Seite gelegt (`settings.json.defekt`) und durch Standardwerte ersetzt.

## 17. Speichern, Dateien, Wiederherstellung

- **Tische sind `.ptbl`-Dateien** (Szenen, Song, Bewegungen, MIDI-Zuordnung, Notizen, eigene Samples, VST-Zustände, Vorschaubild). Speichern ist atomar; beim Überschreiben entsteht optional `Name.ptbl.bak`.
- **Öffnen** (`Strg+O`, Zuletzt geöffnet, Ziehen ins Fenster): `.ptbl` (auch `.ptable`) und WAV-Aufnahmen mit eingebettetem Tisch. Ungespeicherte Änderungen werden vorher abgefragt (Speichern, Verwerfen, Abbrechen). Reparaturen und Umrechnungen beim Laden erscheinen als Hinweise. Szenen ohne gespeicherte Kamera werden eingepasst; eingebettete Opus-Samples werden mit einem reinen Rust-Dekoder gelesen, was sich nicht lesen lässt, erscheint als Hinweis „Samples fehlen oder sind nicht lesbar“.
- **Wiederherstellung:** Patchtable legt laufend einen letzten Stand und in Abständen Wiederherstellungspunkte im Datenordner an (Unterordner `recovery`). Nach einem Absturz fragt der Start „Letzte Sitzung wiederherstellen?“. Datei → Wiederherstellungspunkte … (ab Fortgeschritten) öffnet einen früheren Punkt als neues, ungespeichertes Dokument.
- **Beim Beenden** mit ungespeicherten Änderungen fragt Patchtable nach.
- **Notizen** (Tisch → Notizen zum Tisch …, ab Experte): freier Text bis 4000 Zeichen im Tisch.
- **Start von außen:** `patchtable [Datei.ptbl]` öffnet die Datei nach dem Start. Mit der Einstellung „Nur ein Fenster“ (Vorgabe: an) reicht ein zweiter Start sein Argument an das laufende Fenster weiter und beendet sich; mit der Umgebungsvariable `PATCHTABLE_MULTI=1` gibt es immer ein neues Fenster. Damit der Doppelklick im Betriebssystem funktioniert, muss die Zuordnung eingerichtet sein: **Einstellungen → Aussehen → „Verknüpfung mit dem System“ → „Mit dem System verknüpfen“** (Windows und Linux, nur für dein Konto im Betriebssystem, ohne Administrator; die Datei bleibt portabel). „Verknüpfung entfernen“ nimmt sie zurück; nach dem Verschieben der Datei einmal „Auf diese Datei umstellen“ wählen. Ohne Verknüpfung öffnest du Tische per Datei → Öffnen oder durch Ziehen ins Fenster. Für Pakete und Installer siehe `BUILD.md`, `docs/packaging/`.

### Fehlende Dateien

Beim Öffnen eines Tisches prüft Patchtable, ob die Dateien seiner Sample- und VST3-Pucks vorhanden sind. Fehlt etwas, öffnet sich das Fenster „Fehlende Dateien“ mit einer Liste aller betroffenen Pucks; die Pucks selbst tragen ein orangefarbenes Warndreieck. Klicke je Eintrag auf „Datei wählen …“ (Sample) oder „Plugin wählen …“ (VST3) und suche die Datei auf deinem Computer. Ein Ersatz-Sample gilt auch für weitere Pucks mit demselben fehlenden Sample; ein Ersatz-Plugin behält Zustand und Regler. Bis dahin spielt ein Sample-Puck einen eingebauten Klang und ein VST3-Puck bleibt stumm. Du erreichst das Fenster jederzeit über Datei → „Fehlende Dateien prüfen …“ oder die Befehlspalette. Samples liegen eigentlich im Tisch; fehlen können sie nur, wenn die Datei beschädigt oder unvollständig ist. VST3-Plugins werden nie im Tisch mitgespeichert: Sie müssen auf dem Rechner installiert sein. Patchtable lädt sie aus Sicherheitsgründen nur aus den Plugin-Ordnern (Einstellungen → Pfade) oder aus Dateien, die du selbst gewählt hast, und durchsucht nie von selbst fremde Ordner.

## 18. Lektionen, Rundgang, Abzeichen

- **Rundgang** (Hilfe → Rundgang): sieben Schritte (Willkommen, Pucks anlegen, Regler drehen, Muster setzen, Start, Inspector, Weiter lernen); `Esc` beendet.
- **Lektionen** (Reiter Lektionen oder Hilfe → Lektionen): drei Stufen mit zusammen 24 Kapiteln und 95 Lektionen. Je Stufe lernst du erst die Grundlagen und danach jeden Puck mit allen seinen Reglern, Varianten und Zusatzeinstellungen im Detail:
  - *Einsteiger:* Dein erster Tisch · Rhythmus · Schlagzeug-Pucks im Detail · Melodie und Klang · Melodie-Pucks im Detail · Effekte und LFO im Detail · Speichern und Teilen
  - *Fortgeschritten:* Klangquellen und Effekte · Synth-Pucks im Detail · Samples, Slicer und VST · MIDI und Computer-Klavier · Steuern und Modulieren · Modulatoren im Detail · Effekte im Detail · Musik und Noten · Schlagzeug: Zusatzregler und Varianten · Live und Ablage
  - *Experte:* Eurorack-Werkstatt · Eurorack-Einstellungen · Modulation und Dynamik · Experten-Modulatoren im Detail · Rhythmus und Zeit · Bühne und Zusammenspiel · MIDI für Experten
- **Optionale Kapitel:** *Samples, Slicer und VST* sowie *MIDI* (Fortgeschritten) und *MIDI für Experten* hängen von Audiodateien, Plugins oder Geräten ab, die nicht jeder hat. Sie sind im Reiter Lektionen mit „(optional)“ gekennzeichnet, zählen nicht für „Weiter mit“, die Fortschrittszahl, „Alle Lektionen“ und die Stufen-Abzeichen und lassen sich jederzeit trotzdem machen. Die MIDI-Lektionen gehen ohne MIDI-Gerät mit dem Computer-Klavier.
- Jede Lektion hat Schritte mit Text und Tipp; die **Ziele** (z. B. „lege einen Kick auf den Tisch“, „setze drei Schritte“) werden vom Programm automatisch am Tisch geprüft (✔ erledigt, ○ offen, ? nicht prüfbar); „Weiter“ geht erst, wenn die Ziele des Schritts erfüllt sind. Manche Lektionen enden mit einem Quiz. „Weiter mit …“ führt zur nächsten offenen Lektion.
- **Abzeichen** (Hilfe → Abzeichen …): Erster Puck, Erster Takt, Voller Tisch, Gespeichert, Szenen-Wechsler, Bewegung, Verkabelt, Schüler, Fleißig (zehn Lektionen), Experte u. a. Das Laden einer Vorlage oder eines Tisches schaltet nie Abzeichen frei: Was schon auf dem Tisch ist, zählt nicht, erst deine Änderungen danach.
- Der Fortschritt wird nur lokal gespeichert (nichts wird abgeglichen oder gesendet).

## 19. Offline

### Komplett offline
Patchtable läuft komplett offline und sendet **keine Telemetrie**. Tische, Bank, Einstellungen, Lektionsfortschritt und Abzeichen liegen als Dateien auf deinem Gerät; Tische tauschst du als `.ptbl`-Datei (oder als WAV mit eingebettetem Tisch).

Ins Netz geht nur ein Blick auf das neueste GitHub-Release beim Start (abschaltbar) bzw. bei „Jetzt prüfen“.

### Einstellungen → Netzwerk → Programmversion
**Beim Start nach einer neuen Programmversion sehen** (Vorgabe: an; die App fragt nur die öffentliche Versionsliste des neuesten GitHub-Release ab; bei einer neueren Fassung erscheint eine Hinweisleiste mit **Jetzt aktualisieren** bzw. **Herunterladen**) mit **Jetzt prüfen**. **Selbst aktualisieren (Windows und Linux):** Patchtable bleibt eine einzelne Datei. Die Option **Neue Version selbst laden und einsetzen** (Vorgabe: an) lädt die neue Programmdatei aus dem neuesten GitHub-Release, prüft Größe, Prüfsumme und die **digitale Signatur** und ersetzt dann die laufende Datei; die alte bleibt 30 Sekunden als `….old` daneben liegen. Die Leiste oben zeigt den Fortschritt (**Abbrechen** möglich). Danach genügt **Jetzt neu starten** (ungesicherte Tische fragen wie beim Beenden) oder du arbeitest weiter und startest später selbst neu. Nicht möglich (dann nur **Herunterladen**): macOS, Android, AppImage, Flatpak, ein Ordner ohne Schreibrecht (z. B. Programme) und Bauten ohne eingetragenen Update-Schlüssel oder ohne eingetragenes GitHub-Repository. **macOS:** Die App zeigt nur den Hinweis mit **Herunterladen** (Link zur macOS-Datei im neuesten GitHub-Release); sie ersetzt sich dort nicht selbst, weil das die Signatur des App-Pakets bräche. **AppImage und Flatpak:** Die App zeigt den Hinweis mit **Herunterladen** und bietet die neue `.AppImage` bzw. `.flatpak` deiner Prozessorart an; ersetzt wird nichts selbst. **Android:** Updates kommen über den Play Store; die App prüft dort nicht selbst, die Einstellung ist ausgeblendet.

## 20. Tastenkürzel

Ctrl bedeutet `Strg` (macOS: `Cmd`).

**Immer**

| Taste | Wirkung |
|---|---|
| `Strg+Z` · `Strg+Y` oder `Strg+Umschalt+Z` · `Strg+Alt+Z` | Rückgängig · Wiederholen · Verlauf als Liste |
| `Strg+S` · `Strg+Umschalt+S` · `Strg+O` · `Strg+N` · `Strg+Q` | Speichern · Speichern unter · Öffnen · Neu · Beenden |
| `Strg+K` | Befehlspalette |
| `Strg+,` | Einstellungen |
| `Leertaste` | Start/Pause |
| `Pos1` | zum Anfang |
| `R` | WAV-Aufnahme |
| `T` | Tempo tippen |
| `K` | Kabel-Modus (ab Fortgeschritten) |
| `B` | Bank ein/aus (ab Fortgeschritten) |
| `A` | Bewegung aufnehmen (ab Fortgeschritten) |
| `P` | Bühne |
| `N` | Tastaturmodus: öffnet die Befehlspalette mit „Puck anlegen:“ |
| `I` | sagt den Stand des Tisches an (Zahl der Pucks, Tempo, Tonart, gewählter Puck) |
| `V` | Tastaturmodus für Kabel (mit gewähltem Puck, ab Fortgeschritten) |
| `Strg+1` · `Strg+2`–`9` | Master stumm · Slave mit dieser Taste stumm |
| `1`…`8` · `Umschalt+1`…`8` | Szene abrufen · Szene speichern |
| `0` | alles zeigen |
| `+` · `-` | zoomen |
| `F11` | Vollbild |
| `F1`, `H`, `?` | Hilfe |
| `Esc` | Dialogfenster, Bühne, Befehlspalette oder Auswahl schließen |

**Mit ausgewähltem Puck**

| Taste | Wirkung |
|---|---|
| `M` · `Umschalt+M` | Stumm · Bypass (Effekte) |
| `S` | Solo (Quellen) |
| `D` oder `Strg+D` | Duplizieren |
| `Strg+A` | alles auswählen |
| `Strg+C` · `Strg+X` · `Strg+V` | kopieren · ausschneiden · einfügen |
| `L` · `Umschalt+L` | Musterlänge +1 · −1 |
| `,` · `.` | Hauptregler − · + (2 %) |
| `Umschalt+,` · `Umschalt+.` | Zweitregler − · + |
| `C` · `Umschalt+C` | dritter Regler + · − |
| `Bild ↑` · `Bild ↓` | Pegel ±5 % |
| `F` | zum Puck fliegen |
| `Entf` | löschen (Master bleibt) |
| `Q` · `W` · `E` | Schritt-Cursor zurück · vor · Schritt am Cursor umschalten (Rhythmus-Pucks, ohne Maus) |
| `Tab` · `Umschalt+Tab` | nächster · vorheriger Puck |
| `Enter` | ersten Puck wählen bzw. in den Inspector |
| Pfeiltasten | Auswahl verschieben (`Umschalt` = 50, `Alt` = fein 2 statt 10); ohne Auswahl den Tisch |

Bei eingeschaltetem **Computer-Klavier** ruhen die Buchstabenkürzel (`M`, `S`, `D`, `L`, `C`, `N`, `I`, `Q`, `W`, `E`, `F`, `P`, `K`, `B`, `A`, `T`, `R`, `H`), weil sie Noten spielen; `Strg`-Kürzel, `Leertaste` und Zifferntasten bleiben.

## 21. Probleme und Lösungen

- **Beta-Version.** Patchtable ist in der Beta-Phase: Der Funktionsumfang steht, aber nicht alles ist ausgiebig getestet. Rechne mit Fehlern, Abstürzen und kleinen Änderungen an der Bedienung, auch am Dateiformat. Sichere wichtige Tische zusätzlich als Datei (Datei → Speichern unter …); Wiederherstellungspunkte gibt es, ersetzen aber keine Sicherung. Das Beta-Zeichen in der Menüleiste und „Über Patchtable“ zeigen den Hinweis jederzeit. Fehler meldest du unter Hilfe → Fehler melden …: Der Bericht enthält Version, System und Audiostatus, keine Tische. Hilfreich ist eine kurze Beschreibung, was du getan hast und ob sich der Fehler wiederholen lässt. Neue Fassungen findest du bei den GitHub-Releases bzw. auf patchtable.net unter „Herunterladen“.
- **Kein Ton.** Prüfe Einstellungen → Audio: Ausgabegerät gewählt? „Übernehmen und Audio neu starten“. Zeigt die Werkzeugleiste ein gelbes ⚠ oder der Tisch „Kein Audio-Gerät …“, kam das Gerät nicht hoch (anderes Gerät oder anderen Audio-System-Eintrag wählen, Gerät nicht von einem anderen Programm exklusiv belegt?). Ist ein Puck oder der Master auf Stumm (Tasten `M`, `1`)? Steht der Takt (Leertaste)? Hat die Quelle Schritte (Step-Ring)? Läuft ein Solo?
- **Knackser, Aussetzer.** Puffergröße erhöhen (256 oder 512), Auslastung in der Werkzeugleiste beobachten, andere Programme schließen. Aussetzer werden in Einstellungen → Audio gezählt.
- **Zu leise oder übersteuert.** der Lautstärkeregler in der Werkzeugleiste (gilt für alle Tische und Szenen und wird mit dem Programm gespeichert), Pegel je Puck im Mixer; der Begrenzer am Ausgang (Einstellungen → Audio) fängt Spitzen ab.
- **Ein Puck klingt „falsch“ in der Tonart.** Prüfe Tonart, Skala und „folgt der Akkordfolge“; Schlagzeug-Pucks folgen nicht.
- **Sample wird nicht geladen.** Format prüfen (Kapitel 12); sehr lange Dateien (> 10 Minuten) werden abgelehnt.
- **VST-Plugin erscheint nicht.** Einstellungen → Pfade: Suchordner ergänzen, im Inspector „Neu suchen“. Es werden nur VST3-**Instrumente** angeboten. Plugins, die beim Scannen hängen, werden nach 20 Sekunden abgebrochen.
- **Datei lässt sich nicht öffnen.** „Das ist keine Patchtable-Datei“ = falsche Kennung; „beschädigt“ = Prüfsumme falsch; „neuere Version“ = die Datei stammt von einer neueren Patchtable-Fassung. Eine `.ptbl.bak` neben der Datei ist die letzte Sicherung.
- **Absturz.** Beim nächsten Start wird der letzte Stand zur Wiederherstellung angeboten. Fehlerbericht: siehe `BUILD.md`, Abschnitt „Fehler melden“.

## 22. Geplant (noch nicht vorhanden)

Diese Dinge sind angekündigt oder in der Engine vorhanden, aber **in der Oberfläche noch nicht bedienbar**:

- Windows- und macOS-Fassungen sind ungebaut und ungetestet (unter Linux läuft die Oberfläche).
- Apple Events unter macOS (Dateien erreichen das Programm dort nicht über Argumente). Fenstersymbol und Taskleistensymbol sind gesetzt; im Release-Build für Windows öffnet sich kein Konsolenfenster.
- Editor-Fenster der VST3-Plugins unter Windows und macOS; MPE-Tonhöhe je Note im VST-Puck; Zeitdehnung und Tonhöhe ändern am Sample (die Engine-Bibliothek kann es).
- Optionen vieler Effekte (Hall-Raum, Delay-Modus, Filter-Zusätze …).
- Markierung der Schritt-Eingabe am Puck.
- Weitere Sprachen (derzeit Deutsch und Englisch, weitere sind als Katalog-Datei ergänzbar).
