//! AUTOFILTER (auto-wah): resonant filter moved by an LFO and an envelope follower.
//! Controls: a rate (0.1 – 12 Hz exponential), b depth (up to ±3000 cents = ±2.5 octaves), c base frequency (150 Hz – 3.5 kHz).
//! Extra values: `env` 0..1 (share of the envelope follower in the movement, default 0.4; 0 = pure LFO), `sens` follower sensitivity (default 4),
//! `type` 0 low-pass (default) · 1 band-pass · 2 high-pass · 3 notch · 4 peak (3 and 4 new), `q` (default 3), `stereo` LFO offset of the right channel in cycles (default 0.1).
use super::util_fx::*;
use crate::api::{Ctx, Effect, Params};
use pt_core::Puck;

pub struct AutoFilter {
    sr: f32,
    svf: [Svf; 2],
    lfo: Phase,
    rate: Smooth,
    depth: Smooth,
    base: Smooth,
    fol: Follower,
    ctr: u32,
    fc: [f32; 2],
    env: f32,
}
impl AutoFilter {
    pub fn new(sr: f32) -> Self {
        AutoFilter { sr, svf: [Svf::default(); 2], lfo: Phase::default(), rate: Smooth::new(1.0, 0.03, sr), depth: Smooth::new(1000.0, 0.03, sr), base: Smooth::new(700.0, 0.03, sr),
            fol: Follower::new(sr, 0.005, 0.08), ctr: 0, fc: [700.0; 2], env: 0.0 }
    }
}
impl Effect for AutoFilter {
    fn process(&mut self, _ctx: &Ctx, puck: &Puck, p: &Params, l: &mut [f32], r: &mut [f32]) {
        let P { a, b, c } = prm(p);
        let n = frames(l, r);
        sanitize_in(l, r);
        let env_amt = ex_f(puck, "env", 0.4).clamp(0.0, 1.0);
        let sens = ex_f(puck, "sens", 4.0).clamp(0.5, 32.0);
        let ty = ex_i(puck, "type", 0).clamp(0, 4);
        let q = ex_f(puck, "q", 3.0).clamp(0.5, 20.0);
        let stereo = ex_f(puck, "stereo", 0.1).clamp(0.0, 1.0) as f64;
        self.rate.set(exp_map(a, 0.1, 12.0)); self.depth.set(b * 3000.0); self.base.set(exp_map(c, 150.0, 3500.0));
        for i in 0..n {
            let rate = self.rate.tick();
            let depth = self.depth.tick();
            let base = self.base.tick();
            let ph = self.lfo.advance(rate as f64 / self.sr as f64);
            let e = self.fol.process(l[i].abs().max(r[i].abs()));
            self.env = (e * sens).min(1.0);
            if self.ctr.is_multiple_of(4) {
                for ch in 0..2 {
                    let lf = (((ph + if ch == 1 { stereo } else { 0.0 }) * TAU).sin()) as f32;
                    let cents = depth * ((1.0 - env_amt) * lf + env_amt * (2.0 * self.env - 1.0));
                    self.fc[ch] = (base * 2f32.powf(cents / 1200.0)).clamp(40.0, self.sr * 0.45);
                    self.svf[ch].set(self.fc[ch], q, self.sr);
                }
            }
            self.ctr = self.ctr.wrapping_add(1);
            let (sl, sr_) = (self.svf[0].process(l[i]), self.svf[1].process(r[i]));
            let (yl, yr) = match ty { 1 => (sl.bp / q * 1.5, sr_.bp / q * 1.5), 2 => (sl.hp, sr_.hp), 3 => (sl.lp + sl.hp, sr_.lp + sr_.hp), 4 => ((sl.lp - sl.hp) * 0.5, (sr_.lp - sr_.hp) * 0.5), _ => (sl.lp, sr_.lp) };
            l[i] = soft(yl); r[i] = soft(yr);
        }
        if guard(l, r, 64.0) { self.reset(); }
    }
    fn reset(&mut self) { self.svf[0].reset(); self.svf[1].reset(); self.fol.env = 0.0; }
    fn tail_secs(&self) -> f32 { 0.3 }
}
