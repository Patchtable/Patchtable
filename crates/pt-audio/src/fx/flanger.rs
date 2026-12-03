//! FLANGER: very short, sweeping delay (3.5 ms ± 2.8 ms) with feedback.
//! Controls: a rate (0.05 – 5 Hz exponential), b feedback (up to 88 %), c mix (dry 1 − 0.35c, wet 0.75c).
//! Extra values: `neg` 0/1 (negative feedback, hollower), `depth` 0..1.5 (default 1), `stereo` 0..1 (LFO offset of the right channel, default 0.25), `fwave` 0 sine (default) · 1 triangle (even sweep like on a tape machine).
use super::util_fx::*;
use crate::api::{Ctx, Effect, Params};
use pt_core::Puck;

pub struct Flanger {
    sr: f32,
    line: [Delay; 2],
    lfo: Phase,
    rate: Smooth,
    fb: Smooth,
    mix: Smooth,
    hp: [OnePole; 2],
}
impl Flanger {
    pub fn new(sr: f32) -> Self {
        let cap = (sr * 0.02) as usize;
        let mut hp = [OnePole::new(); 2];
        for h in hp.iter_mut() { h.set_freq(30.0, sr); }
        Flanger { sr, line: [Delay::new(cap), Delay::new(cap)], lfo: Phase::default(), rate: Smooth::new(0.5, 0.03, sr), fb: Smooth::new(0.4, 0.03, sr), mix: Smooth::new(0.5, 0.02, sr), hp }
    }
}
impl Effect for Flanger {
    fn process(&mut self, _ctx: &Ctx, puck: &Puck, p: &Params, l: &mut [f32], r: &mut [f32]) {
        let P { a, b, c } = prm(p);
        let n = frames(l, r);
        sanitize_in(l, r);
        let neg = ex_f(puck, "neg", 0.0) >= 0.5;
        let depth = ex_f(puck, "depth", 1.0).clamp(0.0, 1.5);
        let stereo = ex_f(puck, "stereo", 0.25).clamp(0.0, 1.0) as f64;
        let tri = ex_i(puck, "fwave", 0) >= 1;
        self.rate.set(exp_map(a, 0.05, 5.0)); self.fb.set(b * 0.88 * if neg { -1.0 } else { 1.0 }); self.mix.set(c);
        for i in 0..n {
            let rate = self.rate.tick();
            let fb = self.fb.tick();
            let m = self.mix.tick();
            let ph = self.lfo.advance(rate as f64 / self.sr as f64);
            let x = [l[i], r[i]];
            let mut y = [0.0f32; 2];
            for ch in 0..2 {
                let pc = (ph + if ch == 1 { stereo } else { 0.0 }).fract();
                let lf = if tri { tri_ph(pc) } else { (pc * TAU).sin() as f32 };
                let d = (0.0035 + lf * 0.0028 * depth) * self.sr;
                let w = self.line[ch].read_fb(d.max(2.0));
                self.line[ch].push(flush(x[ch] + soft(self.hp[ch].hp(w)) * fb));
                y[ch] = x[ch] * (1.0 - m * 0.35) + w * m * 0.75;
            }
            l[i] = y[0]; r[i] = y[1];
        }
        if guard(l, r, 64.0) { self.reset(); }
    }
    fn reset(&mut self) { for ch in 0..2 { self.line[ch].clear(); self.hp[ch].reset(); } }
    fn tail_secs(&self) -> f32 { 0.4 }
}
