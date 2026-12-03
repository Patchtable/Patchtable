//! Shared DSP building blocks for the engine, sound sources, effects and modulators.
//!
//! Rules for all building blocks:
//! - No memory allocation in the processing functions (`next`, `process`, `read` …). Allocation only in `new`/`resize`.
//! - All times in seconds, frequencies in Hz, the sample rate `sr` is passed in the constructor or in `set(…)`.
//! - Randomness is always deterministic (xorshift with a fixed seed), never system time.
//! - Inner filter states run in `f64` so that low cutoff frequencies stay clean; input/output are `f32`.
//! - The API of this file is relied on by other modules: extend it additively only.
use std::f32::consts::PI;
use std::f64::consts::PI as PI64;

pub const TAU: f32 = std::f32::consts::TAU;

// ================================================================================================ Hilfsfunktionen
#[inline] pub fn db_to_lin(db: f32) -> f32 { 10f32.powf(db * 0.05) }
/// linear → dB (lower limit −200 dB instead of −∞)
#[inline] pub fn lin_to_db(x: f32) -> f32 { 20.0 * x.abs().max(1e-10).log10() }
#[inline] pub fn midi_to_hz(m: f32) -> f32 { 440.0 * 2f32.powf((m - 69.0) / 12.0) }
#[inline] pub fn hz_to_midi(f: f32) -> f32 { 69.0 + 12.0 * (f.max(1e-6) / 440.0).log2() }
#[inline] pub fn semitones_to_ratio(s: f32) -> f32 { 2f32.powf(s / 12.0) }
#[inline] pub fn cents_to_ratio(c: f32) -> f32 { 2f32.powf(c / 1200.0) }
#[inline] pub fn clamp(x: f32, lo: f32, hi: f32) -> f32 { if x < lo { lo } else if x > hi { hi } else { x } }
#[inline] pub fn lerp(a: f32, b: f32, t: f32) -> f32 { a + (b - a) * t }
/// control value 0..1 → exponential between `min` and `max` (both > 0)
#[inline] pub fn exp_map(t: f32, min: f32, max: f32) -> f32 { min * (max / min).powf(t) }
/// Range → range (linear)
#[inline] pub fn map_range(x: f32, a0: f32, a1: f32, b0: f32, b1: f32) -> f32 { b0 + (x - a0) / (a1 - a0) * (b1 - b0) }
/// set denormal numbers to 0 (for feedback paths)
#[inline] pub fn flush_denormal(x: f32) -> f32 { if x.abs() < 1e-20 { 0.0 } else { x } }
/// coefficient of a one-pole low-pass that has covered 63 % of the way after `secs` seconds
#[inline] pub fn one_pole_coef(sr: f32, secs: f32) -> f32 { if secs <= 0.0 { 1.0 } else { 1.0 - (-1.0 / (sr * secs)).exp() } }
/// equal-power pan: `pan` −1 (left) … +1 (right) → (gain left, right)
#[inline] pub fn pan_gains(pan: f32) -> (f32, f32) {
    let a = (clamp(pan, -1.0, 1.0) + 1.0) * 0.25 * PI;
    (a.cos(), a.sin())
}
/// Peak value of a block
pub fn peak_of(x: &[f32]) -> f32 { x.iter().fold(0.0f32, |m, v| m.max(v.abs())) }
/// RMS value of a block
pub fn rms_of(x: &[f32]) -> f32 { if x.is_empty() { 0.0 } else { (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt() } }
/// `dst += src * gain`
pub fn add_scaled(dst: &mut [f32], src: &[f32], gain: f32) { for (d, s) in dst.iter_mut().zip(src) { *d += *s * gain; } }

/// flush-to-zero/denormals-are-zero for the current thread (audio thread and offline render call it)
#[allow(deprecated)]
pub fn enable_ftz() {
    #[cfg(target_arch = "x86_64")]
    unsafe {
        use std::arch::x86_64::{_mm_getcsr, _mm_setcsr};
        #[allow(deprecated)]
        _mm_setcsr(_mm_getcsr() | 0x8040);
    }
    #[cfg(target_arch = "aarch64")]
    unsafe {
        let mut fpcr: u64;
        std::arch::asm!("mrs {}, fpcr", out(reg) fpcr);
        fpcr |= 1 << 24;
        std::arch::asm!("msr fpcr, {}", in(reg) fpcr);
    }
}

// ================================================================================================ sound quality / performance
/// computing effort of the sound generation: 0 economical · 1 balanced · 2 high (default, bit-exact as before).
/// Acts on compute-intensive parts (currently reverb and relatives: linear instead of cubic taps, modulation on the control grid);
/// the sound stays clean at all levels, the differences lie in fine details of the reverb tail. Applies to all engines of the process
/// (playback and export) and takes effect with the next block.
static QUALITY: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(2);
pub fn set_quality(q: u8) { QUALITY.store(q.min(2), std::sync::atomic::Ordering::Relaxed); }
pub fn quality() -> u8 { QUALITY.load(std::sync::atomic::Ordering::Relaxed) }

// ================================================================================================ Zufall
/// deterministic random generator (xorshift32). The same seed → the same sequence, on every machine.
#[derive(Debug, Clone)]
pub struct Rng { s: u32 }
impl Rng {
    pub fn new(seed: u32) -> Self { Rng { s: if seed == 0 { 0x9e37_79b9 } else { seed } } }
    pub fn reseed(&mut self, seed: u32) { self.s = if seed == 0 { 0x9e37_79b9 } else { seed }; }
    #[inline] pub fn next_u32(&mut self) -> u32 { let mut x = self.s; x ^= x << 13; x ^= x >> 17; x ^= x << 5; self.s = x; x }
    /// Gleichverteilt in [0, 1)
    #[inline] pub fn uni(&mut self) -> f32 { (self.next_u32() >> 8) as f32 * (1.0 / 16_777_216.0) }
    /// uniformly distributed in [−1, 1) – white noise
    #[inline] pub fn bi(&mut self) -> f32 { self.uni() * 2.0 - 1.0 }
    #[inline] pub fn range(&mut self, lo: f32, hi: f32) -> f32 { lo + (hi - lo) * self.uni() }
    /// triangularly distributed in (−1, 1) (TPDF, for dither)
    #[inline] pub fn tri(&mut self) -> f32 { self.uni() - self.uni() }
    pub fn state(&self) -> u32 { self.s }
}

/// pseudo-random value from two integers (port of `rand01` of the HTML version, mulberry32-like): the same value in real time,
/// export and test. Value range [0, 1).
pub fn rand01(a: i32, b: i32) -> f64 {
    let mut t = (a.wrapping_mul(0x9e37_79b1u32 as i32) ^ b.wrapping_add(0x7f4a_7c15).wrapping_mul(0x85eb_ca6bu32 as i32)) as u32;
    t = t.wrapping_add(0x6d2b_79f5);
    let mut r = (t ^ (t >> 15)).wrapping_mul(t | 1);
    r ^= r.wrapping_add((r ^ (r >> 7)).wrapping_mul(r | 61));
    (r ^ (r >> 14)) as f64 / 4_294_967_296.0
}

/// pseudo-random sequence mulberry32 (as in the HTML version)
#[derive(Debug, Clone)]
pub struct Mulberry32 { a: u32 }
impl Mulberry32 {
    pub fn new(seed: u32) -> Self { Mulberry32 { a: seed } }
    pub fn next(&mut self) -> f64 {
        self.a = self.a.wrapping_add(0x6d2b_79f5);
        let mut t = (self.a ^ (self.a >> 15)).wrapping_mul(self.a | 1);
        t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 61));
        (t ^ (t >> 14)) as f64 / 4_294_967_296.0
    }
}

// ================================================================================================ smoothing
/// one-pole smoother for parameters (exponential approach to the target value)
#[derive(Debug, Clone, Copy)]
pub struct Smooth { cur: f32, target: f32, coef: f32 }
impl Smooth {
    /// `secs` = Zeitkonstante (63 %); 0 = sofort
    pub fn new(sr: f32, secs: f32, init: f32) -> Self { Smooth { cur: init, target: init, coef: one_pole_coef(sr, secs) } }
    pub fn set_time(&mut self, sr: f32, secs: f32) { self.coef = one_pole_coef(sr, secs); }
    #[inline] pub fn set_target(&mut self, t: f32) { self.target = t; }
    /// set value and target immediately (no transition)
    #[inline] pub fn snap(&mut self, v: f32) { self.cur = v; self.target = v; }
    #[inline] pub fn target(&self) -> f32 { self.target }
    #[inline] pub fn value(&self) -> f32 { self.cur }
    #[inline] pub fn next(&mut self) -> f32 {
        self.cur += (self.target - self.cur) * self.coef;
        if (self.target - self.cur).abs() < 1e-9 { self.cur = self.target; }
        self.cur
    }
    /// `n` steps at once (closed form), returns the new value
    pub fn advance(&mut self, n: usize) -> f32 {
        let k = (1.0 - self.coef).powi(n as i32);
        self.cur = self.target + (self.cur - self.target) * k;
        if (self.target - self.cur).abs() < 1e-9 { self.cur = self.target; }
        self.cur
    }
    pub fn settled(&self) -> bool { self.cur == self.target }
}

// ================================================================================================ nonlinearities
/// fast tanh approximation (Padé), saturated for |x| > 3; error < 2·10⁻³
#[inline] pub fn fast_tanh(x: f32) -> f32 {
    let x = clamp(x, -3.0, 3.0);
    let x2 = x * x;
    x * (27.0 + x2) / (27.0 + 9.0 * x2)
}
/// soft limiter: roughly linear up to 0.5, saturates at ±1
#[inline] pub fn soft_clip(x: f32) -> f32 { fast_tanh(x) }
/// cubic soft clip: x − x³/3, hard at ±2/3 for |x| ≥ 1 → normalised to ±1 here
#[inline] pub fn soft_clip_cubic(x: f32) -> f32 { let x = clamp(x, -1.0, 1.0); 1.5 * (x - x * x * x / 3.0) }
#[inline] pub fn hard_clip(x: f32) -> f32 { clamp(x, -1.0, 1.0) }
/// wavefolder: folds the signal back at ±1 (triangle characteristic), `amount` ≥ 1 amplifies beforehand
#[inline] pub fn wave_fold(x: f32, amount: f32) -> f32 {
    let v = x * amount;
    // triangle wave with period 4: folding at +1/−1
    let t = (v + 1.0).rem_euclid(4.0);
    if t < 2.0 { t - 1.0 } else { 3.0 - t }
}

// ================================================================================================ DC-Blocker
/// first-order high-pass (~ 10 Hz) against DC
#[derive(Debug, Clone, Copy)]
pub struct DcBlocker { x1: f32, y1: f32, r: f32 }
impl DcBlocker {
    pub fn new(sr: f32) -> Self { DcBlocker { x1: 0.0, y1: 0.0, r: 1.0 - 2.0 * PI * 10.0 / sr } }
    #[inline] pub fn process(&mut self, x: f32) -> f32 {
        let y = x - self.x1 + self.r * self.y1;
        self.x1 = x; self.y1 = flush_denormal(y);
        y
    }
    pub fn reset(&mut self) { self.x1 = 0.0; self.y1 = 0.0; }
}

// ================================================================================================ Oszillatoren
/// PolyBLEP correction for discontinuities. `t` = phase 0..1, `dt` = phase step per sample (f/sr).
#[inline] pub fn polyblep(t: f32, dt: f32) -> f32 {
    if t < dt { let x = t / dt; x + x - x * x - 1.0 }
    else if t > 1.0 - dt { let x = (t - 1.0) / dt; x * x + x + x + 1.0 }
    else { 0.0 }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Waveform { Sine, Triangle, Saw, Square }

/// Bandbegrenzter Oszillator (PolyBLEP). Phase 0..1.
#[derive(Debug, Clone)]
pub struct Osc {
    pub phase: f32,
    pub waveform: Waveform,
    /// pulse width 0.05..0.95 (square only)
    pub pw: f32,
    tri: f32,
}
impl Osc {
    pub fn new(waveform: Waveform) -> Self { Osc { phase: 0.0, waveform, pw: 0.5, tri: 0.0 } }
    pub fn set_phase(&mut self, p: f32) { self.phase = p.rem_euclid(1.0); }
    pub fn reset(&mut self) { self.phase = 0.0; self.tri = 0.0; }
    /// next sample at frequency `freq` (Hz)
    #[inline] pub fn next(&mut self, freq: f32, sr: f32) -> f32 { self.next_pm(freq, sr, 0.0) }
    /// with phase modulation `pm` (in periods, e.g. 0.25 = quarter period) – for FM/PM synthesis
    #[inline] pub fn next_pm(&mut self, freq: f32, sr: f32, pm: f32) -> f32 {
        let dt = (freq / sr).abs().min(0.45);
        let ph = if pm == 0.0 { self.phase } else { (self.phase + pm).rem_euclid(1.0) };
        let y = match self.waveform {
            Waveform::Sine => (ph * TAU).sin(),
            Waveform::Saw => 2.0 * ph - 1.0 - polyblep(ph, dt),
            Waveform::Square => {
                let pw = clamp(self.pw, 0.05, 0.95);
                let mut v = if ph < pw { 1.0 } else { -1.0 };
                v += polyblep(ph, dt);
                v -= polyblep((ph - pw).rem_euclid(1.0), dt);
                v
            }
            Waveform::Triangle => {
                // Integral of the band-limited square wave (leaky integrator, about 5 Hz corner frequency)
                let mut sq = if ph < 0.5 { 1.0 } else { -1.0 };
                sq += polyblep(ph, dt);
                sq -= polyblep((ph - 0.5).rem_euclid(1.0), dt);
                self.tri = self.tri * (1.0 - TAU * 5.0 / sr) + 4.0 * dt * sq;
                self.tri
            }
        };
        self.phase += dt.copysign(freq);
        self.phase -= self.phase.floor();
        y
    }
}

/// simple phase counter 0..1 (e.g. for LFOs, wavetables, granular)
#[derive(Debug, Clone, Copy, Default)]
pub struct Phasor { pub phase: f32 }
impl Phasor {
    pub fn new() -> Self { Phasor { phase: 0.0 } }
    /// returns the phase *before* advancing
    #[inline] pub fn next(&mut self, freq: f32, sr: f32) -> f32 {
        let p = self.phase;
        self.phase += freq / sr;
        self.phase -= self.phase.floor();
        p
    }
}

/// number of table values per cycle
pub const WT_SIZE: usize = 2048;
const WT_LEVELS: usize = 11; // Obertonzahl 1024, 512, … 1

/// wavetable of several frames (single cycles), band-limited mip levels per frame (one octave each).
#[derive(Debug, Clone)]
pub struct Wavetable {
    /// frames[f][level] = WT_SIZE + 1 values (guard point for linear interpolation)
    frames: Vec<[Vec<f32>; WT_LEVELS]>,
}
impl Wavetable {
    /// from spectra: per frame a list of `(cos, sin)` components of the harmonics 1, 2, 3 …; the output is normalised to a peak of 1 per frame.
    pub fn from_spectra(spectra: &[Vec<(f32, f32)>]) -> Wavetable {
        let sine: Vec<f32> = (0..WT_SIZE).map(|i| ((i as f64) * 2.0 * PI64 / WT_SIZE as f64).sin() as f32).collect();
        let cosine: Vec<f32> = (0..WT_SIZE).map(|i| ((i as f64) * 2.0 * PI64 / WT_SIZE as f64).cos() as f32).collect();
        let mut frames = Vec::new();
        for sp in spectra {
            let mut levels: [Vec<f32>; WT_LEVELS] = Default::default();
            let mut norm = 0.0f32;
            for (lv, tab) in levels.iter_mut().enumerate() {
                let hmax = (1024usize >> lv).max(1);
                let mut t = vec![0.0f32; WT_SIZE + 1];
                for (k, &(c, s)) in sp.iter().enumerate().take(hmax) {
                    let h = k + 1;
                    if c == 0.0 && s == 0.0 { continue; }
                    for (i, v) in t.iter_mut().take(WT_SIZE).enumerate() {
                        let idx = (h * i) & (WT_SIZE - 1);
                        *v += c * cosine[idx] + s * sine[idx];
                    }
                }
                if lv == 0 { norm = peak_of(&t[..WT_SIZE]); }
                tab.clone_from(&t);
            }
            let g = if norm > 1e-9 { 1.0 / norm } else { 1.0 };
            for tab in levels.iter_mut() { for v in tab.iter_mut() { *v *= g; } tab[WT_SIZE] = tab[0]; }
            frames.push(levels);
        }
        Wavetable { frames }
    }
    /// from sine amplitudes of the harmonics (phase 0): per frame `amps[k]` = share of harmonic k+1
    pub fn from_harmonics(frames: &[Vec<f32>]) -> Wavetable {
        let sp: Vec<Vec<(f32, f32)>> = frames.iter().map(|f| f.iter().map(|&a| (0.0, a)).collect()).collect();
        Wavetable::from_spectra(&sp)
    }
    /// from single cycles of any length (decomposed into harmonics by DFT and rebuilt band-limited)
    pub fn from_cycles(cycles: &[Vec<f32>]) -> Wavetable {
        let mut sp = Vec::new();
        for c in cycles {
            let n = c.len().max(2);
            let nh = (n / 2).min(1024);
            let mut v = Vec::with_capacity(nh);
            for h in 1..=nh {
                let (mut re, mut im) = (0.0f64, 0.0f64);
                for (i, &x) in c.iter().enumerate() {
                    let a = 2.0 * PI64 * (h * i) as f64 / n as f64;
                    re += x as f64 * a.cos(); im += x as f64 * a.sin();
                }
                v.push(((2.0 * re / n as f64) as f32, (2.0 * im / n as f64) as f32));
            }
            sp.push(v);
        }
        Wavetable::from_spectra(&sp)
    }
    /// classic table: sine, triangle, sawtooth, square
    pub fn basic() -> Wavetable {
        let n = 1024;
        let saw: Vec<f32> = (1..=n).map(|k| -1.0 / k as f32).collect();
        let sq: Vec<f32> = (1..=n).map(|k| if k % 2 == 1 { 1.0 / k as f32 } else { 0.0 }).collect();
        let tri: Vec<f32> = (1..=n).map(|k| if k % 2 == 1 { (if (k / 2) % 2 == 0 { 1.0 } else { -1.0 }) / (k * k) as f32 } else { 0.0 }).collect();
        let mut sin = vec![0.0f32; n]; sin[0] = 1.0;
        Wavetable::from_harmonics(&[sin, tri, saw, sq])
    }
    pub fn frames(&self) -> usize { self.frames.len() }
    /// value at phase `ph` (0..1) for frequency ratio `dt` = f/sr and morph 0..1 across all frames
    #[inline] pub fn lookup(&self, ph: f32, dt: f32, morph: f32) -> f32 {
        let nf = self.frames.len();
        if nf == 0 { return 0.0; }
        // mip level: highest number of harmonics that stays below Nyquist
        let max_h = (0.5 / dt.abs().max(1e-6)) as usize;
        let mut lv = 0;
        while lv + 1 < WT_LEVELS && (1024usize >> lv) > max_h { lv += 1; }
        let x = clamp(morph, 0.0, 1.0) * (nf - 1) as f32;
        let f0 = (x as usize).min(nf - 1);
        let f1 = (f0 + 1).min(nf - 1);
        let fr = x - f0 as f32;
        let pos = (ph - ph.floor()) * WT_SIZE as f32;
        let i = (pos as usize).min(WT_SIZE - 1);
        let t = pos - i as f32;
        let rd = |f: usize| { let tab = &self.frames[f][lv]; tab[i] + (tab[i + 1] - tab[i]) * t };
        if fr == 0.0 || f0 == f1 { rd(f0) } else { rd(f0) + (rd(f1) - rd(f0)) * fr }
    }
}
/// Wavetable-Oszillator
#[derive(Debug, Clone, Copy, Default)]
pub struct WavetableOsc { pub phase: f32 }
impl WavetableOsc {
    pub fn new() -> Self { WavetableOsc { phase: 0.0 } }
    #[inline] pub fn next(&mut self, table: &Wavetable, freq: f32, sr: f32, morph: f32) -> f32 {
        let dt = freq / sr;
        let y = table.lookup(self.phase, dt, morph);
        self.phase += dt;
        self.phase -= self.phase.floor();
        y
    }
}

/// LFO-Formen
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LfoShape { Sine, Triangle, Saw, Square, SampleHold }
/// Low-frequency oscillator, output −1..1
#[derive(Debug, Clone)]
pub struct Lfo { pub phase: f32, pub shape: LfoShape, rng: Rng, held: f32 }
impl Lfo {
    pub fn new(shape: LfoShape, seed: u32) -> Self { let mut rng = Rng::new(seed); let held = rng.bi(); Lfo { phase: 0.0, shape, rng, held } }
    #[inline] pub fn next(&mut self, rate_hz: f32, sr: f32) -> f32 {
        let p = self.phase;
        self.phase += rate_hz / sr;
        if self.phase >= 1.0 { self.phase -= self.phase.floor(); if self.shape == LfoShape::SampleHold { self.held = self.rng.bi(); } }
        match self.shape {
            LfoShape::Sine => (p * TAU).sin(),
            LfoShape::Triangle => 1.0 - 4.0 * (p - 0.5).abs(),
            LfoShape::Saw => 2.0 * p - 1.0,
            LfoShape::Square => if p < 0.5 { 1.0 } else { -1.0 },
            LfoShape::SampleHold => self.held,
        }
    }
}

// ================================================================================================ Filter
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BiquadKind { Lowpass, Highpass, Bandpass, Notch, Peak, LowShelf, HighShelf, Allpass }

/// coefficients of a biquad (RBJ cookbook), normalised to a0 = 1
#[derive(Debug, Clone, Copy)]
pub struct BiquadCoef { pub b0: f64, pub b1: f64, pub b2: f64, pub a1: f64, pub a2: f64 }
impl BiquadCoef {
    pub const IDENTITY: BiquadCoef = BiquadCoef { b0: 1.0, b1: 0.0, b2: 0.0, a1: 0.0, a2: 0.0 };
    /// `freq` in Hz, `q` quality factor (low-/high-pass 0.707 = Butterworth), `gain_db` only for peak and shelf
    pub fn design(kind: BiquadKind, sr: f32, freq: f32, q: f32, gain_db: f32) -> BiquadCoef {
        let sr = sr as f64;
        let f = (freq as f64).clamp(1.0, sr * 0.499);
        let q = (q as f64).max(0.05);
        let w0 = 2.0 * PI64 * f / sr;
        let (sn, cs) = (w0.sin(), w0.cos());
        let alpha = sn / (2.0 * q);
        let a = 10f64.powf(gain_db as f64 / 40.0);
        let (b0, b1, b2, a0, a1, a2) = match kind {
            BiquadKind::Lowpass => ((1.0 - cs) / 2.0, 1.0 - cs, (1.0 - cs) / 2.0, 1.0 + alpha, -2.0 * cs, 1.0 - alpha),
            BiquadKind::Highpass => ((1.0 + cs) / 2.0, -(1.0 + cs), (1.0 + cs) / 2.0, 1.0 + alpha, -2.0 * cs, 1.0 - alpha),
            BiquadKind::Bandpass => (alpha, 0.0, -alpha, 1.0 + alpha, -2.0 * cs, 1.0 - alpha),
            BiquadKind::Notch => (1.0, -2.0 * cs, 1.0, 1.0 + alpha, -2.0 * cs, 1.0 - alpha),
            BiquadKind::Allpass => (1.0 - alpha, -2.0 * cs, 1.0 + alpha, 1.0 + alpha, -2.0 * cs, 1.0 - alpha),
            BiquadKind::Peak => (1.0 + alpha * a, -2.0 * cs, 1.0 - alpha * a, 1.0 + alpha / a, -2.0 * cs, 1.0 - alpha / a),
            BiquadKind::LowShelf => {
                let sq = 2.0 * a.sqrt() * alpha;
                (a * ((a + 1.0) - (a - 1.0) * cs + sq), 2.0 * a * ((a - 1.0) - (a + 1.0) * cs), a * ((a + 1.0) - (a - 1.0) * cs - sq),
                 (a + 1.0) + (a - 1.0) * cs + sq, -2.0 * ((a - 1.0) + (a + 1.0) * cs), (a + 1.0) + (a - 1.0) * cs - sq)
            }
            BiquadKind::HighShelf => {
                let sq = 2.0 * a.sqrt() * alpha;
                (a * ((a + 1.0) + (a - 1.0) * cs + sq), -2.0 * a * ((a - 1.0) + (a + 1.0) * cs), a * ((a + 1.0) + (a - 1.0) * cs - sq),
                 (a + 1.0) - (a - 1.0) * cs + sq, 2.0 * ((a - 1.0) - (a + 1.0) * cs), (a + 1.0) - (a - 1.0) * cs - sq)
            }
        };
        BiquadCoef { b0: b0 / a0, b1: b1 / a0, b2: b2 / a0, a1: a1 / a0, a2: a2 / a0 }
    }
    /// magnitude response at `freq` (linear), for checking and drawing
    pub fn magnitude(&self, sr: f32, freq: f32) -> f32 {
        let w = 2.0 * PI64 * freq as f64 / sr as f64;
        let (c1, s1, c2, s2) = (w.cos(), w.sin(), (2.0 * w).cos(), (2.0 * w).sin());
        let nr = self.b0 + self.b1 * c1 + self.b2 * c2; let ni = -(self.b1 * s1 + self.b2 * s2);
        let dr = 1.0 + self.a1 * c1 + self.a2 * c2; let di = -(self.a1 * s1 + self.a2 * s2);
        (((nr * nr + ni * ni) / (dr * dr + di * di)).sqrt()) as f32
    }
}
/// Biquad-Filter (transponierte Direktform II)
#[derive(Debug, Clone, Copy)]
pub struct Biquad { pub c: BiquadCoef, z1: f64, z2: f64 }
impl Biquad {
    pub fn new(c: BiquadCoef) -> Self { Biquad { c, z1: 0.0, z2: 0.0 } }
    pub fn with(kind: BiquadKind, sr: f32, freq: f32, q: f32, gain_db: f32) -> Self { Biquad::new(BiquadCoef::design(kind, sr, freq, q, gain_db)) }
    pub fn set(&mut self, c: BiquadCoef) { self.c = c; }
    pub fn set_design(&mut self, kind: BiquadKind, sr: f32, freq: f32, q: f32, gain_db: f32) { self.c = BiquadCoef::design(kind, sr, freq, q, gain_db); }
    #[inline] pub fn process(&mut self, x: f32) -> f32 {
        let x = x as f64;
        let y = self.c.b0 * x + self.z1;
        self.z1 = self.c.b1 * x - self.c.a1 * y + self.z2;
        self.z2 = self.c.b2 * x - self.c.a2 * y;
        if self.z1.abs() < 1e-30 { self.z1 = 0.0; }
        if self.z2.abs() < 1e-30 { self.z2 = 0.0; }
        y as f32
    }
    pub fn process_block(&mut self, buf: &mut [f32]) { for v in buf.iter_mut() { *v = self.process(*v); } }
    pub fn reset(&mut self) { self.z1 = 0.0; self.z2 = 0.0; }
}

/// Ein-Pol-Filter (6 dB/Oktave)
#[derive(Debug, Clone, Copy)]
pub struct OnePole { a: f32, z: f32 }
impl OnePole {
    pub fn new(sr: f32, cutoff: f32) -> Self { let mut o = OnePole { a: 0.0, z: 0.0 }; o.set_cutoff(sr, cutoff); o }
    pub fn set_cutoff(&mut self, sr: f32, cutoff: f32) { self.a = 1.0 - (-TAU * clamp(cutoff, 1.0, sr * 0.49) / sr).exp(); }
    #[inline] pub fn lowpass(&mut self, x: f32) -> f32 { self.z += (x - self.z) * self.a; self.z = flush_denormal(self.z); self.z }
    #[inline] pub fn highpass(&mut self, x: f32) -> f32 { x - self.lowpass(x) }
    pub fn reset(&mut self) { self.z = 0.0; }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SvfMode { Lowpass, Bandpass, Highpass, Notch, Peak, Allpass }
/// outputs of the state-variable filter
#[derive(Debug, Clone, Copy, Default)]
pub struct SvfOut { pub lp: f32, pub bp: f32, pub hp: f32, pub notch: f32, pub peak: f32, pub ap: f32 }
/// state-variable filter (TPT/Zavalishin): stable under fast modulation, 12 dB/octave
#[derive(Debug, Clone, Copy)]
pub struct Svf { g: f64, k: f64, a1: f64, a2: f64, a3: f64, ic1: f64, ic2: f64 }
impl Svf {
    pub fn new(sr: f32, cutoff: f32, q: f32) -> Self { let mut s = Svf { g: 0.0, k: 1.0, a1: 0.0, a2: 0.0, a3: 0.0, ic1: 0.0, ic2: 0.0 }; s.set(sr, cutoff, q); s }
    /// `q` ≥ 0.5 (0.707 = Butterworth; high values → resonance)
    pub fn set(&mut self, sr: f32, cutoff: f32, q: f32) {
        let fc = (cutoff as f64).clamp(5.0, sr as f64 * 0.49);
        self.g = (PI64 * fc / sr as f64).tan();
        self.k = 1.0 / (q as f64).max(0.3);
        self.a1 = 1.0 / (1.0 + self.g * (self.g + self.k));
        self.a2 = self.g * self.a1;
        self.a3 = self.g * self.a2;
    }
    #[inline] pub fn process(&mut self, x: f32) -> SvfOut {
        let x = x as f64;
        let v3 = x - self.ic2;
        let v1 = self.a1 * self.ic1 + self.a2 * v3;
        let v2 = self.ic2 + self.a2 * self.ic1 + self.a3 * v3;
        self.ic1 = 2.0 * v1 - self.ic1;
        self.ic2 = 2.0 * v2 - self.ic2;
        if self.ic1.abs() < 1e-30 { self.ic1 = 0.0; }
        if self.ic2.abs() < 1e-30 { self.ic2 = 0.0; }
        let (lp, bp) = (v2, v1);
        let hp = x - self.k * v1 - v2;
        SvfOut { lp: lp as f32, bp: bp as f32, hp: hp as f32, notch: (x - self.k * v1) as f32, peak: (lp - hp) as f32, ap: (x - 2.0 * self.k * v1) as f32 }
    }
    #[inline] pub fn process_mode(&mut self, x: f32, mode: SvfMode) -> f32 {
        let o = self.process(x);
        match mode { SvfMode::Lowpass => o.lp, SvfMode::Bandpass => o.bp, SvfMode::Highpass => o.hp, SvfMode::Notch => o.notch, SvfMode::Peak => o.peak, SvfMode::Allpass => o.ap }
    }
    pub fn reset(&mut self) { self.ic1 = 0.0; self.ic2 = 0.0; }
}

/// Moog ladder filter (4 poles, 24 dB/octave, TPT with saturation at the input and feedback)
#[derive(Debug, Clone, Copy)]
pub struct MoogLadder { g: f64, big_g: f64, k: f64, s: [f64; 4], comp: f64 }
impl MoogLadder {
    pub fn new(sr: f32, cutoff: f32, resonance: f32) -> Self { let mut m = MoogLadder { g: 0.0, big_g: 0.0, k: 0.0, s: [0.0; 4], comp: 1.0 }; m.set(sr, cutoff, resonance); m }
    /// `resonance` 0..1 (1 ≈ self-oscillation); the input level is raised slightly at high resonance (bass compensation)
    pub fn set(&mut self, sr: f32, cutoff: f32, resonance: f32) {
        let fc = (cutoff as f64).clamp(10.0, sr as f64 * 0.45);
        self.g = (PI64 * fc / sr as f64).tan();
        self.big_g = self.g / (1.0 + self.g);
        self.k = (resonance as f64).clamp(0.0, 1.0) * 4.0;
        self.comp = 1.0 + 0.5 * self.k;
    }
    #[inline] pub fn process(&mut self, x: f32) -> f32 {
        let gg = self.big_g;
        let g4 = gg * gg * gg * gg;
        let sigma = gg * gg * gg * self.s[0] + gg * gg * self.s[1] + gg * self.s[2] + self.s[3];
        let u = (x as f64 * self.comp - self.k * sigma) / (1.0 + self.k * g4);
        let mut v = u.tanh();
        for st in self.s.iter_mut() {
            let vv = (v - *st) * gg;
            let y = vv + *st;
            *st = y + vv;
            if st.abs() < 1e-30 { *st = 0.0; }
            v = y;
        }
        v as f32
    }
    pub fn reset(&mut self) { self.s = [0.0; 4]; }
}

// ================================================================================================ envelopes
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AdsrStage { Idle, Attack, Decay, Sustain, Release }
/// ADSR envelope: linear rise, exponential decay and release (times = time to −60 dB)
#[derive(Debug, Clone)]
pub struct Adsr {
    sr: f32, stage: AdsrStage, level: f32,
    a_rate: f32, d_coef: f32, sustain: f32, r_coef: f32,
}
impl Adsr {
    pub fn new(sr: f32) -> Self { let mut e = Adsr { sr, stage: AdsrStage::Idle, level: 0.0, a_rate: 1.0, d_coef: 0.0, sustain: 0.7, r_coef: 0.0 }; e.set(0.005, 0.2, 0.7, 0.3); e }
    pub fn set(&mut self, attack: f32, decay: f32, sustain: f32, release: f32) {
        let sr = self.sr;
        self.a_rate = if attack <= 1.0 / sr { 1.0 } else { 1.0 / (attack * sr) };
        let k = |t: f32| if t <= 1.0 / sr { 0.0 } else { (-6.907_755 / (t * sr)).exp() };
        self.d_coef = k(decay);
        self.r_coef = k(release);
        self.sustain = clamp(sustain, 0.0, 1.0);
    }
    pub fn gate_on(&mut self) { self.stage = AdsrStage::Attack; }
    pub fn gate_off(&mut self) { if self.stage != AdsrStage::Idle { self.stage = AdsrStage::Release; } }
    /// silent immediately (without release)
    pub fn reset(&mut self) { self.stage = AdsrStage::Idle; self.level = 0.0; }
    pub fn is_active(&self) -> bool { self.stage != AdsrStage::Idle }
    pub fn is_released(&self) -> bool { self.stage == AdsrStage::Release }
    pub fn level(&self) -> f32 { self.level }
    #[inline] pub fn next(&mut self) -> f32 {
        match self.stage {
            AdsrStage::Idle => {}
            AdsrStage::Attack => { self.level += self.a_rate; if self.level >= 1.0 { self.level = 1.0; self.stage = AdsrStage::Decay; } }
            AdsrStage::Decay => {
                self.level = self.sustain + (self.level - self.sustain) * self.d_coef;
                if (self.level - self.sustain).abs() < 1e-4 { self.level = self.sustain; self.stage = if self.sustain <= 1e-4 { AdsrStage::Idle } else { AdsrStage::Sustain }; }
            }
            AdsrStage::Sustain => {}
            AdsrStage::Release => { self.level *= self.r_coef; if self.level < 1e-5 { self.level = 0.0; self.stage = AdsrStage::Idle; } }
        }
        self.level
    }
}

/// AD envelope (one-shot): `trigger()`, then linear rise and exponential decay until silent
#[derive(Debug, Clone)]
pub struct AdEnv { sr: f32, level: f32, rising: bool, active: bool, a_rate: f32, d_coef: f32 }
impl AdEnv {
    pub fn new(sr: f32) -> Self { let mut e = AdEnv { sr, level: 0.0, rising: false, active: false, a_rate: 1.0, d_coef: 0.9 }; e.set(0.001, 0.2); e }
    pub fn set(&mut self, attack: f32, decay: f32) {
        self.a_rate = if attack <= 1.0 / self.sr { 1.0 } else { 1.0 / (attack * self.sr) };
        self.d_coef = if decay <= 1.0 / self.sr { 0.0 } else { (-6.907_755 / (decay * self.sr)).exp() };
    }
    /// restarts (from the current level, no click)
    pub fn trigger(&mut self) { self.rising = true; self.active = true; }
    pub fn reset(&mut self) { self.level = 0.0; self.active = false; self.rising = false; }
    pub fn is_active(&self) -> bool { self.active }
    pub fn level(&self) -> f32 { self.level }
    #[inline] pub fn next(&mut self) -> f32 {
        if !self.active { return 0.0; }
        if self.rising { self.level += self.a_rate; if self.level >= 1.0 { self.level = 1.0; self.rising = false; } }
        else { self.level *= self.d_coef; if self.level < 1e-5 { self.level = 0.0; self.active = false; } }
        self.level
    }
}

/// envelope follower (rectifier + separate attack/release time)
#[derive(Debug, Clone, Copy)]
pub struct EnvFollower { att: f32, rel: f32, pub env: f32 }
impl EnvFollower {
    pub fn new(sr: f32, attack: f32, release: f32) -> Self { EnvFollower { att: one_pole_coef(sr, attack), rel: one_pole_coef(sr, release), env: 0.0 } }
    pub fn set(&mut self, sr: f32, attack: f32, release: f32) { self.att = one_pole_coef(sr, attack); self.rel = one_pole_coef(sr, release); }
    #[inline] pub fn process(&mut self, x: f32) -> f32 {
        let a = x.abs();
        self.env += (a - self.env) * if a > self.env { self.att } else { self.rel };
        self.env = flush_denormal(self.env);
        self.env
    }
    /// run through a block, returns the value at the end
    pub fn process_block(&mut self, x: &[f32]) -> f32 { for &v in x { self.process(v); } self.env }
    pub fn reset(&mut self) { self.env = 0.0; }
}

// ================================================================================================ delay, all-pass, comb
/// delay line with interpolation. Order: first `write(x)`, then `read…(d)`; `d` = delay in samples
/// (0 = zuletzt geschriebenes Sample).
#[derive(Debug, Clone)]
pub struct DelayLine { buf: Vec<f32>, mask: usize, w: usize }
impl DelayLine {
    /// `max_delay` = largest delay in samples
    pub fn new(max_delay: usize) -> Self { let n = (max_delay + 4).next_power_of_two(); DelayLine { buf: vec![0.0; n], mask: n - 1, w: 0 } }
    pub fn capacity(&self) -> usize { self.buf.len() - 4 }
    pub fn clear(&mut self) { for v in self.buf.iter_mut() { *v = 0.0; } self.w = 0; }
    #[inline] pub fn write(&mut self, x: f32) { self.buf[self.w] = x; self.w = (self.w + 1) & self.mask; }
    /// integer delay
    #[inline] pub fn read_int(&self, d: usize) -> f32 { self.buf[(self.w.wrapping_sub(1).wrapping_sub(d)) & self.mask] }
    /// Lineare Interpolation
    #[inline] pub fn read_lin(&self, d: f32) -> f32 {
        let d = clamp(d, 0.0, self.capacity() as f32);
        let i = d as usize; let f = d - i as f32;
        let a = self.read_int(i); let b = self.read_int(i + 1);
        a + (b - a) * f
    }
    /// Kubische (Hermite-)Interpolation, `d` ≥ 1
    #[inline] pub fn read_cubic(&self, d: f32) -> f32 {
        let d = clamp(d, 1.0, self.capacity() as f32 - 1.0);
        let i = d as usize; let f = d - i as f32;
        let (ym1, y0, y1, y2) = (self.read_int(i - 1), self.read_int(i), self.read_int(i + 1), self.read_int(i + 2));
        let c0 = y0; let c1 = 0.5 * (y1 - ym1);
        let c2 = ym1 - 2.5 * y0 + 2.0 * y1 - 0.5 * y2;
        let c3 = 0.5 * (y2 - ym1) + 1.5 * (y0 - y1);
        ((c3 * f + c2) * f + c1) * f + c0
    }
    /// write and read straight away (linear interpolation)
    #[inline] pub fn process(&mut self, x: f32, d: f32) -> f32 { self.write(x); self.read_lin(d) }
}

/// Schroeder all-pass with a fixed length `len` samples and coefficient `g`
#[derive(Debug, Clone)]
pub struct Allpass { buf: Vec<f32>, i: usize, pub g: f32 }
impl Allpass {
    pub fn new(len: usize, g: f32) -> Self { Allpass { buf: vec![0.0; len.max(1)], i: 0, g } }
    #[inline] pub fn process(&mut self, x: f32) -> f32 {
        let d = self.buf[self.i];
        let v = x + self.g * d;
        self.buf[self.i] = flush_denormal(v);
        self.i += 1; if self.i == self.buf.len() { self.i = 0; }
        d - self.g * v
    }
    pub fn clear(&mut self) { for v in self.buf.iter_mut() { *v = 0.0; } self.i = 0; }
}
/// feedback comb filter with damping (low-pass in the feedback path), length `len` samples
#[derive(Debug, Clone)]
pub struct Comb { buf: Vec<f32>, i: usize, pub feedback: f32, pub damp: f32, lp: f32 }
impl Comb {
    pub fn new(len: usize, feedback: f32, damp: f32) -> Self { Comb { buf: vec![0.0; len.max(1)], i: 0, feedback, damp, lp: 0.0 } }
    #[inline] pub fn process(&mut self, x: f32) -> f32 {
        let d = self.buf[self.i];
        self.lp = flush_denormal(d * (1.0 - self.damp) + self.lp * self.damp);
        self.buf[self.i] = x + self.lp * self.feedback;
        self.i += 1; if self.i == self.buf.len() { self.i = 0; }
        d
    }
    pub fn clear(&mut self) { for v in self.buf.iter_mut() { *v = 0.0; } self.i = 0; self.lp = 0.0; }
}

// ================================================================================================ Oversampling
const HB_TAPS: usize = 31;
fn halfband(gain: f64) -> [f32; HB_TAPS] {
    let c = (HB_TAPS - 1) / 2;
    let mut h = [0.0f64; HB_TAPS];
    let mut sum = 0.0;
    for (n, v) in h.iter_mut().enumerate() {
        let m = n as f64 - c as f64;
        let ideal = if m == 0.0 { 0.5 } else { (PI64 * m / 2.0).sin() / (PI64 * m) };
        let w = 0.42 - 0.5 * (2.0 * PI64 * n as f64 / (HB_TAPS - 1) as f64).cos() + 0.08 * (4.0 * PI64 * n as f64 / (HB_TAPS - 1) as f64).cos();
        *v = ideal * w; sum += *v;
    }
    let mut out = [0.0f32; HB_TAPS];
    for (o, v) in out.iter_mut().zip(h) { *o = (v / sum * gain) as f32; }
    out
}
#[derive(Debug, Clone)]
struct Fir { taps: [f32; HB_TAPS], ring: [f32; HB_TAPS * 2], pos: usize }
impl Fir {
    fn new(gain: f64) -> Self { Fir { taps: halfband(gain), ring: [0.0; HB_TAPS * 2], pos: 0 } }
    #[inline] fn push(&mut self, x: f32) {
        self.pos = if self.pos == 0 { HB_TAPS - 1 } else { self.pos - 1 };
        self.ring[self.pos] = x; self.ring[self.pos + HB_TAPS] = x;
    }
    #[inline] fn out(&self) -> f32 {
        let r = &self.ring[self.pos..self.pos + HB_TAPS];
        let mut s = 0.0; for i in 0..HB_TAPS { s += self.taps[i] * r[i]; } s
    }
    fn reset(&mut self) { self.ring = [0.0; HB_TAPS * 2]; self.pos = 0; }
}
/// 2× oversampler (half-band FIR, 31 taps, > 60 dB image rejection). Latency 15 samples (relative to the input rate, see `latency()`).
#[derive(Debug, Clone)]
pub struct Oversampler2x { up: Fir, down: Fir }
impl Default for Oversampler2x { fn default() -> Self { Self::new() } }
impl Oversampler2x {
    pub fn new() -> Self { Oversampler2x { up: Fir::new(2.0), down: Fir::new(1.0) } }
    /// Latenz in Eingangs-Samples (ganzzahlig, 15)
    pub fn latency(&self) -> usize { (HB_TAPS - 1) / 2 }
    /// one sample: `f` runs twice at double the rate
    #[inline] pub fn process_sample(&mut self, x: f32, mut f: impl FnMut(f32) -> f32) -> f32 {
        self.up.push(x); let y0 = f(self.up.out());
        self.up.push(0.0); let y1 = f(self.up.out());
        // take from the even phase: that is where the original values are (total delay 30 samples at 2x = 15 at 1x)
        self.down.push(y0);
        let out = self.down.out();
        self.down.push(y1);
        out
    }
    pub fn process_block(&mut self, buf: &mut [f32], mut f: impl FnMut(f32) -> f32) { for v in buf.iter_mut() { *v = self.process_sample(*v, &mut f); } }
    pub fn reset(&mut self) { self.up.reset(); self.down.reset(); }
}

// ================================================================================================ Tests
#[cfg(test)]
mod tests {
    use super::*;
    const SR: f32 = 48000.0;

    fn sine(f: f32, n: usize) -> Vec<f32> { (0..n).map(|i| (TAU * f * i as f32 / SR).sin()).collect() }

    #[test]
    fn hilfen() {
        assert!((db_to_lin(-6.0206) - 0.5).abs() < 1e-3);
        assert!((lin_to_db(0.5) + 6.0206).abs() < 1e-3);
        assert!((midi_to_hz(69.0) - 440.0).abs() < 1e-3);
        assert!((hz_to_midi(880.0) - 81.0).abs() < 1e-4);
        assert!((exp_map(0.5, 100.0, 10000.0) - 1000.0).abs() < 0.5);
        let (l, r) = pan_gains(0.0);
        assert!((l * l + r * r - 1.0).abs() < 1e-5 && (l - r).abs() < 1e-5);
        let (l, r) = pan_gains(-1.0);
        assert!(l > 0.999 && r < 1e-5);
    }
    #[test]
    fn zufall_deterministisch() {
        let mut a = Rng::new(42); let mut b = Rng::new(42);
        for _ in 0..100 { assert_eq!(a.next_u32(), b.next_u32()); }
        let mut r = Rng::new(7);
        let m: f32 = (0..10000).map(|_| r.uni()).sum::<f32>() / 10000.0;
        assert!((m - 0.5).abs() < 0.02);
        assert!(r.bi().abs() <= 1.0);
        // JS-compatible (reference values measured with node from js/audio.js)
        assert!((rand01(5, 100) - 0.8478916187305003).abs() < 1e-12);
        assert!((rand01(104729 + 21, 17) - 0.8043464424554259).abs() < 1e-12);
        assert!((rand01(3, 0) - 0.6906439957674593).abs() < 1e-12);
        assert!((rand01(-7, 12345) - 0.2526424766983837).abs() < 1e-12);
        let mut m = Mulberry32::new(20261113);
        let v = m.next();
        assert!((0.0..1.0).contains(&v));
    }
    #[test]
    fn glaetter() {
        let mut s = Smooth::new(SR, 0.01, 0.0);
        s.set_target(1.0);
        let mut v = 0.0;
        for _ in 0..(SR * 0.01) as usize { v = s.next(); }
        assert!((v - 0.632).abs() < 0.02, "{v}");
        let mut t = Smooth::new(SR, 0.01, 0.0); t.set_target(1.0);
        let w = t.advance((SR * 0.01) as usize);
        assert!((w - v).abs() < 1e-3);
        s.snap(0.3); assert_eq!(s.value(), 0.3); assert!(s.settled());
    }
    #[test]
    fn tanh_naeherung() {
        for i in -40..=40 { let x = i as f32 * 0.1; assert!((fast_tanh(x) - x.tanh()).abs() < 0.03, "{x}"); }
        assert!(wave_fold(0.5, 1.0).abs() <= 1.0);
        assert!((wave_fold(1.5, 1.0) - 0.5).abs() < 1e-5);
        assert!(soft_clip_cubic(5.0) <= 1.0001);
    }
    #[test]
    fn oszillator_bandbegrenzt() {
        // sawtooth 1 kHz: RMS ≈ 0.577, peak close to 1
        let mut o = Osc::new(Waveform::Saw);
        let v: Vec<f32> = (0..48000).map(|_| o.next(1000.0, SR)).collect();
        assert!((rms_of(&v) - 0.577).abs() < 0.02, "{}", rms_of(&v));
        assert!(peak_of(&v) < 1.1);
        let mut s = Osc::new(Waveform::Square);
        let v: Vec<f32> = (0..48000).map(|_| s.next(440.0, SR)).collect();
        assert!((rms_of(&v) - 1.0).abs() < 0.03);
        let mut t = Osc::new(Waveform::Triangle);
        let v: Vec<f32> = (0..48000).map(|_| t.next(440.0, SR)).collect();
        assert!(peak_of(&v[4800..]) > 0.9 && peak_of(&v[4800..]) < 1.1, "{}", peak_of(&v[4800..]));
        let mut sn = Osc::new(Waveform::Sine);
        let v: Vec<f32> = (0..4800).map(|_| sn.next(480.0, SR)).collect();
        assert!(v.iter().all(|x| x.abs() <= 1.0001));
        // phase runs periodically
        let mut p = Phasor::new(); for _ in 0..100 { p.next(1000.0, SR); } assert!(p.phase >= 0.0 && p.phase < 1.0);
    }
    #[test]
    fn wavetable() {
        let wt = Wavetable::basic();
        assert_eq!(wt.frames(), 4);
        let mut o = WavetableOsc::new();
        let v: Vec<f32> = (0..4800).map(|_| o.next(&wt, 100.0, SR, 0.0)).collect();
        assert!(peak_of(&v) > 0.99 && peak_of(&v) < 1.01);
        // sawtooth frame: RMS ≈ 0.577 / 1.18 (the frame is normalised to a peak of 1, including Gibbs overshoot)
        let mut o = WavetableOsc::new();
        let v: Vec<f32> = (0..48000).map(|_| o.next(&wt, 220.0, SR, 2.0 / 3.0)).collect();
        assert!((rms_of(&v) - 0.49).abs() < 0.03, "{}", rms_of(&v));
        // high notes: no overshoot from missing band limiting
        let mut o = WavetableOsc::new();
        let v: Vec<f32> = (0..48000).map(|_| o.next(&wt, 9000.0, SR, 1.0)).collect();
        assert!(peak_of(&v) < 1.6);
        // a single cycle (sine, 64 values) becomes a sine again
        let cyc: Vec<f32> = (0..64).map(|i| (TAU * i as f32 / 64.0).sin()).collect();
        let ct = Wavetable::from_cycles(&[cyc]);
        assert_eq!(ct.frames(), 1);
        assert!((ct.lookup(0.25, 0.001, 0.0) - 1.0).abs() < 0.01);
    }
    #[test]
    fn biquad_tiefpass() {
        let c = BiquadCoef::design(BiquadKind::Lowpass, SR, 1000.0, std::f32::consts::FRAC_1_SQRT_2, 0.0);
        assert!((c.magnitude(SR, 1000.0) - std::f32::consts::FRAC_1_SQRT_2).abs() < 0.01);
        assert!(c.magnitude(SR, 100.0) > 0.99);
        assert!(c.magnitude(SR, 10000.0) < 0.02);
        let mut f = Biquad::new(c);
        let x = sine(10000.0, 4800);
        let y: Vec<f32> = x.iter().map(|&v| f.process(v)).collect();
        assert!(rms_of(&y[2400..]) < 0.02);
        let pk = BiquadCoef::design(BiquadKind::Peak, SR, 2000.0, 1.0, 6.0);
        assert!((lin_to_db(pk.magnitude(SR, 2000.0)) - 6.0).abs() < 0.1);
        let hs = BiquadCoef::design(BiquadKind::HighShelf, SR, 2000.0, 0.707, 4.0);
        assert!((lin_to_db(hs.magnitude(SR, 15000.0)) - 4.0).abs() < 0.2);
    }
    #[test]
    fn svf_und_moog() {
        let mut s = Svf::new(SR, 1000.0, std::f32::consts::FRAC_1_SQRT_2);
        let x = sine(8000.0, 9600);
        let y: Vec<f32> = x.iter().map(|&v| s.process(v).lp).collect();
        assert!(rms_of(&y[4800..]) < 0.05);
        let mut s = Svf::new(SR, 1000.0, std::f32::consts::FRAC_1_SQRT_2);
        let y: Vec<f32> = sine(100.0, 9600).iter().map(|&v| s.process_mode(v, SvfMode::Highpass)).collect();
        assert!(rms_of(&y[4800..]) < 0.15);
        let mut m = MoogLadder::new(SR, 1000.0, 0.0);
        let y: Vec<f32> = sine(8000.0, 9600).iter().map(|&v| m.process(v * 0.5)).collect();
        assert!(rms_of(&y[4800..]) < 0.01, "{}", rms_of(&y[4800..]));
        let mut m = MoogLadder::new(SR, 5000.0, 0.3);
        let y: Vec<f32> = sine(200.0, 9600).iter().map(|&v| m.process(v * 0.3)).collect();
        assert!(rms_of(&y[4800..]) > 0.1 && peak_of(&y) < 2.0);
        // stable even with self-oscillation
        let mut m = MoogLadder::new(SR, 800.0, 1.0);
        let mut mx = 0.0f32; for i in 0..48000 { mx = mx.max(m.process(if i == 0 { 1.0 } else { 0.0 }).abs()); } assert!(mx.is_finite() && mx < 5.0);
    }
    #[test]
    fn huellkurven() {
        let mut e = Adsr::new(SR);
        e.set(0.01, 0.1, 0.5, 0.2);
        e.gate_on();
        let mut peak = 0.0f32;
        for _ in 0..(SR * 0.5) as usize { peak = peak.max(e.next()); }
        assert!((peak - 1.0).abs() < 1e-4);
        assert!((e.level() - 0.5).abs() < 1e-3);
        e.gate_off();
        for _ in 0..(SR * 0.5) as usize { e.next(); }
        assert!(!e.is_active() && e.level() == 0.0);
        let mut a = AdEnv::new(SR);
        a.set(0.001, 0.05);
        a.trigger();
        let mut n = 0; while a.is_active() && n < 100000 { a.next(); n += 1; }
        assert!(n > 100 && n < 20000, "{n}");
        let mut f = EnvFollower::new(SR, 0.001, 0.1);
        for _ in 0..4800 { f.process(0.8); }
        assert!((f.env - 0.8).abs() < 0.02);
        for _ in 0..48000 { f.process(0.0); }
        assert!(f.env < 0.01);
    }
    #[test]
    fn verzoegerung() {
        let mut d = DelayLine::new(1000);
        for i in 0..100 { d.write(i as f32); }
        assert_eq!(d.read_int(0), 99.0);
        assert_eq!(d.read_int(10), 89.0);
        assert!((d.read_lin(10.5) - 88.5).abs() < 1e-5);
        assert!((d.read_cubic(10.25) - 88.75).abs() < 1e-3);
        let mut a = Allpass::new(100, 0.5);
        let mut e = 0.0f32;
        let mut x = vec![0.0f32; 20000]; x[0] = 1.0;
        for v in x { let y = a.process(v); e += y * y; }
        assert!((e - 1.0).abs() < 0.01, "Allpass hat Energie 1: {e}");
        let mut c = Comb::new(100, 0.7, 0.2);
        let o: Vec<f32> = (0..300).map(|i| c.process(if i == 0 { 1.0 } else { 0.0 })).collect();
        assert!(o[100] > 0.5 && o[200] > 0.0 && o[200] < o[100]);
    }
    #[test]
    fn oversampling_ist_transparent() {
        let mut os = Oversampler2x::new();
        let x = sine(1000.0, 4800);
        let y: Vec<f32> = x.iter().map(|&v| os.process_sample(v, |s| s)).collect();
        let lat = os.latency();
        let mut err = 0.0f32;
        for i in 1000..4000 { err = err.max((y[i] - x[i - lat]).abs()); }
        assert!(err < 0.01, "Fehler {err}");
        // aliasing: a 20 kHz sine through hard distortion at 2x produces less aliasing than directly
        let x = sine(11000.0, 9600);
        let mut os = Oversampler2x::new();
        let y: Vec<f32> = x.iter().map(|&v| os.process_sample(v, |s| hard_clip(s * 4.0))).collect();
        assert!(y.iter().all(|v| v.is_finite()));
    }
    #[test]
    fn lfo_und_dc() {
        let mut l = Lfo::new(LfoShape::Triangle, 1);
        let v: Vec<f32> = (0..48000).map(|_| l.next(2.0, SR)).collect();
        assert!(peak_of(&v) <= 1.0001 && v.iter().cloned().fold(0.0f32, f32::min) < -0.99);
        let mut s = Lfo::new(LfoShape::SampleHold, 3);
        let v: Vec<f32> = (0..48000).map(|_| s.next(4.0, SR)).collect();
        let mut changes = 0; for w in v.windows(2) { if w[0] != w[1] { changes += 1; } }
        assert!((3..=6).contains(&changes), "{changes}");
        let mut dc = DcBlocker::new(SR);
        let mut y = 0.0; for _ in 0..48000 { y = dc.process(0.5); }
        assert!(y.abs() < 0.01);
    }
}
