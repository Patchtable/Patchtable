//! STEPCV: step sequencer for control voltage. One value per step (`puck.notes`, levels −7…+7, value = level/7; default sequence 0 3 −2 5 1 −4 2 6);
//! disabled steps (`puck.steps`) hold the last value. Own length `puck.len` (polyrhythm).
//! Controls: a Depth, b Glide (0 = steps … 1 = ramp over one step), c Range (< 0.5 bipolar −1..1, ≥ 0.5 unipolar 0..1).
//! Quantizer: `ex.quant` = scale ID (e.g. "minor", "majPent"; default off): the level is mapped to the scale's semitone positions, ±1 = ±one octave.
//! Extra value `uni` acts like c ≥ 0.5.
use super::common::*;
use crate::api::{Ctx, Modulator, Params};
use pt_core::{music, Puck};

pub const DEFAULT_SEQ: [i32; 8] = [0, 3, -2, 5, 1, -4, 2, 6];

pub struct StepCv { clk: StepClock, uni: bool }
impl StepCv {
    pub fn new(_sr: f32) -> Self { StepCv { clk: StepClock::default(), uni: false } }
    fn degree(puck: &Puck, s: usize) -> i32 {
        match &puck.notes { Some(v) if s < v.len() => v[s].unwrap_or(DEFAULT_SEQ[s % 8]), _ => DEFAULT_SEQ[s % 8] }
    }
    fn active(puck: &Puck, s: usize, n: usize) -> bool {
        match &puck.steps { Some(v) if v.len() == n => v[s], _ => true }
    }
    /// Value (−1..1, before range) at global step gs; disabled steps hold the last
    pub fn value_at(puck: &Puck, gs: i64) -> f32 {
        let n = (puck.len as usize).clamp(2, 64);
        for k in 0..n {
            let j = (gs - k as i64).rem_euclid(n as i64) as usize;
            if Self::active(puck, j, n) {
                let d = Self::degree(puck, j);
                return match ex_str_q(puck) {
                    Some(sc) => (music::degree_to_midi(d, 0, 0, sc, 0) as f32 / 12.0).clamp(-1.0, 1.0),
                    None => (d as f32 / 7.0).clamp(-1.0, 1.0),
                };
            }
        }
        0.0
    }
}
fn ex_str_q(puck: &Puck) -> Option<&str> {
    match crate::fx::util_fx::ex_str(puck, "quant") { Some(s) if !s.is_empty() && s != "off" => Some(s), _ => None }
}
impl Modulator for StepCv {
    fn next(&mut self, ctx: &Ctx, puck: &Puck, p: &Params, n: usize) -> f32 {
        let P { a, b, c } = params(p);
        self.uni = c >= 0.5 || ex_flag(puck, "uni");
        let (gs, sub) = self.clk.at(ctx);
        let cur = Self::value_at(puck, gs);
        let v = if b > 0.001 {
            let prev = Self::value_at(puck, gs - 1);
            let t = (sub / b as f64).clamp(0.0, 1.0) as f32;
            prev + (cur - prev) * t
        } else { cur };
        self.clk.advance(ctx, n);
        let v = if self.uni { (v + 1.0) * 0.5 } else { v };
        v * a
    }
    fn unipolar(&self) -> bool { self.uni }
    fn reset(&mut self) { self.clk.reset(); }
}
