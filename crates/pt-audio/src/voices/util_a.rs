//! Local DSP helpers of the sources A (drums, percussion, noise).
//! Everything without memory allocation in the audio thread: voices live as values in fixed arrays (`Pool`).
#![allow(dead_code)]
use crate::api::{Ctx, NoteEvent};
use pt_core::Puck;
use std::f32::consts::{PI, TAU};

/// block size of the inner loop (stack buffer)
pub const CH: usize = 64;
const NONE: usize = usize::MAX;

// ------------------------------------------------------------------------------------------------ Zufall
#[inline]
pub fn hash32(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^= x >> 16;
    x
}
#[inline]
pub fn mix(a: u32, b: u32) -> u32 { hash32(a ^ hash32(b.wrapping_add(0x9e37_79b9))) }

/// small, fast, deterministic random generator (counter + hash, good spread even with small seeds)
#[derive(Clone, Copy, Debug)]
pub struct Rng(pub u32);
impl Rng {
    pub fn new(seed: u32) -> Self { Rng(hash32(seed ^ 0xa511_e9b3)) }
    #[inline]
    pub fn u32(&mut self) -> u32 {
        self.0 = self.0.wrapping_add(0x9e37_79b9);
        hash32(self.0)
    }
    /// 0..1
    #[inline]
    pub fn f01(&mut self) -> f32 { (self.u32() >> 8) as f32 * (1.0 / 16_777_216.0) }
    /// -1..1
    #[inline]
    pub fn bi(&mut self) -> f32 { (self.u32() >> 8) as f32 * (2.0 / 16_777_216.0) - 1.0 }
}

/// noise generators (white, pink after Kellet, brown as a leaky integrator)
#[derive(Clone, Copy, Debug)]
pub struct Noise {
    pub rng: Rng,
    p: [f32; 7],
    brown: f32,
    leak: f32,
    bscale: f32,
}
impl Noise {
    pub fn new(seed: u32, sr: f32) -> Self {
        let eps = (TAU * 18.0 / sr).min(0.5);
        let leak = 1.0 - eps;
        // spread of the output about 0.3 (a uniform distribution has σ = 0.577)
        let bscale = 0.3 * (2.0 * eps).sqrt() / 0.577;
        Noise { rng: Rng::new(seed), p: [0.0; 7], brown: 0.0, leak, bscale }
    }
    #[inline]
    pub fn white(&mut self) -> f32 { self.rng.bi() }
    #[inline]
    pub fn pink(&mut self) -> f32 {
        let w = self.rng.bi();
        let p = &mut self.p;
        p[0] = 0.99886 * p[0] + w * 0.0555179;
        p[1] = 0.99332 * p[1] + w * 0.0750759;
        p[2] = 0.96900 * p[2] + w * 0.153_852;
        p[3] = 0.86650 * p[3] + w * 0.3104856;
        p[4] = 0.55000 * p[4] + w * 0.5329522;
        p[5] = -0.7616 * p[5] - w * 0.0168980;
        let out = p[0] + p[1] + p[2] + p[3] + p[4] + p[5] + p[6] + w * 0.5362;
        p[6] = w * 0.115926;
        out * 0.25
    }
    #[inline]
    pub fn brown(&mut self) -> f32 {
        let w = self.rng.bi();
        self.brown = self.brown * self.leak + w * self.bscale;
        self.brown * 2.2
    }
}

// ------------------------------------------------------------------------------------------------ kleine Mathe
#[inline]
pub fn lerp(a: f32, b: f32, t: f32) -> f32 { a + (b - a) * t }
#[inline]
pub fn expmap(t: f32, lo: f32, hi: f32) -> f32 { lo * (hi / lo).powf(t.clamp(0.0, 1.0)) }
#[inline]
pub fn flush(x: f32) -> f32 { if x.abs() < 1e-20 { 0.0 } else { x } }
#[inline]
pub fn tanh_fast(x: f32) -> f32 {
    let x = x.clamp(-3.0, 3.0);
    let x2 = x * x;
    x * (27.0 + x2) / (27.0 + 9.0 * x2)
}
/// saturation with level compensation (output at input 1 ≈ 1)
#[inline]
pub fn sat(x: f32, drive: f32) -> f32 {
    if drive < 0.02 { return x; }
    tanh_fast(x * drive) / tanh_fast(drive)
}
/// Wellenfalter (Dreiecksspiegelung an ±1)
#[inline]
pub fn fold(x: f32) -> f32 {
    let y = (x + 1.0) * 0.25;
    let y = y - y.floor();
    (y * 4.0 - 2.0).abs() - 1.0
}
/// soft limiter: linear up to 0.7, then a knee, upper limit 1.15
#[inline]
pub fn limit(x: f32) -> f32 {
    let a = x.abs();
    if a <= 0.7 { x } else { x.signum() * (0.7 + 0.45 * tanh_fast((a - 0.7) / 0.45)) }
}
#[inline]
pub fn decay_k(t60: f32, sr: f32) -> f32 { (-6.907_755 / (t60.max(1e-4) * sr)).exp() }
#[inline]
pub fn semis(st: f32) -> f32 { (st * (std::f32::consts::LN_2 / 12.0)).exp() }
/// Equal-power pan: (left, right), centre = (1, 1)
#[inline]
pub fn pan_gains(pan: f32) -> (f32, f32) {
    let a = (pan.clamp(-1.0, 1.0) + 1.0) * std::f32::consts::FRAC_PI_4;
    (a.cos() * std::f32::consts::SQRT_2, a.sin() * std::f32::consts::SQRT_2)
}

// ------------------------------------------------------------------------------------------------ Filter
/// state-variable filter (TPT, stable under fast modulation). `tick` returns (low-pass, band-pass, high-pass).
#[derive(Clone, Copy, Debug)]
pub struct Svf { ic1: f32, ic2: f32, a1: f32, a2: f32, a3: f32, k: f32 }
impl Svf {
    pub fn new() -> Self {
        let mut s = Svf { ic1: 0.0, ic2: 0.0, a1: 0.0, a2: 0.0, a3: 0.0, k: 1.0 };
        s.set(1000.0, 0.707, 48_000.0);
        s
    }
    pub fn with(f: f32, q: f32, sr: f32) -> Self { let mut s = Self::new(); s.set(f, q, sr); s }
    pub fn set(&mut self, f: f32, q: f32, sr: f32) {
        let f = f.clamp(8.0, sr * 0.47);
        let g = (PI * f / sr).tan();
        let k = 1.0 / q.max(0.05);
        self.k = k;
        self.a1 = 1.0 / (1.0 + g * (g + k));
        self.a2 = g * self.a1;
        self.a3 = g * self.a2;
    }
    pub fn reset(&mut self) { self.ic1 = 0.0; self.ic2 = 0.0; }
    #[inline]
    pub fn tick(&mut self, x: f32) -> (f32, f32, f32) {
        let v3 = x - self.ic2;
        let v1 = self.a1 * self.ic1 + self.a2 * v3;
        let v2 = self.ic2 + self.a2 * self.ic1 + self.a3 * v3;
        self.ic1 = 2.0 * v1 - self.ic1;
        self.ic2 = 2.0 * v2 - self.ic2;
        (v2, v1, x - self.k * v1 - v2)
    }
    #[inline]
    pub fn lp(&mut self, x: f32) -> f32 { self.tick(x).0 }
    #[inline]
    pub fn bp(&mut self, x: f32) -> f32 { self.tick(x).1 }
    #[inline]
    pub fn hp(&mut self, x: f32) -> f32 { self.tick(x).2 }
}
impl Default for Svf { fn default() -> Self { Self::new() } }

/// Einpol-Tiefpass
#[derive(Clone, Copy, Debug, Default)]
pub struct Lp1 { y: f32, a: f32 }
impl Lp1 {
    pub fn new(f: f32, sr: f32) -> Self { let mut s = Lp1 { y: 0.0, a: 0.0 }; s.set(f, sr); s }
    pub fn set(&mut self, f: f32, sr: f32) { self.a = 1.0 - (-TAU * f.min(sr * 0.45) / sr).exp(); }
    #[inline]
    pub fn tick(&mut self, x: f32) -> f32 { self.y += self.a * (x - self.y) + 1e-20; self.y }
    #[inline]
    pub fn hp(&mut self, x: f32) -> f32 { x - self.tick(x) }
}

// ------------------------------------------------------------------------------------------------ envelopes
/// rise (linear) → hold → exponential decay; after the hold optionally a different (faster) decay.
#[derive(Clone, Copy, Debug)]
pub struct Env { pub v: f32, stage: u8, inc: f32, hold: u32, k: f32, k_rel: f32, held: bool }
impl Env {
    pub fn new(sr: f32, att: f32, hold: f32, t60: f32) -> Self {
        let k = decay_k(t60, sr);
        Env { v: 0.0, stage: 0, inc: 1.0 / (att * sr).max(1.0), hold: (hold * sr) as u32, k, k_rel: k, held: hold > 0.0 }
    }
    /// different decay after the hold time (e.g. hat closes)
    pub fn rel(mut self, sr: f32, t60: f32) -> Self { self.k_rel = decay_k(t60, sr); self }
    #[inline]
    pub fn tick(&mut self) -> f32 {
        match self.stage {
            0 => { self.v += self.inc; if self.v >= 1.0 { self.v = 1.0; self.stage = 1; } }
            1 => {
                if self.hold > 0 { self.hold -= 1; } else { self.stage = 2; if self.held { self.k = self.k_rel; } }
            }
            _ => { self.v *= self.k; if self.v < 1e-9 { self.v = 0.0; } }
        }
        self.v
    }
    pub fn dead(&self) -> bool { self.stage == 2 && self.v < 3e-5 }
    /// straight into the decay (choke)
    pub fn cut(&mut self, sr: f32, t60: f32) { self.stage = 2; self.k = decay_k(t60, sr); }
}

/// Ausblendung (Choke, Stimmenklau)
#[derive(Clone, Copy, Debug)]
pub struct Fade { pub v: f32, k: f32 }
impl Fade {
    pub fn new() -> Self { Fade { v: 1.0, k: 1.0 } }
    pub fn start(&mut self, secs: f32, sr: f32) { self.k = decay_k(secs, sr); }
    #[inline]
    pub fn tick(&mut self) -> f32 { self.v *= self.k; self.v }
    pub fn dead(&self) -> bool { self.v < 1e-3 }
}
impl Default for Fade { fn default() -> Self { Self::new() } }

// ------------------------------------------------------------------------------------------------ Oszillatoren
#[inline]
pub fn polyblep(t: f32, dt: f32) -> f32 {
    if t < dt { let x = t / dt; 2.0 * x - x * x - 1.0 }
    else if t > 1.0 - dt { let x = (t - 1.0) / dt; x * x + 2.0 * x + 1.0 }
    else { 0.0 }
}
/// square with PolyBLEP (band-limited)
#[derive(Clone, Copy, Debug, Default)]
pub struct Square { pub ph: f32 }
impl Square {
    pub fn new(ph: f32) -> Self { Square { ph } }
    #[inline]
    pub fn tick(&mut self, f: f32, sr: f32) -> f32 {
        let dt = (f / sr).clamp(1e-5, 0.45);
        let mut v = if self.ph < 0.5 { 1.0 } else { -1.0 };
        v += polyblep(self.ph, dt);
        let mut p2 = self.ph + 0.5;
        if p2 >= 1.0 { p2 -= 1.0; }
        v -= polyblep(p2, dt);
        self.ph += dt;
        if self.ph >= 1.0 { self.ph -= 1.0; }
        v
    }
}
/// sine over phase 0..1
#[inline]
pub fn sinp(ph: f32) -> f32 { (ph * TAU).sin() }

/// Bank abklingender Sinusschwingungen (Modalsynthese: Holz, Metall, Membran)
#[derive(Clone, Copy, Debug)]
pub struct Modal<const N: usize> { ph: [f32; N], inc: [f32; N], amp: [f32; N], k: [f32; N] }
impl<const N: usize> Modal<N> {
    pub fn new() -> Self { Modal { ph: [0.0; N], inc: [0.0; N], amp: [0.0; N], k: [1.0; N] } }
    pub fn set(&mut self, i: usize, f: f32, amp: f32, t60: f32, phase: f32, sr: f32) {
        if i >= N { return; }
        let ok = f > 10.0 && f < sr * 0.45;
        self.inc[i] = f / sr;
        self.amp[i] = if ok { amp } else { 0.0 };
        self.k[i] = decay_k(t60, sr);
        self.ph[i] = phase;
    }
    /// track the frequency (e.g. pitch contour)
    pub fn set_freq(&mut self, i: usize, f: f32, sr: f32) { if i < N { self.inc[i] = f / sr; } }
    #[inline]
    pub fn tick(&mut self) -> f32 {
        let mut s = 0.0;
        for i in 0..N {
            if self.amp[i] != 0.0 {
                s += self.amp[i] * sinp(self.ph[i]);
                self.ph[i] += self.inc[i];
                if self.ph[i] >= 1.0 { self.ph[i] -= 1.0; }
                self.amp[i] *= self.k[i];
                if self.amp[i] < 1e-7 { self.amp[i] = 0.0; }
            }
        }
        s
    }
    /// sum of individual partials (left: even, right: odd) for stereo
    #[inline]
    pub fn tick_split(&mut self) -> (f32, f32) {
        let (mut a, mut b) = (0.0, 0.0);
        for i in 0..N {
            if self.amp[i] != 0.0 {
                let v = self.amp[i] * sinp(self.ph[i]);
                if i % 2 == 0 { a += v } else { b += v }
                self.ph[i] += self.inc[i];
                if self.ph[i] >= 1.0 { self.ph[i] -= 1.0; }
                self.amp[i] *= self.k[i];
                if self.amp[i] < 1e-7 { self.amp[i] = 0.0; }
            }
        }
        (a, b)
    }
}
impl<const N: usize> Default for Modal<N> { fn default() -> Self { Self::new() } }

// ------------------------------------------------------------------------------------------------ Bitreduktion, Oversampling
#[derive(Clone, Copy, Debug)]
pub struct Crush { n: u32, cnt: u32, held: f32, levels: f32 }
impl Crush {
    pub fn new(bits: f32, hold: u32) -> Self { Crush { n: hold.max(1), cnt: 0, held: 0.0, levels: (2.0f32).powf(bits - 1.0) } }
    pub fn from_rate(bits: f32, rate: f32, sr: f32) -> Self { Self::new(bits, (sr / rate).round().max(1.0) as u32) }
    #[inline]
    pub fn tick(&mut self, x: f32) -> f32 {
        if self.cnt == 0 { self.held = (x * self.levels).round() / self.levels; }
        self.cnt += 1;
        if self.cnt >= self.n { self.cnt = 0; }
        self.held
    }
}

/// 2× oversampling for nonlinear stages (4th-order low-pass before and after the characteristic curve)
#[derive(Clone, Copy, Debug)]
pub struct Os2 { up: [Svf; 2], dn: [Svf; 2] }
impl Os2 {
    pub fn new(sr: f32, frac: f32) -> Self {
        let fc = frac * sr;
        let mk = || [Svf::with(fc, 0.5412, 2.0 * sr), Svf::with(fc, 1.3066, 2.0 * sr)];
        Os2 { up: mk(), dn: mk() }
    }
    #[inline]
    pub fn process<F: Fn(f32) -> f32>(&mut self, x: f32, f: F) -> f32 {
        let mut out = 0.0;
        for k in 0..2 {
            let inp = if k == 0 { 2.0 * x } else { 0.0 };
            let u0 = self.up[0].lp(inp);
            let u = self.up[1].lp(u0);
            let y = f(u);
            let y0 = self.dn[0].lp(y);
            out = self.dn[1].lp(y0);
        }
        out
    }
}

// ------------------------------------------------------------------------------------------------ ex values and trigger parameters
pub fn ex_f(p: &Puck, key: &str, def: f32) -> f32 {
    p.ex.get(key).and_then(|v| v.as_f64()).map(|x| x as f32).filter(|x| x.is_finite()).unwrap_or(def)
}
pub fn ex_opt(p: &Puck, key: &str) -> Option<f32> {
    p.ex.get(key).and_then(|v| v.as_f64()).map(|x| x as f32).filter(|x| x.is_finite())
}
/// sound variant: `ex.var` (integer) takes precedence, otherwise bands of `c`
pub fn variant(c: f32, n: usize, p: &Puck) -> usize {
    if let Some(v) = ex_opt(p, "var") { return (v.round().max(0.0) as usize).min(n - 1); }
    ((c.clamp(0.0, 1.0) * n as f32).floor() as usize).min(n - 1)
}
/// sound variant with appended variants: `ex.var` (integer, 0…`total`−1) takes precedence, otherwise the bands of `c` choose only among the
/// original `legacy` variants (`floor(c · legacy)`), so that old scenes sound the same. New variants (index ≥ `legacy`) exist only through `ex.var`.
pub fn variant_l(c: f32, legacy: usize, total: usize, p: &Puck) -> usize {
    let total = total.max(1);
    if let Some(v) = ex_opt(p, "var") { return (v.round().max(0.0) as usize).min(total - 1); }
    ((c.clamp(0.0, 1.0) * legacy as f32).floor() as usize).min(legacy.min(total) - 1)
}
/// pitch only if set: step with its own note degree or MIDI play; reference C4 (60) = unchanged
pub fn note_ratio(puck: &Puck, ev: &NoteEvent) -> f32 {
    let set = match ev.step {
        None => ev.note.is_finite() && ev.note > 0.0,
        Some(s) => puck.notes.as_ref().and_then(|n| n.get(s)).is_some_and(|v| v.is_some()) && ev.note.is_finite() && ev.note > 0.0,
    };
    if set { semis((ev.note - 60.0).clamp(-24.0, 24.0)) } else { 1.0 }
}

/// everything a voice must know about the hit when triggered
#[derive(Clone, Debug)]
pub struct Tp {
    pub sr: f32,
    /// overall level from velocity, accent, ratchet
    pub gain: f32,
    pub vel: f32,
    pub accent: bool,
    pub slide: bool,
    pub ri: u8,
    pub rn: u8,
    /// hold time in seconds, 0 = none
    pub hold: f32,
    pub hum: f32,
    pub rng: Rng,
    /// decay factor from `ex.dec` and ratchet
    pub dec: f32,
    /// pitch factor from `ex.tune`
    pub tune: f32,
    /// pitch factor from a set note (1 = none; only perc/noise use it)
    pub nr: f32,
    pub pan: f32,
    /// stereo width 0..1; None = default of the variant
    pub wid: Option<f32>,
    pub step_secs: f32,
}
impl Tp {
    pub fn new(sr: f32, ctx: &Ctx, puck: &Puck, ev: &NoteEvent, counter: u32) -> Tp {
        let step = ev.step.map_or(0xffff, |s| s as u32);
        let seed = mix(
            mix(ctx.rng, puck.id),
            mix(counter, (ctx.step_global as u32) ^ (step << 20) ^ ((ev.ratchet.0 as u32) << 28)),
        );
        let vel = if ev.velocity > 0.0 { ev.velocity.min(1.2) } else { 0.8 };
        let (ri, rn) = (ev.ratchet.0, ev.ratchet.1.max(1));
        let mut gain = vel;
        if ev.accent { gain *= 1.2; }
        let mut dec = (2.0f32).powf(2.0 * ex_f(puck, "dec", 0.5).clamp(0.0, 1.0) - 1.0);
        if rn > 1 {
            gain *= (1.0 - 0.09 * ri as f32).max(0.5);
            dec /= 1.0 + 0.3 * (rn - 1) as f32;
        }
        let nr = note_ratio(puck, ev);
        Tp {
            sr, gain, vel: vel.min(1.0), accent: ev.accent, slide: ev.slide, ri, rn,
            hold: (ev.hold_frames as f32 / sr).min(8.0),
            hum: ex_f(puck, "hum", 0.5).clamp(0.0, 1.0),
            rng: Rng::new(seed), dec,
            tune: semis(ex_f(puck, "tune", 0.0).clamp(-12.0, 12.0)),
            nr,
            pan: ex_f(puck, "pan", 0.0).clamp(-1.0, 1.0),
            wid: ex_opt(puck, "wid").map(|w| w.clamp(0.0, 1.0)),
            step_secs: ctx.step_secs.max(0.01),
        }
    }
    /// random deviation ±amt·(2·hum): with default humanize ±amt
    #[inline]
    pub fn jit(&mut self, amt: f32) -> f32 { self.rng.bi() * amt * self.hum * 2.0 }
}

// ------------------------------------------------------------------------------------------------ Stimmenpool
pub trait Hit {
    fn tick(&mut self) -> (f32, f32);
    fn alive(&self) -> bool;
    fn choke(&mut self, secs: f32);
}

struct Slot<H> { hit: Option<H>, delay: usize, choke_in: usize, choke_secs: f32, age: u32 }

pub struct Pool<H: Hit, const N: usize> { slots: [Slot<H>; N], age: u32 }
impl<H: Hit, const N: usize> Pool<H, N> {
    pub fn new() -> Self {
        Pool { slots: std::array::from_fn(|_| Slot { hit: None, delay: 0, choke_in: NONE, choke_secs: 0.0, age: 0 }), age: 0 }
    }
    pub fn start(&mut self, delay: usize, hit: H) {
        self.age = self.age.wrapping_add(1);
        let mut idx = 0;
        let mut oldest = u32::MAX;
        let mut free = None;
        for (i, s) in self.slots.iter().enumerate() {
            if s.hit.is_none() { free = Some(i); break; }
            let a = self.age.wrapping_sub(s.age); // age (larger = older)
            if oldest == u32::MAX || a > oldest { oldest = a; idx = i; }
        }
        let idx = free.unwrap_or(idx);
        let s = &mut self.slots[idx];
        s.hit = Some(hit);
        s.delay = delay;
        s.choke_in = NONE;
        s.age = self.age;
    }
    /// all voices sounding so far (or pending) are faded out from frame `at`
    pub fn choke_all(&mut self, at: usize, secs: f32) {
        for s in self.slots.iter_mut() {
            if s.hit.is_some() && s.delay <= at {
                s.choke_in = s.choke_in.min(at);
                s.choke_secs = secs;
            }
        }
    }
    pub fn clear(&mut self) { for s in self.slots.iter_mut() { s.hit = None; s.delay = 0; s.choke_in = NONE; } }
    pub fn active(&self) -> bool { self.slots.iter().any(|s| s.hit.is_some()) }
    pub fn count(&self) -> usize { self.slots.iter().filter(|s| s.hit.is_some()).count() }
    /// adds all voices into l/r, after `post` (kit, saturation, limiter)
    pub fn render(&mut self, l: &mut [f32], r: &mut [f32], post: &mut Post) {
        let n = l.len().min(r.len());
        let mut pos = 0;
        while pos < n {
            let m = (n - pos).min(CH);
            let mut bl = [0.0f32; CH];
            let mut br = [0.0f32; CH];
            for s in self.slots.iter_mut() {
                let Some(h) = s.hit.as_mut() else { continue };
                if s.choke_in != NONE {
                    if s.choke_in < m { h.choke(s.choke_secs); s.choke_in = NONE; } else { s.choke_in -= m; }
                }
                let start = if s.delay >= m { s.delay -= m; continue } else { let d = s.delay; s.delay = 0; d };
                let mut dead = false;
                for i in start..m {
                    let (a, b) = h.tick();
                    bl[i] += a;
                    br[i] += b;
                    if !h.alive() { dead = true; break; }
                }
                if dead { s.hit = None; }
            }
            post.process(&mut bl[..m], &mut br[..m]);
            for i in 0..m { l[pos + i] += bl[i]; r[pos + i] += br[i]; }
            pos += m;
        }
    }
}
impl<H: Hit, const N: usize> Default for Pool<H, N> { fn default() -> Self { Self::new() } }

// ------------------------------------------------------------------------------------------------ kit, saturation, limiter (per source)
/// post-processing of the source: `ex.kit` (0 clean, 1 clear/bright, 2 warm/tape, 3 lo-fi), `ex.sat` (0..1), then limiter
pub struct Post {
    sr: f32,
    kit: u8,
    drive: f32,
    hp_l: Lp1, hp_r: Lp1,
    warm_l: Lp1, warm_r: Lp1,
    low_l: Lp1, low_r: Lp1,
    lo_l: Lp1, lo_r: Lp1,
    cr_l: Crush, cr_r: Crush,
    os_l: Os2, os_r: Os2,
}
impl Post {
    pub fn new(sr: f32) -> Self {
        Post {
            sr, kit: 0, drive: 0.0,
            hp_l: Lp1::new(3500.0, sr), hp_r: Lp1::new(3500.0, sr),
            warm_l: Lp1::new(5500.0, sr), warm_r: Lp1::new(5500.0, sr),
            low_l: Lp1::new(220.0, sr), low_r: Lp1::new(220.0, sr),
            lo_l: Lp1::new(7000.0, sr), lo_r: Lp1::new(7000.0, sr),
            cr_l: Crush::from_rate(10.0, 11_025.0, sr), cr_r: Crush::from_rate(10.0, 11_025.0, sr),
            os_l: Os2::new(sr, 0.4), os_r: Os2::new(sr, 0.4),
        }
    }
    pub fn configure(&mut self, p: &Puck) {
        self.kit = ex_f(p, "kit", 0.0).round().clamp(0.0, 3.0) as u8;
        self.drive = ex_f(p, "sat", 0.0).clamp(0.0, 1.0) * 5.0;
    }
    pub fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        let kit = self.kit;
        let drive = if kit == 2 { self.drive.max(0.9) } else if kit == 3 { self.drive.max(0.6) } else { self.drive };
        for i in 0..l.len().min(r.len()) {
            let (mut a, mut b) = (l[i], r[i]);
            match kit {
                1 => {
                    a += 0.5 * self.hp_l.hp(a);
                    b += 0.5 * self.hp_r.hp(b);
                }
                2 => {
                    a = self.warm_l.tick(a) * 0.9 + self.low_l.tick(a) * 0.3;
                    b = self.warm_r.tick(b) * 0.9 + self.low_r.tick(b) * 0.3;
                }
                3 => {
                    a = self.lo_l.tick(self.cr_l.tick(a));
                    b = self.lo_r.tick(self.cr_r.tick(b));
                }
                _ => {}
            }
            if drive > 0.02 {
                a = self.os_l.process(a, |x| sat(x, 1.0 + drive));
                b = self.os_r.process(b, |x| sat(x, 1.0 + drive));
            }
            l[i] = limit(flush(a));
            r[i] = limit(flush(b));
        }
    }
}
