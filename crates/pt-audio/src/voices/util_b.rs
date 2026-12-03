//! Helper building blocks of the melody/pad sources (sources B): PolyBLEP oscillators, filters, envelopes,
//! voice management and the event driver that splits blocks sample-accurately at the note times.
//! Everything allocation-free in the audio path (buffers are created in the factories).
use crate::api::{Ctx, ModKind, NoteEvent, Params, Source};
pub use crate::modbus::ModBus;
use pt_core::Puck;

pub const TAU: f32 = std::f32::consts::TAU;
pub const PI: f32 = std::f32::consts::PI;
/// accent gain (like ACCENT_GAIN of the HTML version)
pub const ACCENT_GAIN: f32 = 1.5;

#[inline] pub fn midi_hz(m: f32) -> f32 { 440.0 * ((m - 69.0) / 12.0).exp2() }
#[inline] pub fn exp_map(t: f32, min: f32, max: f32) -> f32 { min * (max / min).powf(t.clamp(0.0, 1.0)) }
#[inline] pub fn lerp(a: f32, b: f32, t: f32) -> f32 { a + (b - a) * t }
/// smoothing coefficient for time constant `tau` (seconds)
#[inline] pub fn coef(tau: f32, sr: f32) -> f32 { 1.0 - (-1.0 / (tau.max(1e-5) * sr)).exp() }
/// tanh approximation (Padé), saturates exactly at ±1
#[inline] pub fn tanh_fast(x: f32) -> f32 {
    if x > 3.0 { 1.0 } else if x < -3.0 { -1.0 } else { let x2 = x * x; x * (27.0 + x2) / (27.0 + 9.0 * x2) }
}
/// soft limiting of the sum: linear up to 0.9, above that gently towards 1.15
#[inline] pub fn soft_limit(x: f32) -> f32 {
    let a = x.abs();
    if a <= 0.9 { x } else { x.signum() * (0.9 + 0.25 * tanh_fast((a - 0.9) / 0.25)) }
}
/// Pan −1..1 → (links, rechts), Equal-Power
#[inline] pub fn pan_gains(p: f32) -> (f32, f32) { let a = (p.clamp(-1.0, 1.0) + 1.0) * 0.25 * PI; (a.cos(), a.sin()) }
/// Entdenormalisieren
#[inline] pub fn dn(x: f32) -> f32 { if x.abs() < 1e-18 { 0.0 } else { x } }

// ---------------------------------------------------------------- Zufall
/// mulberry32 – deterministisch
#[derive(Clone, Debug)]
pub struct Rng(pub u32);
impl Rng {
    pub fn new(seed: u32) -> Self { Rng(seed ^ 0x9e37_79b9) }
    #[inline] pub fn next_u32(&mut self) -> u32 {
        self.0 = self.0.wrapping_add(0x6D2B_79F5);
        let mut t = self.0;
        t = (t ^ (t >> 15)).wrapping_mul(t | 1);
        t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 61));
        t ^ (t >> 14)
    }
    /// 0..1
    #[inline] pub fn f(&mut self) -> f32 { (self.next_u32() >> 8) as f32 * (1.0 / 16_777_216.0) }
    /// −1..1
    #[inline] pub fn bi(&mut self) -> f32 { self.f() * 2.0 - 1.0 }
}

// ---------------------------------------------------------------- puck helpers
/// variant and remainder (0..1 within the variant) from a control in 0..1; `ex["var"]` overrides the variant
pub fn variant(puck: &Puck, c: f32, n: usize) -> (usize, f32) {
    if let Some(v) = puck.ex.get("var").and_then(|v| v.as_f64()) {
        return ((v.max(0.0) as usize).min(n - 1), c.clamp(0.0, 1.0));
    }
    let x = c.clamp(0.0, 1.0) * n as f32;
    let i = (x.floor() as usize).min(n - 1);
    (i, (x - i as f32).clamp(0.0, 1.0))
}
/// like `variant`, with appended variants: bands of `c` choose only among the original `legacy` variants (old scenes sound the same),
/// `ex["var"]` chooses 0…`total`−1; the remainder is then the whole `c` (as with `variant` with `ex["var"]`).
pub fn variant_l(puck: &Puck, c: f32, legacy: usize, total: usize) -> (usize, f32) {
    let total = total.max(1);
    if let Some(v) = puck.ex.get("var").and_then(|v| v.as_f64()) {
        return ((v.max(0.0) as usize).min(total - 1), c.clamp(0.0, 1.0));
    }
    variant(puck, c, legacy.min(total))
}
/// only `ex["var"]` (for sources whose c already means something else)
pub fn ex_variant(puck: &Puck, n: usize) -> usize {
    puck.ex.get("var").and_then(|v| v.as_f64()).map(|v| (v.max(0.0) as usize).min(n - 1)).unwrap_or(0)
}
pub fn ex_f(puck: &Puck, key: &str) -> Option<f32> { puck.ex.get(key).and_then(|v| v.as_f64()).map(|v| v as f32) }

// ---------------------------------------------------------------- envelope
/// ADSR-Zeiten in Sekunden (S = Haltepegel 0..1)
#[derive(Clone, Copy, Debug)]
pub struct EnvTimes { pub a: f32, pub d: f32, pub s: f32, pub r: f32 }
impl EnvTimes {
    pub const fn new(a: f32, d: f32, s: f32, r: f32) -> Self { EnvTimes { a, d, s, r } }
}
/// envelope of the puck (`puck.env`, 0..1 → seconds like VR.ENV.times) or the default; `scale` lengthens it (pad ×4)
pub fn env_times(puck: &Puck, default: EnvTimes, scale: f32) -> EnvTimes {
    match &puck.env {
        Some(e) => EnvTimes {
            a: exp_map(e.a, 0.002, 0.4) * scale,
            d: exp_map(e.d, 0.03, 1.2) * scale,
            s: e.s.clamp(0.0, 1.0),
            r: exp_map(e.r, 0.03, 1.5) * scale,
        },
        None => default,
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage { Idle, Attack, Decay, Release }
/// ADSR: linear rise, exponential decay towards the sustain level, exponential release (time constant = time/3)
#[derive(Clone, Debug)]
pub struct Adsr {
    pub level: f32,
    stage: Stage,
    a_inc: f32,
    d_coef: f32,
    s: f32,
    r_coef: f32,
}
impl Adsr {
    pub fn new() -> Self { Adsr { level: 0.0, stage: Stage::Idle, a_inc: 1.0, d_coef: 0.001, s: 0.0, r_coef: 0.001 } }
    /// strike; starts from the current level (no click on restart)
    pub fn trigger(&mut self, t: &EnvTimes, sr: f32) {
        let a = t.a.max(0.0015);
        self.a_inc = (1.0 / (a * sr)).max(1e-6);
        self.d_coef = coef(t.d.max(0.005) / 3.0, sr);
        self.r_coef = coef(t.r.max(0.005) / 3.0, sr);
        self.s = t.s.clamp(0.0, 1.0);
        self.stage = Stage::Attack;
    }
    /// take over new times without striking again (legato/slide)
    pub fn retime(&mut self, t: &EnvTimes, sr: f32) {
        self.d_coef = coef(t.d.max(0.005) / 3.0, sr);
        self.r_coef = coef(t.r.max(0.005) / 3.0, sr);
        self.s = t.s.clamp(0.0, 1.0);
    }
    pub fn release(&mut self) { if self.stage != Stage::Idle { self.stage = Stage::Release; } }
    /// fade out quickly (voice stealing, mono hand-over), `secs` ≈ time until silent
    pub fn kill(&mut self, secs: f32, sr: f32) {
        if self.stage != Stage::Idle { self.r_coef = coef(secs.max(0.001) / 5.0, sr); self.stage = Stage::Release; }
    }
    pub fn reset(&mut self) { self.level = 0.0; self.stage = Stage::Idle; }
    #[inline] pub fn idle(&self) -> bool { self.stage == Stage::Idle }
    #[inline] pub fn releasing(&self) -> bool { self.stage == Stage::Release }
    #[inline] pub fn tick(&mut self) -> f32 {
        match self.stage {
            Stage::Idle => return 0.0,
            Stage::Attack => {
                self.level += self.a_inc;
                if self.level >= 1.0 { self.level = 1.0; self.stage = Stage::Decay; }
            }
            Stage::Decay => {
                self.level += (self.s - self.level) * self.d_coef;
                if self.s <= 0.0 && self.level < 1e-4 { self.level = 0.0; self.stage = Stage::Idle; }
            }
            Stage::Release => {
                self.level -= self.level * self.r_coef;
                if self.level < 1e-4 { self.level = 0.0; self.stage = Stage::Idle; }
            }
        }
        self.level
    }
}
impl Default for Adsr { fn default() -> Self { Adsr::new() } }

// ---------------------------------------------------------------- Oszillatoren (bandbegrenzt)
#[inline] pub fn blep(t: f32, dt: f32) -> f32 {
    if t < dt { let x = t / dt; x + x - x * x - 1.0 }
    else if t > 1.0 - dt { let x = (t - 1.0) / dt; x * x + x + x + 1.0 }
    else { 0.0 }
}
/// integral of the BLEP correction (for kinks): correction = slope change per sample × blamp
#[inline] pub fn blamp(t: f32, dt: f32) -> f32 {
    if t < dt { let x = 1.0 - t / dt; x * x * x * (1.0 / 6.0) }
    else if t > 1.0 - dt { let x = (t - 1.0) / dt + 1.0; x * x * x * (1.0 / 6.0) }
    else { 0.0 }
}
#[inline] pub fn wrap1(p: f32) -> f32 { p - p.floor() }
/// sawtooth −1..1 (falling edge at the phase wrap)
#[inline] pub fn saw(p: f32, dt: f32) -> f32 { 2.0 * p - 1.0 - blep(p, dt) }
/// square/pulse with duty cycle `pw`
#[inline] pub fn pulse(p: f32, dt: f32, pw: f32) -> f32 {
    let mut y = if p < pw { 1.0 } else { -1.0 };
    y += blep(p, dt);
    y -= blep(wrap1(p + 1.0 - pw), dt);
    y
}
/// triangle −1..1 (maximum at p = 0), PolyBLAMP
#[inline] pub fn tri(p: f32, dt: f32) -> f32 {
    let v = 4.0 * (p - 0.5).abs() - 1.0;
    v + 8.0 * dt * blamp(wrap1(p + 0.5), dt) - 8.0 * dt * blamp(p, dt)
}
#[inline] pub fn sine(p: f32) -> f32 { (TAU * p).sin() }

/// phase counter
#[derive(Clone, Copy, Debug, Default)]
pub struct Ph(pub f32);
impl Ph {
    #[inline] pub fn adv(&mut self, dt: f32) -> f32 { let p = self.0; self.0 += dt; if self.0 >= 1.0 { self.0 -= 1.0; } p }
}

// ---------------------------------------------------------------- Filter
/// Zustandsvariablenfilter (TPT/Simper)
#[derive(Clone, Copy, Debug, Default)]
pub struct Svf { s1: f32, s2: f32, a1: f32, a2: f32, a3: f32, k: f32 }
impl Svf {
    pub fn new() -> Self { let mut f = Svf::default(); f.set(1000.0, 0.7, 48000.0); f }
    pub fn set(&mut self, fc: f32, q: f32, sr: f32) {
        let g = (PI * fc.clamp(10.0, 0.45 * sr) / sr).tan();
        self.k = 1.0 / q.max(0.3);
        self.a1 = 1.0 / (1.0 + g * (g + self.k));
        self.a2 = g * self.a1;
        self.a3 = g * self.a2;
    }
    /// (Tiefpass, Bandpass, Hochpass)
    #[inline] pub fn tick(&mut self, x: f32) -> (f32, f32, f32) {
        let v3 = x - self.s2;
        let v1 = self.a1 * self.s1 + self.a2 * v3;
        let v2 = self.s2 + self.a2 * self.s1 + self.a3 * v3;
        self.s1 = dn(2.0 * v1 - self.s1);
        self.s2 = dn(2.0 * v2 - self.s2);
        (v2, v1, x - self.k * v1 - v2)
    }
    #[inline] pub fn lp(&mut self, x: f32) -> f32 { self.tick(x).0 }
    pub fn reset(&mut self) { self.s1 = 0.0; self.s2 = 0.0; }
}
/// Moog-like ladder (4 poles, feedback with tanh), resonance 0..1
#[derive(Clone, Copy, Debug, Default)]
pub struct Ladder { s: [f32; 4], y4: f32, gg: f32, k: f32 }
impl Ladder {
    pub fn new() -> Self { Ladder::default() }
    pub fn set(&mut self, fc: f32, res: f32, sr: f32) {
        let g = (PI * fc.clamp(10.0, 0.30 * sr) / sr).tan();
        self.gg = g / (1.0 + g);
        self.k = res.clamp(0.0, 1.2) * 3.6;
    }
    #[inline] pub fn tick(&mut self, x: f32) -> f32 {
        let xin = x * (1.0 + 0.35 * self.k) - self.k * self.y4;
        let mut u = tanh_fast(xin);
        for i in 0..4 {
            let v = (u - self.s[i]) * self.gg;
            let y = v + self.s[i];
            self.s[i] = dn(y + v);
            u = y;
        }
        self.y4 = u;
        u
    }
    pub fn reset(&mut self) { self.s = [0.0; 4]; self.y4 = 0.0; }
}
/// Einpol-Tiefpass
#[derive(Clone, Copy, Debug, Default)]
pub struct Lp1 { pub z: f32, pub a: f32 }
impl Lp1 {
    pub fn set_cut(&mut self, fc: f32, sr: f32) { self.a = 1.0 - (-TAU * fc.clamp(1.0, 0.45 * sr) / sr).exp(); }
    #[inline] pub fn tick(&mut self, x: f32) -> f32 { self.z += (x - self.z) * self.a; self.z = dn(self.z); self.z }
}
/// Gleitende Sollwertverfolgung (Einpol)
#[derive(Clone, Copy, Debug, Default)]
pub struct Smooth { pub v: f32 }
impl Smooth {
    pub fn new(v: f32) -> Self { Smooth { v } }
    #[inline] pub fn tick(&mut self, target: f32, a: f32) -> f32 { self.v += (target - self.v) * a; self.v }
}

// ---------------------------------------------------------------- Stimmenverwaltung
/// shared control part of every voice
#[derive(Clone, Copy, Debug)]
pub struct Ctl {
    pub active: bool,
    pub note: f32,
    /// frames until the gate ends; −1 = held until note-off
    pub gate_left: i64,
    pub age: u64,
    pub released: bool,
    pub midi_note: i32,
}
impl Default for Ctl {
    fn default() -> Self {
        Self::new()
    }
}

impl Ctl {
    pub const fn new() -> Self { Ctl { active: false, note: 0.0, gate_left: -1, age: 0, released: false, midi_note: -1 } }
    pub fn start(&mut self, note: f32, gate: Option<usize>, age: u64) {
        self.active = true; self.note = note; self.gate_left = gate.map(|g| g.max(1) as i64).unwrap_or(-1); self.age = age; self.released = false;
        self.midi_note = note.round() as i32;
    }
    /// once per sample: true exactly at the moment the gate ends
    #[inline] pub fn tick_gate(&mut self) -> bool {
        if self.gate_left > 0 { self.gate_left -= 1; if self.gate_left == 0 { self.released = true; return true; } }
        false
    }
    pub fn off(&mut self) -> bool { if self.active && !self.released { self.released = true; self.gate_left = -1; true } else { false } }
}
/// index of the voice for a new note: free, otherwise decaying (oldest), otherwise oldest held
pub fn pick_voice(n: usize, info: impl Fn(usize) -> (bool, bool, u64)) -> usize {
    // info(i) = (active, in release, age)
    let mut best = 0usize;
    let mut best_key = (u8::MAX, u64::MAX);
    for i in 0..n {
        let (act, rel, age) = info(i);
        let key = (if !act { 0u8 } else if rel { 1 } else { 2 }, age);
        if key < best_key { best_key = key; best = i; }
    }
    best
}

// ---------------------------------------------------------------- Tonart-Hilfen
/// MIDI note of the scale degree `deg` (with key, scale and chord-progression offset of the context)
pub fn deg_note(ctx: &Ctx, deg: i32, base: i32) -> f32 {
    pt_core::music::degree_to_midi(deg, base, ctx.key, &ctx.scale, ctx.prog_shift) as f32
}
/// inverse: scale degree whose note is closest to the MIDI note `note`
pub fn note_to_deg(ctx: &Ctx, note: f32, base: i32) -> i32 {
    let n = pt_core::music::scale(&ctx.scale).steps.len() as i32;
    let guess = (((note - base as f32 - ctx.key as f32) / 12.0) * n as f32).round() as i32;
    let mut best = guess;
    let mut be = f32::MAX;
    for d in (guess - n - 1)..=(guess + n + 1) {
        let e = (deg_note(ctx, d, base) - note).abs();
        if e < be { be = e; best = d; }
    }
    best
}

// ---------------------------------------------------------------- Ereignis-Treiber
/// trigger in a form prepared for the driver
#[derive(Clone, Copy, Debug)]
pub struct Ev {
    pub offset: usize,
    pub note: f32,
    pub vel: f32,
    pub accent: bool,
    pub slide: bool,
    /// gate in frames; None = held until note-off (MIDI play)
    pub gate: Option<usize>,
    pub off: bool,
    pub step: Option<usize>,
    pub ratchet: (u8, u8),
    /// further notes (e.g. chord), `nn` valid entries
    pub notes: [f32; 6],
    pub nn: usize,
}
/// sound generator behind the driver. `render` receives sections between the events
pub trait Synth: Send {
    /// add to the event (e.g. determine chord notes from the key); access to the context on trigger
    fn prepare(&mut self, _ctx: &Ctx, _puck: &Puck, _p: &Params, _ev: &mut Ev) {}
    fn begin_block(&mut self, _ctx: &Ctx, _puck: &Puck, _p: &Params) {}
    fn note_on(&mut self, ctx: &Ctx, puck: &Puck, p: &Params, ev: &Ev);
    fn note_off(&mut self, ev: &Ev);
    fn render(&mut self, ctx: &Ctx, puck: &Puck, p: &Params, l: &mut [f32], r: &mut [f32]);
    fn silence(&mut self);
    fn active(&self) -> bool;
    /// play-expression storage (pitch bend, pressure, slide) of the synthesis; `None` = the source does not react to it.
    /// The voices read the bend themselves (`bus.semis(ctl.note)`), the driver feeds and smooths the storage.
    fn bus(&mut self) -> Option<&mut ModBus> { None }
}
/// pressure/slide post-processing in the driver: pressure raises the level (up to +3.5 dB), slide opens the highs (high-frequency boost
/// from about 1.5 kHz up to +6 dB). The state rests at 0 (then bit-identical to the unaffected sound).
struct Expr { g: f32, k: f32, lp_l: f32, lp_r: f32, a: f32, sr: f32 }
impl Expr {
    fn new(sr: f32) -> Self { Expr { g: 0.0, k: 0.0, lp_l: 0.0, lp_r: 0.0, a: 1.0 - (-TAU * 1500.0 / sr.max(8000.0)).exp(), sr } }
    fn process(&mut self, press: f32, slide: f32, l: &mut [f32], r: &mut [f32]) {
        let n = l.len().min(r.len());
        if n == 0 { return; }
        let (g1, k1) = (press * 0.5, slide);
        if g1 == 0.0 && k1 == 0.0 && self.g == 0.0 && self.k == 0.0 { return; }
        let (g0, k0) = (self.g, self.k);
        let inv = 1.0 / n as f32;
        for i in 0..n {
            let t = (i + 1) as f32 * inv;
            let g = 1.0 + g0 + (g1 - g0) * t;
            let k = k0 + (k1 - k0) * t;
            self.lp_l += (l[i] - self.lp_l) * self.a; self.lp_l = dn(self.lp_l);
            self.lp_r += (r[i] - self.lp_r) * self.a; self.lp_r = dn(self.lp_r);
            l[i] = (l[i] + k * (l[i] - self.lp_l)) * g;
            r[i] = (r[i] + k * (r[i] - self.lp_r)) * g;
        }
        self.g = g1; self.k = k1;
        if g1 == 0.0 && k1 == 0.0 { self.lp_l = 0.0; self.lp_r = 0.0; }
        let _ = self.sr;
    }
}
pub struct Driver<S: Synth> { pub s: S, q: Vec<Ev>, pub sr: f32, expr: Expr }
impl<S: Synth> Driver<S> {
    pub fn new(s: S, sr: f32) -> Self { Driver { s, q: Vec::with_capacity(512), sr, expr: Expr::new(sr) } }
}
impl<S: Synth + 'static> Source for Driver<S> {
    fn trigger(&mut self, ctx: &Ctx, puck: &Puck, p: &Params, ev: &NoteEvent) {
        let sr = ctx.sr.max(8000.0);
        let (ri, rn) = ev.ratchet;
        let _ = ri;
        let gate = if ev.hold_frames > 0 { Some((ev.hold_frames as f32 * 0.97) as usize) }
            else if ev.step.is_none() { None }
            else { Some((ctx.step_secs * sr * 0.95 / rn.max(1) as f32).max(8.0) as usize) };
        let mut e = Ev {
            offset: ev.offset, note: ev.note, vel: ev.velocity.clamp(0.0, 1.5), accent: ev.accent, slide: ev.slide,
            gate, off: ev.off, step: ev.step, ratchet: ev.ratchet, notes: [0.0; 6], nn: 0,
        };
        if !e.off { self.s.prepare(ctx, puck, p, &mut e); }
        let pos = self.q.partition_point(|x| x.offset <= e.offset);
        if self.q.len() >= self.q.capacity() { self.q.remove(0); }
        let pos = pos.min(self.q.len());
        self.q.insert(pos, e);
    }
    fn render(&mut self, ctx: &Ctx, puck: &Puck, p: &Params, l: &mut [f32], r: &mut [f32]) {
        let n = l.len().min(r.len());
        if let Some(b) = self.s.bus() { b.advance(n, ctx.sr); }
        self.s.begin_block(ctx, puck, p);
        let mut q = std::mem::take(&mut self.q);
        let mut pos = 0usize;
        for ev in q.iter() {
            let o = ev.offset.min(n);
            if o > pos { self.s.render(ctx, puck, p, &mut l[pos..o], &mut r[pos..o]); pos = o; }
            if ev.off { self.s.note_off(ev); } else { self.s.note_on(ctx, puck, p, ev); }
        }
        if pos < n { self.s.render(ctx, puck, p, &mut l[pos..n], &mut r[pos..n]); }
        q.clear();
        self.q = q;
        let (press, slide) = match self.s.bus() { Some(b) => (b.pressure(), b.slide()), None => (0.0, 0.0) };
        self.expr.process(press, slide, &mut l[..n], &mut r[..n]);
    }
    fn silence(&mut self) { self.q.clear(); self.s.silence(); if let Some(b) = self.s.bus() { b.clear_keyed(); } }
    fn active(&self) -> bool { !self.q.is_empty() || self.s.active() }
    fn modulate(&mut self, key: Option<f32>, kind: ModKind, value: f32) {
        let idle = !self.active();
        if let Some(b) = self.s.bus() {
            b.set(key, kind, value);
            // nothing sounds: take over immediately, so that the next note does not slide in from the old tuning
            if idle { b.snap(); }
        }
    }
}
/// pitch (MIDI note, fractions) + portamento: glides exponentially to the target
#[derive(Clone, Copy, Debug)]
pub struct Glide { pub cur: f32, pub tgt: f32, pub a: f32 }
impl Glide {
    pub fn new(n: f32) -> Self { Glide { cur: n, tgt: n, a: 1.0 } }
    #[inline] pub fn tick(&mut self) -> f32 { self.cur += (self.tgt - self.cur) * self.a; self.cur }
    pub fn jump(&mut self, n: f32) { self.cur = n; self.tgt = n; }
    /// n samples at once (control rate)
    #[inline] pub fn tick_n(&mut self, n: u32) -> f32 {
        let a = 1.0 - (1.0 - self.a).powi(n as i32);
        self.cur += (self.tgt - self.cur) * a;
        self.cur
    }
}

#[cfg(test)]
pub mod testutil {
    use super::*;
    pub fn ctx(sr: f32) -> Ctx {
        Ctx { sr, bpm: 120.0, step_secs: 0.125, key: 0, scale: "minor".into(), prog_shift: 0, bar: 0, step_global: 0, playing: true, rng: 12345 }
    }
    pub fn ev(note: f32, step: Option<usize>) -> NoteEvent {
        NoteEvent { offset: 0, step, note, velocity: 1.0, accent: false, slide: false, hold_frames: 0, ratchet: (0, 1), off: false }
    }
    /// simple FFT (radix-2), n a power of 2
    pub fn fft(re: &mut [f32], im: &mut [f32]) {
        let n = re.len();
        let mut j = 0;
        for i in 1..n { let mut bit = n >> 1; while j & bit != 0 { j ^= bit; bit >>= 1; } j ^= bit; if i < j { re.swap(i, j); im.swap(i, j); } }
        let mut len = 2;
        while len <= n {
            let ang = -2.0 * std::f64::consts::PI / len as f64;
            for i in (0..n).step_by(len) {
                for k in 0..len / 2 {
                    let (s, c) = (ang * k as f64).sin_cos();
                    let (c, s) = (c as f32, s as f32);
                    let (a, b) = (i + k, i + k + len / 2);
                    let (tr, ti) = (re[b] * c - im[b] * s, re[b] * s + im[b] * c);
                    re[b] = re[a] - tr; im[b] = im[a] - ti; re[a] += tr; im[a] += ti;
                }
            }
            len <<= 1;
        }
    }
    /// magnitude spectrum with a Hann window (n = 2^k, the signal is cut off/padded)
    pub fn spectrum(x: &[f32], n: usize) -> Vec<f32> {
        let mut re = vec![0.0f32; n]; let mut im = vec![0.0f32; n];
        let m = x.len().min(n);
        for i in 0..m { let w = 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / m as f32).cos(); re[i] = x[i] * w; }
        fft(&mut re, &mut im);
        (0..n / 2).map(|i| (re[i] * re[i] + im[i] * im[i]).sqrt()).collect()
    }
    /// strongest peak near `f0` (± `cents`) relative to the global maximum in dB, plus the frequency found
    pub fn peak_near(spec: &[f32], n: usize, sr: f32, f0: f32, cents: f32) -> (f32, f32) {
        let lo = f0 * 2f32.powf(-cents / 1200.0); let hi = f0 * 2f32.powf(cents / 1200.0);
        let bin = |f: f32| f * n as f32 / sr;
        let (b0, b1) = ((bin(lo).floor() as usize).max(1), (bin(hi).ceil() as usize + 1).min(spec.len() - 2));
        let mut bi = b0; let mut bm = 0.0;
        for b in b0..=b1 { if spec[b] > bm { bm = spec[b]; bi = b; } }
        // centre of gravity of the power in the window (unison clouds: the middle instead of the outer saw)
        let (mut sw, mut sf) = (0.0f64, 0.0f64);
        for b in b0..=b1 { let w = (spec[b] as f64).powi(2); sw += w; sf += w * b as f64; }
        let f = if sw > 0.0 { (sf / sw) as f32 * sr / n as f32 } else { f0 };
        let _ = bi;
        let gmax = spec.iter().cloned().fold(0.0f32, f32::max);
        (f, 20.0 * (bm / gmax.max(1e-12)).log10())
    }
}
