//! CRUSH: bitcrusher with downsampling (sample & hold).
//! Controls: a bits (16 → 2, smoothed continuously), b downsample (factor 1 … 41, quadratic), c mix.
//! Extra value `cmode` (integer, default 0 = rounding as before): 1 dither (triangular noise of ±1 step before rounding, smoother grain) ·
//! 2 soft (linear transitions between the held values instead of stairs) · 3 µ-law (companding before rounding: finer resolution at low levels, like telephony/old samplers).
//! Extra value `aa` 0/1: low-pass before the hold (less aliasing; default 0 = raw like the HTML version).
use super::util_fx::*;
use crate::api::{Ctx, Effect, Params};
use pt_core::Puck;

pub struct Crush {
    sr: f32,
    bits: Smooth,
    factor: Smooth,
    mix: Smooth,
    ph: [f32; 2],
    held: [f32; 2],
    prev: [f32; 2],
    rng: Rng,
    aa: [OnePole; 2],
    first: bool,
}
impl Crush {
    pub fn new(sr: f32) -> Self {
        Crush { sr, bits: Smooth::new(9.0, 0.03, sr), factor: Smooth::new(3.0, 0.03, sr), mix: Smooth::new(0.8, 0.02, sr), ph: [0.0; 2], held: [0.0; 2], prev: [0.0; 2], rng: Rng::new(11), aa: [OnePole::new(); 2], first: true }
    }
}
impl Effect for Crush {
    fn process(&mut self, _ctx: &Ctx, puck: &Puck, p: &Params, l: &mut [f32], r: &mut [f32]) {
        let P { a, b, c } = prm(p);
        let n = frames(l, r);
        sanitize_in(l, r);
        let aa = ex_f(puck, "aa", 0.0) >= 0.5;
        let cm = ex_i(puck, "cmode", 0).clamp(0, 3);
        let (bits, fac) = (16.0 - a * 14.0, 1.0 + b * b * 40.0);
        if self.first { self.bits.jump(bits); self.factor.jump(fac); self.mix.jump(c); self.first = false; }
        self.bits.set(bits); self.factor.set(fac); self.mix.set(c);
        for i in 0..n {
            let bt = self.bits.tick();
            let f = self.factor.tick();
            let m = self.mix.tick();
            let levels = 2f32.powf(bt - 1.0);
            if aa { let fc = (self.sr * 0.5 / f).max(200.0); for ch in 0..2 { self.aa[ch].set_freq(fc, self.sr); } }
            let x = [l[i], r[i]];
            for ch in 0..2 {
                let xi = if aa { self.aa[ch].lp(x[ch]) } else { x[ch] };
                self.ph[ch] += 1.0;
                if self.ph[ch] >= f { self.ph[ch] -= f; if self.ph[ch] >= 1.0 { self.ph[ch] = 0.0; } self.prev[ch] = self.held[ch];
                    let v = xi.clamp(-4.0, 4.0);
                    self.held[ch] = match cm {
                        1 => { let d = if v.abs() > 1e-4 { self.rng.unit() + self.rng.unit() - 1.0 } else { 0.0 }; (v * levels + d).round() / levels }
                        3 => { let u = v.signum() * (1.0 + 255.0 * v.abs() / 4.0).ln() / 256f32.ln(); let q = (u * levels).round() / levels; q.signum() * 4.0 * ((256f32.ln() * q.abs()).exp() - 1.0) / 255.0 }
                        _ => (v * levels).round() / levels,
                    };
                }
                let w = if cm == 2 { let t = (self.ph[ch] / f.max(1.0)).clamp(0.0, 1.0); self.prev[ch] + (self.held[ch] - self.prev[ch]) * t } else { self.held[ch] };
                let o = x[ch] * (1.0 - m) + w * m;
                if ch == 0 { l[i] = o } else { r[i] = o }
            }
        }
        if guard(l, r, 64.0) { self.reset(); }
    }
    fn reset(&mut self) { self.ph = [0.0; 2]; self.held = [0.0; 2]; self.prev = [0.0; 2]; for ch in 0..2 { self.aa[ch].reset(); } self.first = true; }
}
