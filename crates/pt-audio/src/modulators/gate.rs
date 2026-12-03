//! GATE: step gate. No control output: `allow_step` tells whether the target may play this global step.
//! Controls: a Probability, b Divider (all · every 2nd · 3rd · 4th · 6th · 8th), c Offset (0 … n−1). A step plays if `gs % n == Offset`
//! and a deterministic random value from (puck ID, gs) is below the probability. `next` additionally returns 1.0 (open) / 0.0 (closed) for the current step.
use super::common::*;
use crate::api::{Ctx, Modulator, Params};
use pt_core::Puck;

pub struct Gate { open: bool }
impl Gate {
    pub fn new(_sr: f32) -> Self { Gate { open: true } }
    pub fn allows(id: u32, p: &Params, gs: i64) -> bool {
        let P { a, b, c } = params(p);
        let n = GATE_DIVS[pick(GATE_DIVS.len(), b)];
        let off = (c * (n - 1) as f32).round() as i64;
        if gs.rem_euclid(n) != off { return false; }
        a >= 0.999 || rand01(id, gs.rem_euclid(1 << 30) as u32) < a
    }
}
impl Modulator for Gate {
    fn next(&mut self, ctx: &Ctx, puck: &Puck, p: &Params, _n: usize) -> f32 {
        self.open = Self::allows(puck.id, p, ctx.step_global);
        if self.open { 1.0 } else { 0.0 }
    }
    fn unipolar(&self) -> bool { true }
    fn allow_step(&mut self, puck: &Puck, p: &Params, step_global: i64) -> bool { Self::allows(puck.id, p, step_global) }
}
