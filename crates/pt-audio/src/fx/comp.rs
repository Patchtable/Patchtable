//! COMP: compressor, feed-forward, level detection in the dB domain with soft knee (default 6 dB) and auto make-up.
//! Controls: a threshold (−6 … −48 dB), b ratio (1 … 20, quadratic), c makeup.
//! Makeup: with `auto` = 1 (default) the effect compensates half of the reduction of a 0 dBFS signal; c acts as a trim of ±6 dB around that value (c = 0.5 neutral).
//! With `auto` = 0, as in the HTML version, makeup = c · 12 dB. Further extra values: `attack` ms (default 8), `release` ms (default 160),
//! `knee` dB (default 6), `ext` 0/1 (level taken from the sidechain input `set_sidechain` instead of the input signal).
use super::util_fx::*;
use crate::api::{Ctx, Effect, Params};
use pt_core::Puck;

pub struct Comp {
    sr: f32,
    gr: f32,
    sc: f32,
    sc_seen: bool,
    makeup: Smooth,
    last_gr_db: f32,
}
impl Comp {
    pub fn new(sr: f32) -> Self { Comp { sr, gr: 0.0, sc: 0.0, sc_seen: false, makeup: Smooth::new(0.0, 0.03, sr), last_gr_db: 0.0 } }
    /// current gain reduction in dB (≤ 0) – for displays
    pub fn gain_reduction_db(&self) -> f32 { self.last_gr_db }
}
impl Effect for Comp {
    fn process(&mut self, _ctx: &Ctx, puck: &Puck, p: &Params, l: &mut [f32], r: &mut [f32]) {
        let P { a, b, c } = prm(p);
        let n = frames(l, r);
        sanitize_in(l, r);
        let thr = -6.0 - a * 42.0;
        let ratio = 1.0 + b * b * 19.0;
        let knee = ex_f(puck, "knee", 6.0).clamp(0.0, 24.0);
        let att = ex_f(puck, "attack", 8.0).clamp(0.1, 200.0) * 0.001;
        let rel = ex_f(puck, "release", 160.0).clamp(5.0, 2000.0) * 0.001;
        let ext = ex_f(puck, "ext", 0.0) >= 0.5 && self.sc_seen;
        self.sc_seen = false; // applies only to the block in which the engine reported the trigger
        let auto = ex_f(puck, "auto", 1.0) >= 0.5;
        let mk = if auto { -thr * (1.0 - 1.0 / ratio) * 0.5 + (c - 0.5) * 12.0 } else { c * 12.0 };
        self.makeup.set(mk);
        let ka = 1.0 - (-1.0 / (att * self.sr)).exp();
        let kr = 1.0 - (-1.0 / (rel * self.sr)).exp();
        let slope = 1.0 / ratio - 1.0;
        let sc_db = lin_to_db(self.sc);
        let mut worst = 0.0f32;
        for i in 0..n {
            let (xl, xr) = (l[i], r[i]);
            let lev = if ext { sc_db } else { lin_to_db(xl.abs().max(xr.abs())) };
            let over = lev - thr;
            let target = if 2.0 * over < -knee { 0.0 } else if 2.0 * over.abs() <= knee { slope * (over + knee * 0.5).powi(2) / (2.0 * knee.max(1e-6)) } else { slope * over };
            let k = if target < self.gr { ka } else { kr };
            self.gr += (target - self.gr) * k;
            self.gr = flush(self.gr);
            worst = worst.min(self.gr);
            let g = db_to_lin(self.gr + self.makeup.tick());
            l[i] = xl * g; r[i] = xr * g;
        }
        self.last_gr_db = worst;
        if guard(l, r, 64.0) { self.reset(); }
    }
    fn reset(&mut self) { self.gr = 0.0; }
    fn set_sidechain(&mut self, env: f32) { self.sc_seen = true; self.sc = if env.is_finite() { env.max(0.0) } else { 0.0 }; }
}
