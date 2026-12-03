//! CHORUS (stereo): counter-modulated delays (18 and 26 ms, optionally four voices), the channels run with offset LFO phases.
//! Controls: a rate (0.1 – 6 Hz exponential), b depth (up to ±6.5 ms), c mix (dry 1 − 0.4c, wet 0.5c).
//! Extra values: `voices` 2 (default) | 4 | 6 (ensemble, new).
use super::util_fx::*;
use crate::api::{Ctx, Effect, Params};
use pt_core::Puck;

const BASE: [f32; 6] = [0.018, 0.026, 0.0125, 0.0335, 0.0215, 0.0295];
const PHASE: [[f64; 6]; 2] = [[0.0, 0.5, 0.25, 0.75, 0.125, 0.625], [0.25, 0.75, 0.5, 0.0, 0.375, 0.875]];
const SIGN: [f32; 6] = [1.0, -1.0, 1.0, -1.0, 1.0, -1.0];

pub struct Chorus {
    sr: f32,
    line: [Delay; 2],
    lfo: Phase,
    rate: Smooth,
    depth: Smooth,
    mix: Smooth,
}
impl Chorus {
    pub fn new(sr: f32) -> Self {
        let cap = (sr * 0.08) as usize;
        Chorus { sr, line: [Delay::new(cap), Delay::new(cap)], lfo: Phase::default(), rate: Smooth::new(0.5, 0.03, sr), depth: Smooth::new(0.003, 0.03, sr), mix: Smooth::new(0.3, 0.02, sr) }
    }
}
impl Effect for Chorus {
    fn process(&mut self, _ctx: &Ctx, puck: &Puck, p: &Params, l: &mut [f32], r: &mut [f32]) {
        let P { a, b, c } = prm(p);
        let n = frames(l, r);
        sanitize_in(l, r);
        let voices = match ex_i(puck, "voices", 2) { v if v >= 6 => 6, v if v >= 4 => 4, _ => 2 };
        self.rate.set(exp_map(a, 0.1, 6.0)); self.depth.set(b * 0.0065); self.mix.set(c);
        for i in 0..n {
            let rate = self.rate.tick();
            let depth = self.depth.tick();
            let m = self.mix.tick();
            let ph = self.lfo.advance(rate as f64 / self.sr as f64);
            let x = [l[i], r[i]];
            let mut y = [0.0f32; 2];
            for ch in 0..2 {
                self.line[ch].push(x[ch]);
                let mut w = 0.0;
                for v in 0..voices {
                    let lf = (((ph * (1.0 + 0.07 * v as f64) + PHASE[ch][v]) * TAU).sin()) as f32;
                    w += self.line[ch].read((BASE[v] + SIGN[v] * lf * depth) * self.sr);
                }
                w *= 2.0 / voices as f32;
                y[ch] = x[ch] * (1.0 - m * 0.4) + w * 0.5 * m;
            }
            l[i] = y[0]; r[i] = y[1];
        }
        if guard(l, r, 64.0) { self.reset(); }
    }
    fn reset(&mut self) { self.line[0].clear(); self.line[1].clear(); }
    fn tail_secs(&self) -> f32 { 0.06 }
}
