//! FOLLOW: envelope follower. Each block the engine reports the level of the sources in the target via `feed(level)`; attack 3 ms, release set by "Reaction".
//! Controls: a Reaction (5 – 400 ms), b Depth (bipolar, negative = ducking), c Sensitivity (×1 … ×16, clamped to 1).
use super::common::*;
use crate::api::{Ctx, Modulator, Params};
use pt_core::Puck;

pub struct Follow { sr: f32, env: f32, input: f32, depth: f32 }
impl Follow {
    pub fn new(sr: f32) -> Self { Follow { sr, env: 0.0, input: 0.0, depth: 0.0 } }
}
impl Modulator for Follow {
    fn next(&mut self, _ctx: &Ctx, _puck: &Puck, p: &Params, n: usize) -> f32 {
        let P { a, b, c } = params(p);
        let rel = exp_map(a, 0.005, 0.4);
        let sens = exp_map(c, 1.0, 16.0);
        self.depth = b * 2.0 - 1.0;
        let x = self.input;
        self.input = 0.0;
        let tau = if x > self.env { 0.003 } else { rel };
        let k = 1.0 - (-(n as f32) / (tau * self.sr)).exp();
        self.env += (x - self.env) * k;
        if self.env < 1e-7 { self.env = 0.0; }
        (self.env * sens).min(1.0) * self.depth
    }
    fn unipolar(&self) -> bool { self.depth >= 0.0 }
    fn feed(&mut self, level: f32) { if level.is_finite() { self.input = self.input.max(level.abs().min(100.0)); } }
    fn reset(&mut self) { self.env = 0.0; self.input = 0.0; }
}
