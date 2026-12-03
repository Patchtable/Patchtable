//! Contracts between the engine, sound sources, effects and modulators.
//! Everything works in audio blocks (`n` frames, stereo separate). No memory allocation and no locks in `process`/`render`.
use pt_core::{Puck, Scene};

/// Shared time/music context for a block
#[derive(Debug, Clone)]
pub struct Ctx {
    pub sr: f32,
    pub bpm: f32,
    /// Seconds per 16th-note step
    pub step_secs: f32,
    pub key: i32,
    /// Scale name (pt_core::music::scale)
    pub scale: String,
    /// Current transposition of the chord progression in scale degrees
    pub prog_shift: i32,
    /// Current bar (0-based) and global step (16ths since start)
    pub bar: i64,
    pub step_global: i64,
    /// Is the bar running? When paused, sustained sounds (pad drone) fade out; live-played notes (MIDI) are still allowed
    pub playing: bool,
    /// Random state (deterministic in the offline run)
    pub rng: u32,
}

/// Controls after modulation (base value + mod matrix/LFO/…), all 0..1 (level up to 1.2)
#[derive(Debug, Clone, Copy, Default)]
pub struct Params { pub a: f32, pub b: f32, pub c: f32, pub level: f32 }

/// Trigger for a voice (from the sequencer or from MIDI)
#[derive(Debug, Clone)]
pub struct NoteEvent {
    /// Frame in the current block (0..n)
    pub offset: usize,
    /// Step in the puck's pattern (0..len); None for MIDI play
    pub step: Option<usize>,
    /// MIDI note (fractions allowed) – ignored by sources without pitch; the sequencer fills it in from note degrees/scale
    pub note: f32,
    pub velocity: f32,
    pub accent: bool,
    pub slide: bool,
    /// Hold duration in frames (gate); 0 = the voice's default length
    pub hold_frames: usize,
    /// Ratchet index (0 = first hit) and count
    pub ratchet: (u8, u8),
    /// Note-off instead of note-on (MIDI play)
    pub off: bool,
}

/// Kind of performance-expression modulation (pitch bend, aftertouch, MPE) – see [`Source::modulate`]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModKind {
    /// Pitch bend in **semitones** (positive = higher; range already applied: ±2 wheel, ±48 MPE)
    Bend,
    /// Pressure (channel/poly aftertouch, MPE pressure) 0..1
    Pressure,
    /// Slide (CC 74, MPE-Y) 0..1
    Slide,
}

/// Sound source (kick, bass, pad, sample, VST …). One instance per puck.
pub trait Source: Send {
    /// Trigger (or note-off). Called before the block's `render`, events sorted by offset.
    fn trigger(&mut self, ctx: &Ctx, puck: &Puck, p: &Params, ev: &NoteEvent);
    /// Render a block: ADDS into `l`/`r` (length n). `mono_mod` is an optional modulation signal (e.g. sidechain envelope) – usually None.
    fn render(&mut self, ctx: &Ctx, puck: &Puck, p: &Params, l: &mut [f32], r: &mut [f32]);
    /// Silence everything (pause, scene change)
    fn silence(&mut self) {}
    /// true if a tail is still sounding (the engine must not skip the voice)
    fn active(&self) -> bool { true }
    /// (additive) Performance expression from outside: pitch bend, pressure, slide (CC 74).
    /// `voice_key` = the note (`NoteEvent.note`, as at trigger time) that is meant (MPE/poly aftertouch: per note);
    /// `None` = all voices of the source (channel pitch bend, channel aftertouch). `value`: semitones for `Bend`, otherwise 0..1.
    /// The value holds until it is overwritten (bend 0 = neutral); the source smooths it itself. Called on the audio thread between
    /// blocks (no allocation). Default: ignore (drums etc.).
    fn modulate(&mut self, _voice_key: Option<f32>, _kind: ModKind, _value: f32) {}
    /// May `render` run on a worker thread of the pool (multi-core mode)? Almost always yes; sources that are bound to a thread
    /// (third-party plugin code) answer `false` and are computed on the audio thread itself.
    fn parallel_ok(&self) -> bool { true }
}

/// Effect: processes the sum signal of its input in place
pub trait Effect: Send {
    fn process(&mut self, ctx: &Ctx, puck: &Puck, p: &Params, l: &mut [f32], r: &mut [f32]);
    fn reset(&mut self) {}
    /// Tail length in seconds after silence at the input (reverb, delay) – the engine keeps the effect awake that long
    fn tail_secs(&self) -> f32 { 0.0 }
    /// Sidechain input (only effects that need it: sidechain, comp with trigger): level envelope 0..1 of the trigger per block
    fn set_sidechain(&mut self, _env: f32) {}
}

/// Modulator (LFO, ENV, RANDOM …): delivers one value per block, −1..1 (bipolar) or 0..1 (unipolar, `unipolar()`)
pub trait Modulator: Send {
    /// Value at the start of the block; `n` frames are advanced
    fn next(&mut self, ctx: &Ctx, puck: &Puck, p: &Params, n: usize) -> f32;
    fn unipolar(&self) -> bool { false }
    /// External gate/trigger (ENV, GATE, FOLLOW etc.)
    fn gate(&mut self, _on: bool) {}
    /// Input level for FOLLOW (envelope follower)
    fn feed(&mut self, _level: f32) {}
    fn reset(&mut self) {}
    /// (additive, modulators agent) External value 0..1 – TOUCH: value of the currently selected source (aftertouch or CC 74)
    fn set_value(&mut self, _v: f32) {}
    /// (additive) External value per source – TOUCH: 0 = pressure (aftertouch), 1 = slide (CC 74). The modulator takes the value of the source selected with control c.
    fn set_value_src(&mut self, _src: usize, _v: f32) {}
    /// (additive) Step gate (GATE): may the target play this global step? All other modulators: always yes.
    fn allow_step(&mut self, _puck: &Puck, _p: &Params, _step_global: i64) -> bool { true }
}

/// Helper: new voices/effects know the scene only through `Ctx` and their `Puck`; for samples there is `SampleBank`
pub struct SceneRef<'a>(pub &'a Scene);
