# Patchtable (Rust) – User Manual

This manual describes Patchtable version 0.1.2 as it exists in the program. Anything still missing is marked **planned** (summary in the last chapter). The German version is [HILFE-DE.md](HILFE-DE.md). Inside the program, `F1` (or `H`, `?`) opens the short help and `Ctrl+K` the command palette.

Note: the interface has been started on Linux (X11, virtual screen, no audio device) and checked by screenshots; it has not yet run on Windows or macOS. Names of buttons and menu entries are taken from the program text (English catalog); layout and look may differ in detail. Where the English catalog has no translation yet, the program shows the German text.

## Contents

1. [The basic idea](#1-the-basic-idea)
2. [Getting started](#2-getting-started)
3. [Layout of the window](#3-layout-of-the-window)
4. [Working on the table](#4-working-on-the-table)
5. [View levels](#5-view-levels)
6. [The pucks](#6-the-pucks)
7. [Sound variants](#7-sound-variants)
8. [Patterns, notes, envelope](#8-patterns-notes-envelope)
9. [Cabling](#9-cabling)
10. [Key, scale, chord progression, groove](#10-key-scale-chord-progression-groove)
11. [Scenes, song, motions, bank, mixer, stage](#11-scenes-song-motions-bank-mixer-stage)
12. [Sampler and VST3 puck](#12-sampler-and-vst3-puck)
13. [MIDI](#13-midi)
14. [Recording and exporting](#14-recording-and-exporting)
15. [Menus](#15-menus)
16. [Settings](#16-settings)
17. [Saving, files, recovery](#17-saving-files-recovery)
18. [Lessons, tour, badges](#18-lessons-tour-badges)
19. [Offline](#19-offline)
20. [Keyboard shortcuts](#20-keyboard-shortcuts)
21. [Troubleshooting](#21-troubleshooting)
22. [Planned (not available yet)](#22-planned-not-available-yet)

---

## 1. The basic idea

Patchtable is a sound table. On an endless, zoomable table lie **pucks** (round modules). There are four kinds:

- **Sources** make sound (kick, bass, pad, sampler, VST instrument …),
- **Effects** shape it (filter, delay, reverb, distortion …),
- **Modulators** move the knobs of other pucks (LFO, envelope, random …),
- **Slaves** pre-mix several pucks; the **master** in the middle sets tempo, overall volume and swing.

Pucks connect **by themselves**: a source sends its signal to the next effect within reach (the dashed circle around the selected puck), otherwise straight to the master. Effects can be chained (arp → delay → reverb). A modulator acts on the nearest puck. If you want more control, lay cables yourself (chapter 9).

Every puck has three knobs **a**, **b**, **c**: a on the **rim** (main knob), b on the **outer ring** (second knob), c in the inspector (third knob, often the sound variant). In the inspector the main controls a, b and – where c is continuous – c are a row of **rotary knobs** (drag, mouse wheel or arrow keys; touch targets of at least 44 pt), level and further settings are sliders. Sections have clickable headers (Enter/Space folds them). Rhythm pucks also carry a **step ring** of dots that you click.

## 2. Getting started

**System requirements.** *Windows:* 10 or 11, 64-bit (x86_64; an ARM64 build is provided). *macOS:* Intel from 10.13, Apple silicon from 11. *Linux:* x86_64 or aarch64 with glibc 2.35 or newer, ALSA, OpenGL (EGL/GL) and an X11 or Wayland session. *Android:* 8.0 (API 26) or newer with OpenGL ES 3.0, interface for tablets (shortest screen side from 600 dp) and Chromebooks. Window size at least 760 × 480, 1280 × 800 or more recommended; an audio output device with an operating-system driver is enough. Recommended: a multi-core processor and 4 GB of memory or more (these are not measured limits). No internet connection is needed. The download page lists the requirements in detail.

1. **Start.** On first launch the "Welcome" window appears. Choose language (Automatic, Deutsch, English) and view level (Beginner, Advanced, Expert). Then:
   - **Empty table**,
   - **Idea (random table)**: builds a small, coherent table in the chosen key (File → "Idea: random table"; from Advanced on also "Idea with seed …": the same seed always builds the same table in the same key and scale),
   - **Start tour**: seven short steps,
   - **Lessons**: guided learning (chapter 18),
   - **Templates**: the first six templates of your view level as buttons (e.g. First beat) and **All templates …** for the gallery (chapter 3),
   - **Recently opened**: up to five files, one click opens them,
   You can reach the window later via Help → Welcome; `Esc` closes it.
2. **Check the sound.** Press the space bar. If you hear nothing, open Settings (`Ctrl+,`) → Audio (chapters 16 and 21).
3. **Build a beat.**
   - Drag a **kick** from the bar at the bottom onto the table (or click it; it lands on a free spot).
   - Click the kick on the table: the inspector opens on the right. Click dots in the step ring (on the puck or in the inspector) to set steps; dragging across several dots draws a pattern.
   - Add a **hat** and a **snare**. "Randomise" (⚄) in the inspector produces a random pattern.
   - Drag on the **rim** of a puck to turn the main knob, on the **outer ring** for the second.
4. **Melody.** Add a **bass** and an **arp**. Both follow key and scale (toolbar at the top). Move a **delay** or **reverb** close to them: the line changes and the cables follow automatically.
5. **Save.** `Ctrl+S` asks for location and name the first time and writes a `.ptbl` file.

## 3. Layout of the window

```
+--------------------------------------------------------------------------+
| Menu bar: File  Edit  View  Table  Help                                  |
+--------------------------------------------------------------------------+
| Toolbar: play/pause, rewind, record | tempo, tap | key, scale, chords |   |
|   undo, redo, cables, bank, mixer, all | volume, meters, CPU, level      |
+--------+-----------------------------------------------+-----------------+
| Bank   |                                               | Side panel:     |
| (left, |                  T A B L E                    | Inspector,      |
| from   |                                               | Mixer, Scenes,  |
| Adv.)  |                                               | Motion, MIDI,   |
|        |                                               | Lessons,        |
|        |                                               | History         |
+--------+-----------------------------------------------+-----------------+
| Puck bar: Sources | Tone | Room | Modulation                              |
+--------------------------------------------------------------------------+
```

- **Menu bar:** chapter 15. At the top right are a spinner (a background job is running), a `?` button (keyboard shortcuts) and the table name.
- **Toolbar:** one row: ▶/▮▮ play and pause, |◀ rewind, ● WAV recording; tempo (70–180 BPM) with "Tap"; key, scale, chord progression; undo and redo; "Cables" (cable mode), "Bank", "Mixer" (depending on level), "All" (show everything), side panel on/off; overall volume with two level meters. If the window gets too narrow, groups move into the **…** menu at the end of the row (first undo/redo, then the view buttons, then the volume) – the bar never wraps. The **volume slider** applies to every table and scene: templates, loaded tables and scene changes do not change it, and the value is saved with the program.
- **Status bar** at the very bottom: a yellow ⚠ "No audio device" on audio errors (the display keeps running without sound), CPU load, the base latency of the audio buffer ("Latency ≈ n ms"), warnings "Load too high" or "Many pucks", with patterns of different lengths a ⟳ showing the time after which all patterns start over together; on the right the selection of the **view level**.
- **Table:** the work surface. When it is empty a hint is shown.
- **Collapsing:** the side bar and the puck bar can be folded away with the arrow at their edge (on narrow windows below about 1000 points the side bar starts folded). If the puck bar is wider than the window, scroll with the mouse wheel, swipe or the arrows at the edges.
- **Look:** the accent colour follows the selected puck; light/dark is set in Settings → Appearance. On tablets all buttons are at least 44 points tall; "Reduce motion" turns the animations off.
- **Puck bar** at the bottom with four tabs: **Sources**, **Tone** (filter, distortion, dynamics, slave), **Room** (echo, reverb, chorus & co.), **Modulation**. It shows what the view level allows. Click pucks or drag them onto the table.
- **Side panel** on the right: an icon strip at its edge (tooltip = name). At the top the work areas – **Puck** (inspector), **Mixer**, **Scenes** (with song), **Motion**, **MIDI** –, below them **Lessons** and **History** (chapter 5 shows from which level); the arrow at the very bottom folds the panel away. The **Puck** area shows a header with the name and the quick actions (mute, bypass, solo, duplicate, to the bank; on tablets and short windows it scrolls with the content to leave more room for the knobs, and only the sub-tabs stay fixed), below it the sub-tabs **Tone** (knobs, level, envelope, sample/VST), **Rhythm** (step grid, notes, step properties), **Output** (**Modulated** for modulators) and **More** (properties); only what applies to the puck and the level is shown. With no selection it shows table name, number of pucks and the template gallery, with several selected duplicate, mute, delete, to the bank.
- **Bank** on the left (from Advanced, key `B`): stored groups of pucks.
- **Messages** appear as coloured notes at the bottom right and fade after a few seconds.
- **Template gallery** (File → Load template …): 25 templates and the *Empty table*, in three sections by view level, all cards the same size (the description is cut to three lines, the full text is in the tooltip). A template replaces the current table (unsaved changes are asked about first). A template's level is the view in which everything in it can be operated – it never triggers the "Switch view?" hint.
  - **Beginner** (beginner pucks only, no names or groups, original sound variants): *First beat*, *Beat and bass*, *Pad and arpeggio*, *Chill chords*, *Arpeggio in the echo*, *Dirty bass*, *Sunrise*.
  - **Advanced** (styles with sound variants, groups, sidechain and effect chains): *Techno starter*, *House (sidechain, FM, stutter)*, *Lo-fi*, *Dub*, *Drum and bass*, *Synthwave*, *Trap*, *Funk and disco*, *Chiptune*.
  - **Expert** (Eurorack modules, modulator targets, ducking, polyrhythms): *Ambient pad*, *Electro*, *Minimal*, *Eurorack workshop* (patched by hand), *Generative machine*, *Polyrhythms*, *Glitch*, *Dub techno*, *Resonance lab*.
  - All tables are built so that the automatic cabling is right: drums on the left, melody rows on the right, effects further in than their source, modulators right next to their target.

## 4. Working on the table

### Mouse

| Action | Effect |
|---|---|
| Drag a puck from the bar onto the table (or click it) | create a puck; while you drag, the table already shows a semi-transparent **preview** under the pointer: the puck at its real size with its knob arcs, the dashed **range circle**, the connection the puck would get, and pucks that would switch over to it. It lands exactly there (with a finger the name appears above the circle, because the finger covers the puck) |
| Drag a puck by its **body** | move (with a selection: all selected move together; the master stays put) |
| Drag on the **rim** of the puck | main knob (a) |
| Drag on the **outer ring** | second knob (b) |
| **Mouse wheel** over a puck | main knob; over the outer ring second knob; `Shift` = fine |
| Click a **dot of the step ring** | step on/off; dragging across several dots draws |
| Click a **bar tab** under the ring | shows that bar of a long pattern |
| Hover briefly over a puck: **button strip** | **S** solo (sources), **M** mute, **B** bypass (effects), **✕** delete (not on the master) |
| **Right-click** a puck (without dragging) | delete the puck (master stays); Undo brings it back |
| Drag on **empty space** | selection rectangle; `Shift` or `Ctrl` adds |
| Click a puck with `Shift` or `Ctrl` | extend or shrink the selection |
| Drag with the **right** or **middle** button, or `Space` + drag | pan the table |
| Mouse wheel on empty space, `Ctrl`+wheel (anywhere), `+` and `-` | zoom (around the pointer) |
| Drag a puck (or selection) from the table onto the bar | delete; with the bank open (from Advanced): copy to the bank |
| Drag the **socket** under a puck (cable mode) | lay a cable (chapter 9) |
| Drag an audio file onto a sample/slicer/granular puck | assign a sample (chapter 12) |
| Drag a `.ptbl` or `.json` file onto the window | open the table |

### Touch (tablets)

On touch screens (Android tablets, Windows touch) the handles get bigger; once a finger has been used, the **Multi-select** button appears at the bottom left (it replaces the Shift key: tapping selects several pucks).

| Gesture | Effect |
|---|---|
| Drag one finger on empty space | pan the table |
| **Hold** a finger on empty space (about ½ s without moving; a ring shows progress) | pull out a selection rectangle |
| **Two fingers**, apart/together | zoom; moving two fingers pans the table |
| Two fingers **over a puck**: **rotate** | main knob (a) |
| Two fingers over a puck: **spread** or pinch | second knob (b) |
| **Hold** on a puck's socket | removes that puck's own cables |
| Dragging a cable | the cable end sits above the finger so you can see it |
| Quick swipe left in the **bank** | remove the entry ("Undo" brings it back) |

A two-finger gesture is one undo step.

### Keyboard mode for cables (`V`)

With a puck selected you can cable without a mouse: `V` starts the mode (from Advanced), **arrow keys** or `Tab` choose the target (neighbouring pucks, master, Auto), `Enter` connects, `+` adds an extra cable, `Del` removes an own cable to the chosen target, `Esc` cancels. Every step is announced (message bar and screen reader); a preview cable appears on the table.

### Screen reader and keyboard

Each puck is its own element for screen readers with name, type, knob values, target and selection state; the table has a summary (number of pucks, tempo, key, selected puck). The `I` key announces the state and shows it as text; all messages also go through a live region. The tab order runs over the pucks (by position) and then through the side panel. Keyboard shortcuts keep working while a button has focus (not during text entry; Space, Enter, Tab and arrows then belong to the button). `Esc` closes the topmost dialog. This has not been tested with a real screen reader (Orca, NVDA) yet.

### Selection

A click selects one puck, a rectangle several, `Ctrl+A` all, `Esc` clears the selection, `Tab` and `Shift+Tab` walk through the pucks. Arrow keys move the selection (10 units, with `Shift` 50, with `Alt` 2); with no selection they pan the table. `F` flies to the selected puck, `0` shows everything. Copy, cut, paste and duplicate (`Ctrl+C`, `X`, `V`, `D`) work on the whole selection; cables inside the selection are kept.

**Keyboard-only use:** `N` opens the command palette with "Create puck:" (type the puck name, `Enter`); `I` announces the state of the table; with a rhythm puck selected, `Q` and `W` move a step cursor back and forth and `E` toggles the step under it.

The full key list is in chapter 20 and in the program under Help → Keyboard shortcuts (`?`).

## 5. View levels

The level only changes what the interface offers – never the data. Pucks and settings above the chosen level stay on the table and keep sounding. You choose the level in the welcome window, in the toolbar, under View → View level, in Settings, or via the command palette. If you load a table that uses features above the chosen level (puck types, Expert properties, manual cables), a bar appears at the top: "This scene uses features from “…” on – switch view?" with **Switch** and ✕; it appears only once per table content and not in lessons.

| Level | Pucks in the bar | Further operation |
|---|---|---|
| **Beginner** | Kick, Snare, Hat, Bass, Arp, Pad, Chord · Filter, Delay, Reverb, Dist · LFO | knobs a/b/c, level, pattern (randomise, clear, length, swing), mute, solo, bypass, duplicate; key, scale, chord-progression choice; file, templates, export WAV and loop, WAV recording; scenes by keyboard |
| **Advanced** | additionally Noise, Fat, FM, Wave, Perc, Pluck, Modal, Granular, Slicer, Sample, VST · Auto-wah, Ping-pong, Pitch, Chorus, Flanger, Phaser, Tremolo, Crush, Stutter, Sidechain, Comp, Slave · Env, Random | mixer with limiter, Scenes tab with song, Motion, MIDI tab (play aids, assignments), History, bank, cable mode (`K`), chord progression and groove in the Table menu, note roll, envelope, step properties (chance, ratchets, hold, slide, accent), properties (name, colour, group, sound variants and extra knobs), command palette, export stems, recovery points, record notes |
| **Expert** | additionally Reso, Ring, LPG, Shift, Tape, Shimmer, Formant · Step CV, Follow, Gate, Touch | micro-timing per step, MIDI channel per puck, mod-matrix target, sidechain trigger, ducking, MIDI key actions, export MIDI file, notes on the table |

Keys for hidden functions (e.g. `K`, `B`, `A`) do nothing at a lower level.

## 6. The pucks

Knob names are shown in the inspector. In brackets: from which level the puck is in the bar (B = Beginner, A = Advanced, X = Expert).

### Master

| Puck | a | b | c |
|---|---|---|---|
| **MASTER** | tempo (70–180 BPM) | volume | swing |

### Sources

| Puck | Sound | a | b | c | Level |
|---|---|---|---|---|---|
| KICK | bass drum | hits | depth/decay | sound variant | B |
| SNARE | snare, clap | hits | decay | sound variant | B |
| HAT | hi-hat | hits | open | sound variant | B |
| PERC | tom, rimshot, cowbell, open hat, clave, conga, bongo, tambourine, woodblock | hits | tuning | instrument | A |
| NOISE | noise: hits, sweeps, risers, crackle, wind | hits | tone | sound variant | A |
| BASS | monophonic bass | notes | cutoff | waveform (sound variant) | B |
| FAT | fat unison synth | root | detune | cutoff | A |
| ARP | arpeggio on the scale | root | density | waveform (sound variant) | B |
| PAD | pad sound (chord) | root | brightness | tone | B |
| CHORD | chord stabs on the scale | root | chord | rhythm | B |
| FM | FM synthesis (bells, e-piano, basses) | root | index | ratio | A |
| WAVE | wavetable with continuous morph | root | morph | table | A |
| PLUCK | plucked string (Karplus-Strong) | root | decay | brightness (plus variant) | A |
| MODAL | marimba, bell, glass, tube via partials | root | decay | material (sound variant) | A |
| GRANULAR | cloud of sample grains | position | grain size | density | A |
| SLICE | sample slicer | slices | pitch | length | A |
| SAMPLE | plays an audio file in time | hits | start/pitch | mode | A |
| VST | VST3 instrument | root | density | – | A |

Notes: "hits" sets how many steps of the ring are filled (evenly spread, as long as you do not edit the pattern by hand). "Root" and "notes" pick the degree of the scale. Melodic sources follow key, scale and chord progression (switchable per puck with "follows the chord progression"). The pad needs no step ring: it holds one chord per bar.

### Effects

| Puck | Effect | a | b | c | Level |
|---|---|---|---|---|---|
| FILTER | low-, high- or band-pass (SVF and ladder) | cutoff | resonance | type | B |
| AUTO-WAH | filter that wanders by itself | rate | depth | base frequency | A |
| FORMANT | vowel filter A–E–I–O–U | vowel | sharpness | mix | X |
| LPG | low-pass gate | sensitivity | decay | character | X |
| RESO | resonator: turns noise into tonal sounds | root | decay | mix | X |
| DIST | distortion (soft, hard, wavefolder, Chebyshev) | drive | tone | type | B |
| CRUSH | bitcrusher with downsampling | bits | downsample | mix | A |
| RING | ring modulator | frequency | mix | carrier | X |
| SHIFT | frequency shifter | shift | mix | feedback | X |
| PITCH | pitch up to ±1 octave (harmonizer with mix) | pitch | mix | fine | A |
| COMP | compressor | threshold | ratio | makeup | A |
| SIDECHAIN | pumps to the beat of the kick(s) | depth | release | – | A |
| DELAY | tempo-synced echo | time | feedback | – | B |
| PING-PONG | echo between left and right | time | feedback | mix | A |
| TAPE | tape echo with ageing | time | feedback | age | X |
| STUTTER | beat repeat | slice | frequency | duration | A |
| REVERB | reverb (Dattorro plate) | amount | damping | – | B |
| SHIMMER | reverb with an octave in the feedback | mix | shimmer | interval | X |
| CHORUS | doubles and slightly detunes | rate | depth | mix | A |
| FLANGER | jet sound | rate | feedback | mix | A |
| PHASER | wandering notches | rate | depth | mix | A |
| TREMOLO | tremolo and auto-pan | rate | depth | auto-pan | A |

Delay (and ping-pong, tape) snap to note values (1/16, 1/8, dotted 1/8, 1/4, dotted 1/4, 1/2). **Bypass** (effects only) lets the signal pass the effect; **Mute** silences everything that runs only through this puck, without changing the cables.

### Modulators

A modulator moves a knob of its target puck (the nearest one, or the cable target). From Expert on, the entry "target knob" (mod matrix) in the inspector decides which knob.

| Puck | Effect | a | b | c | Level |
|---|---|---|---|---|---|
| LFO | periodic movement (sine, triangle, saw, square, sample & hold; optionally synced to the beat) | rate | depth | – | B |
| ENV | envelope, opens on every hit of the sources in its target | decay | depth | attack | A |
| RANDOM | random (sample & hold) every few steps | rate | depth | smoothness | A |
| STEP CV | step sequencer: one value per step | depth | glide | range | X |
| FOLLOW | follows the loudness of the sources in its target | response | depth | sensitivity | X |
| GATE | skips steps of the target (probability, divider) | probability | divider | offset | X |
| TOUCH | aftertouch/MPE pressure of the keyboard as modulation | depth | response | source | X |

### Slave

| Puck | Effect | a | b | Level |
|---|---|---|---|---|
| SLAVE | sub-mix: volume and mute for everything attached | volume | pan | A |

Every slave has a **key** 2–9 (selectable in the inspector). `Ctrl` plus that number key mutes it; `Ctrl+1` mutes the master. At most eight slaves.

## 7. Sound variants

Many sources have several sound variants. In the inspector you pick the variant in the **Sound variant** box; below it, where the variant provides one, a knob controls the character within the variant (depending on the variant *harmonics amount*, *pulse width*, *detune*, *resonance*, *FM index*, *width*, *length*, *brightness*, *tremolo depth* or *beating*; column "Rest of c" of the engine table in STATUS.md). Internally, knob c divides the range 0…1 into equally wide bands (one variant per band); picking in the box sets c to the middle of the band. For **FAT** and **CHORD**, c means something else (cutoff and rhythm); there you pick the variant in the inspector section "Properties" (from Advanced).

The display next to the c knob on the table and in the inspector always shows the name of the variant; for **FILTER** these are the six types (SVF and ladder, each low-, high-, band-pass), for **SAMPLE** the six modes.

| Source | Variants (before “‖”: reachable through the c band; after “‖”: selectable in the list only) |
|---|---|
| KICK (14) | 808 sub · 909 · Techno punch · Acoustic · Hard kick · Sub boom · Lo-Fi · Electro tight ‖ Gabber · Trap 808 · Hip-hop boom · Click kick · Dub kick · Rumble kick |
| SNARE (14) | Analog · 808 · 909 · Clap · Rimshot · Acoustic · Gated · Lo-Fi ‖ Trap snare · Brush · Cross stick · Reverse snare · Industrial · Piccolo |
| HAT (13) | 808 (metallic) · 909 (metallic) · Noise hat · Trap tick · Shaker · Ride · Lo-Fi · Pedal chick ‖ Tight closed · Open sizzle · Cabasa · Ride bell · Gated hat |
| PERC (16) | Tom · Rimshot · Cowbell · Open hat · Clave · Conga · Bongo · Tambourine · Woodblock ‖ Agogo · Triangle · Guiro · Taiko · Timbales · Finger snap · Water drop |
| NOISE (14) | White · Bandpass (classic) · Pink · Brown · Sweep up · Sweep down · Riser · Vinyl crackle · Wind ‖ Crash · Zap · Rumble · Steam · Radio static |
| BASS (14) | Sub sine · Saw + sub · Square + sub · Reese · Acid (303) · FM bass · Saw stack · Pluck bass ‖ Sub reese · Wobble · Donk · Moog ladder · Funk slap · Detuned square |
| ARP (14) | PWM pulse · Square + saw · Saw detune · Supersaw pluck · Bell arp · Triangle · Sine · Chip ‖ FM pluck · Organ · Sync lead · Marimba · Vocal (formants) · E-piano |
| PAD (10) | Warm drone · Strings ensemble · Analog · Choir (formants) · Glass ‖ Ice · Abyss · Sweep · Tape strings · Morph |
| FM (14) | Sub bass (1:0.5) · E-Piano (1:1) · Organ (1:1.5) · Flute (1:2) · Bell (1:3) · Marimba (1:4) · Metal (1:5) · Glass/gong (1:7) ‖ DX bass (1:1) · Wurli (reed piano) · Brass · Bell pad (soft) · Clav (funky) · Slap bass (FM) |
| FAT (8) | Supersaw (7) · Classic (5 saws) · Hoover · Pulse stack (PWM) ‖ Trance lead · Growl · Hyper detune · Reese stack |
| WAVE (9) | Classic · Organ · Vowel · Glass · Digital ‖ Vowels 2 · Sync · Resonance · Reed |
| PLUCK (10) | Nylon guitar · Harp · Steel string · Muted (palm mute) · Kalimba · Sitar ‖ Banjo · Electric guitar (clean) · Harpsichord · Koto |
| MODAL (14) | Marimba · Vibraphone · Bell · Glass · Tube (chime) · Steeldrum · Gong · Xylophone ‖ Tubular bells · Music box · Singing bowl · Gamelan (saron) · Triangle · Handpan |
| CHORD (8) | Stab · Organ · Keys (FM e-piano) · Super (3 saws) ‖ Pluck (plucked synth) · Pad (soft) · Brass stab · Choir (aah) |

New variants (after “‖”) are selected only in the **Sound variant** list; knob c then acts as the variant's character control. Saved scenes and motion on c therefore sound the same. For WAVE, tables 0–4 (Classic … Digital) are reachable through c, tables 5–8 through the list.

More variants via c on effects: **DIST** soft · hard · wavefolder · Chebyshev (with Chebyshev, drive means the amount of overtones); **RING** sine · triangle · square · saw; **LPG** volume only · both · filter only; **SHIMMER** interval +12 · +19 · +24 · −12 semitones. **FILTER**: the engine knows six zones of c (boundaries at 0.18 · 0.34 · 0.50 · 0.67 · 0.84): SVF low-pass, SVF high-pass, SVF band-pass, ladder low-pass, ladder high-pass, ladder band-pass.

New effect variants (Inspector → Sound → *Variant*, tab *More* for fine controls): **FILTER** notch · peak · comb (+/−) · low-pass 24 dB; **DIST** tube · rectifier · tape saturation · triangle fold; **DELAY** tape echo · dub · ducked · dotted; **REVERB/SHIMMER** rooms studio · ambient · dark hall · tunnel, shimmer intervals +7 · +17 · −5 · −24; **RESO** fifths · major · minor · drum head; **FORMANT** bass · dwarf; **PHASER** up to 12 stages; **CHORUS** 6 voices; **TREMOLO** saw down · saw up · pulse · random; **FLANGER** triangle; **AUTOFILTER** notch · peak; **CRUSH** dither · soft · µ-law; **LFO** smooth random · steps · exponential · skewed triangle; **GRANULAR** windows Blackman · narrow Gaussian · asymmetric · square. Without a selection all effects sound as before.

### Extra knobs (inspector → Properties, from Advanced)

- **Drums and noise** (kick, snare, hat, perc, noise): *kit* (clean / clear / warm / lo-fi), *saturation*, *humanize*, *decay*, *stereo width*, *tuning* (±12 semitones), *pan*, *length*.
- **FAT and PAD:** *unison width*. **CHORD:** *voicing* (lead / drop 2 / wide) and *fixed chord* (otherwise via b).
- The engine knows further options (e.g. reverb room, delay mode) and reads them from the file, but there are no knobs for them yet (**planned**).

## 8. Patterns, notes, envelope

In the inspector (section **Rhythm**, for pucks with a step ring):

- **Step grid** with all steps; the playback position has a white outline, the selected step is blue.
- ⚄ **Randomise** (random pattern), ◀ ▶ **shift**, **Clear**, **Automatic** (back to the pattern derived from the "hits" knob).
- **Length** 2 to 64 steps; with multi-bar patterns every puck runs its own length, and several pucks can run against each other (polyrhythm).
- **own swing:** a puck can have its own swing instead of the master swing.
- **follows the chord progression** (from Advanced).

Section **Notes** (from Advanced, for melodic sources): note roll with the pitch per step; clicking and dragging sets notes (and switches the step on). "Reset notes" and ⚄ "Random melody". For the **slicer**, the value per step is the number of the slice.

Section **Envelope** (from Advanced, for sources with an envelope): attack, decay, sustain, release with a curve picture; "Default envelope" resets.

Section **Step properties** (from Advanced): for the selected step *chance* (0–100 %), *ratchets* (repeats within the step), *hold* (note length in steps), *slide* (tie, for monophonic sources), *accent*; from Expert on *micro-timing* (offset in percent of a step). "Clear chance/ratchets" and "Clear hold/slide/accent" reset them.

Section **Properties** (from Advanced): *name*, *colour*, *group* (1–8, for the stem export), sound variant and extra knobs; from Expert on *MIDI channel* (all or 1–16), for modulators the *target knob*, for sidechain the *trigger*, for sources and effects *ducked by* (a source whose hits make this puck quieter, with *depth*).

## 9. Cabling

- **Automatic (proximity):** a source and an effect send their signal to the nearest effect within reach, otherwise to the master. A modulator acts on the nearest puck. Loops are not possible.
- **By hand:** **Cable mode** (key `K` or the "Cables" button, from Advanced) shows a **socket** under every source and effect. Drag it onto an effect, slave or the master: a fixed cable is made, independent of distance. With `Shift`/`Ctrl` on release, **another cable** is added (or removed if it already exists). Right-click on the socket removes all cables of that puck.
- **In the inspector:** section **Output** (for modulators **Modulates**): "Target" = Automatic, Master, a puck, for modulators also "No target"; in cable mode also "Another cable …" and the list of extra cables.
- **Remove custom cables** (Table menu) returns to automatic connection.
- In cable mode only what is plugged counts; a puck without a cable then has no target by the proximity rule.

## 10. Key, scale, chord progression, groove

- **Key** (C to B) and **scale** are chosen in the toolbar or in Table → "Key and scale …". Scales: minor pentatonic, major pentatonic, natural minor, major, Dorian, Phrygian.
- **Chord progression** (toolbar, Table → Chord progression …): Off, I–V–VI–IV, VI–IV–I–V, I–VI–IV–V, i–VI–III–VII, i–VII–VI–V, II–V–I–I or "Custom …" (up to eight chords, degrees I–VII, one chord per bar). Melodic sources follow it, except pucks with "follows the chord progression" switched off.
- **Groove** (from Advanced, Table → Groove …): Off (swing only), MPC 54 %, 58 %, 62 %, 66 %, Shuffle (triplet), Loose (Dilla-like), Humanize (fixed random), with an amount. The groove shifts hits slightly; it also applies in the export.
- **Swing** is set by the master puck (knob c); single pucks can have their own swing.

## 11. Scenes, song, motions, bank, mixer, stage

### Scenes and song
Eight scenes store knob positions, mute and bypass state and patterns. Keys: `1`…`8` recall a scene, `Shift+1`…`8` store one. In the **Scenes** tab (from Advanced): each scene has "Save", a click recalls it, a double click renames, ✕ empties it; **Crossfade** immediately or over a few bars (the knobs glide). The **song** (from Advanced) chains scenes with lengths (bars), optionally as a loop; "Play song" starts it, and "Record song" (below it) plays it from the start while recording it as a WAV file. With "Loop" switched off, playback stops by itself after the last bar and jumps back to the start; a running WAV, note or motion recording is ended at that moment (the WAV file is saved). With the loop on, the recording runs until you press "Stop song recording".

### Motions
**Record motion** (`A`, from Advanced; or Motion tab → "● Record"): turn knobs during the recording; after the chosen length (1–8 bars) the movements keep playing as a loop. In the list a tick switches a motion on or off and ✕ deletes it; clicking the name opens the **curve editor**: click adds a point, dragging moves it, right-click deletes. Knobs driven by motions are not changed by scene recall.

### Bank
The **bank** (left, `B`, from Advanced) stores pucks with their settings: select pucks and use "To the bank" in the inspector (or Table menu → Selection to the bank). Drag entries onto the table to insert them; right-click an entry: rename, assign a group, "Overwrite with selection" or remove. Search field and group filter; at most 48 entries. At the bottom **Export** (all entries as `patchtable-bank-<date>.json`) and **Import** (adds; duplicates and invalid items are skipped). The file format is JSON (puck packages in scene format v4); entries with a sample or VST are not shareable and are missing from the export. The bank is stored in the data folder and applies to all tables.

### Mixer
**Mixer** tab (from Advanced): loudness (LUFS, short-term) and peak, limiter at the output, per channel a colour dot, **M** (mute), **S** (solo, sources only), level knob and level meter; the master channel is at the end.

### History
Undo/redo (`Ctrl+Z`, `Ctrl+Y`) remembers up to 100 steps; changes that belong together (one mouse gesture, one wheel run, knob moves) are one step. The **History** tab (from Advanced, also `Ctrl+Alt+Z`) lists the steps; a click jumps to that state.

### Stage
**Stage** (key `P`, View → Stage): a performance view with big scene buttons (only filled scenes), play/pause, tempo, bar and per channel a level knob and mute. `Esc` closes it.

## 12. Sampler and VST3 puck

### Sample, slicer, granular
These three pucks play audio files. In the inspector (sections **Sample**, and for granular also **Granular**):

- **Choose file …** or drag an audio file onto the puck. Readable: WAV, AIFF, FLAC, MP3, OGG/Vorbis and AAC/M4A, up to 10 minutes, mono or stereo (multichannel is mixed down to stereo).
- Built-in sounds to click: *clap*, *rim*, *tom*, *chime*, *kit* (sample/slicer/granular start with clap or kit). Own samples appear under "Own samples". A waveform shows the sample, below it name, sample rate and length.
- **SAMPLE:** a = hits, b = start/pitch (pitch ±24 semitones), c = mode. The engine knows six modes in six bands of c: **one-shot, loop, gate** (sounds while the step is held), **reverse, ping-pong, random start**. Pitch follows the steps only when a note degree is set for the step (or when playing via MIDI).
- **SLICE:** a = slices (2–16), b = pitch (±12 semitones), c = length of the slice (8–100 %). You set the slice number per step in the note roll; without a value the slices run in order. With MIDI: key from C2 = slice 0, 1, 2 …
- **GRANULAR:** a = position in the sample, b = grain size (15–400 ms), c = density (2–60 grains/s); in the **Granular** section *pitch* (±24 semitones) and *spread*.
- The **envelope** (Envelope sub-section in the Sample section) sets attack and release; without an own envelope there is a short attack (2 ms) and release (30 ms) against clicks. With "Own envelope" you start from exactly these values; it is kept when saving and loading.
- Samples are **stored in the table** (`.ptbl`). Tables are exchanged as files; a table with its own samples is correspondingly larger.

**Waveform and editing.** You can zoom the waveform in and out. On it you drag the points **Start** and **End** and, for loop modes, **Loop start** and **Loop end**; with the slicer you drag the slice marks, a click on a slice plays it, **Find loop** suggests loop points with matching surroundings. **Edit** offers All/Selection (range), **Normalize**, **Trim** (to the range) and **Reverse**; "Undo edit" takes back the last step (its own stack – sample data is not in the history). If several pucks share the same sample, a change applies to all of them (a note gives the number). **Audition** plays the puck through the engine (hold for gate and loop modes). The **Settings** section holds all fine values of sample (`sm_*`), slicer (`sl_*`) and granular (`gr_*`): start, end, loop, direction, pitch, play style, level, pan and more.

### VST3
The **VST** puck plays the notes of its step ring (and MIDI playing) in a **VST3 instrument**. In the inspector, section **VST3 plugin**:

1. **Search**: scans the standard folders (Windows `%CommonProgramFiles%\VST3`, `%LOCALAPPDATA%\Programs\Common\VST3`; macOS `/Library/Audio/Plug-Ins/VST3`, `~/Library/Audio/Plug-Ins/VST3`; Linux `~/.vst3`, `/usr/lib/vst3`, `/usr/local/lib/vst3`) and the folders entered under Settings → Paths – in a **separate process** (the app starts itself in scanner mode; a crashing plugin does not take the app down) and with a progress display. The result is cached. Alternatively **Choose file …** for a single `.vst3`.
2. Click a plugin in the list (filter by name or vendor; "Include effects" shows effect plugins, which receive silence at their input): it loads in the background; the load state is shown above ("Loading plugin …", "Plugin loaded", "Loading failed" with the reason).
3. **Assign knobs**: choose which parameters the puck's knobs a, b and c control.
4. The **parameters** of the running plugin appear as a list with sliders (with search field, "Reset to default", up to 64, not read-only). The **plugin state** is stored in the table when you save; "Apply state" writes it immediately, **Save state …** and **Load state …** write it to a file or read it from one.
5. **Open editor**: opens the plugin's own interface in a window of its own. This exists on Windows and Linux/X11; on macOS it says "The editor opens in its own window – not available in this version" (use the parameter list instead). Plugins without an interface say so.

Limits: a plugin crash while playing can take the program down; no latency compensation, no aux buses. The pitch wheel (channel) is passed to the plugin as MIDI controller 129 (range ±2 semitones, as in the VST3 standard), per-note MPE is not. **Tables with VST pucks cannot be passed on as a JSON v4 file (the plugin itself is never in the file).**

## 13. MIDI

### Inputs
Settings → MIDI: tick inputs ("Search again" after plugging in a device). Devices that are entered but not connected are shown grey and re-connected every few seconds. Without an audio device MIDI is off.

### MIDI tab (from Advanced)
- **Computer piano** (A W S E D F T G Z H U J, one octave from C4): plays the selected puck or a fixed target (selection box). The letter keys then belong to the piano; shortcuts such as `M` or `S` rest. The piano runs through the same play aids as a MIDI keyboard.
- **Play aids:** *mode* **Normal**, **Hold** (notes stay) or **Arpeggio** (rate 1/8, 1/16, 1/32; direction up, down, up and down, random); **chord** mode (Off, triad, seventh, sus2, sus4, fifth, octave – in key from key and scale); the name of the held chord is shown.
- **Record notes** (Table menu, command palette, MIDI tab; from Advanced): with the clock running, played notes land on the sounding step of the selected puck (optionally "Clear pattern first"); with the clock stopped it is **step entry** (→ rest, ← back, `Esc` ends; the next step is shown in the side panel, not yet on the puck). Drum hits switch steps on, accent from velocity 100. The whole recording is one history step.
- **Knob assignments:** pick puck, knob (main, second, third, level), channel and CC and press **Assign**, or press **Learn** and turn the controller. Assignments are stored with the table; ✕ removes them.
- **Key actions** (from Expert): assign a note or CC to an action (play/pause, rewind, scene n, next/previous scene, mute, solo, master mute/slave n mute, undo, redo, record, tap tempo, key, limiter), also with **Learn**.
- **Follow knobs:** a CC turns the currently selected puck (main knob, second, third, level); setting per CC on/off.
- **Follow MIDI clock / send MIDI clock**, **program change recalls scenes** (program 0–7).
- Channel 10 plays like General MIDI drums on the first matching puck or the selected one. The **MIDI channel** of a puck can be set from Expert on. Aftertouch and CC 74 control TOUCH.
- **Send notes** (Settings → MIDI): sends the patterns of the pucks as MIDI notes in time with the engine to the chosen **MIDI output** (same calculation as the MIDI file export: swing, groove, probability, ratchets, GATE, mute). The sequence is rebuilt on every change. **Send MIDI clock** sends the clock to the same output.
- **Key by note:** keys below a selectable note (or all notes of a chosen channel) change the key of the table instead of playing sounds; optionally only at the start of the next bar.
- *Pitch-bend range:* ±1…48 semitones (default 2). The wheel bends bass, arp, pad, FM, fat, wave, pluck, modal, chord as well as sample, slicer and granular (not the drums). MPE controllers are detected by their MPE configuration: bend, pressure and slide (CC 74) then apply per note (range ±48 semitones or as the controller reports it); the master channel uses the configured range. In the melodic sources aftertouch raises the level (up to +3.5 dB) and slide opens the highs. With the VST puck only the channel wheel is passed to the plugin. *MPE:* Automatic (default: as soon as the controller turns MPE on), On (always; master channel 1, members 2–15) or Off (bend, pressure and slide apply per channel).

## 14. Recording and exporting

**Live WAV recording** (`R` or ●): writes the output as a 32-bit float WAV into the export folder (Settings → Paths, default `Documents/Patchtable/Export`), file name from table name and time stamp; starts the clock if it is stopped. `R` again stops. If the table is shareable (no sampler/VST pucks), Patchtable appends the table as it was at the start of the recording as its own `sona` chunk after the audio data of the WAV file (players and DAWs skip it). Such a WAV file can be loaded again as a table with File → Open or by dragging it onto the window (when it does not land on a sample puck).

**Export** (File → Export): renders the table offline and deterministically (same scene gives the same file). Tabs in the export window:

| Kind | Content | Options |
|---|---|---|
| **WAV** | mix | bars (1–64), tail (0–12 s), bit depth (16, 24, 32 float), sample rate (44100, 48000, 96000), "Normalise to −1 dBFS" |
| **Loop** (seamless) | the bars, tail folded back, with loop markers | as WAV (without tail) |
| **Stems** (from Advanced) | one file per puck, plus `mix.wav` and `info.txt` | additionally "Per group instead of per puck", "Pack as ZIP", "Write effect returns" (sources are written dry, plus one return stem `returns-NN-<name>.wav` per effect with only the effect part; sources plus returns add up to the full mix; takes longer, one pass per effect); the target is a folder |
| **MIDI** (from Expert) | patterns as Standard MIDI file (type 1, drums on channel 10, swing and groove, accent, hold, ratchets, chord progression, probability, GATE) | bars (1–64) |

Defaults: 8 bars, 4 s tail, 24 bit, 48000 Hz, normalise on. The result shows duration and loudness (LUFS). *Not in the window yet (the engine can do it):* multichannel WAV, level matching to LUFS.

## 15. Menus

**File**
- New (`Ctrl+N`), Open … (`Ctrl+O`), Recently opened (list, up to 12 entries)
- Save (`Ctrl+S`), Save as … (`Ctrl+Shift+S`)
- Load template … (gallery), Idea: random table, Idea with seed … (from Advanced)
- Export: WAV …, Stems … (from Advanced), Loop (seamless) …, MIDI file … (from Expert)
- Recovery points … (from Advanced), Check missing files …
- Quit (`Ctrl+Q`)

**Edit:** Undo (`Ctrl+Z`), Redo (`Ctrl+Y`), Cut, Copy, Paste, Duplicate, Select all, Delete (`Del`); from Advanced History (`Ctrl+Alt+Z`) and Command palette … (`Ctrl+K`); at the bottom Settings … (`Ctrl+,`).

**View:** Full screen (`F11`), Show all (`0`), Zoom in (`+`), Zoom out (`-`), Window size (1280 × 800, 1500 × 900, 1920 × 1080), Interface zoom (80–200 %), View level, Mixer, Bank, Stage, Help texts (tick), Hints on the table (tick).

**Table:** Key and scale …; from Advanced Chord progression …, Groove …, Scenes, Motions; from Expert Notes on the table …; Cable mode (`K`), Remove custom cables, Selection to the bank, Record notes (MIDI/piano).

**Help:** Help and help texts (`F1`), Keyboard shortcuts (`?`), Lessons, Tour, Welcome, Check audio latency … (opens Settings → Audio), Report a problem … (a report to copy and paste into a GitHub issue; it contains neither table nor audio, and nothing is sent by itself), Website (submenu; opens only reference pages in the default browser, the app itself does not need them: Download and new versions, Changelog, Learn (course), Contact), About Patchtable, Licences … (the licence of Patchtable, GNU GPL version 3 or later, and the licences of the bundled third-party components; with a button to the source code on GitHub).

**Command palette** (`Ctrl+K`): search field; all words must occur in the command; arrow keys and `Enter`. Contains only commands of the chosen level, plus every scene (recall/store) and every template.

**Full screen and window:** `F11` toggles full screen; Settings → Appearance → "At start" (window, maximised, full screen). Window position and size are remembered.

**Custom window bar:** Patchtable draws its own window frame. The menu bar is the title bar: dragging an empty spot moves the window, a double click maximises or restores it. To the right of the `?` are the buttons Minimise, Maximise/Restore and Close (Close asks first if there are unsaved changes). Resizing works on all edges and corners. If you prefer the operating system's frame, switch it on under Settings → Appearance → "Use the operating system's window frame" (takes effect at the next start). Android has no windows, so this does not apply there.

## 16. Settings

`Ctrl+,` or Edit → Settings …. Six tabs:

- **Audio:** *audio system* (host, e.g. WASAPI, CoreAudio, ALSA), *output device*, *sample rate*, *buffer size* (64–2048; "Default" = the device's default), *audio threads* (Automatic or 1–8 CPU cores for sound processing – helps big tables avoid dropouts; the sound is identical regardless of the number; Automatic is 1 on Android), *sound quality* (*High* = full quality, the default on computers; *Balanced* = the default on Android, reverb with simpler interpolation and calmer modulation – barely audible, noticeably less load; *Economy* = additionally simpler interpolation inside the reverb tank, for weak tablets and big tables), "Apply and restart audio"; *limiter at the output*; *overall volume*; display of dropouts (xruns), load and frames drawn per second. Small buffers give low delay but crackles on weak machines.
- **MIDI:** inputs (list, "Search again", enter a device name by hand), knob follow (own assignments, follows the selection, both), follow and send MIDI clock, **Send notes** with **MIDI output** (a choice or "first available"), **Key by note** (Off, "Keys below C1/C2/C3/C4" or one channel 1–16; optionally only at the next bar), program change recalls scenes, computer piano, pitch-bend range (no effect for now).
- **Paths:** folders for **tables**, **samples**, **exports** (empty = `Documents/Patchtable`, or `Samples` and `Export` inside it); **VST3 search folders** in addition to the usual ones.
- **Appearance:** *language* (Automatic, Deutsch, English), *colour scheme* (dark, light), *interface size* (0.6–2.5), *view* (level), *at start* (window, maximised, full screen), "Show help texts on hover", "Show hints on the table", "Single window" (files open in the running Patchtable; takes effect at the next start), "Use the operating system's window frame" (instead of the custom title bar; takes effect at the next start), "Less motion (no flights and flashes)". The size also changes font and symbols.
- **Network:** program version (check at start, self-update); details in chapter 19.
- **Save:** recovery after a crash, automatic recovery points (interval 10–3600 s, default 60), number of points (1–200, default 20), "Autosave writes into the file itself", "Make a backup copy (.bak) when saving"; below it the locations of `settings.json` and the data folder.

Settings live in `settings.json` (Linux `~/.config/Patchtable/`, Windows `%APPDATA%\Patchtable\`, macOS `~/Library/Application Support/Patchtable/`). A broken file is put aside (`settings.json.defekt`) and replaced by defaults.

## 17. Saving, files, recovery

- **Tables are `.ptbl` files** (scenes, song, motions, MIDI assignments, notes, own samples, VST states, preview image). Saving is atomic; when overwriting, `Name.ptbl.bak` is optionally made.
- **Open** (`Ctrl+O`, Recently opened, drag onto the window): `.ptbl` (also `.ptable`) and WAV recordings with an embedded table. Unsaved changes are asked about first (save, discard, cancel). Repairs and conversions while loading appear as notes. Scenes without a stored camera are fitted to the window; embedded Opus samples are read with a pure-Rust decoder, and anything that cannot be read shows up as the note "Samples missing or unreadable". A scene link (`…#s=z.…`) or the JSON text of a scene is pasted via File → "Paste scene link …".
- **Recovery:** Patchtable continuously writes a latest state and, at intervals, recovery points into the data folder (subfolder `recovery`). After a crash, the start asks "Restore last session?". File → Recovery points … (from Advanced) opens an earlier point as a new, unsaved document.
- **On quitting** with unsaved changes, Patchtable asks.
- **Notes** (Table → Notes on the table …, from Expert): free text up to 4000 characters in the table.
- **Start from outside:** `patchtable [file.ptbl]` opens the file after starting. With the setting "Single window" (default: on), a second start passes its argument to the running window and exits; with the environment variable `PATCHTABLE_MULTI=1` there is always a new window. For double click in the operating system to work, the association must be set up: **Settings → Appearance → "Link with the system (optional)" → "Link with the system"** (Windows and Linux, for your operating-system account only, no administrator; the file stays portable). "Remove link" undoes it; after moving the file choose "Switch to this file" once. Without the link you still open tables through File → Open or by dragging them into the window. For packages and installers see `BUILD.md`, `docs/packaging/`.

### Missing files

When you open a table, Patchtable checks that the files used by its sample and VST3 pucks are present. If something is missing, the “Missing files” window opens with a list of the affected pucks, and the pucks themselves show an orange warning triangle. For each entry click “Choose file …” (sample) or “Choose plugin …” (VST3) and pick the file on your computer. A replacement sample is also used for other pucks that had the same missing sample; a replacement plugin keeps its state and knobs. Until then a sample puck plays a built-in sound and a VST3 puck stays silent. You can open the window at any time via File → “Check for missing files …” or the command palette. Samples are normally stored inside the table, so they can only be missing if the file is damaged or incomplete. VST3 plugins are never stored in the table: they must be installed on the computer. For security, Patchtable only loads them from the plugin folders (Settings → Paths) or from files you picked yourself, and never searches other folders on its own.

## 18. Lessons, tour, badges

- **Tour** (Help → Tour): seven steps (Welcome, create pucks, turn knobs, set a pattern, start, inspector, keep learning); `Esc` ends it.
- **Lessons** (Lessons tab or Help → Lessons): three levels with 24 chapters and 95 lessons in all. In each level you first learn the basics and then every puck with all of its controls, variants and extra settings in detail:
  - *Beginner:* Your first table · Rhythm · Drum pucks in detail · Melody and sound · Melody pucks in detail · Effects and LFO in detail · Save and share
  - *Advanced:* Sources and effects · Synth pucks in detail · Samples, slicer and VST · MIDI and computer piano · Control and modulation · Modulators in detail · Effects in detail · Music and notes · Drums: extra controls and variants · Live and storage
  - *Expert:* Eurorack workshop · Eurorack settings · Modulation and dynamics · Expert modulators in detail · Rhythm and time · Stage and ensemble · MIDI for experts
- **Optional chapters:** *Samples, slicer and VST* and *MIDI* (Advanced) and *MIDI for experts* depend on audio files, plugins or devices that not everybody has. They are marked “(optional)” in the Lessons tab, do not count for “Continue with”, the progress number, “All lessons” and the level badges, and you can still do them any time. The MIDI lessons work without a MIDI device, using the computer piano.
- Each lesson has steps with text and a tip; the **goals** (e.g. "put a kick on the table", "set three steps") are checked on the table automatically by the program (✔ done, ○ open, ? not checkable); "Next" only works once the goals of the step are met. Some lessons end with a quiz. "Continue with …" leads to the next open lesson.
- **Badges** (Help → Badges …): First puck, First bar, Full table, Saved, Scene switcher, Motion, Wired, Student, Diligent (ten lessons), Expert and more. Loading a template or a table never unlocks badges: what is already on the table does not count, only your changes afterwards.
- Progress is stored locally only (nothing is synchronised or sent).

## 19. Offline

### Completely offline
Patchtable runs completely offline and sends **no telemetry**. Tables, bank, settings, lesson progress and badges are files on your device; you exchange tables as `.ptbl` files (or as WAV with an embedded table).

Only one thing goes onto the network: a look at the latest GitHub release at start (can be switched off) or on "Check now".

### Settings → Network → Program version
**Check for a new app version at start** (default: on; the app only asks the public version list of the latest GitHub release; if a newer version exists a notice bar with **Update now** / **Download** appears) with **Check now**. **Self-update (Windows and Linux):** Patchtable stays a single file. The option **Download and install new versions automatically** (default: on) downloads the new program file from the latest GitHub release, checks size, checksum and the **digital signature**, and then replaces the running file; the old one stays next to it as `….old` for 30 seconds. The bar at the top shows progress (**Cancel** possible). Afterwards just choose **Restart now** (unsaved tables ask as when quitting) or keep working and restart yourself later. Not possible (then only **Download**): macOS, Android, AppImage, Flatpak, a folder without write access (e.g. Program Files) and builds without an update key or without a GitHub repository entered. **macOS:** the app only shows the notice with **Download** (link to the macOS file in the latest GitHub release); it never replaces itself there, as that would break the app bundle's signature. **AppImage and Flatpak:** the app shows the notice with **Download** and offers the new `.AppImage` or `.flatpak` for your processor type; nothing is replaced automatically. **Android:** updates come through the Play Store; the app does not check by itself there and the setting is hidden.

## 20. Keyboard shortcuts

Ctrl means `Ctrl` (macOS: `Cmd`).

**Always**

| Key | Effect |
|---|---|
| `Ctrl+Z` · `Ctrl+Y` or `Ctrl+Shift+Z` · `Ctrl+Alt+Z` | undo · redo · history as a list |
| `Ctrl+S` · `Ctrl+Shift+S` · `Ctrl+O` · `Ctrl+N` · `Ctrl+Q` | save · save as · open · new · quit |
| `Ctrl+K` | command palette |
| `Ctrl+,` | settings |
| `Space` | play/pause |
| `Home` | rewind |
| `R` | WAV recording |
| `T` | tap tempo |
| `K` | cable mode (from Advanced) |
| `B` | bank on/off (from Advanced) |
| `A` | record motion (from Advanced) |
| `P` | stage |
| `N` | keyboard mode: opens the command palette with "Create puck:" |
| `I` | announces the state of the table (number of pucks, tempo, key, selected puck) |
| `V` | keyboard mode for cables (with a puck selected, from Advanced) |
| `Ctrl+1` · `Ctrl+2`–`9` | mute master · mute the slave with this key |
| `1`…`8` · `Shift+1`…`8` | recall scene · store scene |
| `0` | show all |
| `+` · `-` | zoom |
| `F11` | full screen |
| `F1`, `H`, `?` | help |
| `Esc` | close dialog, stage, command palette or selection |

**With a puck selected**

| Key | Effect |
|---|---|
| `M` · `Shift+M` | mute · bypass (effects) |
| `S` | solo (sources) |
| `D` or `Ctrl+D` | duplicate |
| `Ctrl+A` | select all |
| `Ctrl+C` · `Ctrl+X` · `Ctrl+V` | copy · cut · paste |
| `L` · `Shift+L` | pattern length +1 · −1 |
| `,` · `.` | main knob − · + (2 %) |
| `Shift+,` · `Shift+.` | second knob − · + |
| `C` · `Shift+C` | third knob + · − |
| `Page Up` · `Page Down` | level ±5 % |
| `F` | fly to the puck |
| `Del` | delete (master stays) |
| `Q` · `W` · `E` | step cursor back · forward · toggle the step at the cursor (rhythm pucks, no mouse needed) |
| `Tab` · `Shift+Tab` | next · previous puck |
| `Enter` | select the first puck, or move into the inspector |
| Arrow keys | move the selection (`Shift` = 50, `Alt` = fine 2, instead of 10); with no selection pan the table |

With the **computer piano** on, the letter shortcuts (`M`, `S`, `D`, `L`, `C`, `N`, `I`, `Q`, `W`, `E`, `F`, `P`, `K`, `B`, `A`, `T`, `R`, `H`) rest because they play notes; `Ctrl` shortcuts, `Space` and number keys stay.

## 21. Troubleshooting

- **Beta version.** Patchtable is in its beta phase: the feature set is in place, but not everything has been tested extensively. Expect bugs, crashes and small changes to the controls, including to the file format. Also keep important tables safe as a file (File → Save as …); restore points exist, but they are no substitute for a backup. The beta badge in the menu bar and "About Patchtable" show the notice at any time. Report bugs under Help → Report a problem …: the report contains version, system and audio status, no tables. A short description of what you did and whether the bug can be repeated helps. You find new versions on patchtable.net under "Download".
- **No sound.** Check Settings → Audio: is an output device selected? "Apply and restart audio". If the toolbar shows a yellow ⚠ or the table shows "No audio device …", the device did not come up (choose another device or another audio system entry; is the device held exclusively by another program?). Is a puck or the master muted (keys `M`, `1`)? Is the clock running (space bar)? Does the source have steps (step ring)? Is a solo active?
- **Crackles, dropouts.** Raise the buffer size (256 or 512), watch the load in the toolbar, close other programs. Dropouts are counted in Settings → Audio.
- **Too quiet or overdriven.** the volume slider in the toolbar (it applies to every table and scene and is saved with the program), level per puck in the mixer; the limiter at the output (Settings → Audio) catches peaks.
- **A puck sounds "wrong" in the key.** Check key, scale and "follows the chord progression"; drum pucks do not follow.
- **Sample does not load.** Check the format (chapter 12); very long files (> 10 minutes) are rejected.
- **VST plugin does not appear.** Settings → Paths: add search folders, then "Search again" in the inspector. Only VST3 **instruments** are offered. Plugins that hang while scanning are aborted after 20 seconds.
- **A file cannot be opened.** "Not a Patchtable file" = wrong identifier; "damaged" = checksum wrong; "newer version" = the file comes from a newer Patchtable version. A `.ptbl.bak` next to the file is the last backup.
- **Crash.** At the next start the last state is offered for recovery. Bug report: see `BUILD.md`, section "Reporting problems"; Help → "Report a problem …" produces a report to copy.

## 22. Planned (not available yet)

These things are announced or exist in the engine but are **not yet operable in the interface**:

- The Windows and macOS builds are unbuilt and untested (the interface runs on Linux).
- Apple Events on macOS (files do not reach the program through arguments there). Window and taskbar icon are set; the Windows release build opens no console window.
- Editor window of VST3 plugins on Windows and macOS; per-note MPE pitch in the VST puck; time-stretch and pitch change on the sample (the engine library can do it).
- Options of many effects (reverb room, delay mode, filter extras …).
- Marking of the step entry on the puck.
- More languages (currently German and English, more can be added as a catalog file).
