//! TOUCH: aftertouch / MPE pressure or slide (CC 74) as modulation. The engine sets the values externally (`set_value_src(0 | 1, v)` or `set_value(v)`),
//! the modulator smooths them. Controls: a Depth (bipolar: center 0), b Reaction (5 – 500 ms, time constant = time/3), c Source (< 0.5 pressure, ≥ 0.5 slide).
//! The engine uses `feed(v)` (value of the source selected by c, per block). Without input (offline export, no keyboard) the value stays 0.
use super::common::*;
use crate::api::{Ctx, Modulator, Params};
use pt_core::Puck;

pub struct Touch { sr: f32, vals: [f32; 2], sel: usize, cur: f32, depth: f32, fed: Option<f32> }
impl Touch {
    pub fn new(sr: f32) -> Self { Touch { sr, vals: [0.0; 2], sel: 0, cur: 0.0, depth: 0.0, fed: None } }
    /// Set manually (like `Modulator::set_value`), independent of the source selection
    pub fn set_value(&mut self, v: f32) { self.vals[self.sel] = if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 }; }
}
impl Modulator for Touch {
    fn next(&mut self, _ctx: &Ctx, _puck: &Puck, p: &Params, n: usize) -> f32 {
        let P { a, b, c } = params(p);
        self.sel = if c >= 0.5 { 1 } else { 0 };
        self.depth = a * 2.0 - 1.0;
        let tc = exp_map(b, 0.005, 0.5) / 3.0;
        let k = 1.0 - (-(n as f32) / (tc * self.sr)).exp();
        let target = self.fed.take().unwrap_or(self.vals[self.sel]);
        self.cur += (target - self.cur) * k;
        if self.cur.abs() < 1e-7 { self.cur = 0.0; }
        self.cur * self.depth
    }
    fn unipolar(&self) -> bool { self.depth >= 0.0 }
    fn set_value(&mut self, v: f32) { Touch::set_value(self, v); }
    /// The engine feeds in the value of the selected source per block via `feed` (applies to this block)
    fn feed(&mut self, level: f32) { self.fed = Some(if level.is_finite() { level.clamp(0.0, 1.0) } else { 0.0 }); }
    fn set_value_src(&mut self, src: usize, v: f32) { if src < 2 { self.vals[src] = if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 }; } }
    fn reset(&mut self) { self.cur = 0.0; self.vals = [0.0; 2]; }
}
