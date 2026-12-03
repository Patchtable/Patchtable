//! Perc: 16 instruments in one voice (control `c` chooses the first nine, `ex.var` all): tom, rimshot, cowbell, open hat, clave (as in the
//! HTML version), conga, bongo, tambourine, woodblock, plus agogo, triangle, guiro, taiko, timbales, finger snap and water drop. `b` = tuning ×0.6…×1.6; a set note (step with own degree or MIDI)
//! additionally shifts the pitch (C4 = unchanged). Shared `ex` keys see `drums.rs`.
#![allow(unused_assignments, dead_code)]
use super::util_a::*;
use crate::api::{Ctx, NoteEvent, Params, Source};
use pt_core::Puck;

use super::legacy_variants as lv;
/// The first `lv::PERC` (9) instruments are chosen by `c` through bands, all others only by `ex.var`; for these `c` is the character control
/// (0 = basic sound): agogo length, triangle damping, guiro groove density, taiko mallet hardness, timbales ring portion,
/// finger snap body, water drop glide depth.
pub const PERC_VARIANTS: usize = 16;
pub const PERC_NAMES: [&str; PERC_VARIANTS] = [
    "Tom", "Rimshot", "Cowbell", "Offenes Hat", "Clave", "Conga", "Bongo", "Tamburin", "Woodblock",
    "Agogo", "Triangle", "Guiro", "Taiko", "Timbales", "Fingerschnipser", "Wassertropfen",
];
const HAT_808: [f32; 6] = [205.3, 304.4, 369.6, 522.7, 540.0, 800.0];

pub struct PercHit {
    v: u8,
    sr: f32,
    inv_sr: f32,
    // tone oscillators with pitch contour (tom, conga, bongo)
    ph: [f32; 2], f: [f32; 2], g: [f32; 2], pa: f32, e0: f32, k0: f32,
    bend: f32, bk: f32, bend_amt: f32,
    te: [f32; 2], tk: [f32; 2],
    modal: Modal<10>, mg: f32, stereo_modal: bool,
    // Metall (Cowbell, offenes Hat)
    sq: [Square; 6], fr: [f32; 6], nsq: usize, sq_g: f32, mhp: Svf, mbp: Svf, m_bp: bool,
    m1: f32, mk1: f32, mg1: f32, m2: f32, mk2: f32, mg2: f32,
    // Rauschen
    noise: Noise, wc: f32, ws: f32, nf: [Svf; 2], n_bp: bool, n_g: f32, ne: f32, nk: f32, n2_at: u32, n2_g: f32,
    // Amplitude modulation of the noise (guiro ridges)
    am_ph: f32, am_inc: f32,
    drive: f32,
    t: u32,
    gain: f32, trim: f32,
    left: i64,
    fade: Fade,
    gl: f32, gr: f32,
}

impl PercHit {
    /// `ch` (0…1): character control `c` of the appended instruments (from index 9), otherwise without effect
    pub fn new(tp: &mut Tp, b: f32, v: usize, ch: f32) -> PercHit {
        let sr = tp.sr;
        let ch = ch.clamp(0.0, 1.0);
        let mut am_hz = 0.0f32;
        let k = 0.6 * (1.6f32 / 0.6).powf(b.clamp(0.0, 1.0)) * tp.tune * tp.nr;
        let hold_mul = 1.0 + (tp.hold * 3.0).min(2.0);
        let dec = tp.dec * (1.0 + tp.jit(0.06)) * hold_mul * if tp.slide { 1.8 } else { 1.0 };
        let vb = 0.8 + 0.4 * tp.vel;
        let mut f = [0.0f32; 2];
        let mut g = [0.0f32; 2];
        let mut tt = [0.2f32; 2];
        let (mut pa, mut tau0) = (0.0f32, 0.02f32);
        let mut modal = Modal::<10>::new();
        let mut mg = 0.0f32;
        let mut stereo_modal = false;
        let mut fr = [0.0f32; 6];
        let (mut nsq, mut sq_g) = (0usize, 0.0f32);
        let (mut mhp_f, mut mbp_f, mut mbp_q, mut m_bp) = (7000.0f32, 1000.0f32, 1.0f32, false);
        let (mut m1g, mut m1t, mut m2g, mut m2t) = (1.0f32, 0.1f32, 0.0f32, 0.1f32);
        let (mut n_g, mut nt, mut nf_f, mut nq, mut n_bp) = (0.0f32, 0.04f32, 1500.0f32, 0.8f32, false);
        let (mut n2_at, mut n2_g) = (u32::MAX, 0.0f32);
        let (mut wid, mut drive, mut trim) = (0.2f32, 1.0f32, 0.9f32);
        let mut bend_amt = 0.0f32;
        let mut life_t = 0.4f32;
        match v {
            0 => { // tom: sine 180→90 Hz, plus skin harmonic and short noise
                f = [90.0 * k, 90.0 * k * 1.52]; g = [0.9, 0.2]; tt = [0.40, 0.12]; pa = 1.0; tau0 = 0.025;
                n_g = 0.5; nt = 0.05; nf_f = 1500.0 * k; nq = 0.8; n_bp = true; drive = 1.3; life_t = 0.7; trim = 0.95;
            }
            1 => { // Rimshot: Holz-/Metallresonanzen + Klick
                let fr = [480.0, 1100.0, 1750.0, 2600.0];
                let am = [0.7, 0.6, 0.35, 0.2];
                let tm = [0.06, 0.04, 0.03, 0.02];
                for i in 0..4 { modal.set(i, fr[i] * k, am[i], tm[i] * dec, tp.rng.f01(), sr); }
                mg = 1.0; n_g = 0.9; nt = 0.03; nf_f = 2500.0; drive = 1.6; life_t = 0.2; trim = 0.9;
            }
            2 => { // cowbell: two square waves 540/800 Hz through band-pass, two-stage envelope
                fr[0] = 540.0 * k; fr[1] = 800.0 * k; nsq = 2; sq_g = 1.6; m_bp = true; mbp_f = 1900.0 * k; mbp_q = 0.9;
                m1g = 0.75; m1t = 0.03 * dec; m2g = 0.5; m2t = 0.40 * dec; life_t = 0.6; drive = 1.3; trim = 0.9;
            }
            3 => { // offenes Hat: sechs Rechtecke, Hochpass
                for i in 0..6 { fr[i] = HAT_808[i] * k; }
                nsq = 6; sq_g = 2.0; mhp_f = 7200.0 * vb; m1g = 0.55; m1t = 0.02; m2g = 0.45 * 1.0; m2t = 0.35 * dec; life_t = 0.6; trim = 1.0; // +1.4 dB: the open hat was 10 dB below its neighbours
                n_g = 0.15; nt = 0.2 * dec; nf_f = 8000.0; wid = 0.5;
            }
            4 => { // Clave
                let fr = [2500.0, 3880.0, 6100.0];
                let am = [0.8, 0.22, 0.08];
                let tm = [0.05, 0.03, 0.02];
                for i in 0..3 { modal.set(i, fr[i] * k, am[i], tm[i] * dec, tp.rng.f01(), sr); }
                mg = 1.0; n_g = 0.2; nt = 0.004; nf_f = 5000.0; life_t = 0.12; trim = 0.95;
            }
            5 => { // conga: skin tone with slight drop, harmonics, hand strike
                f = [330.0 * k, 330.0 * k * 1.58]; g = [0.9, 0.25]; tt = [0.30, 0.12]; pa = 0.07; tau0 = 0.012;
                n_g = 0.6; nt = 0.012; nf_f = 1800.0 * k; nq = 0.9; n_bp = true; drive = 1.2; life_t = 0.55; trim = 0.95;
            }
            6 => { // bongo: high or (rarely) low
                let low = tp.rng.f01() < 0.35;
                let base = if low { 340.0 } else { 480.0 };
                f = [base * k, base * k * 1.6]; g = [0.9, 0.3]; tt = [0.18, 0.07]; pa = 0.06; tau0 = 0.008;
                n_g = 0.7; nt = 0.01; nf_f = 2600.0 * k; nq = 1.0; n_bp = true; drive = 1.2; life_t = 0.35; trim = 0.95;
            }
            7 => { // tambourine: skin hit + jingles (random partials)
                f = [190.0 * k, 0.0]; g = [0.4, 0.0]; tt = [0.05, 0.1]; pa = 0.5; tau0 = 0.012;
                for i in 0..8 {
                    let fc = 4200.0 + 7200.0 * (i as f32 / 7.0) + 600.0 * tp.rng.bi();
                    modal.set(i, fc * k.sqrt(), 0.10 * (0.7 + 0.6 * tp.rng.f01()), (0.08 + 0.18 * tp.rng.f01()) * dec, tp.rng.f01(), sr);
                }
                mg = 1.0; stereo_modal = true;
                n_g = 0.5; nt = 0.12 * dec; nf_f = 5200.0; wid = 0.9; n2_at = (0.010 * sr) as u32; n2_g = 0.6; life_t = 0.5; trim = 0.9;
            }
            8 => { // Woodblock
                let fr = [1100.0, 2650.0, 4100.0];
                let am = [0.8, 0.35, 0.15];
                let tm = [0.06, 0.035, 0.02];
                for i in 0..3 { modal.set(i, fr[i] * k * (1.0 + tp.jit(0.004)), am[i], tm[i] * dec, tp.rng.f01(), sr); }
                mg = 1.0; n_g = 0.4; nt = 0.004; nf_f = 3000.0; life_t = 0.2; trim = 0.95;
            }
            9 => { // agogo: two metal bells (high/low, random), inharmonic overtones; ch = length (×1…2)
                let low = tp.rng.f01() < 0.4;
                let base = if low { 590.0 } else { 880.0 };
                let fr = [1.0, 2.74, 5.02, 7.9];
                let am = [0.8, 0.35, 0.15, 0.08];
                let tm = [0.22, 0.12, 0.07, 0.04];
                let ln = lerp(1.0, 2.0, ch);
                for i in 0..4 { modal.set(i, base * k * fr[i] * (1.0 + tp.jit(0.004)), am[i], tm[i] * dec * ln, 0.0, sr); }
                mg = 1.0; n_g = 0.25; nt = 0.004; nf_f = 4500.0; life_t = 0.45 * ln; trim = 0.9; drive = 1.3;
            }
            10 => { // triangle: long, bright metal overtones; ch = damping (1 = damped, short)
                let fr = [1.0, 2.76, 4.9, 6.3, 7.4];
                let am = [0.6, 0.35, 0.25, 0.15, 0.08];
                let tm = [0.9, 0.6, 0.45, 0.3, 0.2];
                let dm = lerp(1.0, 0.25, ch);
                for i in 0..5 { modal.set(i, 2700.0 * k * fr[i] * (1.0 + tp.jit(0.003)), am[i], tm[i] * dec * dm, 0.0, sr); }
                mg = 1.0; n_g = 0.12; nt = 0.003; nf_f = 6500.0; life_t = 1.1; trim = 0.8;
            }
            11 => { // guiro: scraping over grooves = filtered noise, amplitude-modulated; ch = groove density (60…130 Hz)
                am_hz = lerp(60.0, 130.0, ch);
                n_g = 1.8; nt = 0.12; nf_f = 3400.0 * k; nq = 1.2; n_bp = true; wid = 0.5; life_t = 0.3; trim = 0.9;
            }
            12 => { // taiko: deep large drum with long decay, skin harmonic and mallet noise; ch = mallet hardness
                f = [62.0 * k, 62.0 * k * 1.5]; g = [1.0, 0.35]; tt = [0.9, 0.35]; pa = 0.9; tau0 = 0.04;
                n_g = lerp(0.35, 0.9, ch); nt = 0.03; nf_f = lerp(700.0, 1600.0, ch) * k; nq = 0.8; n_bp = true; drive = lerp(1.6, 2.4, ch); life_t = 1.3; trim = 0.65;
            }
            13 => { // timbales: high skin, sharp shell ring and rim shot; ch = ring portion
                f = [400.0 * k, 400.0 * k * 1.65]; g = [0.8, 0.3]; tt = [0.16, 0.06]; pa = 0.1; tau0 = 0.006;
                let rg = lerp(0.2, 1.0, ch);
                modal.set(0, 3200.0 * k, 0.35 * rg, 0.15 * dec, 0.0, sr);
                modal.set(1, 4700.0 * k, 0.20 * rg, 0.10 * dec, 0.0, sr);
                mg = 1.0;
                n_g = 0.8; nt = 0.008; nf_f = 3500.0 * k; nq = 1.0; n_bp = true; drive = 1.5; life_t = 0.4; trim = 0.9;
            }
            14 => { // finger snap: short pop with resonance around 2 kHz; ch = body (pop portion)
                f = [220.0 * k, 0.0]; g = [lerp(0.3, 0.7, ch), 0.0]; tt = [0.03, 0.1]; pa = 0.6; tau0 = 0.01;
                let fr = [1800.0, 2700.0, 3900.0];
                let am = [0.8, 0.5, 0.25];
                let tm = [0.025, 0.02, 0.015];
                for i in 0..3 { modal.set(i, fr[i] * k * (1.0 + tp.jit(0.006)), am[i], tm[i] * dec, 0.0, sr); }
                mg = 1.0; n_g = 0.35; nt = 0.006; nf_f = 2200.0; nq = 1.2; n_bp = true; life_t = 0.15; trim = 0.85;
            }
            _ => { // water drop: sine jumps from below to above (plink); ch = glide depth
                f = [1000.0 * k, 2000.0 * k]; g = [0.9, 0.3]; tt = [0.12, 0.05]; pa = -lerp(0.35, 0.8, ch); tau0 = 0.03;
                n_g = 0.04; nt = 0.004; nf_f = 5000.0; life_t = 0.3; trim = 0.9;
            }
        }
        if v == 0 || v == 5 || v == 6 || v == 7 { for x in f.iter_mut() { *x *= 1.0 + tp.jit(0.01); } }
        // slide: pitch bends upwards (only oscillator instruments and cowbell)
        if tp.slide && (matches!(v, 0 | 5 | 6 | 7) || v == 2) { bend_amt = 0.12; }
        let accent = tp.accent;
        if accent { drive += 0.4; n_g *= 1.2; }
        let (gl, gr) = pan_gains(tp.pan);
        let wid = tp.wid.unwrap_or(wid);
        let seed = tp.rng.u32();
        let mut sq = [Square::new(0.0); 6];
        for q in sq.iter_mut() { q.ph = tp.rng.f01(); }
        let dd = dec.max(0.1);
        let life_s = life_t * dd + 0.05;
        PercHit {
            v: v as u8, sr, inv_sr: 1.0 / sr,
            ph: [0.0; 2], f, g, pa, e0: 1.0, k0: (-1.0 / (tau0 * sr)).exp(),
            bend: 1.0, bk: (-1.0 / (0.05 * sr)).exp(), bend_amt,
            te: [1.0, 1.0], tk: [decay_k((tt[0] * dd).max(0.01), sr), decay_k((tt[1] * dd).max(0.01), sr)],
            modal, mg, stereo_modal,
            sq, fr, nsq, sq_g, mhp: Svf::with(mhp_f, 0.8, sr), mbp: Svf::with(mbp_f, mbp_q, sr), m_bp,
            m1: 1.0, mk1: decay_k(m1t.max(0.005), sr), mg1: m1g, m2: 1.0, mk2: decay_k(m2t.max(0.005), sr), mg2: m2g,
            noise: Noise::new(seed, sr), wc: (1.0 - wid).sqrt(), ws: wid.sqrt(),
            nf: [Svf::with(nf_f * vb, nq, sr), Svf::with(nf_f * vb, nq, sr)], n_bp, n_g, ne: 1.0, nk: decay_k((nt * dd).max(0.002), sr), n2_at, n2_g,
            am_ph: 0.0, am_inc: am_hz / sr,
            drive,
            t: 0,
            gain: tp.gain, trim,
            left: (life_s * sr) as i64,
            fade: Fade::new(),
            gl, gr,
        }
    }
}

impl Hit for PercHit {
    #[inline]
    fn tick(&mut self) -> (f32, f32) {
        self.e0 *= self.k0;
        self.bend *= self.bk;
        let pf = (1.0 + self.pa * self.e0) * (1.0 + self.bend_amt * (1.0 - self.bend));
        let mut body = 0.0;
        for i in 0..2 {
            if self.g[i] > 0.0 {
                self.ph[i] += self.f[i] * pf * self.inv_sr;
                if self.ph[i] >= 1.0 { self.ph[i] -= 1.0; }
                body += sinp(self.ph[i]) * self.g[i] * self.te[i];
                self.te[i] *= self.tk[i];
            }
        }
        let (mut ml, mut mr) = (body, body);
        if self.mg > 0.0 {
            if self.stereo_modal {
                let (a, b) = self.modal.tick_split();
                ml += a * self.mg * 1.4 + b * 0.5;
                mr += b * self.mg * 1.4 + a * 0.5;
            } else {
                let m = self.modal.tick() * self.mg;
                ml += m;
                mr += m;
            }
        }
        if self.nsq > 0 {
            let mut m = 0.0;
            for i in 0..self.nsq { m += self.sq[i].tick(self.fr[i] * (1.0 + self.bend_amt * (1.0 - self.bend)), self.sr); }
            m *= 2.2 / self.nsq as f32 * self.sq_g;
            m = if self.m_bp { self.mbp.bp(m) } else { self.mhp.hp(m) };
            let e = self.mg1 * self.m1 + self.mg2 * self.m2;
            self.m1 *= self.mk1;
            self.m2 *= self.mk2;
            ml += m * e;
            mr += m * e;
        }
        if self.n_g > 0.0 {
            if self.t == self.n2_at { self.ne = self.ne.max(1.0) * 1.0 + self.n2_g; }
            let c = self.noise.white();
            let nl = self.noise.white();
            let nr = self.noise.white();
            let inl = self.wc * c + self.ws * nl;
            let inr = self.wc * c + self.ws * nr;
            let (a, b) = if self.n_bp { (self.nf[0].bp(inl), self.nf[1].bp(inr)) } else { (self.nf[0].hp(inl), self.nf[1].hp(inr)) };
            let mut am = 1.0;
            if self.am_inc > 0.0 {
                self.am_ph += self.am_inc;
                if self.am_ph >= 1.0 { self.am_ph -= 1.0; }
                let s = 0.5 + 0.5 * sinp(self.am_ph);
                am = 0.2 + 0.8 * s * s;
            }
            ml += a * self.ne * self.n_g * am;
            mr += b * self.ne * self.n_g * am;
            self.ne *= self.nk;
        }
        self.t = self.t.wrapping_add(1);
        let (mut xl, mut xr) = (ml * self.gain, mr * self.gain);
        if self.drive > 1.0 { xl = sat(xl, self.drive); xr = sat(xr, self.drive); }
        let f = self.trim * 0.8 * self.fade.tick();
        self.left -= 1;
        (xl * f * self.gl, xr * f * self.gr)
    }
    fn alive(&self) -> bool { self.left > 0 && !self.fade.dead() }
    fn choke(&mut self, secs: f32) { self.fade.start(secs, self.sr); }
}

pub struct Perc { sr: f32, pool: Pool<PercHit, 12>, post: Post, counter: u32 }
impl Perc {
    pub fn new(sr: f32) -> Self { Perc { sr, pool: Pool::new(), post: Post::new(sr), counter: 0 } }
}
impl Source for Perc {
    fn trigger(&mut self, ctx: &Ctx, puck: &Puck, p: &Params, ev: &NoteEvent) {
        if ev.off { return; }
        self.counter = self.counter.wrapping_add(1);
        let mut tp = Tp::new(self.sr, ctx, puck, ev, self.counter);
        let v = variant_l(p.c, lv::PERC, PERC_VARIANTS, puck);
        // the open hat is choked by the next hit – like a hi-hat
        if v == 3 && !ev.slide { self.pool.choke_all(ev.offset, 0.012); }
        let hit = PercHit::new(&mut tp, p.b, v, p.c);
        self.pool.start(ev.offset, hit);
    }
    fn render(&mut self, _ctx: &Ctx, puck: &Puck, _p: &Params, l: &mut [f32], r: &mut [f32]) {
        self.post.configure(puck);
        self.pool.render(l, r, &mut self.post);
    }
    fn silence(&mut self) { self.pool.clear(); }
    fn active(&self) -> bool { self.pool.active() }
}
