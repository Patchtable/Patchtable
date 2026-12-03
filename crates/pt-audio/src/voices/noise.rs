//! Noise: noise hits, sweeps, risers, vinyl crackle and wind (control `c` selects the variant).
//! `b` = sound (center/corner frequency 250 Hz … 9 kHz, ×pitch of a set note), `ex.len` 0–1 = length (hits 30–550 ms,
//! sweeps/risers/wind in tempo steps). A set hold (gate) overrides the length. For shared `ex` keys see `drums.rs`.
#![allow(unused_assignments, dead_code)]
use super::util_a::*;
use crate::api::{Ctx, NoteEvent, Params, Source};
use pt_core::Puck;
use std::f32::consts::PI;

use super::legacy_variants as lv;
/// `c` selects the first `lv::NOISE` (9) variants via bands, all further ones only via `ex.var`; for those `c` is the character control
/// (0 = base sound): crash brightness, zap sweep depth, rumble distortion, steam pulsing, radio static density.
pub const NOISE_VARIANTS: usize = 14;
pub const NOISE_NAMES: [&str; NOISE_VARIANTS] = [
    "Weiß", "Bandpass (klassisch)", "Rosa", "Braun", "Sweep auf", "Sweep ab", "Riser", "Vinyl-Knistern", "Wind",
    "Crash", "Zap", "Rumble", "Dampf", "Radio-Statik",
];
/// Variants with their own envelope (noise hits); all others run over the length in steps
#[inline]
fn hit_like(v: usize) -> bool { matches!(v, 0..=3 | 9 | 11) }

pub struct NoiseHit {
    v: u8,
    sr: f32,
    nz: [Noise; 3],
    wc: f32, ws: f32, wid: f32,
    f: [Svf; 2], f2: [Svf; 2], hp: [Svf; 2],
    fc: f32, q: f32,
    // Envelope
    env: Env,
    len_n: u32, t: u32,
    // Sweeps/risers/wind
    lo: f32, hi: f32, ph_a: f32, ph_b: f32, ph_c: f32, ph_d: f32, whistle: f32,
    // Zap (slide)
    zap: f32, zk: f32, zamt: f32,
    // Crackle
    lam: f32, cl: [Svf; 2], cl2: [Svf; 2], thump: [Svf; 2], tin: [f32; 2],
    g: f32,
    // Crash (metal portion), zap (whistle), radio static (hold, dropouts), character control
    sq: [Square; 6], ch: f32, sh: [f32; 2], sh_cnt: u32, gate_left: u32, gate_on: bool, gs: f32,
    gain: f32, trim: f32,
    left: i64,
    fade: Fade,
    gl: f32, gr: f32,
}

impl NoiseHit {
    /// `ch` (0…1): character control `c` of the appended variants (from index 9), otherwise without effect
    pub fn new(tp: &mut Tp, b: f32, v: usize, len01: Option<f32>, ch: f32) -> NoiseHit {
        let sr = tp.sr;
        let ch = ch.clamp(0.0, 1.0);
        let mut fc = expmap(b, 250.0, 9000.0) * tp.tune * tp.nr * (1.0 + tp.jit(0.03));
        if tp.accent { fc *= 1.1; }
        fc *= 0.85 + 0.3 * tp.vel;
        let fc = fc.clamp(60.0, sr * 0.42);
        let jl = 1.0 + tp.jit(0.05);
        let st = tp.step_secs;
        let (len, att, t60): (f32, f32, f32) = match v {
            0..=3 => {
                let l01 = len01.unwrap_or(0.4);
                let l = lerp(0.03, 0.55, l01 * l01) * tp.dec * jl;
                (l, if v == 3 { 0.003 } else { 0.0015 }, 0.75 * l)
            }
            4 | 5 => { let l = lerp(1.0, 12.0, len01.unwrap_or(0.3)) * st * tp.dec * jl; (l, 0.0, 0.0) }
            6 => { let l = lerp(2.0, 32.0, len01.unwrap_or(0.45)) * st * tp.dec * jl; (l, 0.0, 0.0) }
            7 => { let l = lerp(1.0, 16.0, len01.unwrap_or(0.25)) * st * tp.dec * jl; (l, 0.0, 0.0) }
            9 => { let l = lerp(0.6, 3.0, len01.unwrap_or(0.4)) * tp.dec * jl; (l, 0.004, l) }
            10 => { let l = lerp(0.06, 0.6, len01.unwrap_or(0.3)) * tp.dec * jl; (l, 0.0, 0.0) }
            11 => { let l = lerp(0.3, 1.8, len01.unwrap_or(0.4)) * tp.dec * jl; (l, 0.004, l) }
            12 => { let l = lerp(2.0, 20.0, len01.unwrap_or(0.4)) * st * tp.dec * jl; (l, 0.0, 0.0) }
            13 => { let l = lerp(1.0, 12.0, len01.unwrap_or(0.3)) * st * tp.dec * jl; (l, 0.0, 0.0) }
            _ => { let l = lerp(2.0, 24.0, len01.unwrap_or(0.4)) * st * tp.dec * jl; (l, 0.0, 0.0) }
        };
        let hold = tp.hold.min(10.0);
        let len = if !hit_like(v) && hold > 0.0 { hold } else { len }.clamp(0.02, 12.0);
        let wid = tp.wid.unwrap_or(match v { 0..=2 => 0.6, 3 => 0.4, 4 | 5 => 0.8, 6 => 0.2, 7 => 0.9, 9 => 0.8, 10 => 0.7, 11 => 0.3, 13 => 0.5, _ => 0.9 });
        let (gl, gr) = pan_gains(tp.pan);
        let mk = |f: f32, q: f32| Svf::with(f, q, sr);
        let mut seed_rng = tp.rng;
        let seeds = [seed_rng.u32(), seed_rng.u32(), seed_rng.u32()];
        tp.rng = seed_rng;
        let zamt = if tp.slide && v <= 3 { 2.0 } else { 0.0 };
        // Brown noise (3) +3 dB relative to 1.0 (QA A2)
        let (g, trim) = match v { 0 => (3.8, 0.85), 1 => (3.0, 0.85), 2 => (4.3, 0.85), 3 => (1.4, 0.85), 4 | 5 => (1.2, 0.8), 6 => (0.5, 0.8), 7 => (1.0, 0.9), 9 => (1.0, 0.75), 10 => (0.45, 0.8), 11 => (1.2, 0.45), 12 => (3.2, 0.8), 13 => (1.0, 0.8), _ => (1.4, 0.8) };
        // Bandwidth grows with frequency: balance the level
        let g = match v { 3 | 7 | 9 | 10 | 11 | 13 => g, 2 | 8 | 12 => g * 0.8, 6 => g * 0.9 * (1500.0 / fc).powf(0.25), _ => g * 0.8 * (1500.0 / fc).sqrt() };
        let hold_env = if hit_like(v) { hold } else { 0.0 };
        let env = Env::new(sr, att.max(0.0005), hold_env, t60.max(0.01));
        let life = if hit_like(v) { att + hold_env + 1.6 * t60 + 0.05 } else { len + 0.06 };
        let lo = (fc * 0.1).max(70.0);
        let hi = (fc * 2.6).min(sr * 0.4);
        let q = match v { 1 => 0.9, 2 => 0.5, 4 | 5 => 3.0, 6 => 1.2, 8 => 2.5, 10 => 5.0, 12 => 0.5, 13 => 1.2, _ => 0.7 };
        let mut s = NoiseHit {
            v: v as u8, sr,
            nz: [Noise::new(seeds[0], sr), Noise::new(seeds[1], sr), Noise::new(seeds[2], sr)],
            wc: (1.0 - wid).sqrt(), ws: wid.sqrt(), wid,
            f: [mk(fc, q), mk(fc, q)], f2: [mk(fc, 3.0), mk(fc, 3.0)], hp: [mk(110.0, 0.7), mk(110.0, 0.7)],
            fc, q,
            env, len_n: (len * sr) as u32, t: 0,
            lo, hi, ph_a: tp.rng.f01(), ph_b: tp.rng.f01(), ph_c: tp.rng.f01(), ph_d: tp.rng.f01(), whistle: 0.0,
            zap: 1.0, zk: (-1.0 / (0.03 * sr)).exp(), zamt,
            lam: lerp(6.0, 70.0, b), cl: [mk(800.0, 0.7), mk(800.0, 0.7)], cl2: [mk(9000.0, 0.7), mk(9000.0, 0.7)], thump: [mk(140.0, 2.0), mk(140.0, 2.0)], tin: [0.0; 2],
            g,
            sq: [Square::new(0.0); 6], ch, sh: [0.0; 2], sh_cnt: 0, gate_left: 0, gate_on: true, gs: 1.0,
            gain: tp.gain * (1.0 + tp.jit(0.04)), trim,
            left: (life * sr) as i64,
            fade: Fade::new(),
            gl, gr,
        };
        if v == 3 { s.f = [mk(fc * 0.5, 0.7), mk(fc * 0.5, 0.7)]; }
        match v {
            9 => {
                // Crash: wide band around 6.5 kHz (ch raises it) + high-pass for the metal portion
                let cf = 6500.0 * lerp(1.0, 1.5, ch);
                s.f = [mk(cf, 0.5), mk(cf, 0.5)];
                s.f2 = [mk(3500.0, 0.7), mk(3500.0, 0.7)];
                for q in s.sq.iter_mut() { q.ph = tp.rng.f01(); }
            }
            11 => {
                // Rumble: deep brown noise, corner frequency 45…160 Hz with b
                let rf = lerp(45.0, 160.0, b.clamp(0.0, 1.0)) * tp.tune * tp.nr;
                s.f = [mk(rf, 0.9), mk(rf, 0.9)];
            }
            12 => {
                s.f = [mk((fc * 0.8).max(1500.0), 0.5), mk((fc * 0.8).max(1500.0), 0.5)];
                s.f2 = [mk(2500.0, 0.7), mk(2500.0, 0.7)];
            }
            13 => {
                s.f = [mk((fc * 0.6).clamp(400.0, 6000.0), 1.2), mk((fc * 0.6).clamp(400.0, 6000.0), 1.2)];
            }
            _ => {}
        }
        s
    }
}

/// Partials of the crash metal portion (slightly inharmonic)
const CRASH_F: [f32; 6] = [3140.0, 4650.0, 5440.0, 7710.0, 8270.0, 11300.0];

#[inline]
fn bell(x: f32, p: f32) -> f32 { (PI * x).sin().max(0.0).powf(p) }

impl Hit for NoiseHit {
    fn tick(&mut self) -> (f32, f32) {
        let sr = self.sr;
        let x = (self.t as f32 / self.len_n.max(1) as f32).min(1.0);
        let c = self.nz[0].white();
        let (cn, ln, rn) = match self.v {
            2 => (self.nz[0].pink(), self.nz[1].pink(), self.nz[2].pink()),
            3 | 11 => (self.nz[0].brown(), self.nz[1].brown(), self.nz[2].brown()),
            8 | 12 => (self.nz[0].pink(), self.nz[1].pink(), self.nz[2].pink()),
            _ => (c, self.nz[1].white(), self.nz[2].white()),
        };
        let inl = self.wc * cn + self.ws * ln;
        let inr = self.wc * cn + self.ws * rn;
        let (mut yl, mut yr);
        let amp;
        match self.v {
            0..=3 => {
                amp = self.env.tick();
                if self.zamt > 0.0 {
                    self.zap *= self.zk;
                    if self.t.is_multiple_of(8) {
                        let f = self.fc * (1.0 + self.zamt * self.zap) * if self.v == 3 { 0.5 } else { 1.0 };
                        for i in 0..2 { self.f[i].set(f, self.q, sr); }
                    }
                }
                if self.v == 0 || self.v == 3 {
                    yl = self.f[0].lp(inl);
                    yr = self.f[1].lp(inr);
                    if self.v == 0 { yl = self.hp[0].hp(yl); yr = self.hp[1].hp(yr); }
                } else {
                    yl = self.f[0].bp(inl);
                    yr = self.f[1].bp(inr);
                }
            }
            9 => {
                amp = self.env.tick();
                let mut m = 0.0;
                for i in 0..6 { m += self.sq[i].tick(CRASH_F[i], sr); }
                let m = self.f2[0].hp(m) * (1.0 / 6.0 * 2.2) * 0.45;
                yl = self.f[0].bp(inl) * 0.9 + self.f2[0].hp(inl) * 0.35 + m;
                yr = self.f[1].bp(inr) * 0.9 + self.f2[1].hp(inr) * 0.35 + m;
            }
            11 => {
                amp = self.env.tick();
                let d = 1.5 + 3.0 * self.ch;
                yl = sat(self.f[0].lp(inl) * 5.0, d);
                yr = sat(self.f[1].lp(inr) * 5.0, d);
            }
            4..=6 => {
                let xx = if self.v == 5 { 1.0 - x } else { x };
                let ratio = self.hi / self.lo;
                let (fcn, qn) = if self.v == 6 {
                    (self.lo * (ratio * 1.4).powf(x), 1.2 + 3.0 * x)
                } else {
                    (self.lo * ratio.powf(xx), self.q)
                };
                if self.t.is_multiple_of(8) {
                    let fcn = fcn.min(sr * 0.42);
                    for i in 0..2 { self.f[i].set(fcn, qn, sr); }
                    if self.v == 6 {
                        // Stereo width grows with the rise
                        let w = lerp(0.2, 1.0, x);
                        self.wc = (1.0 - w).sqrt();
                        self.ws = w.sqrt();
                    }
                    self.whistle = fcn;
                }
                yl = self.f[0].bp(inl);
                yr = self.f[1].bp(inr);
                // Air
                let air = if self.v == 6 { 0.1 + 0.25 * x } else { 0.12 };
                yl += self.hp[0].hp(inl) * air * 0.35;
                yr += self.hp[1].hp(inr) * air * 0.35;
                if self.v == 6 {
                    // Tremolo with accelerated rate and soft whistling
                    let rate = 4.0 + 20.0 * x * x;
                    self.ph_a += rate / sr;
                    if self.ph_a >= 1.0 { self.ph_a -= 1.0; }
                    let am = 1.0 - 0.35 * (0.5 + 0.5 * sinp(self.ph_a));
                    self.ph_b += self.whistle * 0.5 / sr;
                    if self.ph_b >= 1.0 { self.ph_b -= 1.0; }
                    let wh = sinp(self.ph_b) * 0.12 * x;
                    yl = yl * am + wh;
                    yr = yr * am + wh;
                }
                amp = match self.v {
                    6 => x.powf(2.2) * (((1.0 - x) / 0.02).min(1.0)),
                    _ => bell(x, 0.7),
                };
            }
            7 => {
                // Crackle: Poisson impulses, occasional larger pops with bass content, plus groove noise
                let p = self.lam / sr;
                let mut tl = 0.0;
                let mut tr_ = 0.0;
                if self.nz[0].rng.f01() < p {
                    let r = self.nz[0].rng.f01();
                    let a = (r * r * r * 0.9 + 0.05) * if self.nz[0].rng.f01() < 0.5 { 1.0 } else { -1.0 };
                    let pan = self.nz[0].rng.f01();
                    tl += a * (1.0 - pan) * 1.4;
                    tr_ += a * pan * 1.4;
                    if r > 0.97 { self.tin[0] += a * 0.8 * (1.0 - pan); self.tin[1] += a * 0.8 * pan; }
                }
                let hl = self.cl[0].hp(tl);
                let hr = self.cl[1].hp(tr_);
                let ll = self.cl2[0].lp(hl);
                let lr = self.cl2[1].lp(hr);
                let th_l = self.thump[0].lp(self.tin[0]);
                let th_r = self.thump[1].lp(self.tin[1]);
                self.tin = [0.0, 0.0];
                let sl = self.hp[0].hp(inl) * 0.035;
                let sr_ = self.hp[1].hp(inr) * 0.035;
                yl = ll * 2.0 + th_l * 3.0 + sl;
                yr = lr * 2.0 + th_r * 3.0 + sr_;
                amp = ((self.t as f32 / (0.01 * sr)).min(1.0)) * (((self.len_n.saturating_sub(self.t)) as f32 / (0.03 * sr)).min(1.0));
            }
            10 => {
                // Zap: band-pass and sine fall exponentially from high to low
                let ratio = lerp(6.0, 20.0, self.ch);
                let fz = (self.fc * ratio * (1.0 / ratio).powf(x.sqrt())).clamp(80.0, sr * 0.4);
                if self.t.is_multiple_of(8) { for i in 0..2 { self.f[i].set(fz, 5.0, sr); } }
                self.ph_b += fz / sr;
                if self.ph_b >= 1.0 { self.ph_b -= 1.0; }
                let w = sinp(self.ph_b) * 0.5;
                yl = self.f[0].bp(inl) + w;
                yr = self.f[1].bp(inr) + w;
                amp = (1.0 - x).powf(1.5) * ((self.t as f32 / (0.002 * sr)).min(1.0));
            }
            12 => {
                // Steam: soft, quietly pulsing hiss with gentle fade-in and fade-out
                self.ph_a += 6.0 / sr;
                if self.ph_a >= 1.0 { self.ph_a -= 1.0; }
                let fl = 1.0 - lerp(0.05, 0.5, self.ch) * (0.5 + 0.5 * sinp(self.ph_a));
                yl = self.f[0].bp(inl) * 0.9 + self.f2[0].hp(inl) * 0.3;
                yr = self.f[1].bp(inr) * 0.9 + self.f2[1].hp(inr) * 0.3;
                amp = fl * ((self.t as f32 / (0.04 * sr)).min(1.0)) * (((self.len_n.saturating_sub(self.t)) as f32 / (0.12 * sr)).min(1.0));
            }
            13 => {
                // Radio static: sampled noise (≈ 7 kHz) that randomly cuts out and back in; ch = density
                if self.sh_cnt == 0 {
                    self.sh = [self.nz[1].white(), self.nz[2].white()];
                    self.sh_cnt = ((sr / 7000.0).round() as u32).max(1);
                }
                self.sh_cnt -= 1;
                if self.gate_left == 0 {
                    let r = self.nz[0].rng.f01();
                    self.gate_on = r < lerp(0.45, 0.85, self.ch);
                    self.gate_left = ((0.002 + 0.028 * self.nz[0].rng.f01()) * sr) as u32 + 1;
                } else { self.gate_left -= 1; }
                self.gs += ((if self.gate_on { 1.0 } else { 0.0 }) - self.gs) * 0.03;
                yl = self.f[0].bp(self.sh[0]);
                yr = self.f[1].bp(self.sh[1]);
                amp = self.gs * ((self.t as f32 / (0.01 * sr)).min(1.0)) * (((self.len_n.saturating_sub(self.t)) as f32 / (0.03 * sr)).min(1.0));
            }
            _ => {
                // Wind: pink noise through wandering band-passes, gusts
                let (r1, r2, r3) = (0.31 / sr, 0.113 / sr, 0.57 / sr);
                self.ph_a += r1; if self.ph_a >= 1.0 { self.ph_a -= 1.0; }
                self.ph_b += r2; if self.ph_b >= 1.0 { self.ph_b -= 1.0; }
                self.ph_c += r3; if self.ph_c >= 1.0 { self.ph_c -= 1.0; }
                self.ph_d += 0.23 / sr; if self.ph_d >= 1.0 { self.ph_d -= 1.0; }
                if self.t.is_multiple_of(16) {
                    let wl = 0.5 + 0.35 * sinp(self.ph_a) + 0.15 * sinp(self.ph_b * 1.0);
                    let wr = 0.5 + 0.35 * sinp(self.ph_a + 0.31) + 0.15 * sinp(self.ph_b + 0.5);
                    let fl = self.fc * 0.3 * (2.0f32).powf(2.0 * wl);
                    let fr = self.fc * 0.3 * (2.0f32).powf(2.0 * wr);
                    self.f[0].set(fl, self.q, sr);
                    self.f[1].set(fr, self.q, sr);
                    self.f2[0].set(fl * 1.7, 3.0, sr);
                    self.f2[1].set(fr * 1.7, 3.0, sr);
                }
                yl = self.f[0].bp(inl) + 0.4 * self.f2[0].bp(inl);
                yr = self.f[1].bp(inr) + 0.4 * self.f2[1].bp(inr);
                let gust = 0.65 + 0.35 * sinp(self.ph_c + 0.2 * sinp(self.ph_d));
                amp = bell(x, 1.2).max(0.0) * gust;
            }
        }
        self.t += 1;
        let f = self.g * self.gain * self.trim * amp * self.fade.tick();
        self.left -= 1;
        (yl * f * self.gl, yr * f * self.gr)
    }
    fn alive(&self) -> bool {
        self.left > 0 && !self.fade.dead() && !(hit_like(self.v as usize) && self.env.dead()) && !(!hit_like(self.v as usize) && self.t > self.len_n)
    }
    fn choke(&mut self, secs: f32) { self.fade.start(secs, self.sr); }
}

pub struct NoiseSrc { sr: f32, pool: Pool<NoiseHit, 8>, post: Post, counter: u32 }
impl NoiseSrc {
    pub fn new(sr: f32) -> Self { NoiseSrc { sr, pool: Pool::new(), post: Post::new(sr), counter: 0 } }
}
impl Source for NoiseSrc {
    fn trigger(&mut self, ctx: &Ctx, puck: &Puck, p: &Params, ev: &NoteEvent) {
        if ev.off { return; }
        self.counter = self.counter.wrapping_add(1);
        let mut tp = Tp::new(self.sr, ctx, puck, ev, self.counter);
        let v = variant_l(p.c, lv::NOISE, NOISE_VARIANTS, puck);
        let hit = NoiseHit::new(&mut tp, p.b, v, ex_opt(puck, "len").map(|x| x.clamp(0.0, 1.0)), p.c);
        // Sweeps, risers, wind, zap, steam and static replace each other (short crossfade)
        if !hit_like(v) && v != 7 { self.pool.choke_all(ev.offset, 0.03); }
        self.pool.start(ev.offset, hit);
    }
    fn render(&mut self, _ctx: &Ctx, puck: &Puck, _p: &Params, l: &mut [f32], r: &mut [f32]) {
        self.post.configure(puck);
        self.pool.render(l, r, &mut self.post);
    }
    fn silence(&mut self) { self.pool.clear(); }
    fn active(&self) -> bool { self.pool.active() }
}
