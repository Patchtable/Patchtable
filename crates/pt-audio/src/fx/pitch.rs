//! PITCH: pitch shifting using the granular/overlap principle (two counter-moving read positions with Hann windows,
//! sum of the windows = 1). The dry signal is delayed by half the window length so that the mix (harmonizer) stays free of comb filtering.
//! Controls: a pitch (±12 semitones, integer, center = 0), b mix, c fine (±50 cents, center = 0).
//! Extra value `grain` = window length in ms (default 50, 20 … 100; longer = cleaner on low notes, smearier on transients).
//! The `PitchShifter` is public (SHIMMER uses it).
use super::util_fx::*;
use crate::api::{Ctx, Effect, Params};
use pt_core::Puck;

pub struct PitchShifter {
    dly: Delay,
    ph: f32,
    win: f32,
}
impl PitchShifter {
    pub fn new(sr: f32, max_win_s: f32) -> Self {
        let cap = (sr * max_win_s) as usize + 64;
        PitchShifter { dly: Delay::new(cap), ph: 0.0, win: sr * 0.05 }
    }
    pub fn set_window(&mut self, samples: f32) { self.win = samples.clamp(64.0, self.dly.capacity() as f32 - 16.0); }
    pub fn window(&self) -> f32 { self.win }
    /// Latency of the converter (mean delay) in samples
    pub fn latency(&self) -> f32 { self.win * 0.5 }
    #[inline]
    pub fn process(&mut self, x: f32, ratio: f32) -> f32 {
        self.dly.push(x);
        let inc = (1.0 - ratio) / self.win;
        self.ph += inc;
        self.ph -= self.ph.floor();
        let p2 = (self.ph + 0.5).fract();
        let w1 = 0.5 - 0.5 * (self.ph * 2.0 * PI).cos();
        let w2 = 1.0 - w1;
        let d1 = self.ph * self.win + 2.0;
        let d2 = p2 * self.win + 2.0;
        w1 * self.dly.read(d1) + w2 * self.dly.read(d2)
    }
    pub fn reset(&mut self) { self.dly.clear(); self.ph = 0.0; }
}

pub struct Pitch {
    sr: f32,
    sh: [PitchShifter; 2],
    dry: [Delay; 2],
    ratio: Smooth,
    mix: Smooth,
    hold: f32,
}
impl Pitch {
    pub fn new(sr: f32) -> Self {
        Pitch { sr, sh: [PitchShifter::new(sr, 0.11), PitchShifter::new(sr, 0.11)], dry: [Delay::new((sr * 0.06) as usize), Delay::new((sr * 0.06) as usize)],
            ratio: Smooth::new(1.0, 0.02, sr), mix: Smooth::new(0.5, 0.02, sr), hold: 0.0 }
    }
}
impl Effect for Pitch {
    fn process(&mut self, _ctx: &Ctx, puck: &Puck, p: &Params, l: &mut [f32], r: &mut [f32]) {
        let P { a, b, c } = prm(p);
        let n = frames(l, r);
        sanitize_in(l, r);
        let semi = ((a - 0.5) * 24.0).round();
        let cents = ((c - 0.5) * 100.0).round();
        let active = semi != 0.0 || cents != 0.0;
        let ratio = 2f32.powf((semi + cents / 100.0) / 12.0);
        let win = ex_f(puck, "grain", 50.0).clamp(20.0, 100.0) * 0.001 * self.sr;
        for ch in 0..2 { self.sh[ch].set_window(win); }
        let lat = self.sh[0].latency().round();
        self.ratio.set(ratio);
        self.mix.set(if active { b } else { 0.0 });
        self.hold = win / self.sr;
        for i in 0..n {
            let rt = self.ratio.tick();
            let m = self.mix.tick();
            let (xl, xr) = (l[i], r[i]);
            self.dry[0].push(xl); self.dry[1].push(xr);
            let (dl, dr) = (self.dry[0].tap(lat as usize), self.dry[1].tap(lat as usize));
            let (wl, wr) = (self.sh[0].process(xl, rt), self.sh[1].process(xr, rt));
            l[i] = dl * (1.0 - m) + wl * m;
            r[i] = dr * (1.0 - m) + wr * m;
        }
        if guard(l, r, 64.0) { self.reset(); }
    }
    fn reset(&mut self) { for ch in 0..2 { self.sh[ch].reset(); self.dry[ch].clear(); } }
    fn tail_secs(&self) -> f32 { self.hold }
}
