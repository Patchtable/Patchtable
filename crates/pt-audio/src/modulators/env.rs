//! ENV: envelope via gate (ADSR). With sustain 0 (default) it behaves like the HTML version: attack, then exponential decay, the gate end does not count.
//! Controls: a decay (20 ms – 2 s), b depth (bipolar: center 0, > 0.5 positive, < 0.5 negative), c attack (2 – 300 ms, quadratic).
//! Extra values: `sus` 0..1 (sustain level, default 0), `rel` release in seconds (default = decay time). Time constant of the decay = time/4 (like `setTargetAtTime`).
use super::common::*;
use crate::api::{Ctx, Modulator, Params};
use pt_core::Puck;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Stage { Idle, Attack, Release }

pub struct Env {
    sr: f32,
    stage: Stage,
    t: f64,
    from: f32,
    rise: f32,
    fall: f32,
    rel: f32,
    sus: f32,
    depth: f32,
}
impl Env {
    pub fn new(sr: f32) -> Self { Env { sr, stage: Stage::Idle, t: 0.0, from: 0.0, rise: 0.002, fall: 0.2, rel: 0.2, sus: 0.0, depth: 0.0 } }
    /// Envelope value (0..1) at step time t
    fn level_at(&self, t: f64) -> f32 {
        match self.stage {
            Stage::Idle => 0.0,
            Stage::Attack => {
                let rise = self.rise as f64;
                if rise > 1e-5 && t < rise { self.from + (1.0 - self.from) * (t / rise) as f32 }
                else { let td = if rise > 1e-5 { t - rise } else { t }; self.sus + (1.0 - self.sus) * (-(td as f32) / (self.fall / 4.0)).exp() }
            }
            Stage::Release => self.from * (-(t as f32) / (self.rel / 4.0).max(1e-4)).exp(),
        }
    }
    /// current value 0..1 (for displays)
    pub fn level(&self) -> f32 { self.level_at(self.t) }
}
impl Modulator for Env {
    fn next(&mut self, _ctx: &Ctx, puck: &Puck, p: &Params, n: usize) -> f32 {
        let P { a, b, c } = params(p);
        self.fall = exp_map(a, 0.02, 2.0);
        self.depth = b * 2.0 - 1.0;
        self.rise = lerp(0.002, 0.3, c * c);
        self.sus = ex_num(puck, "sus", 0.0).clamp(0.0, 1.0);
        self.rel = ex_num(puck, "rel", self.fall).clamp(0.005, 10.0);
        let v = self.level_at(self.t);
        self.t += n as f64 / self.sr as f64;
        if self.stage == Stage::Release && v < 1e-5 { self.stage = Stage::Idle; }
        if self.stage == Stage::Attack && self.sus <= 0.0 && self.t > (self.rise + self.fall * 8.0) as f64 { self.stage = Stage::Idle; }
        v * self.depth
    }
    fn unipolar(&self) -> bool { self.depth >= 0.0 }
    fn gate(&mut self, on: bool) {
        if on {
            self.from = self.level_at(self.t).clamp(0.0, 1.0);
            self.stage = Stage::Attack; self.t = 0.0;
        } else if self.stage == Stage::Attack && self.sus > 0.0 {
            self.from = self.level_at(self.t); self.stage = Stage::Release; self.t = 0.0;
        }
    }
    fn reset(&mut self) { self.stage = Stage::Idle; self.t = 0.0; self.from = 0.0; }
}
