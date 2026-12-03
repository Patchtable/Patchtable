//! FORMANT: vowel filter – three parallel band-passes on the formants, A–E–I–O–U continuously (logarithmically interpolated), weights 1 · 0.5 · 0.25.
//! Controls: a vowel, b sharpness (Q 4 … 25), c mix. Extra value `voice`: 0 man (default) · 1 woman (formants ×1.17) · 2 child (×1.32) · 3 bass (×0.82) · 4 dwarf (×1.6).
use super::util_fx::*;
use crate::api::{Ctx, Effect, Params};
use pt_core::Puck;

pub const VOWELS: [[f32; 3]; 5] = [[800.0, 1150.0, 2900.0], [400.0, 1600.0, 2700.0], [350.0, 1700.0, 2700.0], [450.0, 800.0, 2830.0], [325.0, 700.0, 2700.0]];
const W: [f32; 3] = [1.0, 0.5, 0.25];

/// Formants (Hz) for control value a (0 = A … 1 = U)
pub fn vowel_at(a: f32) -> [f32; 3] {
    let x = a.clamp(0.0, 0.99999) * 4.0;
    let i = x.floor() as usize;
    let t = x - i as f32;
    std::array::from_fn(|k| VOWELS[i][k] * (VOWELS[i + 1][k] / VOWELS[i][k]).powf(t))
}

pub struct Formant {
    sr: f32,
    bands: [[Svf; 3]; 2],
    vow: Smooth,
    q: Smooth,
    mix: Smooth,
    shift: Smooth,
    tail: f32,
    first: bool,
}
impl Formant {
    pub fn new(sr: f32) -> Self {
        Formant { sr, bands: [[Svf::default(); 3]; 2], vow: Smooth::new(0.25, 0.03, sr), q: Smooth::new(10.0, 0.03, sr), mix: Smooth::new(0.8, 0.02, sr), shift: Smooth::new(1.0, 0.05, sr), tail: 0.2, first: true }
    }
}
impl Effect for Formant {
    fn process(&mut self, _ctx: &Ctx, puck: &Puck, p: &Params, l: &mut [f32], r: &mut [f32]) {
        let P { a, b, c } = prm(p);
        let n = frames(l, r);
        sanitize_in(l, r);
        let voice = match ex_i(puck, "voice", 0).clamp(0, 4) { 1 => 1.17, 2 => 1.32, 3 => 0.82, 4 => 1.6, _ => 1.0 };
        let q = exp_map(b, 4.0, 25.0);
        if self.first { self.vow.jump(a); self.q.jump(q); self.mix.jump(c); self.shift.jump(voice); self.first = false; }
        self.vow.set(a); self.q.set(q); self.mix.set(c); self.shift.set(voice);
        self.tail = (6.9 * q / (PI * 325.0)).min(1.0);
        let mut dirty = true;
        for i in 0..n {
            if !(self.vow.is_settled() && self.q.is_settled() && self.shift.is_settled()) || dirty {
                let f = vowel_at(self.vow.tick());
                let qq = self.q.tick();
                let sh = self.shift.tick();
                for ch in 0..2 { for k in 0..3 { self.bands[ch][k].set((f[k] * sh).min(self.sr * 0.4), qq, self.sr); } }
                dirty = false;
            }
            let m = self.mix.tick();
            let (xl, xr) = (l[i], r[i]);
            let (mut sl, mut sr_) = (0.0f32, 0.0f32);
            for k in 0..3 { sl += self.bands[0][k].bp_n(xl) * W[k]; sr_ += self.bands[1][k].bp_n(xr) * W[k]; }
            l[i] = xl * (1.0 - m) + soft(sl * 2.4) * m;
            r[i] = xr * (1.0 - m) + soft(sr_ * 2.4) * m;
        }
        if guard(l, r, 64.0) { self.reset(); }
    }
    fn reset(&mut self) { for ch in 0..2 { for k in 0..3 { self.bands[ch][k].reset(); } } self.first = true; }
    fn tail_secs(&self) -> f32 { self.tail }
}
