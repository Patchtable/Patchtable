# pt-core

The core of Patchtable in Rust: data model, catalogue, music theory, the `.ptbl` file format, import of the HTML scenes (v1–v4),
table logic (cables, hit testing, camera), history (undo/redo), templates and the "shareable online" check.
No dependency on audio or the user interface; every function is testable without a clock, without file-system coupling and without randomness
(time comes from the caller, randomness via `edit::Rng`).

The reference is the HTML version (`js/world.js`, `music.js`, `types.js`, `scenes.js`, `automation.js`, `midi.js`, `history.js`,
`presets.js`); deviations are listed at the end.

```
cargo test  -p pt-core      # 222 tests
cargo check -p pt-core
```

Dependencies: serde, serde_json, anyhow, thiserror, flate2, base64, crc32fast.

## Modules

| Module | Contents |
|---|---|
| `model` | `Scene`, `Puck`, `Target`, `Master`, `Camera`, `SampleData`; master = puck of type `master` (ID 1), values are authoritative in `Scene::master`, `sync_master()` reconciles them |
| `catalog` | Puck types from `assets/puck-catalog.json`, cable rules, pattern/note helpers, `variant_of`, `clean_ex` |
| `music` | Scales, chord progressions, degrees → MIDI |
| `edit` | `impl Scene`: create/remove pucks, cables, controls, patterns, notes, `ex`, `sanitize()`; randomness via `Rng` |
| `world` | `compute_links` (auto-cabling, mod edges, bus), selection, hit testing (`hit_zone`), camera (`fit_camera`) |
| `scenes` | Scene slots, song, crossfade (`SceneBank`) |
| `automation` | Motion lanes (`AutoLane`, `AutoLanes`) |
| `midimap` | MIDI mapping (controls and actions) |
| `legacy` | Import and export of the HTML scenes, conversion of old `c` values |
| `format` | `.ptbl` |
| `samplefmt` | WAV and µ-law, helpers for embedded samples |
| `history` | History |
| `templates` | Gallery templates and the empty table |
| `share` | Shareability (RUST-PLAN 8b) |

## Catalogue

`catalog::info(ty)` returns `TypeInfo` (label, kind `master|source|fx|mod|bus`, colour, defaults `defA/defB/defC`, control labels).
The `fresh` field means: files from older versions used `c` differently (kick/snare/hat `fresh: 5`) – the import ignores the old `c` there.
New compared with the HTML version: `sample`, `slicer`, `granular` (sample sources) and `vst` (plugin host).

`catalog::clean_ex(&map)` is the only place that decides which extra values stay in `Puck::ex` (everything else is dropped,
values are clamped to their range). Allowed keys:

- General: `name`, `col`, `grp`, `ch`, `tp`, `sc`, `dk`, `dd`, `un`
- Sound variants (drums): `var` (integer, overrides `c`), `kit` 0–3, `sat`, `hum`, `dec`, `wid`, `len` (each 0–1), `tune` ±12, `pan` −1…1
- Melodic sources: `voicing` 0–2, `chord` 0–5
- Sampler: `sm_*`, `sl_*`, `gr_*`; VST: `vst_*`
- Effects and modulators: `mode room voice band type stages voices shape damp mix width decay predelay mod bias open spread hiss fb stereo depth env sens q knee attack release grain phase sus rel`, switches `aa rev neg auto ext sync uni`
  (`auto` is on by default: `false` is kept as a value)

Envelope: `catalog::env_defaults(ty)` exists for bass, arp, fm, chord, fat, wave, pad as well as `sample`, `slicer`, `granular` (default = engine without its own envelope); for other types `Puck::env` is removed when cleaning.

`catalog::variant_of(&puck, n)` = `ex.var` or `floor(c · n)`.

## Importing the HTML scenes (`legacy`)

```rust
let (scene, report) = pt_core::legacy::import_str(&text)?;      // JSON text (also the recording envelope)
let (scene, report) = pt_core::legacy::import_str_with(&text, &my_hook)?; // with a decoder for Opus/MP3/FLAC
```

- Versions 1–4 and the recording envelope `{patchtable:'recording', scene}`. References (cables, scene rows, motions, MIDI, `ex.sc/dk`) are stored in the
  files by position and are mapped to new IDs (master = 1, pucks from 2).
- Embedded samples: WAV and µ-law are built in, everything else goes through the `SampleHook` (`pt-audio::sampler` can provide it).
  Unreadable samples end up in `report.missing_samples`.
- `ImportReport`: unknown types, discarded sampler pucks (earlier design), skipped slaves, warnings, `needs_fit` (no camera in the file).
- **Conversion of old `c` values** (also in scene rows and motion lanes):

  | Type | New |
  |---|---|
  | perc | `c = (old index + 0.5) / 9` (nine instruments) |
  | noise | old `c` → `ex.len`, `c = 0.2` |
  | kick, snare, hat | old `c` (did not exist) → 0 |
  | bass, arp, modal | old bands → centre of the corresponding new band |
  | filter | high (≈ 0.5) → ≈ 0.25, band (≈ 0.83) → ≈ 0.42, low unchanged |
  | comp | `ex.auto = false` (old make-up) |

  MIDI controls and motions on `c` of kick/snare/hat/noise are dropped (the old meaning no longer fits).
- Export: `legacy::export_v4(&scene)` produces the v4 format of the HTML version (converts `c` back approximately; lossy for the new variants).
  Tables that cannot be shared are rejected (`LegacyError::NotShareable`); `export_v4_stripped` removes the unshareable parts first (returns JSON and the number of removed pucks).

## `.ptbl` (`format`)

New files use the extension `.ptbl` (`format::EXTENSION`); the old extension `.ptable` (`format::LEGACY_EXTENSION`) is still read, `format::has_table_extension(path)` checks both.

```rust
let bytes = format::save_bytes(&scene, &SaveOptions::default())?;   // deterministic
format::save_file(path, &scene, &SaveOptions::now_for(&scene))?;     // with name and timestamp
let loaded = format::load_bytes(&bytes)?;      // Loaded { scene, meta, thumbnail, warnings, file_version }
let loaded = format::load_any(&bytes, &hook)?;  // .ptbl or HTML JSON
let (meta, png) = format::peek(&bytes)?;        // header data only (for file lists)
```

Layout (little endian): header `PTBL` · version `u16` · flags `u16` · number of sections `u32`; per section identifier · length · CRC-32 · content.
`MODL` (JSON model, zlib, mandatory), `META`, `THMB` (PNG), `SMPL` (one embedded sample each, f32 or i16). Unknown sections are skipped,
a newer format version is rejected, truncated files are detected. After loading, `Scene::sanitize()` runs; repairs appear as
notes in `Loaded::warnings`. Locally, samples and VST state are saved in full – the shareability check applies only when publishing.

## World and editing (`world`, `edit`)

- `world::compute_links(&scene) -> Links`: targets after auto-cabling (chain, buses, master), mod edges; queries `outs_of`, `reaches_audio`, `feeders_of`,
  `silenced`, `signal_order`, `path_to_master`, `attached_to` …
- Cables: `can_cable`, `cable_targets`, `set_cable`, `toggle_cable`, `extra_cables`, `unplug`, `set_cable_mode(manual)`, `freeze_links`.
  In manual mode (`manual_cables`) only what was set applies; otherwise auto-cabling determines the main targets.
- Patterns and notes: `toggle_step`, `rotate_steps`, `randomize_steps`, `set_length`, `set_note`, `set_hold`, `set_step_flag` (slide/acc), `set_prob`, `set_rat`, `set_shift`, `set_swing`, `set_env`, `set_ex`.
- Hit testing: `hit_zone(scene, wx, wy, &HitCtx) -> Option<Hit>` for knobs, steps, jack, body; `Camera::{screen_to_world, world_to_screen, zoom_at, pan_by}`, `fit_camera`.
- `sanitize()` turns foreign data into a valid model (ranges, references, cable cycles, master, slots, samples) and returns notes.

## History (`history`)

Sans-IO: the caller calls `history.observe(&scene, now_ms)` once per frame; the clock comes from outside. Changes are detected by hash and merged into one step
after a pause (350 ms); gestures (`pointer_down/up`, `wheel`) and groups (`begin_group/end_group`) each form one step; controls driven by motions and
`quietly` changes produce none. `undo/redo/jump(n) -> Option<Applied>`, `list()` for the history list, `foreign(…)` for changes by other players in the room,
`replace_all` when a new table is loaded. At most 100 steps, states are stored compressed (`memory_bytes()`).

## Templates (`templates`)

```rust
for t in templates::gallery() { /* t.id, t.name, t.info, t.pucks, t.scenes */ }
let scene = templates::build("techno").unwrap();   // master ID 1, pucks from 2, camera fitted, name = template name
let empty = templates::empty();
```

Identifiers: `techno, house, ambient, lofi, dub, electro, minimal, werkstatt` (gallery order) and `templates::EMPTY`. The data lives in `data/templates.json`
and comes mechanically from `js/presets.js` (script: `data/dump_presets.js` (`node data/dump_presets.js data/templates.json <path>/js/presets.js`) reads `PRESETS` and the gallery list from the HTML version and writes `{gallery, presets}`;
regenerate it when the templates of the HTML version change). `presetOpt`, `presetScenes` and `loadPreset` are re-implemented in `templates.rs` and produce a v4 JSON that the
normal import reads – so the same conversions and checks apply as for any file. The workshop template is cabled by hand (`manual_cables`).
All templates are shareable.

## Shareability online (`share`, RUST-PLAN 8b)

Tables with sample or VST pucks must not be shared online (copyright, size, plugin state depends on the device). Saving locally (`.ptbl`) is unaffected.

```rust
match scene.shareable() {
    Ok(()) => { /* publish / send */ }
    Err(blockers) => { for b in &blockers { println!("{b}"); } }   // German texts
}
let (clean, removed) = scene.strip_unshareable();     // copy without the unshareable parts, number of removed pucks
let rep = scene.strip_for_sharing();                  // StripReport { scene, removed_pucks, reset_samples, dropped_samples }
```

`ShareBlocker`: `SamplePuck{id}`, `VstPuck{id}`, `OwnSample{id, ty, sample}` (slicer/granular with their own sample instead of `builtin:`), `EmbeddedSamples{count, values}`.
When cleaning, sample/VST pucks are removed and their cables rerouted (`can_cable`/`set_cable`), modulators that pointed at removed pucks fall back to auto,
slicer/granular with their own sample get the default sample, embedded samples are not carried over; scenes, motions and MIDI assignments are cleaned up.
`pt_audio::sampler::scene_has_unshareable` remains valid as a cheap pre-check; `shareable()` is stricter (own sample on slicer/granular).
**pt-net, the server and the room must call `shareable()` before publishing/sending** (also server-side after decoding) and offer `strip_unshareable()`.

## Deviations from the HTML version

- The master is a normal puck (ID 1); IDs are stable and no longer derived from positions.
- New types `sample`, `slicer`, `granular`, `vst`; new `ex` keys (see above); new field `Puck::sample`.
- Sound variants via `c` or `ex.var`; old files are converted on import (table above), the export back is approximate.
- `.ptbl` is new; scene slots, motions and MIDI mapping are typed instead of free JSON.
- The history has no clock and no timers; gesture timeout and idle are computed from the timestamps passed in.
- Embedded samples in the HTML import: only WAV and µ-law are built in; Opus/MP3/FLAC need the `SampleHook`.
