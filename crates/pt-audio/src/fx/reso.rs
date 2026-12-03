//! RESO: resonator – six parallel band-passes on the partials of a fundamental (follows key, scale and chord progression).
//! Controls: a fundamental (scale degree 1–15, MIDI base C3), b decay (Q 15 … 400), c mix.
//! Extra value `mode`: 0 harmonic (1·2·3·4·5·6, default) · 1 odd (1·3·5·7·9·11, clarinet) · 2 bell (1 · 2.76 · 5.40 · 8.93 · 13.34 · 18.64) · 3 fifths (1 · 1.5 · 2 · 3 · 4 · 6) · 4 major (1 · 1.25 · 1.5 · 2 · 2.5 · 3) · 5 minor (1 · 1.2 · 1.5 · 2 · 2.4 · 3) · 6 drumhead (1 · 1.59 · 2.14 · 2.30 · 2.65 · 2.92).
//! Weights 1/k^0.7, level raised with Q (like the HTML version). The fundamental glides on chord changes (≈ 0.12 s).
use super::util_fx::*;
use crate::api::{Ctx, Effect, Params};
use pt_core::{music, Puck};

pub const RESO_MODES: [[f32; 6]; 7] = [
    [1.0, 2.0, 3.0, 4.0, 5.0, 6.0],
    [1.0, 3.0, 5.0, 7.0, 9.0, 11.0],
    [1.0, 2.76, 5.40, 8.93, 13.34, 18.64],
    [1.0, 1.5, 2.0, 3.0, 4.0, 6.0],
    [1.0, 1.25, 1.5, 2.0, 2.5, 3.0],
    [1.0, 1.2, 1.5, 2.0, 2.4, 3.0],
    [1.0, 1.59, 2.14, 2.30, 2.65, 2.92],
];
pub const RESO_NAMES: [&str; 7] = ["Harmonisch", "Ungerade", "Glocke", "Quinten", "Dur", "Moll", "Trommelfell"];

pub struct Reso {
    sr: f32,
    bands: [[Svf; 6]; 2],
    ln_f: Smooth,
    q: Smooth,
    mix: Smooth,
    tail: f32,
    first: bool,
}
impl Reso {
    pub fn new(sr: f32) -> Self {
        Reso { sr, bands: [[Svf::default(); 6]; 2], ln_f: Smooth::new(130f32.ln(), 0.12, sr), q: Smooth::new(100.0, 0.05, sr), mix: Smooth::new(0.6, 0.02, sr), tail: 0.0, first: true }
    }
}
impl Effect for Reso {
    fn process(&mut self, ctx: &Ctx, puck: &Puck, p: &Params, l: &mut [f32], r: &mut [f32]) {
        let P { a, b, c } = prm(p);
        let n = frames(l, r);
        sanitize_in(l, r);
        let root = (a * 14.0).round() as i32;
        let midi = music::degree_to_midi(root, 48, ctx.key, &ctx.scale, ctx.prog_shift);
        let f0 = music::midi_to_hz(midi as f32).clamp(20.0, 4000.0);
        let q = exp_map(b, 15.0, 400.0);
        let mode = ex_i(puck, "mode", 0).clamp(0, 6) as usize;
        let ratios = RESO_MODES[mode];
        if self.first { self.ln_f.jump(f0.ln()); self.q.jump(q); self.mix.jump(c); self.first = false; }
        self.ln_f.set(f0.ln()); self.q.set(q); self.mix.set(c);
        self.tail = if c > 0.01 { (6.9 * q / (PI * f0)).min(8.0) } else { 0.05 };
        let w: [f32; 6] = std::array::from_fn(|k| 1.0 / ((k + 1) as f32).powf(0.7));
        let mut dirty = true;
        let mut mk = 1.0f32;
        for i in 0..n {
            if !self.ln_f.is_settled() || !self.q.is_settled() || dirty {
                let f = self.ln_f.tick().exp();
                let qq = self.q.tick();
                for ch in 0..2 { for k in 0..6 { self.bands[ch][k].set((f * ratios[k]).min(18000.0), qq, self.sr); } }
                mk = 0.9 + qq / 12.0;
                dirty = false;
            }
            let m = self.mix.tick();
            let (xl, xr) = (l[i], r[i]);
            let (mut sl, mut sr_) = (0.0f32, 0.0f32);
            for k in 0..6 { sl += self.bands[0][k].bp_n(xl) * w[k]; sr_ += self.bands[1][k].bp_n(xr) * w[k]; }
            l[i] = xl * (1.0 - m) + soft(sl * m * mk);
            r[i] = xr * (1.0 - m) + soft(sr_ * m * mk);
        }
        if guard(l, r, 64.0) { self.reset(); }
    }
    fn reset(&mut self) { for ch in 0..2 { for k in 0..6 { self.bands[ch][k].reset(); } } self.first = true; }
    fn tail_secs(&self) -> f32 { self.tail }
}
