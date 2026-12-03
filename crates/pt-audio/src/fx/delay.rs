//! DELAY: tempo-synced echo (`DELAY_DIVS`), feedback through a low-pass and DC blocker, soft limiting.
//! Controls: a time (1/16 … 1/2), b feedback (up to 85 %). Extra values in `puck.ex`:
//! `mode` 0 stereo (one line per channel, default) · 1 cross feedback (ping-pong with stereo input) · 2 wide (right 1.5× as long),
//! More modes: 3 tape echo (wow and flutter on the time, saturation, darker with each repeat) · 4 dub (low- and high-pass in the feedback,
//! repeats get thin and dark) · 5 ducked (echo gets quieter while the input signal plays, and swells afterwards) · 6 dotted (left ¾, right 1× the time).
//! `damp` 0..1 (default 0.45 ≈ 3.5 kHz; higher = darker), `mix` 0..1 (default 0.6 wet share).
use super::util_fx::*;
use crate::api::{Ctx, Effect, Params};
use pt_core::Puck;

pub struct DelayFx {
    sr: f32,
    line: [Delay; 2],
    time: [Smooth; 2],
    fb: Smooth,
    wet: Smooth,
    lp: [OnePole; 2],
    hp: [OnePole; 2],
    tail: f32,
    first: bool,
    wow: Phase,
    flut: Phase,
    duck: Follower,
    lp2: [OnePole; 2],
    hp2: [OnePole; 2],
}
/// Names of modes 0…6 (0–2 as before, 3–6 new)
pub const DELAY_MODES: [&str; 7] = ["Stereo", "Kreuz", "Breit", "Tape-Echo", "Dub", "Ducked", "Punktiert"];
impl DelayFx {
    pub fn new(sr: f32) -> Self {
        let cap = (sr * 4.0) as usize;
        let mut hp = [OnePole::new(); 2];
        for h in hp.iter_mut() { h.set_freq(20.0, sr); }
        DelayFx { sr, line: [Delay::new(cap), Delay::new(cap)], time: [Smooth::new(sr * 0.25, 0.05, sr), Smooth::new(sr * 0.25, 0.05, sr)],
            fb: Smooth::new(0.4, 0.02, sr), wet: Smooth::new(0.6, 0.02, sr), lp: [OnePole::new(); 2], hp, tail: 0.0, first: true,
            wow: Phase::default(), flut: Phase::default(), duck: Follower::new(sr, 0.005, 0.25), lp2: [OnePole::new(); 2], hp2: [OnePole::new(); 2] }
    }
}
impl Effect for DelayFx {
    fn process(&mut self, ctx: &Ctx, puck: &Puck, p: &Params, l: &mut [f32], r: &mut [f32]) {
        let P { a, b, .. } = prm(p);
        let n = frames(l, r);
        sanitize_in(l, r);
        let mode = ex_i(puck, "mode", 0).clamp(0, 6);
        let damp = ex_f(puck, "damp", 0.45).clamp(0.0, 1.0);
        let mix = ex_f(puck, "mix", 0.6).clamp(0.0, 1.0);
        let step = if ctx.step_secs.is_finite() && ctx.step_secs > 0.0 { ctx.step_secs } else { 0.125 };
        let t = (step * DELAY_DIVS[delay_div(a)] * self.sr).clamp(4.0, self.line[0].capacity() as f32 - 8.0);
        let cap_t = self.line[0].capacity() as f32 - 12.0;
        let tr = if mode == 2 { (t * 1.5).min(cap_t) } else { t };
        let (t, tr) = if mode == 6 { (t * 0.75, t) } else { (t, tr) };
        let fbv = b * 0.85;
        if self.first { self.time[0].jump(t); self.time[1].jump(tr); self.fb.jump(fbv); self.wet.jump(mix); self.first = false; }
        self.time[0].set(t); self.time[1].set(tr); self.fb.set(fbv); self.wet.set(mix);
        let fc = exp_map(1.0 - damp, 800.0, 12000.0);
        let fc = match mode { 3 => fc.min(5500.0), 4 => fc.min(2200.0), _ => fc };
        for ch in 0..2 { self.lp[ch].set_freq(fc, self.sr); self.lp2[ch].set_freq(1800.0, self.sr); self.hp2[ch].set_freq(180.0, self.sr); }
        let (wow_inc, flut_inc) = (0.55 / self.sr as f64, 5.3 / self.sr as f64);
        self.tail = echo_tail(tr.max(t) / self.sr, fbv);
        for i in 0..n {
            let (mut tl, mut tr_) = (self.time[0].tick(), self.time[1].tick());
            if mode == 3 {
                let m = 1.0 + 0.0035 * sin_ph(self.wow.advance(wow_inc)) + 0.0012 * sin_ph(self.flut.advance(flut_inc));
                tl = (tl * m).min(cap_t); tr_ = (tr_ * m).min(cap_t);
            }
            let fb = self.fb.tick();
            let mut wet = self.wet.tick();
            let (xl, xr) = (l[i], r[i]);
            if mode == 5 { let e = self.duck.process(xl.abs().max(xr.abs())); wet *= 1.0 - 0.85 * (e * 4.0).min(1.0); }
            let yl = self.line[0].read_fb(tl);
            let yr = self.line[1].read_fb(tr_);
            // Feedback: low-pass → DC blocker → soft limiting
            let (mut fl, mut fr) = (self.hp[0].hp(self.lp[0].lp(yl)), self.hp[1].hp(self.lp[1].lp(yr)));
            if mode == 4 { fl = self.hp2[0].hp(self.lp2[0].lp(fl)); fr = self.hp2[1].hp(self.lp2[1].lp(fr)); }
            let (fl, fr) = if mode == 3 { (soft(fl * fb * 1.35), soft(fr * fb * 1.35)) } else { (soft(fl * fb), soft(fr * fb)) };
            if mode == 1 {
                self.line[0].push(flush(xl + fr));
                self.line[1].push(flush(xr + fl));
            } else {
                self.line[0].push(flush(xl + fl));
                self.line[1].push(flush(xr + fr));
            }
            l[i] = xl + yl * wet;
            r[i] = xr + yr * wet;
        }
        if guard(l, r, 64.0) { self.reset(); }
    }
    fn reset(&mut self) {
        for ch in 0..2 { self.line[ch].clear(); self.lp[ch].reset(); self.hp[ch].reset(); self.lp2[ch].reset(); self.hp2[ch].reset(); }
        self.duck.env = 0.0;
        self.first = true;
    }
    fn tail_secs(&self) -> f32 { self.tail }
}
