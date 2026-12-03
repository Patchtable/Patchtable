//! LPG: low-pass gate with vactrol model. A fast level follower at the input drives volume and/or low-pass through two cascaded smoothing stages
//! (LED → photoresistor, slow tail). The signal is delayed by 3 ms so that the control leads the attack.
//! Controls: a sensitivity (×1 … ×16), b decay (30 ms – 1.2 s), c character: volume only · both · filter only.
//! Extra value `open` (octaves of filter opening, default 4).
use super::util_fx::*;
use crate::api::{Ctx, Effect, Params};
use pt_core::Puck;

pub const LPG_MODES: [&str; 3] = ["nur Lautstärke", "beides", "nur Filter"];

pub struct Lpg {
    sr: f32,
    pre: [Delay; 2],
    v1: f32,
    v2: f32,
    svf: [Svf; 2],
    rel: f32,
}
impl Lpg {
    pub fn new(sr: f32) -> Self {
        Lpg { sr, pre: [Delay::new(512), Delay::new(512)], v1: 0.0, v2: 0.0, svf: [Svf::default(); 2], rel: 0.1 }
    }
}
impl Effect for Lpg {
    fn process(&mut self, _ctx: &Ctx, puck: &Puck, p: &Params, l: &mut [f32], r: &mut [f32]) {
        let P { a, b, c } = prm(p);
        let n = frames(l, r);
        sanitize_in(l, r);
        let mode = pick(3, c);
        let sens = exp_map(a, 1.0, 16.0);
        let rel = exp_map(b, 0.03, 1.2);
        self.rel = rel;
        let open = ex_f(puck, "open", 4.0).clamp(0.0, 7.0);
        let lead = (0.003 * self.sr).round();
        // Vactrol: two smoothing stages with fast rise and fall according to "decay" (first stage shorter, second longer → "plonk")
        let att1 = (-1.0 / (0.0008 * self.sr)).exp();
        let rel1 = (-1.0 / (rel * 0.35 * self.sr)).exp();
        let att2 = (-1.0 / (0.0020 * self.sr)).exp();
        let rel2 = (-1.0 / (rel * 0.65 * self.sr)).exp();
        for i in 0..n {
            let (xl, xr) = (l[i], r[i]);
            self.pre[0].push(xl); self.pre[1].push(xr);
            // Peak follower (instantaneous) on the undelayed input
            let lvl = (xl.abs().max(xr.abs()) * sens).min(1.0);
            let k1 = if lvl > self.v1 { att1 } else { rel1 };
            self.v1 = flush(lvl + (self.v1 - lvl) * k1);
            let k2 = if self.v1 > self.v2 { att2 } else { rel2 };
            self.v2 = flush(self.v1 + (self.v2 - self.v1) * k2);
            let ctl = self.v2.clamp(0.0, 1.0);
            let gain = match mode { 2 => 1.0, 1 => ctl.powf(1.5), _ => ctl * ctl };
            let (dl, dr) = (self.pre[0].tap(lead as usize), self.pre[1].tap(lead as usize));
            let (yl, yr) = if mode == 0 { (dl, dr) } else {
                let fc = (220.0 * 2f32.powf(ctl * open)).min(self.sr * 0.45);
                self.svf[0].set(fc, 0.8, self.sr); self.svf[1].set(fc, 0.8, self.sr);
                (self.svf[0].process(dl).lp, self.svf[1].process(dr).lp)
            };
            l[i] = yl * gain; r[i] = yr * gain;
        }
        if guard(l, r, 64.0) { self.reset(); }
    }
    fn reset(&mut self) { self.v1 = 0.0; self.v2 = 0.0; for ch in 0..2 { self.pre[ch].clear(); self.svf[ch].reset(); } }
    fn tail_secs(&self) -> f32 { (self.rel * 4.0 + 0.05).min(6.0) }
}
