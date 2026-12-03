# pt-app – the Patchtable user interface

Native UI with eframe/egui 0.37 (`cargo run -p pt-app --release`, program name `patchtable`). It owns the table
(`pt_core::Scene`), the history and the settings, and uses them to drive the engine from `pt-audio`.
Development: `CARGO_TARGET_DIR=/tmp/tgt-app cargo check -p pt-app` (egui builds slowly), `cargo test -p pt-app`.
The UI runs on Linux/X11 (verified with Xvfb, without an audio device); Windows and macOS are unbuilt.
Parity with the HTML version: `PARITAET.md` (what is missing, what is deliberately different).

## Module map (`src/`)
| Module | Contents |
|---|---|
| `main.rs`, `app.rs` | Window (size/position/fullscreen from the settings, icon, drag & drop; no console in the Windows release), `App` (state, main loop, command dispatch, files, scenes, autosave, jobs) |
| `launch.rs` | Start from outside: `.ptbl` argument or `patchtable://…`, single window (loopback port + port file), hand-over to the running window |
| `icon.rs` | Window/taskbar icon: redraws `assets/icon.svg` without an SVG library (RGBA) |
| `perf.rs`, `idea.rs`, `bank_io.rs`, `wav_scene.rs`, `scene_link.rs`, `jam_sync.rs` | Load hint, idea (random table), bank file of the HTML version, scene in the WAV chunk `sona`, link to the scene (`#s=z.…`), shared editing in the jam |
| `variants.rs` | Sound variants, extra controls and the "rest of c" per type (names from `pt-audio`) |
| `engine_link.rs` | Connection to the engine per frame: `device.tick()`, `poll_events`, solo, song, MIDI hub, learn, scenes from the engine, note recording |
| `midi_hub.rs` | MIDI inputs (midir) → `pt_audio::midi::Router` → play aids (chord, hold, arpeggio) → engine; arpeggio thread, clock on/off |
| `play.rs`, `noterec.rs` | Pure logic (tested): arpeggio, chords, chord name, pitch → degree; note recording and step entry |
| `adapters.rs` | `Engine` (wrapper around `AudioDevice`/`EngineHandle`), file input/output through `pt_core::format`/`legacy`, export (WAV, loop, stems, MIDI), VST connection |
| `doc.rs`, `state.rs`, `settings.rs`, `recovery.rs` | Document with history (`History`), window/dialog state and bank, settings (JSON in the data folder), recovery points |
| `actions.rs`, `menus.rs` | All commands (`Action`), key bindings, command palette, menus File/Edit/View/Table/Account/Settings/Help |
| `theme.rs`, `glyphs.rs` | Look like the website: light/dark palette, accent = colour of the selected puck, helpers (`pill_button`, `icon_button`, `card`, `chip`, `capsule`, `section_header`, `knob`, `slider_row`, `segmented`, `glow`), vector icons `Icon`, embedded Inter font (`assets/fonts`), touch sizes (≥ 44 pt), collapsible bars |
| `table/` | Table: camera, drawing, hit testing, cables, gestures (drag, selection, steps, zoom) |
| `panels/` | Transport, palette, inspector, side bar (mixer, scenes/song, motions, MIDI, jam, lessons, history), bank |
| `dialogs/` | Welcome, gallery (card grid with mini maps), key/scale, chord progression, groove, notes, export, badges, stage, curve window, settings (account: device list, switches, version check), help, tour, account (`account.rs`: sign in, profile, publish), `library.rs` (library and "My tables" as tiles with preview, heart, follow, report, versions), `social.rs` (state and jobs for hearts/follows/reports, preview images, devices, invitations, version notice, notice bars) |
| `access.rs`, `editor_window.rs` | Screen-reader text of the table, keyboard mode `V` (cables), editor window of the VST3 plugins (Windows and Linux/X11, feature `editor`, on by default) |
| `lessons.rs`, `lessons_data.rs`, `level.rs` | Lessons with goal checking, badges, levels beginner/advanced/expert |
| `online.rs`, `net_online.rs`, `share_rules.rs` | `OnlineApi`, background jobs, binding to `pt-net`, rule "sampler/VST cannot be shared online" |
| `i18n.rs` + `assets/i18n/en.json` | German is the source (`tr("…")`), English is the catalogue; further languages: `assets/i18n/<code>.json` |

## Connection to the engine (short version)
- `set_scene` on every structural change, `set_param` only for a/b/c/level while dragging (`Doc::take_sync`).
- `poll_events` and `Router` reconciliation once per frame, `device.tick()` ≈ once per second.
- Scene recall: `set_fade` + `recall_scene`, then `handle.scene()` → `Doc::commit_external` (camera/samples are kept).
- Learned MIDI: `router.map()` → `scene.midi` (one history step); `UiAction` undo/redo/rec/tap are handled as an `Action`.
- Without an audio device the UI keeps running silently (own clock) and a notice appears; Settings → Audio restarts it.

## Using the play aids
Side bar "MIDI": mode Normal/Hold/Arpeggio (rate 1/8, 1/16, 1/32, direction), chord mode, chord name, "record notes".
Recording: while the clock runs, notes land on the sounding step, otherwise step entry (→ rest, ← back, Esc ends). The computer keyboard piano
(A W S E D F T G Z H U J) goes through the same aids. "Learn" next to "Assign" waits for the next controller or key.

## Launching from outside, files, windows
- `patchtable [file.ptbl | patchtable://…]`: after start-up the file is opened or the link is handled (table from the library, jam room). Only these two forms are accepted (`pt_net::deeplink::parse_launch_args`).
- Setting "single window only" (default on): a second launch passes its argument to the running window and exits.
- File association and protocol: templates in `docs/packaging`, constants in `pt_net::deeplink::registration`.
- Drag & drop into the window: an audio file onto a sample/slicer/granular puck = assign the sample; `.ptbl`, JSON, WAV with a table and bank files are opened or imported (`classify_drop`).
- Old scenes: if the camera is missing, the table is fitted (`needs_fit`); embedded Opus samples are read by the pure-Rust decoder `opus-decoder` (`adapters::decode_opus_packets`); anything unreadable is reported as a notice.
- Display of the controls: `table/fmt.rs` shows the variant name for types with sound variants; below it the inspector shows the "rest of c" with the name of its effect (`variants::rest_label`).
- Pitch bend/MPE: connected (`midi_hub.rs` → router → engine; setting MPE Auto/On/Off under Settings → MIDI); aftertouch and slide additionally go through `set_touch`.
- Touch (tablets): `table/touch.rs` (long press, two-finger rotate/spread, swipe) with `table/view.rs` and `panels/side.rs` (bank); "multi-select" button. Keyboard mode `V` and screen-reader text of the table: `access.rs`. Sample editor: `panels/inspector/sample_editor.rs`; VST UI: `panels/inspector/vst_editor.rs`, editor window `editor_window.rs` (Windows and Linux/X11, Cargo feature `editor`, on by default).
- Esc closes the topmost dialog window (`App::close_top_dialog`); keyboard shortcuts also apply while a button has focus.

## Window test under Xvfb (without a display and audio device)
```
Xvfb :77 -screen 0 1400x850x24 &       # pick your own free display number; only terminate your own processes (note the PID)
DISPLAY=:77 HOME=/tmp/hh LIBGL_ALWAYS_SOFTWARE=1 /tmp/tgt-app/debug/patchtable [file.ptbl]
DISPLAY=:77 xdotool mousemove 395 352 click 1      # click
DISPLAY=:77 import -window root /tmp/s.png          # screenshot (ImageMagick)
```
Without an audio device the message "No audio device …" appears and the display runs on its own clock. A separate `HOME` keeps the test's settings and data folder apart.

## Environment variables
`PATCHTABLE_TOUCH=1` – forces tablet mode (large targets, larger type) on a desktop, for checking 1024×600.
`PATCHTABLE_OFFLINE_MOCK=1` – account/library against the offline stand-in instead of the server. Effective only with the stand-in (for trying out the UI): `PT_MOCK_UPDATE=1.2.3` (version notice), `PT_MOCK_INVITE=name` (open jam invitation), `PT_MOCK_PEERS=bea,carl` (further seats in the new room).
`PT_I18N_MISSES=<file>` – writes every text that has no translation in the chosen language to the file once (quality tool for clicking through the UI; set the language to English for it).

## Look and performance
All colours, sizes and shapes live in `theme.rs` (Pal, `begin_frame` per frame); tests check AA contrast (`contrast`, `sel_fill`) and `table::draw` measures 30 pucks (`frame_time_with_30_pucks`, debug build ≈ 8 ms, limit 60 ms). The UI only redraws when something is running (playback, animation, input); "Reduced motion" switches off sparkle, flow dots and crossfades. Screenshots of the redesign: `docs/screenshots/`.

## Open
See `PARITAET.md` (short list at the end) and `STATUS.md`, section "pt-app": Windows/macOS testing, the VST editor window (Windows/Linux) was checked without a real editor plugin, macOS is missing, screen reader not tested with Orca/NVDA.
