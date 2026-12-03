//! LFO: sine · triangle · sawtooth · square · S&H · smooth random · staircase · exponential · skewed triangle, free rate (0.05 – 15 Hz) or tempo-synced, depth, optionally unipolar.
//! Controls: a Rate (free: exponential; synced: division 4 bars … 1/16), b Depth (0..1). Output = depth · shape (−1..1); the engine scales it to the target.
//! Extra values in `puck.ex`: `shape` 0..8 (default 0; 0 sine · 1 triangle · 2 saw · 3 square · 4 S&H · 5 smooth random (cosine transitions) · 6 staircase (4 steps upward) · 7 exponential (fast decay) · 8 skewed triangle (fast rise, long decay)), `sync` 0/1 (default 0), `uni` 0/1 (output 0..depth), `phase` 0..1 (start phase/offset).
//! When synced, the phase is locked to the global step (transport jump → phase jumps too); S&H draws its values deterministically from (puck ID, cycle).
use super::common::*;
use crate::api::{Ctx, Modulator, Params};
use crate::fx::util_fx::{sin_ph, tri_ph};
use pt_core::Puck;

pub struct Lfo {
    sr: f32,
    phase: f64,
    cycle: i64,
    clk: StepClock,
    uni: bool,
    prev_sync: bool,
}
impl Lfo {
    pub fn new(sr: f32) -> Self { Lfo { sr, phase: 0.0, cycle: 0, clk: StepClock::default(), uni: false, prev_sync: false } }
    /// Shape names (index = `ex.shape`)
    pub const SHAPES: [&'static str; 9] = ["Sinus", "Dreieck", "Säge", "Rechteck", "Sample & Hold", "Zufall weich", "Treppe", "Exponential", "Dreieck schief"];
    fn shape(shape: i32, ph: f64, id: u32, cycle: i64) -> f32 {
        match shape {
            1 => tri_ph(ph),
            2 => (2.0 * ph - 1.0) as f32,
            3 => if ph < 0.5 { 1.0 } else { -1.0 },
            4 => rand01(id, (cycle.rem_euclid(1 << 20)) as u32) * 2.0 - 1.0,
            5 => { let a = rand01(id, (cycle.rem_euclid(1 << 20)) as u32) * 2.0 - 1.0; let b = rand01(id, ((cycle + 1).rem_euclid(1 << 20)) as u32) * 2.0 - 1.0; let t = 0.5 - 0.5 * (ph as f32 * std::f32::consts::PI).cos(); a + (b - a) * t }
            6 => ((ph * 4.0).floor().min(3.0) as f32) * (2.0 / 3.0) - 1.0,
            7 => { let e5 = (-5f32).exp(); 2.0 * (((-5.0 * ph as f32).exp() - e5) / (1.0 - e5)) - 1.0 }
            8 => { let p = ph as f32; if p < 0.15 { p / 0.15 * 2.0 - 1.0 } else { 1.0 - (p - 0.15) / 0.85 * 2.0 } }
            _ => sin_ph(ph),
        }
    }
}
impl Modulator for Lfo {
    fn next(&mut self, ctx: &Ctx, puck: &Puck, p: &Params, n: usize) -> f32 {
        let P { a, b, .. } = params(p);
        let shape = ex_int(puck, "shape", 0).clamp(0, 8);
        let sync = ex_flag(puck, "sync");
        let off = ex_num(puck, "phase", 0.0).rem_euclid(1.0) as f64;
        self.uni = ex_flag(puck, "uni");
        let (ph, cycle);
        if sync {
            let period = SYNC_PERIODS[pick(SYNC_PERIODS.len(), a)];
            let (gs, sub) = self.clk.at(ctx);
            let pos = (gs as f64 + sub) / period + off;
            ph = pos.rem_euclid(1.0);
            cycle = pos.floor() as i64;
            self.clk.advance(ctx, n);
            self.prev_sync = true;
        } else {
            let hz = exp_map(a, 0.05, 15.0) as f64;
            if self.prev_sync { self.prev_sync = false; }
            let pos = self.phase + off;
            ph = pos.rem_euclid(1.0);
            cycle = self.cycle + pos.floor() as i64;
            let adv = hz * n as f64 / self.sr as f64;
            self.phase += adv;
            while self.phase >= 1.0 { self.phase -= 1.0; self.cycle += 1; }
        }
        let v = Self::shape(shape, ph, puck.id, cycle) * b;
        if self.uni { 0.5 * (v + b) } else { v }
    }
    fn unipolar(&self) -> bool { self.uni }
    fn reset(&mut self) { self.phase = 0.0; self.cycle = 0; self.clk.reset(); }
}
