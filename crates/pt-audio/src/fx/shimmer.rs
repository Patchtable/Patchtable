//! SHIMMER: Dattorro reverb with pitch shifting in the feedback (granular shifter, 220 Hz high-pass against boominess, soft limiting).
//! Controls: a mix (dry 1 − 0.4a, wet 1.1a), b shimmer (feedback 0 … 80 % × 0.72), c interval: +12 · +19 · +24 · −12 semitones.
//! Extra values: `decay` 0..1 (default 0.55), `ival` (integer, default 0 = interval per c): 1 +7 (fifth) · 2 +17 (octave + fifth) · 3 −5 (fourth down) · 4 −24 (two octaves down), `room` as in REVERB (default 3 = cathedral is too long, hence default 0 = hall).
use super::pitch::PitchShifter;
use super::reverb::{room_index, Dattorro, ROOMS};
use super::util_fx::*;
use crate::api::{Ctx, Effect, Params};
use pt_core::Puck;

pub const SHIMMER_INTERVALS: [i32; 4] = [12, 19, 24, -12];
/// Additional intervals (`ex.ival` 1…4)
pub const SHIMMER_EXTRA: [i32; 4] = [7, 17, -5, -24];

pub struct Shimmer {
    sr: f32,
    tank: Dattorro,
    sh: PitchShifter,
    hp: Biquad,
    fbv: f32,
    fb: Smooth,
    ratio: Smooth,
    dry: Smooth,
    wet: Smooth,
    tail: f32,
    first: bool,
}
impl Shimmer {
    pub fn new(sr: f32) -> Self {
        let mut hp = Biquad::new(); hp.highpass(220.0, 0.6, sr);
        Shimmer { sr, tank: Dattorro::new(sr), sh: PitchShifter::new(sr, 0.11), hp, fbv: 0.0, fb: Smooth::new(0.0, 0.05, sr), ratio: Smooth::new(2.0, 0.05, sr),
            dry: Smooth::new(0.8, 0.02, sr), wet: Smooth::new(0.5, 0.02, sr), tail: 0.0, first: true }
    }
}
impl Effect for Shimmer {
    fn process(&mut self, _ctx: &Ctx, puck: &Puck, p: &Params, l: &mut [f32], r: &mut [f32]) {
        let P { a, b, c } = prm(p);
        let n = frames(l, r);
        sanitize_in(l, r);
        let room = room_index(puck);
        let (size, dd, pre0, bw) = ROOMS[room];
        let decay = (lerp(0.25, 0.9, ex_f(puck, "decay", 0.55).clamp(0.0, 1.0)) + dd).clamp(0.1, 0.95);
        self.tank.set(size, decay, 7000.0, pre0, bw, 0.5, self.first);
        let iv = ex_i(puck, "ival", 0).clamp(0, 4) as usize;
        let semi = if iv > 0 { SHIMMER_EXTRA[iv - 1] } else { SHIMMER_INTERVALS[pick(4, c)] };
        let ratio = 2f32.powf(semi as f32 / 12.0);
        self.sh.set_window(self.sr * if semi > 12 { 0.035 } else { 0.045 });
        let fb = b * 0.8 * 0.72;
        let (dry, wet) = (1.0 - a * 0.4, a * 1.1);
        if self.first { self.fb.jump(fb); self.ratio.jump(ratio); self.dry.jump(dry); self.wet.jump(wet); self.first = false; }
        self.fb.set(fb); self.ratio.set(ratio); self.dry.set(dry); self.wet.set(wet);
        self.tail = (self.tank.rt60() * (1.0 + 2.0 * fb) * 1.1 + 0.5).min(25.0);
        for i in 0..n {
            let (d, w) = (self.dry.tick(), self.wet.tick());
            let g = self.fb.tick();
            let rt = self.ratio.tick();
            let (xl, xr) = (l[i], r[i]);
            let input = 0.5 * (xl + xr) + self.fbv;
            let (yl, yr) = self.tank.tick(input);
            let mono = 0.5 * (yl + yr);
            let sh = self.sh.process(self.hp.process(mono), rt);
            self.fbv = soft(flush(sh * g * 2.0)) * 0.5;
            l[i] = xl * d + yl * w;
            r[i] = xr * d + yr * w;
        }
        if guard(l, r, 64.0) || !self.fbv.is_finite() { self.reset(); }
    }
    fn reset(&mut self) { self.tank.reset(); self.sh.reset(); self.hp.reset(); self.fbv = 0.0; self.first = true; }
    fn tail_secs(&self) -> f32 { self.tail }
}
