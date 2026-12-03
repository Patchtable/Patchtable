//! RANDOM: sample & hold or smoothed random; a new value −1..1 every 1/16 … 2 bars (deterministic from puck ID and step, repeats after 256 steps).
//! Controls: a Rate (`RANDOM_RATES`), b Depth, c Smoothness (0 = steps, 1 = glide over the whole period).
//! Extra value `uni` 0/1: output 0..depth instead of ±depth.
use super::common::*;
use crate::api::{Ctx, Modulator, Params};
use pt_core::Puck;

pub struct Random { clk: StepClock, uni: bool }
impl Random {
    pub fn new(_sr: f32) -> Self { Random { clk: StepClock::default(), uni: false } }
    fn value(id: u32, idx: i64) -> f32 { rand01(id, idx.rem_euclid(256) as u32) * 2.0 - 1.0 }
}
impl Modulator for Random {
    fn next(&mut self, ctx: &Ctx, puck: &Puck, p: &Params, n: usize) -> f32 {
        let P { a, b, c } = params(p);
        self.uni = ex_flag(puck, "uni");
        let per = RANDOM_RATES[pick(RANDOM_RATES.len(), a)];
        let (gs, sub) = self.clk.at(ctx);
        let idx = gs - gs.rem_euclid(per);
        let cur = Self::value(puck.id, idx);
        let v = if c > 0.001 {
            let prev = Self::value(puck.id, idx - per);
            let t = (((gs - idx) as f64 + sub) / (c as f64 * per as f64)).clamp(0.0, 1.0) as f32;
            prev + (cur - prev) * t
        } else { cur };
        self.clk.advance(ctx, n);
        let out = v * b;
        if self.uni { 0.5 * (out + b) } else { out }
    }
    fn unipolar(&self) -> bool { self.uni }
    fn reset(&mut self) { self.clk.reset(); }
}
