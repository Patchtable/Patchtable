//! SIDECHAIN: pumping in time with the kick(s). The engine reports the level envelope of the trigger per block with `set_sidechain(env)`;
//! the ducking follows it downwards in 3 ms and releases again after "release". If `set_sidechain` is never called (no kick on the table),
//! the effect pumps on every quarter note (like the HTML version); the trigger applies only to the block in which it was reported.
//! Controls: a depth (up to −26 dB: floor = 1 − 0.95·a), b release (60 – 450 ms). Extra value `band`: 0 all (default) · 1 lows only (< 200 Hz) · 2 highs only.
use super::util_fx::*;
use crate::api::{Ctx, Effect, Params};
use pt_core::Puck;

pub struct Sidechain {
    sr: f32,
    ext: f32,
    seen: bool,
    fresh: bool,
    d: f32,
    int_env: f32,
    last_quarter: i64,
    lp: [OnePole; 2],
    depth: Smooth,
}
impl Sidechain {
    pub fn new(sr: f32) -> Self {
        let mut lp = [OnePole::new(); 2];
        for l in lp.iter_mut() { l.set_freq(200.0, sr); }
        Sidechain { sr, ext: 0.0, seen: false, fresh: false, d: 0.0, int_env: 0.0, last_quarter: i64::MIN, lp, depth: Smooth::new(0.75, 0.02, sr) }
    }
}
impl Effect for Sidechain {
    fn process(&mut self, ctx: &Ctx, puck: &Puck, p: &Params, l: &mut [f32], r: &mut [f32]) {
        let P { a, b, .. } = prm(p);
        let n = frames(l, r);
        sanitize_in(l, r);
        // The trigger applies only as long as the engine reported it in this block; otherwise quarter-note pumping
        self.seen = self.fresh;
        self.fresh = false;
        let band = ex_i(puck, "band", 0).clamp(0, 2);
        self.depth.set(a);
        let rel = lerp(0.060, 0.450, b);
        let k_att = 1.0 - (-1.0 / (0.003 * self.sr)).exp();
        let k_rel = 1.0 - (-1.0 / ((rel / 3.2) * self.sr)).exp();
        // Substitute trigger on the quarter notes as long as the engine reports no sidechain
        let quarter = ctx.step_global.div_euclid(4);
        if !self.seen && quarter != self.last_quarter { self.int_env = 1.0; }
        self.last_quarter = quarter;
        let int_k = (-1.0 / (0.04 * self.sr)).exp();
        // Envelope → impulse: from ≈ 0.2 the ducking engages, from 0.5 fully (engine: 1.0 on the hit, then τ ≈ 30 ms)
        let target_ext = ((self.ext - 0.2) / 0.3).clamp(0.0, 1.0);
        for i in 0..n {
            let depth = self.depth.tick();
            let target = if self.seen { target_ext } else { self.int_env };
            if !self.seen { self.int_env *= int_k; }
            self.d += (target - self.d) * if target > self.d { k_att } else { k_rel };
            self.d = flush(self.d);
            let g = 1.0 - depth * 0.95 * self.d.clamp(0.0, 1.0);
            let (xl, xr) = (l[i], r[i]);
            match band {
                1 => { let (lo_l, lo_r) = (self.lp[0].lp(xl), self.lp[1].lp(xr)); l[i] = (xl - lo_l) + lo_l * g; r[i] = (xr - lo_r) + lo_r * g; }
                2 => { let (lo_l, lo_r) = (self.lp[0].lp(xl), self.lp[1].lp(xr)); l[i] = lo_l + (xl - lo_l) * g; r[i] = lo_r + (xr - lo_r) * g; }
                _ => { l[i] = xl * g; r[i] = xr * g; }
            }
        }
        if guard(l, r, 64.0) { self.reset(); }
    }
    fn reset(&mut self) { self.d = 0.0; self.int_env = 0.0; self.lp[0].reset(); self.lp[1].reset(); self.last_quarter = i64::MIN; }
    fn set_sidechain(&mut self, env: f32) { self.fresh = true; self.ext = if env.is_finite() { env.clamp(0.0, 4.0) } else { 0.0 }; }
}
