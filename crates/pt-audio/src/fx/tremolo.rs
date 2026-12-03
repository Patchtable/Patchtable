//! TREMOLO / auto-pan: amplitude modulation plus stereo panner.
//! Controls: a rate (0.5 – 16 Hz exponential), b depth, c auto-pan share (amplitude depth = b·(1 − c)·0.5, pan depth = b·c).
//! Extra value `shape` 0 sine (default) · 1 triangle · 2 square (soft, 2 ms edges) · 3 saw down · 4 saw up · 5 pulse (25 %, soft) · 6 random (sample & hold, smoothed; deterministic).
use super::util_fx::*;
use crate::api::{Ctx, Effect, Params};
use pt_core::Puck;

pub struct Tremolo {
    sr: f32,
    lfo: Phase,
    rate: Smooth,
    depth: Smooth,
    pan: Smooth,
    sq: f32,
    rng: Rng,
    sh_t: f32,
    sh_v: f32,
    last_ph: f64,
}
pub const TREMOLO_SHAPES: [&str; 7] = ["Sinus", "Dreieck", "Rechteck", "Säge ab", "Säge auf", "Puls", "Zufall"];
impl Tremolo {
    pub fn new(sr: f32) -> Self { Tremolo { sr, lfo: Phase::default(), rate: Smooth::new(4.0, 0.03, sr), depth: Smooth::new(0.2, 0.03, sr), pan: Smooth::new(0.0, 0.03, sr), sq: 0.0, rng: Rng::new(7), sh_t: 0.0, sh_v: 0.0, last_ph: 0.0 } }
}
impl Effect for Tremolo {
    fn process(&mut self, _ctx: &Ctx, puck: &Puck, p: &Params, l: &mut [f32], r: &mut [f32]) {
        let P { a, b, c } = prm(p);
        let n = frames(l, r);
        sanitize_in(l, r);
        let shape = ex_i(puck, "shape", 0).clamp(0, 6);
        self.rate.set(exp_map(a, 0.5, 16.0)); self.depth.set(b * (1.0 - c) * 0.5); self.pan.set(b * c);
        let k = 1.0 - (-1.0 / (0.002 * self.sr)).exp();
        for i in 0..n {
            let rate = self.rate.tick();
            let d = self.depth.tick();
            let pd = self.pan.tick();
            let ph = self.lfo.advance(rate as f64 / self.sr as f64);
            if ph < self.last_ph { self.sh_t = self.rng.bip(); }
            self.last_ph = ph;
            let lf = match shape {
                1 => tri_ph(ph),
                2 => { let t = if ph < 0.5 { 1.0 } else { -1.0 }; self.sq += (t - self.sq) * k; self.sq }
                3 => 1.0 - 2.0 * ph as f32,
                4 => 2.0 * ph as f32 - 1.0,
                5 => { let t = if ph < 0.25 { 1.0 } else { -1.0 }; self.sq += (t - self.sq) * k; self.sq * 0.75 + 0.25 * 0.0 }
                6 => { self.sh_v += (self.sh_t - self.sh_v) * k * 0.5; self.sh_v }
                _ => sin_ph(ph) };
            let amp = (1.0 - d) + d * lf;
            let pan = (pd * lf).clamp(-1.0, 1.0);
            let ang = (pan + 1.0) * PI * 0.25;
            let (gl, gr) = (ang.cos() * std::f32::consts::SQRT_2, ang.sin() * std::f32::consts::SQRT_2);
            l[i] *= amp * gl; r[i] *= amp * gr;
        }
        if guard(l, r, 64.0) { self.reset(); }
    }
    fn reset(&mut self) { self.sq = 0.0; self.sh_v = 0.0; self.sh_t = 0.0; self.last_ph = 0.0; }
}
