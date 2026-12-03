//! Shared helpers of the modulators: step clock, randomness, selection lists.
use crate::api::{Ctx, Params};
use crate::fx::util_fx::{ex_f, ex_i, prm, unit};
use pt_core::Puck;

pub use crate::fx::util_fx::{exp_map, lerp, pick, rand01, P};
pub fn params(p: &Params) -> P { prm(p) }
pub fn ex_flag(puck: &Puck, key: &str) -> bool { ex_f(puck, key, 0.0) >= 0.5 }
pub fn ex_int(puck: &Puck, key: &str, def: i32) -> i32 { ex_i(puck, key, def) }
pub fn ex_num(puck: &Puck, key: &str, def: f32) -> f32 { ex_f(puck, key, def) }
pub fn unit_(x: f32) -> f32 { unit(x) }

/// RANDOM: rate in 16th notes (`RANDOM_RATES` of the HTML version)
pub const RANDOM_RATES: [i64; 6] = [1, 2, 4, 8, 16, 32];
pub const RANDOM_LABELS: [&str; 6] = ["1/16", "1/8", "1/4", "1/2", "1 Takt", "2 Takte"];
/// GATE: divider (`GATE_DIVS`)
pub const GATE_DIVS: [i64; 6] = [1, 2, 3, 4, 6, 8];
/// LFO synced: period in 16th notes (4 bars … 1/16)
pub const SYNC_PERIODS: [f64; 10] = [64.0, 32.0, 16.0, 8.0, 6.0, 4.0, 3.0, 2.0, 1.5, 1.0];
pub const SYNC_LABELS: [&str; 10] = ["4 Takte", "2 Takte", "1 Takt", "1/2", "1/4.", "1/4", "1/8.", "1/8", "1/16.", "1/16"];
pub const LFO_SHAPES: [&str; 5] = ["Sinus", "Dreieck", "Sägezahn", "Rechteck", "S&H"];
pub const TOUCH_SOURCES: [&str; 2] = ["Druck (Aftertouch)", "Slide (CC 74)"];

/// Step clock: the modulator only knows the global step at the start of the block; `sub` estimates the fraction of the current step
/// (0 on a change of `step_global`, afterwards increased by `n / step samples` per block).
#[derive(Debug, Clone, Default)]
pub struct StepClock { last: i64, started: bool, pub sub: f64 }
impl StepClock {
    /// (global step, fraction of the step) at the start of the block
    pub fn at(&mut self, ctx: &Ctx) -> (i64, f64) {
        if !self.started || ctx.step_global != self.last { self.last = ctx.step_global; self.sub = 0.0; self.started = true; }
        (self.last, self.sub.clamp(0.0, 0.9999))
    }
    pub fn advance(&mut self, ctx: &Ctx, n: usize) {
        let step = if ctx.step_secs.is_finite() && ctx.step_secs > 0.0 { ctx.step_secs as f64 } else { 0.125 };
        self.sub += n as f64 / (step * ctx.sr.max(1.0) as f64);
    }
    pub fn reset(&mut self) { self.started = false; self.sub = 0.0; }
}
