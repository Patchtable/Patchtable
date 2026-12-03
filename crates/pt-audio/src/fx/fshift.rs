//! FSHIFT: frequency shifter (single-sideband modulation) with Hilbert pair (Niemitalo all-pass chains, image rejection ≈ 45 dB between 80 Hz and 10 kHz).
//! Controls: a shift (center = off, exponential 10 … 1000 Hz towards the edges, negative at the bottom), b mix, c feedback (0–70 %, barberpole effect).
//! Extra value `spread` 0..1: the right channel is shifted in the opposite direction (stereo spread, 0 = both the same).
use super::util_fx::*;
use crate::api::{Ctx, Effect, Params};
use pt_core::Puck;

/// Shift in Hz from control a (dead zone around the center)
pub fn shift_hz(a: f32) -> f32 {
    let x = (a - 0.5) * 2.0;
    if x.abs() < 0.03 { 0.0 } else { x.signum() * 10.0 * 100f32.powf(x.abs()) }
}

pub struct FShift {
    sr: f32,
    hil: [Hilbert; 2],
    ph: [Phase; 2],
    hz: Smooth,
    spread: Smooth,
    mix: Smooth,
    fb: Smooth,
    fbd: [Delay; 2],
    dc: [DcBlock; 2],
    tail: f32,
}
impl FShift {
    pub fn new(sr: f32) -> Self {
        FShift { sr, hil: [Hilbert::new(), Hilbert::new()], ph: [Phase::default(); 2], hz: Smooth::new(0.0, 0.03, sr), spread: Smooth::new(0.0, 0.05, sr),
            mix: Smooth::new(0.6, 0.03, sr), fb: Smooth::new(0.0, 0.03, sr), fbd: [Delay::new(2048), Delay::new(2048)], dc: [DcBlock::new(sr, 10.0), DcBlock::new(sr, 10.0)], tail: 0.0 }
    }
}
impl Effect for FShift {
    fn process(&mut self, _ctx: &Ctx, puck: &Puck, p: &Params, l: &mut [f32], r: &mut [f32]) {
        let P { a, b, c } = prm(p);
        let n = frames(l, r);
        sanitize_in(l, r);
        self.hz.set(shift_hz(a));
        self.spread.set(ex_f(puck, "spread", 0.0).clamp(0.0, 1.0));
        self.mix.set(b);
        self.fb.set(c * 0.7);
        self.tail = if c > 0.02 { echo_tail(0.013, c * 0.7).min(2.0) } else { 0.02 };
        let dly = (0.012 * self.sr).round();
        for i in 0..n {
            let hz = self.hz.tick();
            let sp = self.spread.tick();
            let m = self.mix.tick();
            let fb = self.fb.tick();
            let hzs = [hz, hz * (1.0 - 2.0 * sp)];
            let x = [l[i], r[i]];
            let mut y = [0.0f32; 2];
            for ch in 0..2 {
                let back = soft(tanh_s(self.fbd[ch].tap(dly as usize - 1) * 1.0)) * fb;
                let inp = x[ch] + back;
                let (hi, hq) = self.hil[ch].process(inp);
                let ph = self.ph[ch].advance(hzs[ch] as f64 / self.sr as f64);
                let (s, co) = ((ph * TAU).sin() as f32, (ph * TAU).cos() as f32);
                let w = self.dc[ch].process(hi * co + hq * s);
                self.fbd[ch].push(flush(w));
                y[ch] = x[ch] * (1.0 - m) + w * m;
            }
            l[i] = y[0]; r[i] = y[1];
        }
        if guard(l, r, 64.0) { self.reset(); }
    }
    fn reset(&mut self) { for ch in 0..2 { self.hil[ch].reset(); self.fbd[ch].clear(); self.dc[ch].reset(); } }
    fn tail_secs(&self) -> f32 { self.tail }
}
