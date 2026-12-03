//! TAPE: tape echo, tempo-synced. Feedback through 80 Hz high-pass, low-pass (9 → 2.5 kHz with age) and tanh saturation;
//! wow (0.5 Hz) and flutter (7 Hz) plus slow random drift, noise (tape hiss, only while signal is present), high-frequency loss already at recording.
//! Controls: a time (`DELAY_DIVS`), b feedback (up to 95 %), c age. Extra value `hiss` 0..1 (default 0.5).
use super::util_fx::*;
use crate::api::{Ctx, Effect, Params};
use pt_core::Puck;

pub struct Tape {
    sr: f32,
    line: [Delay; 2],
    time: Smooth,
    fb: Smooth,
    age: Smooth,
    lp: [Biquad; 2],
    rec_lp: [Biquad; 2],
    hp: [OnePole; 2],
    wow: Phase,
    flut: Phase,
    drift: [f32; 2],
    drift_t: [f32; 2],
    drift_n: u32,
    rng: Rng,
    nlp: OnePole,
    env: Follower,
    tail: f32,
    first: bool,
}
impl Tape {
    pub fn new(sr: f32) -> Self {
        let cap = (sr * 4.0) as usize;
        let mut hp = [OnePole::new(); 2];
        for h in hp.iter_mut() { h.set_freq(80.0, sr); }
        let mut nlp = OnePole::new(); nlp.set_freq(7000.0, sr);
        Tape { sr, line: [Delay::new(cap), Delay::new(cap)], time: Smooth::new(sr * 0.25, 0.08, sr), fb: Smooth::new(0.5, 0.03, sr), age: Smooth::new(0.4, 0.05, sr),
            lp: [Biquad::new(); 2], rec_lp: [Biquad::new(); 2], hp, wow: Phase::default(), flut: Phase { p: 0.37 }, drift: [0.0; 2], drift_t: [0.0; 2], drift_n: 0,
            rng: Rng::new(0x7a9e), nlp, env: Follower::new(sr, 0.005, 0.05), tail: 0.0, first: true }
    }
}
impl Effect for Tape {
    fn process(&mut self, ctx: &Ctx, puck: &Puck, p: &Params, l: &mut [f32], r: &mut [f32]) {
        let P { a, b, c } = prm(p);
        let n = frames(l, r);
        sanitize_in(l, r);
        let hiss = ex_f(puck, "hiss", 0.5).clamp(0.0, 1.0);
        let step = if ctx.step_secs.is_finite() && ctx.step_secs > 0.0 { ctx.step_secs } else { 0.125 };
        let t = (step * DELAY_DIVS[delay_div(a)] * self.sr).clamp(64.0, self.line[0].capacity() as f32 - 400.0);
        let fbv = b * 0.95;
        if self.first { self.time.jump(t); self.fb.jump(fbv); self.age.jump(c); self.first = false; }
        self.time.set(t); self.fb.set(fbv); self.age.set(c);
        self.tail = echo_tail(t / self.sr, fbv);
        let mut age_last = f32::NAN;
        let (wow_inc, fl_inc) = (0.5 / self.sr as f64, 7.0 / self.sr as f64);
        for i in 0..n {
            let dly = self.time.tick();
            let fb = self.fb.tick();
            let age = self.age.tick();
            if age != age_last {
                age_last = age;
                let fc = exp_map(1.0 - age, 2500.0, 9000.0);
                let fc_rec = exp_map(1.0 - age, 5000.0, 17000.0);
                for ch in 0..2 { self.lp[ch].lowpass(fc, 0.6, self.sr); self.rec_lp[ch].lowpass(fc_rec, 0.6, self.sr); }
            }
            let wph = self.wow.advance(wow_inc);
            let fph = self.flut.advance(fl_inc);
            // slow random drift (new target every ≈ 0.25 s, approached linearly)
            self.drift_n += 1;
            if self.drift_n as f32 >= self.sr * 0.25 { self.drift_n = 0; self.drift_t = [self.rng.bip(), self.rng.bip()]; }
            for ch in 0..2 { self.drift[ch] += (self.drift_t[ch] - self.drift[ch]) * (4.0 / self.sr); }
            let drive = 1.0 + age * 1.6;
            let hiss_amp = hiss * db_to_lin(-74.0 + age * 14.0);
            let xin = [l[i], r[i]];
            let mut wet = [0.0f32; 2];
            let env = self.env.process(xin[0].abs().max(xin[1].abs()));
            let gate = (env * 8.0).min(1.0);
            let noise = self.nlp.lp(self.rng.bip());
            for ch in 0..2 {
                let off = if ch == 0 { 0.0 } else { 0.13 };
                let wow = ((wph + off) * TAU).sin() as f32;
                let flut = ((fph + off * 2.0) * TAU).sin() as f32;
                let m = (wow * 0.004 + flut * 0.0015 + self.drift[ch] * 0.0006) * age * self.sr;
                let y = self.line[ch].read_fb((dly + m).max(4.0));
                wet[ch] = y;
                let loop_sig = tanh_s(self.lp[ch].process(self.hp[ch].hp(y)) * drive) / drive;
                let rec = tanh_s(self.rec_lp[ch].process(xin[ch]) * (1.0 + age * 0.6)) / (1.0 + age * 0.6);
                self.line[ch].push(flush(rec + soft(loop_sig * fb) + noise * hiss_amp * gate));
            }
            l[i] = xin[0] + wet[0] * 0.8;
            r[i] = xin[1] + wet[1] * 0.8;
        }
        if guard(l, r, 64.0) { self.reset(); }
    }
    fn reset(&mut self) { for ch in 0..2 { self.line[ch].clear(); self.lp[ch].reset(); self.rec_lp[ch].reset(); self.hp[ch].reset(); } self.drift = [0.0; 2]; self.first = true; }
    fn tail_secs(&self) -> f32 { self.tail }
}
