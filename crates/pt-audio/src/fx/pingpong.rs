//! PINGPONG: two delays, panned left/right and cross-fed back (tempo-synced).
//! Controls: a time, b feedback (up to 82 %), c mix (wet share up to 90 %). Extra values: `damp` 0..1 (default 0.5), `width` 0..1 (default 0.85 = pan of the echoes).
//! The input is mixed to mono and fed in on the left: first echo left, second right, third left …
use super::util_fx::*;
use crate::api::{Ctx, Effect, Params};
use pt_core::Puck;

pub struct PingPong {
    sr: f32,
    dl: Delay,
    dr: Delay,
    time: Smooth,
    fb: Smooth,
    wet: Smooth,
    lp: OnePole,
    hp: OnePole,
    tail: f32,
    first: bool,
}
impl PingPong {
    pub fn new(sr: f32) -> Self {
        let cap = (sr * 4.0) as usize;
        let mut hp = OnePole::new(); hp.set_freq(20.0, sr);
        PingPong { sr, dl: Delay::new(cap), dr: Delay::new(cap), time: Smooth::new(sr * 0.25, 0.05, sr), fb: Smooth::new(0.4, 0.02, sr), wet: Smooth::new(0.4, 0.02, sr), lp: OnePole::new(), hp, tail: 0.0, first: true }
    }
}
impl Effect for PingPong {
    fn process(&mut self, ctx: &Ctx, puck: &Puck, p: &Params, l: &mut [f32], r: &mut [f32]) {
        let P { a, b, c } = prm(p);
        let n = frames(l, r);
        sanitize_in(l, r);
        let damp = ex_f(puck, "damp", 0.5).clamp(0.0, 1.0);
        let width = ex_f(puck, "width", 0.85).clamp(0.0, 1.0);
        let step = if ctx.step_secs.is_finite() && ctx.step_secs > 0.0 { ctx.step_secs } else { 0.125 };
        let t = (step * DELAY_DIVS[delay_div(a)] * self.sr).clamp(4.0, self.dl.capacity() as f32 - 8.0);
        let fbv = b * 0.82;
        if self.first { self.time.jump(t); self.fb.jump(fbv); self.wet.jump(c * 0.9); self.first = false; }
        self.time.set(t); self.fb.set(fbv); self.wet.set(c * 0.9);
        self.lp.set_freq(exp_map(1.0 - damp, 800.0, 12000.0), self.sr);
        // Pan (constant power): left echo at −width, right echo at +width
        let pl = (1.0 - width) * 0.5; // 0..1 (0 = fully left)
        let (l_gl, l_gr) = ((pl * PI * 0.5).cos(), (pl * PI * 0.5).sin());
        let pr = (width + 1.0) * 0.5;
        let (r_gl, r_gr) = ((pr * PI * 0.5).cos(), (pr * PI * 0.5).sin());
        self.tail = echo_tail(2.0 * t / self.sr, fbv);
        for i in 0..n {
            let tt = self.time.tick();
            let fb = self.fb.tick();
            let wet = self.wet.tick();
            let (xl, xr) = (l[i], r[i]);
            let m = 0.5 * (xl + xr);
            let yl = self.dl.read_fb(tt);
            let yr = self.dr.read_fb(tt);
            let back = soft(self.hp.hp(self.lp.lp(yr)) * fb);
            self.dl.push(flush(m + back));
            self.dr.push(flush(yl));
            l[i] = xl + wet * (yl * l_gl + yr * r_gl);
            r[i] = xr + wet * (yl * l_gr + yr * r_gr);
        }
        if guard(l, r, 64.0) { self.reset(); }
    }
    fn reset(&mut self) { self.dl.clear(); self.dr.clear(); self.lp.reset(); self.hp.reset(); self.first = true; }
    fn tail_secs(&self) -> f32 { self.tail }
}
