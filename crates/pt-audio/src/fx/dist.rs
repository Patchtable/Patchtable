//! DIST: distortion with 2× oversampling (half-band FIR, ≈ 23 samples latency).
//! Controls: a drive (soft/hard/fold: gain ×1 … ×30; Chebyshev: harmonic amount), b tone (low-pass 1.2 – 12 kHz), c type (four equally wide zones):
//! soft (tanh) · hard (clip) · wavefolder (sine) · Chebyshev (Σ wₖ·Tₖ, k = 1…6, fundamental stays; level compensated with the harmonic amount).
//! Extra values: `bias` 0..1 (default 0, asymmetric curve → even harmonics, tube character), `mix` 0..1 (default 1; dry is delayed to match the latency).
//! Extra value `dkind` (integer, default 0 = type per `c`): 1 tube (asymmetric, even harmonics) · 2 rectifier (octave component) ·
//! 3 band (arctangent, soft band saturation) · 4 triangle fold (straighter than the sine wavefolder). All limited to ±1, oversampled like the old types.
//! DC is blocked at the output, silence stays silence.
use super::util_fx::*;
use crate::api::{Ctx, Effect, Params};
use pt_core::Puck;

pub const DIST_TYPES: [&str; 4] = ["Weich (Tanh)", "Hart (Clip)", "Wavefolder", "Chebyshev"];
/// Additional curves (`ex.dkind` 1…4)
pub const EXTRA_TYPES: [&str; 4] = ["Röhre", "Gleichrichter", "Band-Sättigung", "Dreieck-Faltung"];
const LATENCY: usize = 23;
const CHEB_N: usize = 65;

#[inline]
fn cheb_weights(a: f32) -> [f32; 7] { [0.0, 1.0, 0.8 * a, 0.5 * a, 0.3 * a, 0.18 * a, 0.1 * a] }
#[inline]
fn cheb_eval(w: &[f32; 7], x: f32) -> f32 {
    let (mut t0, mut t1) = (1.0f32, x);
    let mut sum = w[1] * x;
    for k in 2..7 { let t2 = 2.0 * x * t1 - t0; sum += w[k] * t2; t0 = t1; t1 = t2; }
    sum
}
#[inline]
fn cheb_shape(w: &[f32; 7], zero: f32, g: f32, x: f32) -> f32 { ((cheb_eval(w, x.clamp(-1.0, 1.0)) - zero) * g).clamp(-1.0, 1.0) }

pub struct Dist {
    sr: f32,
    over: [Over2; 2],
    a: Smooth,
    ln_tone: Smooth,
    tone: [Biquad; 2],
    dc: [DcBlock; 2],
    dry: [Delay; 2],
    cheb_gain: [f32; CHEB_N],
    kind: usize,
    prev: usize,
    fade: f32,
    fade_inc: f32,
    first: bool,
}
impl Dist {
    pub fn new(sr: f32) -> Self {
        let mut cg = [1.0f32; CHEB_N];
        for (i, g) in cg.iter_mut().enumerate() {
            let a = i as f32 / (CHEB_N - 1) as f32;
            let w = cheb_weights(a);
            let zero = cheb_eval(&w, 0.0);
            let mut pk = 0.01f32;
            for j in 0..64 { let ph = j as f32 / 64.0 * 2.0 * PI; pk = pk.max((cheb_eval(&w, 0.9 * ph.sin()) - zero).abs()); }
            *g = (0.9 / pk).min(1.6);
        }
        Dist { sr, over: [Over2::new(), Over2::new()], a: Smooth::new(0.4, 0.02, sr), ln_tone: Smooth::new(4000f32.ln(), 0.02, sr), tone: [Biquad::new(); 2],
            dc: [DcBlock::new(sr, 22.0), DcBlock::new(sr, 22.0)], dry: [Delay::new(64), Delay::new(64)], cheb_gain: cg, kind: 0, prev: 0, fade: 1.0, fade_inc: 1.0 / (0.01 * sr), first: true }
    }
    #[inline]
    fn shape(kind: usize, a: f32, k: f32, w: &[f32; 7], zero: f32, cg: f32, x: f32) -> f32 {
        match kind {
            0 => (k * x).clamp(-20.0, 20.0).tanh(),
            1 => (k * x * 0.8).clamp(-1.0, 1.0),
            2 => (k.min(14.0) * x.clamp(-8.0, 8.0) * 1.25).sin(),
            // Tube: the positive half-wave saturates earlier than the negative one
            4 => { let u = (k * x).clamp(-20.0, 20.0); if u >= 0.0 { (u * 1.3).tanh() } else { (u * 0.55).tanh() * 0.85 } }
            // Rectifier: the absolute value mixes in the octave
            5 => { let t = (k * x).clamp(-20.0, 20.0).tanh(); 0.65 * t + 0.35 * (2.0 * t.abs() - 0.6) }
            6 => (k * (PI * 0.5) * x).clamp(-40.0, 40.0).atan() * (2.0 / PI),
            7 => ((k.min(14.0) * x.clamp(-8.0, 8.0) * 1.25).sin().clamp(-1.0, 1.0)).asin() * (2.0 / PI),
            // Level compensation: peak normalization let the level drop by up to 15 dB with the harmonic amount; compensation 1 + 4.5·a, softly limited
            _ => soft(cheb_shape(w, zero, cg, x * 1.8) * (1.0 + 4.5 * a)),
        }
    }
    #[inline]
    fn cheb_g(&self, a: f32) -> f32 { let f = a * (CHEB_N - 1) as f32; let i = (f as usize).min(CHEB_N - 2); lerp(self.cheb_gain[i], self.cheb_gain[i + 1], f - i as f32) }
}
impl Effect for Dist {
    fn process(&mut self, _ctx: &Ctx, puck: &Puck, p: &Params, l: &mut [f32], r: &mut [f32]) {
        let P { a, b, c } = prm(p);
        let n = frames(l, r);
        sanitize_in(l, r);
        let dk = ex_i(puck, "dkind", 0).clamp(0, EXTRA_TYPES.len() as i32) as usize;
        let kind = if dk > 0 { 3 + dk } else { pick(4, c) };
        let bias = ex_f(puck, "bias", 0.0).clamp(0.0, 1.0) * 0.5;
        let mix = ex_f(puck, "mix", 1.0).clamp(0.0, 1.0);
        if self.first { self.a.jump(a); self.ln_tone.jump(exp_map(b, 1200.0, 12000.0).ln()); self.kind = kind; self.prev = kind; self.first = false; }
        self.a.set(a);
        self.ln_tone.set(exp_map(b, 1200.0, 12000.0).ln());
        if kind != self.kind { self.prev = self.kind; self.kind = kind; self.fade = 0.0; }
        let mut tone_dirty = true;
        for i in 0..n {
            let av = self.a.tick();
            let k = lerp(1.0, 30.0, av * av);
            let w = cheb_weights(av);
            let zero = cheb_eval(&w, 0.0);
            let cg = self.cheb_g(av);
            if !self.ln_tone.is_settled() || tone_dirty {
                let fc = self.ln_tone.tick().exp();
                for ch in 0..2 { self.tone[ch].lowpass(fc, 0.707, self.sr); }
                tone_dirty = false;
            }
            let fading = self.fade < 1.0;
            let off_new = Self::shape(self.kind, av, k, &w, zero, cg, bias);
            let off_old = if fading { Self::shape(self.prev, av, k, &w, zero, cg, bias) } else { 0.0 };
            let mut outs = [0.0f32; 2];
            for ch in 0..2 {
                let x = if ch == 0 { l[i] } else { r[i] };
                let u = self.over[ch].up(x);
                let mut s = [0.0f32; 2];
                for j in 0..2 {
                    let v = u[j] + bias;
                    let new = Self::shape(self.kind, av, k, &w, zero, cg, v) - off_new;
                    s[j] = if fading { let old = Self::shape(self.prev, av, k, &w, zero, cg, v) - off_old; old + (new - old) * self.fade } else { new };
                }
                let y = self.over[ch].down(s);
                let y = self.dc[ch].process(y);
                let y = self.tone[ch].process(y) * 0.55;
                self.dry[ch].push(x);
                outs[ch] = if mix >= 0.999 { y } else { self.dry[ch].tap(LATENCY) * (1.0 - mix) + y * mix };
            }
            if fading { self.fade = (self.fade + self.fade_inc).min(1.0); }
            l[i] = outs[0]; r[i] = outs[1];
        }
        if guard(l, r, 16.0) { self.reset(); }
    }
    fn reset(&mut self) { for ch in 0..2 { self.over[ch].reset(); self.tone[ch].reset(); self.dc[ch].reset(); self.dry[ch].clear(); } self.first = true; }
    fn tail_secs(&self) -> f32 { 0.02 }
}
