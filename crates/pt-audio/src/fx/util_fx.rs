//! Shared building blocks of the effects and modulators (filters, delay lines, smoothers, oversampling …).
//! All without memory allocation on the audio thread: buffers are created in `new`, never in `process`.
//! Randomness is deterministic (`Rng`) so that the offline render stays reproducible.
use crate::api::Params;
use pt_core::Puck;

pub const PI: f32 = std::f32::consts::PI;
pub const TAU: f64 = std::f64::consts::TAU;

// ------------------------------------------------------------------------------------------------ Helpers
/// Control values sanitized (NaN/Inf → center, limited to 0..1)
#[derive(Debug, Clone, Copy)]
pub struct P { pub a: f32, pub b: f32, pub c: f32 }
#[inline]
pub fn unit(x: f32) -> f32 { if x.is_finite() { x.clamp(0.0, 1.0) } else { 0.5 } }
#[inline]
pub fn prm(p: &Params) -> P { P { a: unit(p.a), b: unit(p.b), c: unit(p.c) } }
#[inline]
pub fn lerp(a: f32, b: f32, t: f32) -> f32 { a + (b - a) * t }
#[inline]
pub fn exp_map(t: f32, min: f32, max: f32) -> f32 { min * (max / min).powf(t) }
/// Selection from `n` equally wide zones (like `pick` in the HTML version)
#[inline]
pub fn pick(n: usize, t: f32) -> usize { ((t * n as f32).floor() as usize).min(n - 1) }
#[inline]
pub fn db_to_lin(db: f32) -> f32 { 10f32.powf(db / 20.0) }
#[inline]
pub fn lin_to_db(x: f32) -> f32 { 20.0 * x.max(1e-9).log10() }
/// Denormals and tiny values to 0 (in feedback paths)
#[inline]
pub fn flush(x: f32) -> f32 { if x.abs() < 1e-18 { 0.0 } else { x } }
/// Soft limiting (C1-continuous): linear up to ±1, asymptotic towards ±2 above that. For feedback paths.
#[inline]
pub fn soft(x: f32) -> f32 {
    let a = x.abs();
    if a <= 1.0 { x } else { let t = a - 1.0; x.signum() * (1.0 + t / (1.0 + t)) }
}
/// tanh with slope 1 at the origin, saturation at ±1
#[inline]
pub fn tanh_s(x: f32) -> f32 { x.clamp(-12.0, 12.0).tanh() }

/// Extra value from `puck.ex` (number or boolean), otherwise default. No memory allocation.
pub fn ex_f(puck: &Puck, key: &str, def: f32) -> f32 {
    match puck.ex.get(key) {
        Some(serde_json::Value::Number(n)) => n.as_f64().map(|v| v as f32).filter(|v| v.is_finite()).unwrap_or(def),
        Some(serde_json::Value::Bool(b)) => if *b { 1.0 } else { 0.0 },
        _ => def,
    }
}
pub fn ex_i(puck: &Puck, key: &str, def: i32) -> i32 { ex_f(puck, key, def as f32).round() as i32 }
pub fn ex_str<'a>(puck: &'a Puck, key: &str) -> Option<&'a str> {
    match puck.ex.get(key) { Some(serde_json::Value::String(s)) => Some(s.as_str()), _ => None }
}

/// Tempo divisions of the delay (`DELAY_DIVS` of the HTML version): number of 16th notes per echo
pub const DELAY_DIVS: [f32; 6] = [1.0, 2.0, 3.0, 4.0, 6.0, 8.0];
pub const DELAY_LABELS: [&str; 6] = ["1/16", "1/8", "1/8.", "1/4", "1/4.", "1/2"];
#[inline]
pub fn delay_div(a: f32) -> usize { ((a * 6.0).floor() as usize).min(5) }

/// Checks both channels: non-finite values → 0, hard limit ±`lim`. Returns true if something was corrected
/// (the effect should then reset its state so that no NaN stays in memory).
pub fn guard(l: &mut [f32], r: &mut [f32], lim: f32) -> bool {
    let mut bad = false;
    for s in l.iter_mut().chain(r.iter_mut()) {
        if !s.is_finite() { *s = 0.0; bad = true; } else if s.abs() > lim { *s = s.clamp(-lim, lim); }
    }
    bad
}
/// Clean the input before processing (NaN/Inf → 0, limited to ±1000)
pub fn sanitize_in(l: &mut [f32], r: &mut [f32]) {
    for s in l.iter_mut().chain(r.iter_mut()) {
        if !s.is_finite() { *s = 0.0; } else if s.abs() > 1000.0 { *s = s.clamp(-1000.0, 1000.0); }
    }
}
/// Largest |x| of a block
pub fn peak(l: &[f32], r: &[f32]) -> f32 {
    let mut m = 0.0f32;
    for s in l.iter().chain(r.iter()) { m = m.max(s.abs()); }
    m
}

// ------------------------------------------------------------------------------------------------ Randomness
/// Small deterministic random generator (xorshift32)
#[derive(Debug, Clone)]
pub struct Rng(pub u32);
impl Rng {
    pub fn new(seed: u32) -> Self { Rng(if seed == 0 { 0x9e3779b9 } else { seed }) }
    #[inline]
    pub fn next_u32(&mut self) -> u32 { let mut x = self.0; x ^= x << 13; x ^= x >> 17; x ^= x << 5; self.0 = x; x }
    /// 0..1
    #[inline]
    pub fn unit(&mut self) -> f32 { (self.next_u32() >> 8) as f32 / 16777216.0 }
    /// −1..1
    #[inline]
    pub fn bip(&mut self) -> f32 { self.unit() * 2.0 - 1.0 }
}
/// mulberry32 from two numbers (like `audio.rand01(a, b)` of the HTML version): 0..1, purely functional
pub fn rand01(a: u32, b: u32) -> f32 {
    let mut s = a.wrapping_mul(0x9e3779b1) ^ b.wrapping_mul(0x85ebca6b) ^ 0x6d2b79f5;
    s = s.wrapping_add(0x6d2b79f5);
    let mut t = (s ^ (s >> 15)).wrapping_mul(s | 1);
    t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 61));
    ((t ^ (t >> 14)) as f64 / 4294967296.0) as f32
}

// ------------------------------------------------------------------------------------------------ Smoothing
/// One-pole smoother per sample (independent of block size). `set` sets the target, `tick` returns the next value.
#[derive(Debug, Clone)]
pub struct Smooth { pub v: f32, pub t: f32, k: f32, settled: bool, fresh: bool }
impl Smooth {
    pub fn new(v: f32, tau_secs: f32, sr: f32) -> Self { Smooth { v, t: v, k: 1.0 - (-1.0 / (tau_secs.max(1e-4) * sr)).exp(), settled: true, fresh: true } }
    pub fn set_tau(&mut self, tau_secs: f32, sr: f32) { self.k = 1.0 - (-1.0 / (tau_secs.max(1e-4) * sr)).exp(); }
    #[inline]
    /// Set target; the very first call jumps immediately (no settling from the default value)
    pub fn set(&mut self, t: f32) {
        if self.fresh { self.fresh = false; self.v = t; self.t = t; self.settled = true; return; }
        if t != self.t { self.t = t; self.settled = false; }
    }
    /// jump immediately (start, reset)
    pub fn jump(&mut self, v: f32) { self.v = v; self.t = v; self.settled = true; self.fresh = false; }
    #[inline]
    pub fn tick(&mut self) -> f32 {
        if self.settled { return self.v; }
        self.v += (self.t - self.v) * self.k;
        if (self.t - self.v).abs() <= 1e-6 * (1.0 + self.t.abs()) { self.v = self.t; self.settled = true; }
        self.v
    }
    #[inline]
    pub fn is_settled(&self) -> bool { self.settled }
}

// ------------------------------------------------------------------------------------------------ Biquad (RBJ)
#[derive(Debug, Clone, Copy, Default)]
pub struct Biquad { b0: f32, b1: f32, b2: f32, a1: f32, a2: f32, z1: f32, z2: f32 }
impl Biquad {
    pub fn new() -> Self { Biquad { b0: 1.0, ..Default::default() } }
    fn set_raw(&mut self, b0: f32, b1: f32, b2: f32, a0: f32, a1: f32, a2: f32) {
        let i = 1.0 / a0;
        self.b0 = b0 * i; self.b1 = b1 * i; self.b2 = b2 * i; self.a1 = a1 * i; self.a2 = a2 * i;
    }
    fn prep(f: f32, q: f32, sr: f32) -> (f32, f32, f32) {
        let f = if f.is_finite() { f.clamp(8.0, sr * 0.49) } else { 1000.0 };
        let q = if q.is_finite() { q.clamp(0.05, 60.0) } else { 0.707 };
        let w = 2.0 * PI * f / sr;
        (w.cos(), w.sin() / (2.0 * q), w)
    }
    pub fn lowpass(&mut self, f: f32, q: f32, sr: f32) { let (c, al, _) = Self::prep(f, q, sr); self.set_raw((1.0 - c) * 0.5, 1.0 - c, (1.0 - c) * 0.5, 1.0 + al, -2.0 * c, 1.0 - al); }
    pub fn highpass(&mut self, f: f32, q: f32, sr: f32) { let (c, al, _) = Self::prep(f, q, sr); self.set_raw((1.0 + c) * 0.5, -(1.0 + c), (1.0 + c) * 0.5, 1.0 + al, -2.0 * c, 1.0 - al); }
    /// Band-pass with 0 dB peak
    pub fn bandpass(&mut self, f: f32, q: f32, sr: f32) { let (c, al, _) = Self::prep(f, q, sr); self.set_raw(al, 0.0, -al, 1.0 + al, -2.0 * c, 1.0 - al); }
    pub fn notch(&mut self, f: f32, q: f32, sr: f32) { let (c, al, _) = Self::prep(f, q, sr); self.set_raw(1.0, -2.0 * c, 1.0, 1.0 + al, -2.0 * c, 1.0 - al); }
    pub fn allpass(&mut self, f: f32, q: f32, sr: f32) { let (c, al, _) = Self::prep(f, q, sr); self.set_raw(1.0 - al, -2.0 * c, 1.0 + al, 1.0 + al, -2.0 * c, 1.0 - al); }
    pub fn highshelf(&mut self, f: f32, gain_db: f32, sr: f32) {
        let (c, _, w) = Self::prep(f, 0.707, sr);
        let a = 10f32.powf(gain_db / 40.0);
        let s = w.sin();
        let beta = 2.0 * a.sqrt() * s / (2.0f32).sqrt();
        self.set_raw(a * ((a + 1.0) + (a - 1.0) * c + beta), -2.0 * a * ((a - 1.0) + (a + 1.0) * c), a * ((a + 1.0) + (a - 1.0) * c - beta),
            (a + 1.0) - (a - 1.0) * c + beta, 2.0 * ((a - 1.0) - (a + 1.0) * c), (a + 1.0) - (a - 1.0) * c - beta);
    }
    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.z1;
        self.z1 = flush(self.b1 * x - self.a1 * y + self.z2);
        self.z2 = flush(self.b2 * x - self.a2 * y);
        y
    }
    pub fn reset(&mut self) { self.z1 = 0.0; self.z2 = 0.0; }
}

// ------------------------------------------------------------------------------------------------ One-pole filter / DC
#[derive(Debug, Clone, Copy, Default)]
pub struct OnePole { a: f32, z: f32 }
impl OnePole {
    pub fn new() -> Self { OnePole { a: 1.0, z: 0.0 } }
    pub fn set_freq(&mut self, f: f32, sr: f32) { let f = f.clamp(1.0, sr * 0.49); self.a = 1.0 - (-2.0 * PI * f / sr).exp(); }
    pub fn set_coef(&mut self, a: f32) { self.a = a.clamp(0.0, 1.0); }
    #[inline]
    pub fn lp(&mut self, x: f32) -> f32 { self.z += (x - self.z) * self.a; self.z = flush(self.z); self.z }
    /// High-pass = x − low-pass
    #[inline]
    pub fn hp(&mut self, x: f32) -> f32 { x - self.lp(x) }
    pub fn reset(&mut self) { self.z = 0.0; }
}

/// DC blocker (1st-order high-pass)
#[derive(Debug, Clone, Copy)]
pub struct DcBlock { x1: f32, y1: f32, r: f32 }
impl DcBlock {
    pub fn new(sr: f32, fc: f32) -> Self { DcBlock { x1: 0.0, y1: 0.0, r: 1.0 - 2.0 * PI * fc / sr } }
    #[inline]
    pub fn process(&mut self, x: f32) -> f32 { let y = x - self.x1 + self.r * self.y1; self.x1 = x; self.y1 = flush(y); y }
    pub fn reset(&mut self) { self.x1 = 0.0; self.y1 = 0.0; }
}

// ------------------------------------------------------------------------------------------------ TPT state-variable filter
#[derive(Debug, Clone, Copy, Default)]
pub struct SvfOut { pub lp: f32, pub bp: f32, pub hp: f32 }
/// Zavalishin SVF (stable when time-varying). `bp` is the band-pass with gain Q (peak), `bp_n` the normalized one (0 dB peak).
#[derive(Debug, Clone, Copy)]
pub struct Svf { g: f32, r2: f32, h: f32, s1: f32, s2: f32 }
impl Default for Svf { fn default() -> Self { Svf { g: 0.1, r2: 1.0, h: 1.0, s1: 0.0, s2: 0.0 } } }
impl Svf {
    pub fn set(&mut self, f: f32, q: f32, sr: f32) {
        let f = if f.is_finite() { f.clamp(5.0, sr * 0.45) } else { 1000.0 };
        let q = if q.is_finite() { q.clamp(0.3, 1000.0) } else { 0.7 };
        self.g = (PI * f / sr).tan();
        self.r2 = 1.0 / q; // 2R
        self.h = 1.0 / (1.0 + self.r2 * self.g + self.g * self.g);
    }
    #[inline]
    pub fn process(&mut self, x: f32) -> SvfOut {
        let hp = (x - (self.r2 + self.g) * self.s1 - self.s2) * self.h;
        let bp = self.g * hp + self.s1;
        let lp = self.g * bp + self.s2;
        self.s1 = flush(self.g * hp + bp);
        self.s2 = flush(self.g * bp + lp);
        SvfOut { lp, bp, hp }
    }
    /// normalized band-pass (0 dB peak)
    #[inline]
    pub fn bp_n(&mut self, x: f32) -> f32 { self.process(x).bp * self.r2 }
    pub fn reset(&mut self) { self.s1 = 0.0; self.s2 = 0.0; }
}

// ------------------------------------------------------------------------------------------------ Delay line
#[derive(Debug, Clone)]
pub struct Delay { buf: Vec<f32>, mask: usize, w: usize }
impl Delay {
    /// Room for at least `max_samples` of delay
    pub fn new(max_samples: usize) -> Self {
        let n = (max_samples + 8).next_power_of_two();
        Delay { buf: vec![0.0; n], mask: n - 1, w: 0 }
    }
    pub fn capacity(&self) -> usize { self.buf.len() - 4 }
    /// Write value (afterwards `tap(0)` returns it)
    #[inline]
    pub fn push(&mut self, x: f32) { self.w = (self.w + 1) & self.mask; self.buf[self.w] = x; }
    /// Integer delay: `tap(0)` = most recently written
    #[inline]
    pub fn tap(&self, d: usize) -> f32 { self.buf[(self.w.wrapping_sub(d)) & self.mask] }
    /// Fractional delay (cubic, Hermite): value lying `d` samples before the most recently written one (`read(0.0)` = last value)
    #[inline(always)]
    pub fn read(&self, d: f32) -> f32 {
        let d = if d.is_finite() { d.clamp(0.0, self.capacity() as f32 - 3.0) } else { 0.0 };
        // d ≥ 0 and finite: `as usize` truncates (= floor), avoiding the software call to `floorf` on simple CPUs
        let i = d as usize;
        let f = d - i as f32;
        let s0 = self.tap(i);
        let s1 = self.tap(i + 1);
        let s2 = self.tap(i + 2);
        let sm = if i == 0 { s0 } else { self.tap(i - 1) };
        let c1 = 0.5 * (s1 - sm);
        let c2 = sm - 2.5 * s0 + 2.0 * s1 - 0.5 * s2;
        let c3 = 0.5 * (s2 - sm) + 1.5 * (s0 - s1);
        ((c3 * f + c2) * f + c1) * f + s0
    }
    /// Fractional delay, linear (2 instead of 4 taps): for taps that are only summed (reverb output) and the economy levels
    #[inline(always)]
    pub fn read_lin(&self, d: f32) -> f32 {
        let d = if d.is_finite() { d.clamp(0.0, self.capacity() as f32 - 3.0) } else { 0.0 };
        let i = d as usize;
        let f = d - i as f32;
        let a = self.tap(i);
        a + (self.tap(i + 1) - a) * f
    }
    /// `read` (cubic, `hq`) or `read_lin`
    #[inline]
    pub fn read_q(&self, d: f32, hq: bool) -> f32 { if hq { self.read(d) } else { self.read_lin(d) } }
    /// For feedback paths: read **before** writing the new value with a total delay of `d` (≥ 1) samples
    #[inline]
    pub fn read_fb(&self, d: f32) -> f32 { self.read(d - 1.0) }
    #[inline]
    pub fn read_fb_q(&self, d: f32, hq: bool) -> f32 { self.read_q(d - 1.0, hq) }
    pub fn clear(&mut self) { for v in self.buf.iter_mut() { *v = 0.0; } }
}

/// All-pass lattice with fixed delay (reverb diffusion), optionally modulated
#[derive(Debug, Clone)]
pub struct AllpassDelay { d: Delay, pub len: f32, pub g: f32 }
impl AllpassDelay {
    pub fn new(max_len: usize, len: f32, g: f32) -> Self { AllpassDelay { d: Delay::new(max_len + 40), len, g } }
    /// Schroeder all-pass; `len` may change (modulated). Feedback via the Hermite read position.
    #[inline]
    pub fn process(&mut self, x: f32, len: f32) -> f32 {
        let dl = self.d.read_fb(len);
        let v = x - self.g * dl;
        self.d.push(flush(v));
        dl + self.g * v
    }
    pub fn tap(&self, d: f32) -> f32 { self.d.read(d) }
    pub fn tap_lin(&self, d: f32) -> f32 { self.d.read_lin(d) }
    /// Like `process`, but with linear interpolation of the feedback (economy level)
    #[inline]
    pub fn process_lin(&mut self, x: f32, len: f32) -> f32 {
        let dl = self.d.read_lin(len - 1.0);
        let v = x - self.g * dl;
        self.d.push(flush(v));
        dl + self.g * v
    }
    pub fn clear(&mut self) { self.d.clear(); }
}

// ------------------------------------------------------------------------------------------------ Phase / LFO
/// Phase accumulator 0..1 (f64, so that even 0.05 Hz runs cleanly at 96 kHz)
#[derive(Debug, Clone, Copy, Default)]
pub struct Phase { pub p: f64 }
impl Phase {
    #[inline]
    pub fn advance(&mut self, inc: f64) -> f64 { self.p += inc; if self.p >= 1.0 { self.p -= self.p.floor(); }
        if self.p < 0.0 { self.p -= self.p.floor(); } self.p }
}
#[inline]
pub fn sin_ph(p: f64) -> f32 { (p * TAU).sin() as f32 }
#[inline]
pub fn tri_ph(p: f64) -> f32 { let x = p as f32; if x < 0.5 { 4.0 * x - 1.0 } else { 3.0 - 4.0 * x } }

// ------------------------------------------------------------------------------------------------ Envelope follower
#[derive(Debug, Clone, Copy)]
pub struct Follower { pub env: f32, att: f32, rel: f32 }
impl Follower {
    pub fn new(sr: f32, att_s: f32, rel_s: f32) -> Self { Follower { env: 0.0, att: (-1.0 / (att_s.max(1e-5) * sr)).exp(), rel: (-1.0 / (rel_s.max(1e-5) * sr)).exp() } }
    pub fn set(&mut self, sr: f32, att_s: f32, rel_s: f32) { self.att = (-1.0 / (att_s.max(1e-5) * sr)).exp(); self.rel = (-1.0 / (rel_s.max(1e-5) * sr)).exp(); }
    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        let a = x.abs();
        let k = if a > self.env { self.att } else { self.rel };
        self.env = flush(a + (self.env - a) * k);
        self.env
    }
}

// ------------------------------------------------------------------------------------------------ Hilbert pair (Niemitalo)
const HILBERT_I: [f32; 4] = [0.6923878, 0.936_065_44, 0.988_229_5, 0.998_748_84];
const HILBERT_Q: [f32; 4] = [0.402_192_12, 0.856_171_1, 0.972_290_93, 0.995_288_5];
#[derive(Debug, Clone, Copy, Default)]
struct Ap2 { a2: f32, x1: f32, x2: f32, y1: f32, y2: f32 }
impl Ap2 {
    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        // H(z) = (a² − z⁻²) / (1 − a² z⁻²)
        let y = self.a2 * (x + self.y2) - self.x2;
        self.x2 = self.x1; self.x1 = x; self.y2 = self.y1; self.y1 = flush(y);
        y
    }
}
/// Two all-pass chains with ≈ 90° phase difference (from ≈ 40 Hz to near Nyquist). `process` returns (I, Q).
#[derive(Debug, Clone)]
pub struct Hilbert { i: [Ap2; 4], q: [Ap2; 4], i_dly: f32 }
impl Default for Hilbert { fn default() -> Self { Self::new() } }
impl Hilbert {
    pub fn new() -> Self {
        let mut h = Hilbert { i: [Ap2::default(); 4], q: [Ap2::default(); 4], i_dly: 0.0 };
        for k in 0..4 { h.i[k].a2 = HILBERT_I[k] * HILBERT_I[k]; h.q[k].a2 = HILBERT_Q[k] * HILBERT_Q[k]; }
        h
    }
    #[inline]
    pub fn process(&mut self, x: f32) -> (f32, f32) {
        let mut a = self.i_dly; // I chain runs one sample delayed
        self.i_dly = x;
        let mut b = x;
        for k in 0..4 { a = self.i[k].process(a); b = self.q[k].process(b); }
        (a, b)
    }
    pub fn reset(&mut self) { *self = Hilbert::new(); }
}

// ------------------------------------------------------------------------------------------------ 2x oversampling
const OS_TAPS: usize = 47; // odd, half-band
/// Polyphase oversampler (2×) with linear-phase half-band FIR (Blackman-Harris), ≈ 23 samples latency at the base rate
#[derive(Debug, Clone)]
pub struct Over2 { h: [f32; OS_TAPS], up_hist: [f32; OS_TAPS], dn_hist: [f32; OS_TAPS], up_pos: usize, dn_pos: usize }
impl Default for Over2 { fn default() -> Self { Self::new() } }
impl Over2 {
    pub fn new() -> Self {
        let mut h = [0.0f32; OS_TAPS];
        let c = (OS_TAPS - 1) as f64 / 2.0;
        let mut sum = 0.0f64;
        let mut tmp = [0.0f64; OS_TAPS];
        for (n, t) in tmp.iter_mut().enumerate() {
            let x = n as f64 - c;
            let sinc = if x == 0.0 { 0.5 } else { (std::f64::consts::PI * x * 0.5).sin() / (std::f64::consts::PI * x) };
            let w = n as f64 / (OS_TAPS - 1) as f64;
            let win = 0.35875 - 0.48829 * (TAU * w).cos() + 0.14128 * (2.0 * TAU * w).cos() - 0.01168 * (3.0 * TAU * w).cos();
            *t = sinc * win;
            sum += *t;
        }
        for n in 0..OS_TAPS { h[n] = (tmp[n] / sum) as f32; } // DC gain 1 (at rate 2x)
        Over2 { h, up_hist: [0.0; OS_TAPS], dn_hist: [0.0; OS_TAPS], up_pos: 0, dn_pos: 0 }
    }
    /// One input sample → two samples at double rate (gain 1)
    #[inline]
    pub fn up(&mut self, x: f32) -> [f32; 2] {
        self.up_pos = (self.up_pos + 1) % OS_TAPS;
        self.up_hist[self.up_pos] = x;
        // Zero stuffing: even taps → phase 0, odd taps → phase 1; factor 2 compensates the stuffing attenuation
        let (mut e, mut o) = (0.0f32, 0.0f32);
        let mut j = 0;
        while 2 * j < OS_TAPS {
            let v = self.up_hist[(self.up_pos + OS_TAPS - j) % OS_TAPS];
            e += self.h[2 * j] * v;
            if 2 * j + 1 < OS_TAPS { o += self.h[2 * j + 1] * v; }
            j += 1;
        }
        [2.0 * e, 2.0 * o]
    }
    /// Two samples at double rate → one output sample (low-pass, decimation)
    #[inline]
    pub fn down(&mut self, x: [f32; 2]) -> f32 {
        for v in x {
            self.dn_pos = (self.dn_pos + 1) % OS_TAPS;
            self.dn_hist[self.dn_pos] = v;
        }
        let mut acc = 0.0f32;
        for k in 0..OS_TAPS { acc += self.h[k] * self.dn_hist[(self.dn_pos + OS_TAPS - k) % OS_TAPS]; }
        acc
    }
    pub fn reset(&mut self) { self.up_hist = [0.0; OS_TAPS]; self.dn_hist = [0.0; OS_TAPS]; }
}

/// Tail length of an echo: time to −60 dB with gain `fb` per pass of the loop time `loop_s`
pub fn echo_tail(loop_s: f32, fb: f32) -> f32 {
    let fb = fb.clamp(0.0, 0.999);
    let n = if fb < 0.01 { 1.0 } else { (-6.9078 / fb.ln()).clamp(1.0, 200.0) };
    (loop_s * (n + 1.0)).min(30.0)
}

/// Make block-wise stereo processing with identical state per channel easier: check length
#[inline]
pub fn frames(l: &[f32], r: &[f32]) -> usize { l.len().min(r.len()) }

// ------------------------------------------------------------------------------------------------ Tests
#[cfg(test)]
pub mod testkit {
    use crate::api::{Ctx, Params};
    use pt_core::Puck;

    pub const SR: f32 = 48000.0;
    pub fn ctx() -> Ctx {
        Ctx { sr: SR, bpm: 117.1875, step_secs: 0.128, key: 0, scale: "minor".into(), prog_shift: 0, bar: 0, step_global: 0, playing: true, rng: 1 }
    }
    pub fn puck(ty: &str) -> Puck { Puck::new(1, ty, 0.0, 0.0) }
    /// Step in samples at this test clock (0.128 s = 6144 samples: divisible by 64 and 512)
    pub const STEP: usize = 6144;
    pub fn noise(n: usize, amp: f32, seed: u32) -> Vec<f32> { let mut r = super::Rng::new(seed); (0..n).map(|_| r.bip() * amp).collect() }
    pub fn params(a: f32, b: f32, c: f32) -> Params { Params { a, b, c, level: 0.8 } }
    pub fn sine(f: f32, amp: f32, n: usize) -> Vec<f32> { (0..n).map(|i| amp * (2.0 * std::f32::consts::PI * f * i as f32 / SR).sin()).collect() }
    pub fn rms(x: &[f32]) -> f32 { (x.iter().map(|v| (*v as f64) * (*v as f64)).sum::<f64>() / x.len().max(1) as f64).sqrt() as f32 }
    pub fn db(x: f32) -> f32 { 20.0 * x.max(1e-12).log10() }
    /// Magnitude of the DFT component at frequency f (Goertzel, with Hann window), normalized to sine amplitude
    pub fn mag_at(x: &[f32], f: f32) -> f32 {
        let n = x.len();
        let (mut re, mut im, mut wsum) = (0.0f64, 0.0f64, 0.0f64);
        for (i, v) in x.iter().enumerate() {
            let w = 0.5 - 0.5 * (2.0 * std::f64::consts::PI * i as f64 / (n as f64 - 1.0)).cos();
            let ph = 2.0 * std::f64::consts::PI * f as f64 * i as f64 / SR as f64;
            re += *v as f64 * w * ph.cos(); im -= *v as f64 * w * ph.sin(); wsum += w;
        }
        (2.0 * (re * re + im * im).sqrt() / wsum) as f32
    }
    /// Run the effect over the input block by block (same row for both channels if `r` is None)
    pub fn run(fx: &mut dyn crate::api::Effect, pk: &Puck, p: &Params, l: &[f32], r: &[f32], block: usize) -> (Vec<f32>, Vec<f32>) {
        let mut c = ctx();
        let (mut ol, mut or) = (l.to_vec(), r.to_vec());
        let n = l.len();
        let mut i = 0;
        while i < n {
            let e = (i + block).min(n);
            c.step_global = (i / STEP) as i64;
            fx.process(&c, pk, p, &mut ol[i..e], &mut or[i..e]);
            i = e;
        }
        (ol, or)
    }
}
