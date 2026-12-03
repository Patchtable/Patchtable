# pt-audio

Patchtable's own audio engine (no Web Audio): scene → signal graph → sequencer → mixer → master, plus the device (cpal),
export (WAV, stems, loudness) and MIDI (midir, Standard MIDI File). Everything is testable independently of the device: the same `Synth` renders
live and offline.

```
api.rs        Contracts (Source, Effect, Modulator, Ctx, Params, NoteEvent)
dsp.rs        Shared building blocks (PolyBLEP, wavetable, SVF/Moog/biquad, ADSR, delay, allpass/comb, noise, 2x oversampler …)
voices/ fx/ modulators/   Sound sources, effects, modulators (other ranges) behind the *::create factories
sampler.rs    Sample bank, decoding, built-in sounds
engine.rs     Synth (audio part) and Shared (control state), engine/{graph,seq,master,compile,types}.rs
device.rs     cpal output, device list, EngineHandle (control surface for the UI)
export.rs     Offline render, WAV, stems, loop, recording, ZIP; export/loudness.rs (BS.1770)
midi.rs       Parser, router, learn, clock, MIDI export
```

## Engine

### Signal path
Sources (`Source`) → effect chains (`Effect`) → slaves (`bus`) → master. Cables come from `puck.to`/`also` or – in
auto mode – from proximity (`engine::graph::compute_links`, port of `World.computeLinks`; range 260, no cycles,
fixed cables first). Mute, bypass and solo (runtime only, `set_solo`) act through "is the puck audible?": a muted
effect/slave silences everything that only runs through it. Modulators (`lfo`, `env`, `random`, `stepcv`, `follow`, `touch`)
move controls: effective value = base + modulator · 0.5 (the modulator supplies depth itself); the input of each modulator comes from
`ex.tp` (`a|b|c|level|pitch`), otherwise the target's default input (`catalog::mod_in`). ENV/FOLLOW receive `gate(true)` or
`feed(level)` from the sources that run into the target. GATE puck: `Modulator::allow_step` (fallback in the engine if the
factory supplies none). Sidechain: `set_sidechain(env)` per block for `sidechain` (kicks or `ex.sc`) and `comp` with
`ex.ext`/`ex.sc`; ducking from `ex.dk`/`ex.dd` (−95 % · depth, 20 ms hold, recovery τ = 70 ms). The engine applies
`Params.level` (sources do not): level · mute ramp · ducking; slave: control a = volume, b = pan.

### Clock and sequencer
- Tempo = `lerp(70, 180, master.a)`, swing = `master.c` (a puck's own `puck.swing` takes precedence). Groove template (`scene.groove`) and
  step offset `shf` (percent of a step), probability `prob` (deterministic: `rand01(id·7+104729, gs)`),
  ratchets `rat`, hold/slide/accent, patterns up to 64 steps (multi-bar patterns run with `gs % len`), chord progression per bar
  (`ctx.prog_shift`; pucks with `noprog` stay in the root key).
- Steps are scheduled ≈ 1.5 steps ahead with an absolute frame position (queue with fixed capacity). Blocks
  of at most 64 frames are **split at step boundaries** so that `ctx.step_global`/`ctx.step_secs` are correct for the whole block;
  the output does not depend on the device's buffer size (bit-identical). `ctx.rng` comes from seed and frame.
- Notes: degrees → MIDI with `degree_to_midi(root + n, base, key, scale, shift)`; slicer = part number; Step CV = value; sample =
  60 + semitones; drums = note 60 (kick 36). `hold_frames` = hold duration · 0.95 (tie +30 ms); pad receives no
  events (it follows `ctx`). Live playing: `note_on/off` (step `None`).
- Scenes: `set_scene` compares with what is known; known pucks (same ID and type) keep their voice, new/type-changed ones
  get a new one, removed ones go back through the garbage channel. Scene recall (`recall_scene`, immediately or at the start of a bar) with
  a crossfade in bars and a curve (`pt_core::scenes::Curve`); mute/bypass/pattern flip at 50 %; controls turned by motions
  are left untouched. Song mode (`set_song_mode`): at the start of a bar of the song step, its slot is recalled.
  Motions (`scene.auto`) run with the transport and override the base values.
- Master: DC filter (high-pass 5 Hz) → compressor (−14 dB, 4:1, 5/200 ms) → volume `b²·1.1` and +5 dB boost (`master::MAKEUP_DB`, brings the templates to ≈ −15 LUFS) → lookahead limiter (1.5 ms, ceiling −1 dBFS, release 100 ms)
  → hard safety clip; compressor and limiter can be switched individually. Level/RMS/short-term loudness (LUFS) and the level per puck are atomics.
- Idle: sources without a trigger and with `active() == false`, and effects without input after their tail has finished
  (`tail_secs`, at least 0.1 s), are skipped; muted nodes get one `silence()`/`reset()` and are then
  no longer computed. CPU load = compute time / buffer duration (`Meters::cpu`).

### Real-time rules and hand-over
In the audio thread: no allocation, no lock, no I/O. Deliberate exceptions: the synth's `try_lock` in the
cpal callback (only taken during a device restart) and dropping onto a full garbage channel (the memory is then not
freed but leaked). Commands travel through a bounded crossbeam channel (`Shared::send`, blocks for at most 100 ms,
counted in `dropped_commands`). Scene change: the `Compiler` (UI side) builds a `SceneUpdate` (new nodes, plan, music data,
recall plans); the audio thread **only swaps pointers** and sends the package (with the old one inside) back.

### API
```rust
// Offline / tests
let (mut synth, shared) = Synth::standalone(48000.0);       // own factories: Synth::standalone_with(sr, Factories {..})
synth.set_scene(&scene); synth.set_playing(true);
synth.process(&mut left, &mut right);                        // any length, no allocation

// Real time
let (device, handle) = AudioDevice::start(&AudioSettings::default())?;   // Err instead of a panic without a device
handle.set_scene(scene); handle.set_playing(true); handle.set_param(id, "a", 0.4);
handle.recall_scene(3, true); handle.set_solo(id, true); handle.meters(); handle.position();
for e in handle.poll_events() { /* Bar, Recalled, SongStep, Error, DeviceLost, RecordingFinished, Fault(puck) */ }
device.tick();                                               // regularly: device gone → default device
```
`EngineHandle` extensions (additive to the contract): `set_solo`, `clear_solo`, `recall_scene`, `set_fade`, `set_song_mode`,
`set_limiter`, `set_master_comp`, `set_touch`, `silence_all`, `puck_level`, `live_value`, `poll_events`, `scene`,
`sample_bank`, `take_recording_result`, `is_recording`, `dropped_commands`, `shared`.

## Playing expression: pitch bend, pressure, slide, MPE
- **Contract (additive):** `api::ModKind { Bend, Pressure, Slide }` and `Source::modulate(&mut self, voice_key: Option<f32>, kind, value)`
  (default: ignore, `NoteEvent` stays unchanged). `voice_key` = the voice's note as in `NoteEvent.note`, `None` = the whole source.
  `Bend` in **semitones** (range already applied), `Pressure`/`Slide` 0…1; the value holds until the next one (bend 0 = neutral).
- **Engine:** `EngineHandle::{modulate, bend, pressure, slide}(puck, note: Option<u8>, …)` → command to the audio thread → `Source::modulate`.
- **`modbus::ModBus`** stores channel and per-note values (16 entries, no allocation), smooths per block (bend 5 ms, pressure/slide
  25 ms) and returns `semis(note)`/`ratio(note)`; without bending exactly 0 or 1 (old sounds stay bit-identical). If a source is
  silent, the values jump immediately (no gliding into the first note). `silence()` forgets per-note values, the wheel stays.
- **Effect:** bass, arp, fm, fat, wave (frequency per voice at the control rate), pad (all chord notes; key = held MIDI note),
  chord (phase increments of all chord notes with the trigger note as key), pluck (the string's loop length is changed continuously,
  linearly interpolated read position), modal (rotation phasors of the partials recomputed, phase-continuous), sample/slicer (read speed
  of the `PlayerPool`), granular (read speed of all grains). Drums, perc and noise ignore it. `vst`: channel wheel through the new
  default method `VstAudio::pitch_bend(semitones)`; per-note bend (MPE) does not exist there.
- **Pressure and slide** (melodic sources B only, in the `Driver`): pressure raises the level by up to +3.5 dB, slide raises the highs (shelf from 1.5 kHz,
  up to +6 dB); per source the maximum of channel and note value. In addition the router keeps feeding the TOUCH modulators (`Out::Touch`).
- **Router:** `bend_range` (default 2 semitones; a UI setting), `mpe_range` (48). Without MPE, bend/pressure/CC 74 per channel apply
  to the puck with `ex.ch` = channel, otherwise to the selected puck and all pucks holding notes there; poly aftertouch per key. MPE
  (`MpeMode::Auto`: after the controller's MPE configuration RPN 6, `On`: always lower zone, `Off`): member channels → per note
  (bend ±48, RPN 0 overrides the range per channel; values before the note apply from the start), master channel (1 or 16) → the whole zone with
  `bend_range`; notes of the zone go to the pucks that sit on the master channel. On release, pressure/slide end, the pitch stays
  for the decay.

## Device (`device.rs`)
Lists hosts and output devices (`list_hosts`, `list_output_devices`), format f32/i16/u16 (f32 preferred, stereo, with more channels
channels 3+ stay silent), sample rate and buffer from `AudioSettings` (buffer only if the device reports one). Xruns: the callback takes
longer than the buffer duration, or a backend error. Device gone → `EngineEvent::DeviceLost`, `AudioDevice::tick()` restarts on
the default device with the same sample rate (scene and state are kept). Without a sound card `start` returns an error.

## Panic-proof audio thread
Every call into a voice (`trigger`/`render`/`silence`/`modulate`), an effect (`process`/`reset`) and a modulator runs inside
`engine::guard` (`catch_unwind`). A panic only mutes that puck (source, modulator) or bypasses it (effect) and reports
`EngineEvent::Fault(puck_id)`; the engine keeps running. Every change to the puck gives it a new chance. The UI shows a message.
The fuzzer (`examples/fuzz_scenes.rs`) still counts such caught panics as a finding.

## Export (`export.rs`)
- `render_scene(&scene, &RenderOptions)` → `Rendered`: `bars` bars exactly (step grid), then `tail_secs` of tail (sequencer
  stopped, voices and effects ring out), optionally folded back (`fold_tail`) for seamless loops. Same scene + seed
  ⇒ same bits, independent of the block raster.
- WAV: `encode_wav`/`write_wav` (16/24 bit with TPDF dither, 32 bit float), `encode_wav_multi` (multichannel, EXTENSIBLE from 3 channels),
  loop markers (`smpl`) and tempo (`acid`); `read_wav` for reading back.
- Stems: `export_stems(&scene, &StemOptions, dir)` per puck or group (`ex.grp`); sources that are not playing keep running as
  "ghosts" (ducking, sidechain and modulators see the same triggers), `mix.wav`, `info.txt`, optionally multichannel WAV
  and ZIP. Level adjustment (`Level::Peak/Lufs`) from the full mix, applied equally to all stems (the sum stays the sum).
  "Returns": `export_stems_returns(&scene, &StemOptions, dir)` renders the source stems dry (all effects bypassed) and, per effect puck,
  `returns-NN-<name>.wav` with the pure effect portion, measured as the difference of two renders (effects switched on one after the other);
  the sum of all stems = `mix.wav`. No change to the `Effect` trait; costs one render per effect.
- Loudness: `Loudness` (BS.1770-4/R128: K-weighting, momentary 400 ms, short-term 3 s, integrated with gate −70/−10 LU, histogram instead of a
  list), `integrated_lufs`. Verified against the EBU Tech 3341 reference (997 Hz, −23 dBFS stereo → −23.0 LUFS at 44.1/48/96 kHz).
- Recording from live operation: `handle.start_recording(path)` → 32-bit float WAV through a fixed ring into a writer thread
  (the audio thread never blocks), `stop_recording`, result via `take_recording_result`.

## MIDI (`midi.rs`)
`parse` (note, CC, pitch bend, channel/poly pressure, program change, clock, start/stop), `list_inputs/outputs`, `connect(..)`
(midir), `Router` (channel 10 = General MIDI drums to the first puck of the type or the selected one; `ex.ch` = the puck's
channel; learn for knobs and key actions → write `router.map()` back into `scene.midi`; aftertouch/CC 74 → TOUCH;
program change 0–7 → scenes), `apply` executes or reports a `UiAction` (undo, redo, rec, tap). `ClockIn` estimates the tempo from
24 pulses per quarter note, `ClockOut` sends the clock (≈ 1–2 ms jitter). `export_smf` writes type 1, 480 ticks per quarter note
(drums on channel 10, swing/groove as tick offset, accent, hold, ratchets, chord progression, probability, GATE, key).
Playing expression: pitch bend, channel/poly aftertouch and CC 74 → `Out::Modulate` (see the section "Playing expression"); MPE is recognised from the
configuration (RPN 6) or chosen with `Router::set_mpe`. Not implemented: arpeggiator, chord mode, note recording (these live in pt-app).

## Tests
`cargo test -p pt-audio` (engine: timing of the steps, swing/groove/micro-timing/ratchets/probability, multi-bar patterns,
independence of the buffer size, scene change without clicks, mute/solo/bypass, scene recall, song, motion, ducking, sidechain,
modulation, slave, GATE, idle; export: WAV round trip, bit identity, loop, stems, level, ZIP, recording; MIDI: parser, router,
learn, clock, SMF). Load test: `cargo test -p pt-audio --release -- --ignored lastprobe --nocapture`.
