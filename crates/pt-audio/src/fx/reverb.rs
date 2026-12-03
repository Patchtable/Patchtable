//! REVERB: high-quality plate reverb after Dattorro (Griesinger topology, modulated tank all-passes, pre-delay, damping).
//! Controls: a amount (dry 1 − 0.4a, wet 1.1a), b damping (low-pass in the feedback 14 kHz → 1.5 kHz).
//! Extra values in `puck.ex`: `room` 0 hall (default) · 1 room · 2 plate · 3 cathedral · 4 studio · 5 ambient · 6 dark hall · 7 tunnel (4–7 new: same tank, different size/decay/pre-delay/bandwidth), `decay` 0..1 (default 0.35 ≈ 3 s),
//! `predelay` in seconds (default per room), `mod` 0..1 (default 0.5, modulation depth).
//! The tank is public as `Dattorro` so that SHIMMER can use it as well.
use super::util_fx::*;
use crate::api::{Ctx, Effect, Params};
use pt_core::Puck;

const R0: f32 = 29761.0;
const MAX_SIZE: f32 = 1.75;
// Lengths at 29761 Hz
const IN_AP: [(usize, f32); 4] = [(142, 0.75), (107, 0.75), (379, 0.625), (277, 0.625)];
const L_AP1: usize = 672; const L_D1: usize = 4453; const L_AP2: usize = 1800; const L_D2: usize = 3720;
const R_AP1: usize = 908; const R_D1: usize = 4217; const R_AP2: usize = 2656; const R_D2: usize = 3163;

/// Rooms: (size, decay offset, pre-delay s, input bandwidth)
pub const ROOMS: [(f32, f32, f32, f32); 8] = [(1.0, 0.0, 0.012, 0.90), (0.45, -0.05, 0.004, 0.95), (0.75, 0.05, 0.0, 0.985), (1.6, 0.12, 0.030, 0.85),
    (0.28, -0.10, 0.002, 0.97), (1.3, 0.08, 0.045, 0.80), (1.1, 0.04, 0.020, 0.62), (1.75, 0.15, 0.060, 0.75)];
pub const ROOM_NAMES: [&str; 8] = ["Hall", "Raum", "Platte", "Kathedrale", "Studio", "Ambient", "Dunkler Saal", "Tunnel"];

pub struct Dattorro {
    sr: f32,
    k: f32,
    pre: Delay,
    pre_len: f32,
    bw: OnePole,
    in_ap: [AllpassDelay; 4],
    l_ap1: AllpassDelay, l_d1: Delay, l_lp: OnePole, l_ap2: AllpassDelay, l_d2: Delay,
    r_ap1: AllpassDelay, r_d1: Delay, r_lp: OnePole, r_ap2: AllpassDelay, r_d2: Delay,
    size: Smooth,
    pub decay: f32,
    diff2: f32,
    mod_depth: f32,
    lfo: Phase,
    lfo_inc: f64,
    dc: [DcBlock; 2],
    /// Sound quality (dsp::quality): 2 cubic everywhere · 1 linear output taps + modulation on a grid · 0 additionally linear tank lines
    q: u8,
    lfo_n: u32,
    lfo_cur: (f32, f32),
    lfo_step: (f32, f32),
}
impl Dattorro {
    pub fn new(sr: f32) -> Self {
        let k = sr / R0 * MAX_SIZE;
        let m = |n: usize| (n as f32 * k).ceil() as usize + 48;
        let ap = |n: usize, g: f32| AllpassDelay::new(m(n), n as f32, g);
        Dattorro {
            sr, k: sr / R0, pre: Delay::new((sr * 0.25) as usize), pre_len: 0.0, bw: OnePole::new(),
            in_ap: [ap(IN_AP[0].0, IN_AP[0].1), ap(IN_AP[1].0, IN_AP[1].1), ap(IN_AP[2].0, IN_AP[2].1), ap(IN_AP[3].0, IN_AP[3].1)],
            l_ap1: ap(L_AP1, -0.7), l_d1: Delay::new(m(L_D1)), l_lp: OnePole::new(), l_ap2: ap(L_AP2, 0.5), l_d2: Delay::new(m(L_D2)),
            r_ap1: ap(R_AP1, -0.7), r_d1: Delay::new(m(R_D1)), r_lp: OnePole::new(), r_ap2: ap(R_AP2, 0.5), r_d2: Delay::new(m(R_D2)),
            size: Smooth::new(1.0, 0.25, sr), decay: 0.5, diff2: 0.5, mod_depth: 0.5, lfo: Phase::default(), lfo_inc: 0.8 / sr as f64,
            dc: [DcBlock::new(sr, 8.0), DcBlock::new(sr, 8.0)],
            q: 2, lfo_n: 0, lfo_cur: (0.0, 1.0), lfo_step: (0.0, 0.0),
        }
    }
    /// size: size factor of the lines, decay: feedback 0..<1, damp_hz: low-pass in the tank, predelay in s, bw: input bandwidth 0..1, modd: 0..1
    pub fn set(&mut self, size: f32, decay: f32, damp_hz: f32, predelay: f32, bw: f32, modd: f32, first: bool) {
        let size = size.clamp(0.2, MAX_SIZE);
        if first { self.size.jump(size); } else { self.size.set(size); }
        self.decay = decay.clamp(0.0, 0.97);
        self.diff2 = (self.decay + 0.15).clamp(0.25, 0.5);
        self.l_ap2.g = self.diff2; self.r_ap2.g = self.diff2;
        self.l_lp.set_freq(damp_hz, self.sr); self.r_lp.set_freq(damp_hz, self.sr);
        self.pre_len = (predelay * self.sr).clamp(0.0, self.pre.capacity() as f32 - 8.0);
        self.bw.set_coef(bw);
        self.mod_depth = modd.clamp(0.0, 1.0);
        self.q = crate::dsp::quality();
    }
    /// Time to −60 dB (approximation, without damping)
    pub fn rt60(&self) -> f32 {
        let loop_s = (L_AP1 + L_D1 + L_AP2 + L_D2 + R_AP1 + R_D1 + R_AP2 + R_D2) as f32 / R0 * self.size.t;
        let d = self.decay.clamp(0.02, 0.97);
        loop_s * 3.45 / (-d.ln()) + self.pre_len / self.sr
    }
    /// One sample (mono) in, stereo out (without dry/wet level)
    #[inline]
    pub fn tick(&mut self, x: f32) -> (f32, f32) {
        let s = self.size.tick();
        let kk = self.k * s;
        self.pre.push(x);
        let hq = self.q >= 2;
        let tq = self.q >= 1; // Tank lines cubic (High, Balanced)
        let mut v = if self.pre_len < 1.0 { x } else { self.pre.read_q(self.pre_len, tq) };
        v = self.bw.lp(v);
        for (i, ap) in self.in_ap.iter_mut().enumerate() {
            v = if tq { ap.process(v, IN_AP[i].0 as f32 * self.k) } else { ap.process_lin(v, IN_AP[i].0 as f32 * self.k) };
        }
        // Modulation: High computes sine/cosine per sample, the other levels every 16 samples with linear interpolation in between
        let (ml, mr) = if hq {
            let ph = self.lfo.advance(self.lfo_inc);
            let ex = (2.0 + 14.0 * self.mod_depth) * self.k;
            ((ph * TAU).sin() as f32 * ex, (ph * TAU).cos() as f32 * ex)
        } else {
            if self.lfo_n == 0 {
                let ex = (2.0 + 14.0 * self.mod_depth) * self.k;
                let from = self.lfo_cur;
                let ph = self.lfo.advance(self.lfo_inc * 16.0);
                let to = ((ph * TAU).sin() as f32 * ex, (ph * TAU).cos() as f32 * ex);
                self.lfo_step = ((to.0 - from.0) * (1.0 / 16.0), (to.1 - from.1) * (1.0 / 16.0));
                self.lfo_n = 16;
            }
            self.lfo_n -= 1;
            self.lfo_cur = (self.lfo_cur.0 + self.lfo_step.0, self.lfo_cur.1 + self.lfo_step.1);
            self.lfo_cur
        };
        // Cross feedback from the end of the respective other tank
        let l_back = self.r_d2.read_fb_q(R_D2 as f32 * kk, tq);
        let r_back = self.l_d2.read_fb_q(L_D2 as f32 * kk, tq);
        let dec = self.decay;
        // left tank (the modulated all-pass stage stays cubic at all levels)
        let a = self.l_ap1.process(v + dec * l_back, L_AP1 as f32 * kk + ml);
        self.l_d1.push(flush(a));
        let d1 = self.l_d1.read_q(L_D1 as f32 * kk, tq);
        let d1 = self.l_lp.lp(d1) * dec;
        let a2 = if tq { self.l_ap2.process(d1, L_AP2 as f32 * kk) } else { self.l_ap2.process_lin(d1, L_AP2 as f32 * kk) };
        self.l_d2.push(flush(a2));
        // right tank
        let b = self.r_ap1.process(v + dec * r_back, R_AP1 as f32 * kk + mr);
        self.r_d1.push(flush(b));
        let e1 = self.r_d1.read_q(R_D1 as f32 * kk, tq);
        let e1 = self.r_lp.lp(e1) * dec;
        let b2 = if tq { self.r_ap2.process(e1, R_AP2 as f32 * kk) } else { self.r_ap2.process_lin(e1, R_AP2 as f32 * kk) };
        self.r_d2.push(flush(b2));
        // Outputs (taps after Dattorro, scaled to the size); only summed → linearly interpolated from "Balanced" up
        let t = |n: f32| n * kk;
        let (yl, yr) = if hq {
            (self.r_d1.read(t(266.0)) + self.r_d1.read(t(2974.0)) - self.r_ap2.tap(t(1913.0)) + self.r_d2.read(t(1996.0))
                - self.l_d1.read(t(1990.0)) - self.l_ap2.tap(t(187.0)) - self.l_d2.read(t(1066.0)),
             self.l_d1.read(t(353.0)) + self.l_d1.read(t(3627.0)) - self.l_ap2.tap(t(1228.0)) + self.l_d2.read(t(2111.0))
                - self.r_d1.read(t(335.0)) - self.r_ap2.tap(t(121.0)) - self.r_d2.read(t(1990.0)))
        } else {
            (self.r_d1.read_lin(t(266.0)) + self.r_d1.read_lin(t(2974.0)) - self.r_ap2.tap_lin(t(1913.0)) + self.r_d2.read_lin(t(1996.0))
                - self.l_d1.read_lin(t(1990.0)) - self.l_ap2.tap_lin(t(187.0)) - self.l_d2.read_lin(t(1066.0)),
             self.l_d1.read_lin(t(353.0)) + self.l_d1.read_lin(t(3627.0)) - self.l_ap2.tap_lin(t(1228.0)) + self.l_d2.read_lin(t(2111.0))
                - self.r_d1.read_lin(t(335.0)) - self.r_ap2.tap_lin(t(121.0)) - self.r_d2.read_lin(t(1990.0)))
        };
        (self.dc[0].process(yl * 0.6), self.dc[1].process(yr * 0.6))
    }
    pub fn reset(&mut self) {
        self.pre.clear(); self.bw.reset();
        for a in self.in_ap.iter_mut() { a.clear(); }
        self.l_ap1.clear(); self.l_d1.clear(); self.l_lp.reset(); self.l_ap2.clear(); self.l_d2.clear();
        self.r_ap1.clear(); self.r_d1.clear(); self.r_lp.reset(); self.r_ap2.clear(); self.r_d2.clear();
        self.dc[0].reset(); self.dc[1].reset();
    }
}

pub fn room_index(puck: &Puck) -> usize {
    match ex_str(puck, "room") {
        Some("hall") => 0, Some("room") => 1, Some("plate") => 2, Some("cathedral") => 3,
        Some("studio") => 4, Some("ambient") => 5, Some("dark") => 6, Some("tunnel") => 7,
        _ => ex_i(puck, "room", 0).clamp(0, 7) as usize,
    }
}

pub struct Reverb {
    tank: Dattorro,
    dry: Smooth,
    wet: Smooth,
    tail: f32,
    first: bool,
}
impl Reverb {
    pub fn new(sr: f32) -> Self { Reverb { tank: Dattorro::new(sr), dry: Smooth::new(0.8, 0.02, sr), wet: Smooth::new(0.5, 0.02, sr), tail: 0.0, first: true } }
}
impl Effect for Reverb {
    fn process(&mut self, _ctx: &Ctx, puck: &Puck, p: &Params, l: &mut [f32], r: &mut [f32]) {
        let P { a, b, .. } = prm(p);
        let n = frames(l, r);
        sanitize_in(l, r);
        let room = room_index(puck);
        let (size, dd, pre0, bw) = ROOMS[room];
        let decay_t = ex_f(puck, "decay", 0.35).clamp(0.0, 1.0);
        let decay = (lerp(0.25, 0.9, decay_t) + dd).clamp(0.1, 0.95);
        let pre = ex_f(puck, "predelay", pre0).clamp(0.0, 0.2);
        let modd = ex_f(puck, "mod", 0.5);
        let damp = exp_map(1.0 - b, 1500.0, 14000.0);
        self.tank.set(size, decay, damp, pre, bw, modd, self.first);
        let (dry, wet) = (1.0 - a * 0.4, a * 1.1);
        if self.first { self.dry.jump(dry); self.wet.jump(wet); self.first = false; }
        self.dry.set(dry); self.wet.set(wet);
        self.tail = (self.tank.rt60() * 1.1 + 0.2).min(25.0);
        for i in 0..n {
            let (d, w) = (self.dry.tick(), self.wet.tick());
            let (xl, xr) = (l[i], r[i]);
            let (yl, yr) = self.tank.tick(0.5 * (xl + xr));
            l[i] = xl * d + yl * w;
            r[i] = xr * d + yr * w;
        }
        if guard(l, r, 64.0) { self.reset(); }
    }
    fn reset(&mut self) { self.tank.reset(); self.first = true; }
    fn tail_secs(&self) -> f32 { self.tail }
}
