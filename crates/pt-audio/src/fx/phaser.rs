//! PHASER: four (optionally six or eight) all-pass stages, shifted by the LFO in cents, with feedback.
//! Controls: a rate (0.05 – 8 Hz exponential), b depth (up to ±1500 cents), c mix (wet up to 0.5, dry 1 − 0.5c).
//! Extra values: `stages` 4 | 6 | 8 | 10 | 12 (default 4; 10 and 12 new, deeper notches), `fb` −0.9..0.9 (default 0.3), `stereo` 0..1 (phase offset of the right LFO in cycles, default 0.25).
use super::util_fx::*;
use crate::api::{Ctx, Effect, Params};
use pt_core::Puck;

const CENTERS: [f32; 12] = [500.0, 900.0, 1600.0, 2800.0, 4800.0, 300.0, 8000.0, 190.0, 650.0, 1250.0, 2200.0, 3700.0];

pub struct Phaser {
    sr: f32,
    st: [[Biquad; 12]; 2],
    lfo: Phase,
    rate: Smooth,
    depth: Smooth,
    mix: Smooth,
    fbv: [f32; 2],
    ctr: u32,
}
impl Phaser {
    pub fn new(sr: f32) -> Self {
        Phaser { sr, st: [[Biquad::new(); 12]; 2], lfo: Phase::default(), rate: Smooth::new(1.0, 0.03, sr), depth: Smooth::new(0.5, 0.03, sr), mix: Smooth::new(0.4, 0.02, sr), fbv: [0.0; 2], ctr: 0 }
    }
}
impl Effect for Phaser {
    fn process(&mut self, _ctx: &Ctx, puck: &Puck, p: &Params, l: &mut [f32], r: &mut [f32]) {
        let P { a, b, c } = prm(p);
        let n = frames(l, r);
        sanitize_in(l, r);
        let stages = match ex_i(puck, "stages", 4) { s if s >= 12 => 12, s if s >= 10 => 10, s if s >= 8 => 8, s if s >= 6 => 6, _ => 4 };
        let fb = ex_f(puck, "fb", 0.3).clamp(-0.9, 0.9);
        let stereo = ex_f(puck, "stereo", 0.25).clamp(0.0, 1.0) as f64;
        self.rate.set(exp_map(a, 0.05, 8.0)); self.depth.set(b * 1500.0); self.mix.set(c * 0.5);
        for i in 0..n {
            let rate = self.rate.tick();
            let depth = self.depth.tick();
            let m = self.mix.tick();
            let ph = self.lfo.advance(rate as f64 / self.sr as f64);
            if self.ctr.is_multiple_of(8) {
                for ch in 0..2 {
                    let lf = (((ph + if ch == 1 { stereo } else { 0.0 }) * TAU).sin() as f32) * depth;
                    for s in 0..stages { let f = CENTERS[s] * 2f32.powf(lf / 1200.0); self.st[ch][s].allpass(f.min(self.sr * 0.45), 0.8, self.sr); }
                }
            }
            self.ctr = self.ctr.wrapping_add(1);
            let x = [l[i], r[i]];
            let mut y = [0.0f32; 2];
            for ch in 0..2 {
                let mut v = x[ch] + soft(self.fbv[ch]) * fb;
                for s in 0..stages { v = self.st[ch][s].process(v); }
                self.fbv[ch] = flush(v);
                y[ch] = x[ch] * (1.0 - m) + v * m;
            }
            l[i] = y[0]; r[i] = y[1];
        }
        if guard(l, r, 64.0) { self.reset(); }
    }
    fn reset(&mut self) { for ch in 0..2 { for s in 0..12 { self.st[ch][s].reset(); } } self.fbv = [0.0; 2]; }
    fn tail_secs(&self) -> f32 { 0.3 }
}
