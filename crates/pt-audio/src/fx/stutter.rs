//! STUTTER: bar-synced beat repeat. The input constantly runs into a ring buffer; when the pattern triggers (the puck's step ring, otherwise automatically
//! from "frequency": Euclid with 0–4 hits per bar, first at the end of the bar), the last slice is frozen and repeated.
//! Controls: a slice (1/4 · 1/8 · 1/16 · 1/32 = 4 · 2 · 1 · 0.5 steps), b frequency (0–4 per bar), c duration (1 · 2 · 3 · 4 · 6 · 8 steps).
//! Extra values: `rev` 0/1 (reverse), `decay` 0..1 (each repeat quieter, default 0).
//! The trigger is detected at the start of the block (`ctx.step_global` changes): the engine should start blocks on 16th-note boundaries.
use super::util_fx::*;
use crate::api::{Ctx, Effect, Params};
use pt_core::Puck;

pub const SLICES: [f32; 4] = [4.0, 2.0, 1.0, 0.5];
pub const STUT_LEN: [f32; 6] = [1.0, 2.0, 3.0, 4.0, 6.0, 8.0];

pub struct Stutter {
    sr: f32,
    rec: [Delay; 2],
    frozen: [Vec<f32>; 2],
    len: usize,
    pos: usize,
    pass: u32,
    remaining: i64,
    active: bool,
    wetg: Smooth,
    last_step: i64,
    cap: usize,
}
impl Stutter {
    pub fn new(sr: f32) -> Self {
        let cap = (sr * 2.0) as usize;
        Stutter { sr, rec: [Delay::new(cap + 16), Delay::new(cap + 16)], frozen: [vec![0.0; cap], vec![0.0; cap]], len: 1, pos: 0, pass: 0, remaining: 0, active: false,
            wetg: Smooth::new(0.0, 0.0007, sr), last_step: i64::MIN, cap }
    }
    fn hit(puck: &Puck, b: f32, step: i64) -> bool {
        let n = (puck.len as usize).max(2);
        let s = step.rem_euclid(n as i64) as usize;
        if let Some(st) = &puck.steps { if st.len() == n { return st[s]; } }
        // Euclid(k, 4, rotation 3) without memory allocation: hit j lies on step (j · n) / 4
        let k = (b * 4.0).round() as usize;
        (0..4usize).any(|j| { let pos = (j + 1) % 4; (pos * k) % 4 < k && (j * n) / 4 == s })
    }
}
impl Effect for Stutter {
    fn process(&mut self, ctx: &Ctx, puck: &Puck, p: &Params, l: &mut [f32], r: &mut [f32]) {
        let P { a, b, c } = prm(p);
        let n = frames(l, r);
        sanitize_in(l, r);
        let step = if ctx.step_secs.is_finite() && ctx.step_secs > 0.0 { ctx.step_secs } else { 0.125 };
        let step_samples = step * self.sr;
        let slice_steps = SLICES[pick(4, a)];
        let len_steps = STUT_LEN[pick(6, c)];
        let rev = ex_f(puck, "rev", 0.0) >= 0.5;
        let decay = ex_f(puck, "decay", 0.0).clamp(0.0, 1.0);
        let xf = (0.0015 * self.sr) as usize;
        if ctx.step_global != self.last_step {
            self.last_step = ctx.step_global;
            if !self.active && Self::hit(puck, b, ctx.step_global) {
                let len = ((slice_steps * step_samples).round() as usize).clamp(64, self.cap - 1);
                for ch in 0..2 { for k in 0..len { self.frozen[ch][len - 1 - k] = self.rec[ch].tap(k); } }
                self.len = len; self.pos = 0; self.pass = 0;
                self.remaining = (slice_steps.max(len_steps) * step_samples).round() as i64;
                self.active = true;
            }
        }
        let g_decay = 1.0 - decay * 0.3;
        for i in 0..n {
            let (xl, xr) = (l[i], r[i]);
            self.rec[0].push(xl); self.rec[1].push(xr);
            if self.active && self.remaining <= 0 { self.active = false; }
            self.wetg.set(if self.active { 1.0 } else { 0.0 });
            let w = self.wetg.tick();
            if w <= 1e-5 && !self.active { continue; }
            let (mut yl, mut yr) = (0.0, 0.0);
            if self.active || w > 1e-5 {
                let idx = if rev { self.len - 1 - self.pos } else { self.pos };
                let win = ((self.pos as f32) / xf as f32).min(((self.len - self.pos) as f32) / xf as f32).min(1.0);
                let g = win * g_decay.powi(self.pass as i32);
                yl = self.frozen[0][idx] * g; yr = self.frozen[1][idx] * g;
                self.pos += 1;
                if self.pos >= self.len { self.pos = 0; self.pass += 1; }
            }
            self.remaining -= 1;
            l[i] = xl * (1.0 - w) + yl * w;
            r[i] = xr * (1.0 - w) + yr * w;
        }
        if guard(l, r, 64.0) { self.reset(); }
    }
    fn reset(&mut self) { for ch in 0..2 { self.rec[ch].clear(); } self.active = false; self.remaining = 0; self.wetg.jump(0.0); self.last_step = i64::MIN; }
    fn tail_secs(&self) -> f32 { if self.active { self.remaining.max(0) as f32 / self.sr + 0.01 } else { 0.01 } }
}
