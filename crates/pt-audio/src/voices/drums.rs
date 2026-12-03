//! Drum sources: kick, snare, hat (plus the factory for perc and noise).
//!
//! All voices are fixed values in a `Pool` (no memory allocation in the audio thread). Control `c` chooses the
//! sound variant (bands of equal width, `ex.var` overrides), `b` is depth/decay or openness. Further `ex` keys
//! (all optional): `kit` 0–3 (clean / clear / warm / lo-fi), `sat` 0–1, `hum` 0–1 (humanize, default 0.5), `tune` ±12 semitones,
//! `dec` 0–1 (decay factor ×0.5…×2, default 0.5), `wid` 0–1 (stereo width), `pan` −1…1.
//! Velocity, accent, ratchet, hold and slide act per variant (see STATUS.md, "Sound variants").
#![allow(unused_assignments, dead_code)]
use super::util_a::*;
use crate::api::{Ctx, NoteEvent, Params, Source};
use pt_core::Puck;
use std::f32::consts::TAU;

/// factory for all types of this area
pub fn create(ty: &str, sr: f32) -> Option<Box<dyn Source>> {
    match ty {
        "kick" => Some(Box::new(Kick::new(sr))),
        "snare" => Some(Box::new(Snare::new(sr))),
        "hat" => Some(Box::new(HatSrc::new(sr))),
        "perc" => Some(Box::new(super::perc::Perc::new(sr))),
        "noise" => Some(Box::new(super::noise::NoiseSrc::new(sr))),
        _ => None,
    }
}

// ================================================================================================ KICK
use super::legacy_variants as lv;
/// The first `lv::KICK` (8) variants are chosen through the bands of `c`, all others only through `ex.var`;
/// for these `c` is the character control (0 = basic sound): gabber distortion, trap 808 glide time, hip-hop boom knock/brightness,
/// click kick click share, dub kick length, rumble kick amount of rumble.
pub const KICK_VARIANTS: usize = 14;
pub const KICK_NAMES: [&str; KICK_VARIANTS] = [
    "808-Sub", "909", "Techno-Punch", "Akustik", "Hardkick", "Sub-Boom", "Lo-Fi", "Elektro-Tight",
    "Gabber", "Trap-808", "Hip-Hop-Boom", "Click-Kick", "Dub-Kick", "Rumble-Kick",
];

struct KP {
    f_end: f32, a0: f32, t0: f32, a1: f32, t1: f32, t60: f32, att: f32,
    click: f32, click_f: f32, click_len: f32, drive: f32, os: bool, lp: f32, punch: f32, harm2: f32, trim: f32,
}

pub struct KickHit {
    v: u8,
    sr: f32,
    inv_sr: f32,
    ph: f32,
    f_end: f32, a0: f32, a1: f32, k0: f32, k1: f32, e0: f32, e1: f32,
    amp: Env,
    punch: f32, punch_k: f32,
    gain: f32, trim: f32,
    click: Env, cf: Svf, click_g: f32, noise: Noise,
    modal: Modal<4>, mg: f32,
    thud: Env, thud_f: Svf, thud_g: f32,
    harm2: f32,
    drive: f32, use_os: bool, os: Os2,
    lp: Svf, use_lp: bool,
    crush: Crush, lofi: bool, hiss: f32, wob: f32, wob_inc: f32, wob_amt: f32,
    left: i64,
    fade: Fade,
    rumble: Env, rumble_f: Svf, rumble_g: f32,
    gl: f32, gr: f32,
}

impl KickHit {
    /// `ch` (0…1): character control `c` of the appended variants (from index 8), otherwise without effect
    pub fn new(tp: &mut Tp, b: f32, v: usize, ch: f32) -> KickHit {
        let sr = tp.sr;
        let b = b.clamp(0.0, 1.0);
        let ch = ch.clamp(0.0, 1.0);
        let mut rumble_g = 0.0f32;
        let kp = match v {
            0 => KP { f_end: lerp(60.0, 36.0, b), a0: 110.0, t0: 0.007, a1: 45.0, t1: 0.040, t60: 0.28 + 1.0 * b, att: 0.0008, click: 0.10, click_f: 3000.0, click_len: 0.002, drive: 1.4, os: false, lp: 0.0, punch: 0.0, harm2: 0.0, trim: 0.95 },
            1 => KP { f_end: lerp(55.0, 42.0, b), a0: 190.0, t0: 0.005, a1: 60.0, t1: 0.028, t60: 0.22 + 0.5 * b, att: 0.0005, click: 0.35, click_f: 3200.0, click_len: 0.0025, drive: 2.4, os: true, lp: 0.0, punch: 0.15, harm2: 0.0, trim: 0.85 },
            2 => KP { f_end: lerp(53.0, 44.0, b), a0: 260.0, t0: 0.004, a1: 70.0, t1: 0.022, t60: 0.20 + 0.38 * b, att: 0.0004, click: 0.5, click_f: 4500.0, click_len: 0.0018, drive: 3.4, os: true, lp: 9000.0, punch: 0.35, harm2: 0.0, trim: 0.8 },
            3 => KP { f_end: lerp(80.0, 58.0, b), a0: 45.0, t0: 0.028, a1: 15.0, t1: 0.08, t60: 0.22 + 0.35 * b, att: 0.001, click: 0.6, click_f: 2200.0, click_len: 0.004, drive: 1.15, os: false, lp: 5500.0, punch: 0.0, harm2: 0.0, trim: 0.85 },
            4 => KP { f_end: lerp(64.0, 48.0, b), a0: 420.0, t0: 0.0035, a1: 120.0, t1: 0.020, t60: 0.30 + 0.4 * b, att: 0.0004, click: 0.3, click_f: 3800.0, click_len: 0.002, drive: 10.0, os: true, lp: 7000.0, punch: 0.0, harm2: 0.0, trim: 0.7 },
            5 => KP { f_end: lerp(40.0, 28.0, b), a0: 70.0, t0: 0.07, a1: 30.0, t1: 0.25, t60: 0.9 + 1.3 * b, att: 0.003, click: 0.0, click_f: 800.0, click_len: 0.003, drive: 1.25, os: false, lp: 220.0, punch: 0.0, harm2: 0.12, trim: 0.95 },
            6 => KP { f_end: lerp(68.0, 50.0, b), a0: 95.0, t0: 0.009, a1: 30.0, t1: 0.035, t60: 0.2 + 0.4 * b, att: 0.0008, click: 0.2, click_f: 2500.0, click_len: 0.003, drive: 2.0, os: false, lp: 4800.0, punch: 0.0, harm2: 0.0, trim: 0.9 },
            7 => KP { f_end: lerp(78.0, 60.0, b), a0: 170.0, t0: 0.005, a1: 0.0, t1: 0.01, t60: 0.07 + 0.2 * b, att: 0.0003, click: 0.5, click_f: 3000.0, click_len: 0.002, drive: 3.5, os: true, lp: 8000.0, punch: 0.0, harm2: 0.0, trim: 0.8 },
            // gabber: overdriven kick with a short fall and a long distorted tail; ch = distortion
            8 => KP { f_end: lerp(48.0, 38.0, b), a0: 700.0, t0: 0.0045, a1: 160.0, t1: 0.030, t60: 0.38 + 0.5 * b, att: 0.0004, click: 0.25, click_f: 3000.0, click_len: 0.002, drive: 8.0 + 8.0 * ch, os: true, lp: 6500.0, punch: 0.2, harm2: 0.0, trim: 0.6 },
            // trap 808: long sine sub with an audible glide from above and a rich overtone; ch = glide time
            9 => KP { f_end: lerp(46.0, 32.0, b), a0: 55.0, t0: lerp(0.05, 0.22, ch), a1: 0.0, t1: 0.01, t60: 0.9 + 1.6 * b, att: 0.002, click: 0.04, click_f: 1800.0, click_len: 0.003, drive: 2.2, os: false, lp: 0.0, punch: 0.0, harm2: 0.18, trim: 0.6 },
            // hip-hop boom: short, warm kick with a wooden knock as if from tape/sampler; ch = knock and brightness (click 0.15…0.7, low-pass 2.2…6 kHz)
            10 => KP { f_end: lerp(64.0, 52.0, b), a0: 130.0, t0: 0.010, a1: 30.0, t1: 0.050, t60: 0.20 + 0.35 * b, att: 0.0010, click: lerp(0.15, 0.7, ch), click_f: 1800.0, click_len: 0.004, drive: 1.9, os: false, lp: lerp(2200.0, 6000.0, ch), punch: 0.0, harm2: 0.10, trim: 0.95 },
            // click kick: short body under a bright click; ch = click share
            11 => KP { f_end: lerp(54.0, 44.0, b), a0: 230.0, t0: 0.004, a1: 60.0, t1: 0.025, t60: 0.18 + 0.3 * b, att: 0.0004, click: lerp(0.5, 3.2, ch), click_f: lerp(4200.0, 6500.0, ch), click_len: 0.0035, drive: 2.8, os: true, lp: 12000.0, punch: 0.1, harm2: 0.0, trim: 0.75 },
            // dub kick: deep, round pressure with an overtone, no click; ch = length
            12 => KP { f_end: lerp(50.0, 40.0, b), a0: 60.0, t0: 0.025, a1: 20.0, t1: 0.120, t60: (0.5 + 0.9 * b) * lerp(0.6, 1.5, ch), att: 0.002, click: 0.0, click_f: 800.0, click_len: 0.003, drive: 1.3, os: false, lp: 700.0, punch: 0.0, harm2: 0.25, trim: 0.9 },
            // rumble kick: techno kick with the distorted, deep noise reverb of the rumble basses; ch = amount of rumble
            _ => { rumble_g = lerp(0.3, 1.1, ch); KP { f_end: lerp(52.0, 44.0, b), a0: 240.0, t0: 0.0045, a1: 70.0, t1: 0.024, t60: 0.20 + 0.25 * b, att: 0.0004, click: 0.4, click_f: 4000.0, click_len: 0.002, drive: 3.0, os: true, lp: 9000.0, punch: 0.25, harm2: 0.0, trim: 0.8 } }
        };
        // humanize: pitch, decay, level
        let f_end = kp.f_end * tp.tune * (1.0 + tp.jit(0.012));
        let dec = tp.dec * (1.0 + tp.jit(0.06));
        let t60 = (kp.t60 * dec).clamp(0.03, 3.0);
        tp.gain *= 1.0 + tp.jit(0.03);
        let vscale = 0.85 + 0.15 * tp.vel;
        let (mut t0, mut t1, mut a0) = (kp.t0, kp.t1, kp.a0 * vscale * tp.tune);
        let a1 = kp.a1 * vscale * tp.tune;
        if tp.slide { t0 *= 2.4; t1 *= 2.4; a0 *= 1.15; }
        // level matching (revision): acoustic/electro tight +1.5 dB, sub boom −1 dB, hard kick −0.7 dB
        let lvl = match v { 3 | 7 => 1.19, 5 => 0.89, 4 => 0.92, _ => 1.0 };
        let mut drive = kp.drive;
        let mut click_g = kp.click * (0.4 + 0.6 * tp.vel);
        if tp.accent { drive += 0.5; click_g *= 1.4; }
        let hold = tp.hold.min(1.5);
        let (gl, gr) = pan_gains(tp.pan);
        let mut modal = Modal::<4>::new();
        let mut mg = 0.0;
        if v == 3 {
            let base = f_end * 1.7;
            let ratios = [1.0, 1.59, 2.14, 2.65];
            let amps = [0.30, 0.20, 0.12, 0.08];
            let tt = [0.14, 0.10, 0.07, 0.05];
            for i in 0..4 { modal.set(i, base * ratios[i], amps[i], tt[i] * dec, tp.rng.f01(), sr); }
            mg = 1.0;
        }
        let seed = tp.rng.u32();
        let t_att = kp.att;
        let mut life = ((t_att + hold + 1.6 * t60 + 0.05) * sr) as i64;
        let rumble_t = 0.55 * dec;
        if rumble_g > 0.0 { life = life.max(((0.03 + hold + 1.6 * rumble_t + 0.05) * sr) as i64); }
        KickHit {
            v: v as u8, sr, inv_sr: 1.0 / sr, ph: 0.0,
            f_end, a0, a1, k0: (-1.0 / (t0 * sr)).exp(), k1: (-1.0 / (t1.max(1e-4) * sr)).exp(), e0: 1.0, e1: 1.0,
            amp: Env::new(sr, t_att, hold, t60),
            punch: kp.punch, punch_k: (-1.0 / (0.010 * sr)).exp(),
            gain: tp.gain, trim: kp.trim * lvl,
            click: Env::new(sr, 0.0002, 0.0, kp.click_len), cf: Svf::with(kp.click_f * (0.9 + 0.2 * tp.vel), 1.2, sr), click_g: click_g * 2.5,
            noise: Noise::new(seed, sr),
            modal, mg,
            thud: Env::new(sr, 0.0005, 0.0, 0.03 * dec), thud_f: Svf::with(260.0, 0.7, sr), thud_g: if v == 3 { 0.9 } else { 0.0 },
            harm2: kp.harm2,
            drive, use_os: kp.os, os: Os2::new(sr, 0.42),
            lp: Svf::with(if kp.lp > 0.0 { kp.lp } else { 1000.0 }, 0.707, sr), use_lp: kp.lp > 0.0,
            crush: Crush::from_rate(9.0, 10_500.0, sr), lofi: v == 6, hiss: if v == 6 { 0.02 } else { 0.0 },
            wob: tp.rng.f01(), wob_inc: 4.7 / sr, wob_amt: if v == 6 { 0.012 } else { 0.0 },
            left: life,
            fade: Fade::new(),
            rumble: Env::new(sr, 0.03, 0.0, rumble_t), rumble_f: Svf::with(110.0, 0.9, sr), rumble_g,
            gl, gr,
        }
    }
}

impl Hit for KickHit {
    #[inline]
    fn tick(&mut self) -> (f32, f32) {
        self.e0 *= self.k0;
        self.e1 *= self.k1;
        let mut f = self.f_end + self.a0 * self.e0 + self.a1 * self.e1;
        if self.wob_amt > 0.0 {
            self.wob += self.wob_inc;
            if self.wob >= 1.0 { self.wob -= 1.0; }
            f *= 1.0 + self.wob_amt * sinp(self.wob);
        }
        self.ph += f * self.inv_sr;
        if self.ph >= 1.0 { self.ph -= 1.0; }
        let a = self.amp.tick();
        let mut x = sinp(self.ph) * (a + self.punch);
        self.punch *= self.punch_k;
        if self.harm2 > 0.0 { x += self.harm2 * sinp(2.0 * self.ph) * a; }
        if self.mg > 0.0 { x += self.modal.tick() * self.mg * a.min(1.0); }
        if self.rumble_g > 0.0 {
            let re = self.rumble.tick();
            if re > 1e-5 { x += sat(self.rumble_f.lp(self.noise.white()) * 14.0, 2.0) * re * self.rumble_g * 0.5; }
        }
        if self.click_g > 0.0 {
            let ce = self.click.tick();
            if ce > 1e-4 { x += self.cf.bp(self.noise.white()) * ce * self.click_g; }
        }
        if self.thud_g > 0.0 {
            let te = self.thud.tick();
            if te > 1e-4 { x += self.thud_f.lp(self.noise.white()) * te * self.thud_g; }
        }
        // with heavy distortion velocity acts through the characteristic curve (otherwise it would be clipped away)
        let late = self.drive >= 4.0;
        if !late { x *= self.gain; }
        if self.drive > 1.0 {
            let d = self.drive;
            x = if self.use_os { self.os.process(x, |y| sat(y, d)) } else { sat(x, d) };
        }
        if self.lofi {
            x = self.crush.tick(x) + self.hiss * self.noise.white() * a.min(1.0);
        }
        if self.use_lp { x = self.lp.lp(x); }
        if late { x *= self.gain; }
        x *= self.trim * self.fade.tick();
        self.left -= 1;
        (x * self.gl, x * self.gr)
    }
    fn alive(&self) -> bool { self.left > 0 && !self.fade.dead() }
    fn choke(&mut self, secs: f32) { self.fade.start(secs, self.sr); }
}

pub struct Kick { sr: f32, pool: Pool<KickHit, 10>, post: Post, counter: u32 }
impl Kick {
    pub fn new(sr: f32) -> Self { Kick { sr, pool: Pool::new(), post: Post::new(sr), counter: 0 } }
}
impl Source for Kick {
    fn trigger(&mut self, ctx: &Ctx, puck: &Puck, p: &Params, ev: &NoteEvent) {
        if ev.off { return; }
        self.counter = self.counter.wrapping_add(1);
        let mut tp = Tp::new(self.sr, ctx, puck, ev, self.counter);
        let v = variant_l(p.c, lv::KICK, KICK_VARIANTS, puck);
        let hit = KickHit::new(&mut tp, p.b, v, p.c);
        self.pool.start(ev.offset, hit);
    }
    fn render(&mut self, _ctx: &Ctx, puck: &Puck, _p: &Params, l: &mut [f32], r: &mut [f32]) {
        self.post.configure(puck);
        self.pool.render(l, r, &mut self.post);
    }
    fn silence(&mut self) { self.pool.clear(); }
    fn active(&self) -> bool { self.pool.active() }
}

// ================================================================================================ SNARE
/// Appended variants (only through `ex.var`), `c` = character (0 = basic sound): trap snare brightness, brush stroke duration,
/// cross stick pitch, reverse snare length of the run-up, industrial distortion, piccolo tension (pitch).
pub const SNARE_VARIANTS: usize = 14;
pub const SNARE_NAMES: [&str; SNARE_VARIANTS] = [
    "Analog", "808", "909", "Clap", "Rimshot", "Akustik", "Gated", "Lo-Fi",
    "Trap-Snare", "Brush", "Cross-Stick", "Reverse-Snare", "Industrial", "Piccolo",
];

pub struct SnareHit {
    v: u8,
    sr: f32,
    inv_sr: f32,
    // Ton
    ph1: f32, ph2: f32, f1: f32, f2: f32, g1: f32, g2: f32, pa: f32, e0: f32, k0: f32,
    te: f32, tk: f32, tdrive: f32,
    modal: Modal<4>, mg: f32,
    // Rauschen
    noise: Noise, wc: f32, ws: f32,
    hp: [Svf; 2], bp: [Svf; 2], hp_g: f32, bp_g: f32,
    natt: f32, natt_inc: f32,
    e1: f32, k1: f32, g_1: f32, e2: f32, k2: f32, g_2: f32,
    nhold: u32,
    gated: bool, genv: Env,
    rattle: bool,
    // Clap
    clap: bool, bursts: [u32; 5], bg: [f32; 5], nb: usize, bi: usize, t: u32, cenv: f32, ck: f32, ck_fast: f32,
    // Anschlag
    click: Env, cf: Svf, click_g: f32,
    flam_at: u32,
    // reverse: length of the run-up in frames (0 = off)
    rev_n: u32,
    // Ausgang
    drive: f32,
    crush: [Crush; 2], lofi: bool, hiss: f32,
    lp: [Svf; 2], use_lp: bool,
    gain: f32, trim: f32,
    left: i64,
    fade: Fade,
    gl: f32, gr: f32,
}

impl SnareHit {
    /// `ch` (0…1): character control `c` of the appended variants (from index 8), otherwise without effect
    pub fn new(tp: &mut Tp, b: f32, v: usize, ch: f32) -> SnareHit {
        let sr = tp.sr;
        let b = b.clamp(0.0, 1.0);
        let ch = ch.clamp(0.0, 1.0);
        let dec = tp.dec * (1.0 + tp.jit(0.06));
        let tn = tp.tune;
        let vb = 0.8 + 0.4 * tp.vel; // brightness with velocity
        // Vorgaben
        let (mut f1, mut f2, mut g1, mut g2, mut pa, mut tau0) = (0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.012f32);
        let (mut tt60, mut tdrive) = (0.1f32, 1.0f32);
        let (mut hp_f, mut hp_g, mut bp_f, mut bp_q, mut bp_g) = (1300.0f32, 0.55f32, 4200.0f32, 0.7f32, 0.5f32);
        let (mut ng1, mut nt1, mut ng2, mut nt2) = (1.0f32, lerp(0.10, 0.5, b), 0.0f32, 0.1f32);
        let (mut wid, mut drive, mut trim) = (0.4f32, 1.6f32, 0.9f32);
        let (mut click_g, mut click_f) = (0.25f32, 5000.0f32);
        let mut lp_f = 0.0f32;
        let (mut lofi, mut hiss) = (false, 0.0f32);
        let mut gated = false;
        let mut rattle = false;
        let mut clap = false;
        let mut mg = 0.0f32;
        let mut modal = Modal::<4>::new();
        let mut att = 0.0005f32;
        let mut rev_s = 0.0f32;
        match v {
            0 => { f1 = 215.0; g1 = 0.55; pa = 0.5; tt60 = 0.08 + 0.12 * b; tdrive = 1.8; }
            1 => {
                f1 = 180.0; f2 = 330.0; g1 = 0.6; g2 = 0.45; pa = 0.08; tau0 = 0.010; tt60 = 0.10 + 0.10 * b;
                hp_f = 1500.0; hp_g = 0.4; bp_f = 4800.0; bp_q = 1.0; bp_g = 0.6; nt1 = 0.14 + 0.3 * b; wid = 0.3; drive = 1.2; click_g = 0.12;
            }
            2 => {
                f1 = 185.0; f2 = 330.0; g1 = 0.6; g2 = 0.35; pa = 0.9; tau0 = 0.006; tt60 = 0.12 + 0.10 * b;
                hp_f = 1800.0; hp_g = 0.45; bp_f = 5500.0; bp_q = 0.6; bp_g = 0.55;
                ng1 = 0.55; nt1 = 0.05; ng2 = 0.45; nt2 = 0.16 + 0.4 * b; wid = 0.5; drive = 2.0; click_g = 0.3;
            }
            3 => {
                clap = true; hp_f = 900.0; hp_g = 0.25; bp_f = 1250.0 * tn; bp_q = 1.6; bp_g = 1.0;
                nt1 = 0.10 + 0.45 * b; wid = 0.85; drive = 1.3; click_g = 0.0; trim = 1.0; ng1 = 2.6;
            }
            4 => {
                let fr = [520.0, 1180.0, 2100.0, 3100.0];
                let am = [0.8, 0.5, 0.3, 0.2];
                let tt = [0.05, 0.035, 0.025, 0.018];
                for i in 0..4 { modal.set(i, fr[i] * tn * (1.0 + tp.jit(0.01)), am[i], tt[i] * (0.6 + b) * dec, tp.rng.f01(), sr); }
                mg = 1.0; hp_f = 2500.0; hp_g = 0.8; bp_g = 0.0; ng1 = 0.3; nt1 = 0.05 + 0.10 * b; wid = 0.2; drive = 1.5; click_g = 0.5; click_f = 3800.0; trim = 0.9;
            }
            5 => {
                f1 = 185.0; g1 = 0.5; pa = 0.18; tau0 = 0.020; tt60 = 0.14 + 0.10 * b;
                let fr = [1.58, 2.14, 2.65, 3.2];
                let am = [0.25, 0.15, 0.10, 0.06];
                let tt = [0.09, 0.06, 0.04, 0.03];
                for i in 0..4 { modal.set(i, 185.0 * tn * fr[i], am[i], tt[i] * dec, tp.rng.f01(), sr); }
                mg = 1.0;
                hp_f = 2400.0; hp_g = 0.6; bp_f = 6500.0; bp_q = 0.6; bp_g = 0.3;
                ng1 = 0.45; nt1 = 0.05; ng2 = 0.55; nt2 = 0.16 + 0.42 * b; wid = 0.5; drive = 1.3; click_g = 0.3; rattle = true;
            }
            6 => {
                f1 = 175.0; g1 = 0.45; pa = 0.25; tau0 = 0.014; tt60 = 0.10;
                hp_f = 600.0; hp_g = 0.3; bp_f = 2800.0; bp_q = 0.5; bp_g = 1.0;
                ng1 = 1.0; nt1 = 0.9; wid = 1.0; drive = 2.2; trim = 0.8; click_g = 0.2; gated = true;
            }
            7 => {
                f1 = 200.0; g1 = 0.55; pa = 0.5; tt60 = 0.06 + 0.07 * b; tdrive = 1.8; nt1 = 0.08 + 0.2 * b;
                drive = 1.4; lofi = true; hiss = 0.02; lp_f = 5200.0; wid = 0.2;
            }
            // trap snare: crisp hit with a short room tail; ch = brightness
            8 => {
                let br = lerp(1.0, 1.4, ch);
                f1 = 250.0; g1 = 0.4; pa = 0.35; tau0 = 0.008; tt60 = 0.05 + 0.05 * b; tdrive = 1.6;
                hp_f = 2200.0 * br; hp_g = 0.6; bp_f = 7000.0 * br; bp_q = 0.7; bp_g = 0.6;
                ng1 = 0.8; nt1 = 0.07 + 0.12 * b; ng2 = 0.35; nt2 = 0.28 + 0.3 * b; wid = 0.6; drive = 2.4; click_g = 0.45; click_f = 6500.0; trim = 0.8;
            }
            // brush: swept brush, soft onset without a tone; ch = stroke duration
            9 => {
                att = 0.012;
                f1 = 190.0; g1 = 0.12; pa = 0.1; tau0 = 0.02; tt60 = 0.05; tdrive = 1.0;
                hp_f = 1800.0; hp_g = 0.35; bp_f = 4200.0; bp_q = 0.5; bp_g = 0.6;
                ng1 = 1.0; nt1 = (0.10 + 0.25 * b) * lerp(1.0, 2.2, ch); wid = 0.9; drive = 1.0; click_g = 0.0; trim = 2.0;
            }
            // cross stick: stick click on the rim (wood tone with a click); ch = pitch
            10 => {
                let pk = tn * lerp(1.0, 1.35, ch);
                let fr = [610.0, 1220.0, 2300.0, 3400.0];
                let am = [0.9, 0.5, 0.25, 0.12];
                let tt = [0.04, 0.025, 0.015, 0.010];
                for i in 0..4 { modal.set(i, fr[i] * pk * (1.0 + tp.jit(0.008)), am[i], tt[i] * (0.7 + 0.6 * b) * dec, 0.0, sr); }
                mg = 1.0; f1 = 330.0; g1 = 0.35; pa = 0.15; tau0 = 0.010; tt60 = 0.04; tdrive = 1.0;
                hp_f = 3000.0; hp_g = 0.6; bp_g = 0.0; ng1 = 0.35; nt1 = 0.025; wid = 0.25; drive = 1.5; click_g = 0.6; click_f = 3500.0; trim = 0.9;
            }
            // reverse snare: noise swells and cuts off at the peak; ch = length of the run-up (80…450 ms)
            11 => {
                rev_s = lerp(0.08, 0.45, ch);
                hp_f = 1200.0; hp_g = 0.5; bp_f = 3200.0; bp_q = 0.6; bp_g = 0.8; ng1 = 1.0; wid = 0.9; drive = 1.2; click_g = 0.0; trim = 1.0;
            }
            // Industrial: metallisch-rauer Schlag, hart verzerrt; ch = Verzerrung
            12 => {
                let fr = [1.0, 2.76, 5.40, 8.93];
                let am = [0.5, 0.4, 0.3, 0.2];
                let tt = [0.16, 0.12, 0.09, 0.06];
                for i in 0..4 { modal.set(i, 320.0 * fr[i] * tn * (1.0 + tp.jit(0.01)), am[i], tt[i] * dec, 0.0, sr); }
                mg = 1.0; f1 = 140.0; g1 = 0.5; pa = 0.6; tau0 = 0.020; tt60 = 0.10; tdrive = 1.5;
                hp_f = 3000.0; hp_g = 0.7; bp_f = 7500.0; bp_q = 0.7; bp_g = 0.5; ng1 = 0.9; nt1 = 0.12 + 0.10 * b; wid = 1.0;
                drive = 3.5 + 4.5 * ch; click_g = 0.5; click_f = 5000.0; trim = 0.7;
            }
            // piccolo: high, tightly tuned snare with a short rattle; ch = tension (pitch ×1…1.35)
            _ => {
                f1 = 330.0 * lerp(1.0, 1.35, ch); g1 = 0.5; pa = 0.3; tau0 = 0.006; tt60 = 0.05 + 0.04 * b; tdrive = 1.4;
                hp_f = 2800.0; hp_g = 0.55; bp_f = 6000.0; bp_q = 0.8; bp_g = 0.5;
                ng1 = 1.0; nt1 = 0.06 + 0.10 * b; ng2 = 0.2; nt2 = 0.15; wid = 0.4; drive = 1.8; click_g = 0.5; click_f = 5500.0; trim = 0.85;
            }
        }
        f1 *= tn * (1.0 + tp.jit(0.015));
        f2 *= tn * (1.0 + tp.jit(0.015));
        let nt1 = (nt1 * dec).clamp(0.01, 2.0);
        let nt2 = (nt2 * dec).clamp(0.01, 2.0);
        let tt60 = (tt60 * dec).clamp(0.01, 1.0);
        let mut ng1 = ng1;
        ng1 *= 1.0 + tp.jit(0.05);
        let mut drive = drive;
        if tp.accent { drive += 0.4; ng1 *= 1.1; click_g *= 1.4; }
        let hold = tp.hold.min(2.0);
        let mut life_s = nt1.max(if ng2 > 0.0 { nt2 } else { 0.0 }).max(tt60) * 1.6 + hold + 0.05;
        // clap: bursts
        let mut bursts = [0u32; 5];
        let mut bg = [0.0f32; 5];
        let mut nb = 0;
        let mut ck_fast = 0.0;
        let mut ck = 0.0;
        if clap {
            let mut sp = 0.0075 + tp.jit(0.0015);
            if tp.slide { sp *= 2.2; }
            let gains = [0.75, 0.85, 0.95, 0.80];
            nb = 4;
            let mut tpos = 0.0;
            for i in 0..4 {
                bursts[i] = (tpos * sr) as u32;
                bg[i] = gains[i] * (1.0 + tp.jit(0.08));
                tpos += sp * (1.0 + tp.jit(0.15)).max(0.5);
            }
            ck_fast = decay_k(0.012, sr);
            ck = decay_k(nt1, sr);
            life_s = tpos + nt1 * 1.6 + 0.05;
            // the last burst is the reverb: louder and longer
            bg[3] = 1.0;
        }
        // Gated
        let gate_t = if tp.hold > 0.0 { tp.hold.min(1.0) } else { 0.10 + 0.30 * b };
        if gated { life_s = gate_t + 0.2; }
        let rev_n = (rev_s * dec.clamp(0.5, 2.0) * sr) as u32;
        if rev_n > 0 { life_s = rev_n as f32 / sr + 0.03; }
        let flam_at = if tp.slide && !clap && !matches!(v, 4 | 10 | 11) { (0.022 * sr) as u32 } else { u32::MAX };
        if flam_at != u32::MAX { life_s += 0.03; }
        let wid = tp.wid.unwrap_or(wid);
        let (gl, gr) = pan_gains(tp.pan);
        let seed = tp.rng.u32();
        let nhold = if gated { 0 } else { (tp.hold.min(1.0) * sr) as u32 };
        let mkhp = |f: f32| Svf::with(f * vb, 0.7, sr);
        SnareHit {
            v: v as u8, sr, inv_sr: 1.0 / sr,
            ph1: 0.0, ph2: 0.0, f1, f2, g1, g2, pa, e0: 1.0, k0: (-1.0 / (tau0 * sr)).exp(),
            te: 1.0, tk: decay_k(tt60, sr), tdrive,
            modal, mg,
            noise: Noise::new(seed, sr), wc: (1.0 - wid).sqrt(), ws: wid.sqrt(),
            hp: [mkhp(hp_f), mkhp(hp_f)], bp: [Svf::with(bp_f * vb, bp_q, sr), Svf::with(bp_f * vb, bp_q, sr)], hp_g, bp_g,
            natt: 0.0, natt_inc: 1.0 / (att * sr),
            e1: 1.0, k1: decay_k(nt1, sr), g_1: ng1, e2: 1.0, k2: decay_k(nt2, sr), g_2: ng2,
            nhold, gated, genv: Env::new(sr, 0.001, gate_t, 0.015),
            rattle,
            clap, bursts, bg, nb, bi: 0, t: 0, cenv: 0.0, ck, ck_fast,
            click: Env::new(sr, 0.0002, 0.0, 0.0015), cf: Svf::with(click_f, 1.0, sr), click_g: click_g * (0.4 + 0.6 * tp.vel) * 2.0,
            flam_at, rev_n,
            drive,
            crush: [Crush::from_rate(8.0, 9000.0, sr), Crush::from_rate(8.0, 9000.0, sr)], lofi, hiss,
            lp: [Svf::with(lp_f.max(1000.0), 0.7, sr), Svf::with(lp_f.max(1000.0), 0.7, sr)], use_lp: lp_f > 0.0,
            gain: tp.gain, trim,
            left: (life_s * sr) as i64,
            fade: Fade::new(),
            gl, gr,
        }
    }
}

impl Hit for SnareHit {
    #[inline]
    fn tick(&mut self) -> (f32, f32) {
        // Ton
        self.e0 *= self.k0;
        let pf = 1.0 + self.pa * self.e0;
        self.ph1 += self.f1 * pf * self.inv_sr;
        if self.ph1 >= 1.0 { self.ph1 -= 1.0; }
        let mut tone = 0.0;
        if self.g1 > 0.0 { tone += sinp(self.ph1) * self.g1; }
        if self.g2 > 0.0 {
            self.ph2 += self.f2 * pf * self.inv_sr;
            if self.ph2 >= 1.0 { self.ph2 -= 1.0; }
            tone += sinp(self.ph2) * self.g2;
        }
        if self.tdrive > 1.0 { tone = sat(tone, self.tdrive); }
        let te = self.te;
        self.te *= self.tk;
        let mut body = tone * te;
        if self.mg > 0.0 { body += self.modal.tick() * self.mg; }

        // noise envelope
        if self.natt < 1.0 { self.natt = (self.natt + self.natt_inc).min(1.0); }
        let mut namp;
        if self.clap {
            if self.bi < self.nb && self.t >= self.bursts[self.bi] {
                self.cenv = self.bg[self.bi];
                self.ck = if self.bi + 1 == self.nb { self.ck } else { self.ck_fast };
                self.bi += 1;
            }
            // intermediate bursts decay quickly, the last one with the reverb decay
            let kk = if self.bi == self.nb { self.ck } else { self.ck_fast };
            self.cenv *= kk;
            namp = self.cenv * self.g_1;
        } else {
            namp = self.natt * (self.g_1 * self.e1 + self.g_2 * self.e2);
            if self.nhold > 0 { self.nhold -= 1; } else { self.e1 *= self.k1; self.e2 *= self.k2; }
            if self.gated { namp *= self.genv.tick(); }
            if self.rattle { namp *= 0.55 + 0.45 * te.min(1.0); }
        }
        if self.rev_n > 0 {
            // run-up until `rev_n`, then 4 ms fade-out (peak exactly at the end of the run-up)
            let x = self.t as f32 / self.rev_n as f32;
            namp = if self.t < self.rev_n { x * x * x.sqrt() } else { (1.0 - (self.t - self.rev_n) as f32 / (0.004 * self.sr)).max(0.0) } * self.g_1;
        }
        if self.t == self.flam_at {
            self.e0 = 1.0; self.te += 0.4; self.e1 += 0.4; self.e2 += 0.4; self.click = Env::new(self.sr, 0.0002, 0.0, 0.0015);
        }
        self.t = self.t.wrapping_add(1);

        // Stereo-Rauschen
        let c = self.noise.white();
        let nl = self.noise.white();
        let nr = self.noise.white();
        let inl = self.wc * c + self.ws * nl;
        let inr = self.wc * c + self.ws * nr;
        let hl = self.hp[0].hp(inl);
        let hr = self.hp[1].hp(inr);
        let bl = if self.bp_g > 0.0 { self.bp[0].bp(inl) } else { 0.0 };
        let br = if self.bp_g > 0.0 { self.bp[1].bp(inr) } else { 0.0 };
        let mut xl = hl * self.hp_g + bl * self.bp_g;
        let mut xr = hr * self.hp_g + br * self.bp_g;
        xl *= namp;
        xr *= namp;
        // Klick
        let ce = self.click.tick();
        if ce > 1e-4 && self.click_g > 0.0 {
            let k = self.cf.hp(self.noise.white()) * ce * self.click_g;
            xl += k;
            xr += k;
        }
        xl += body;
        xr += body;
        // with heavy distortion velocity acts through the characteristic curve (otherwise it would be clipped away)
        let late = self.drive >= 3.0;
        if !late { xl *= self.gain; xr *= self.gain; }
        if self.drive > 1.0 { xl = sat(xl, self.drive); xr = sat(xr, self.drive); }
        if late { xl *= self.gain; xr *= self.gain; }
        if self.lofi {
            xl = self.crush[0].tick(xl) + self.hiss * self.noise.white() * te.min(1.0);
            xr = self.crush[1].tick(xr) + self.hiss * self.noise.white() * te.min(1.0);
        }
        if self.use_lp { xl = self.lp[0].lp(xl); xr = self.lp[1].lp(xr); }
        let f = self.trim * self.fade.tick();
        self.left -= 1;
        (xl * f * self.gl, xr * f * self.gr)
    }
    fn alive(&self) -> bool { self.left > 0 && !self.fade.dead() }
    fn choke(&mut self, secs: f32) { self.fade.start(secs, self.sr); }
}

pub struct Snare { sr: f32, pool: Pool<SnareHit, 10>, post: Post, counter: u32 }
impl Snare {
    pub fn new(sr: f32) -> Self { Snare { sr, pool: Pool::new(), post: Post::new(sr), counter: 0 } }
}
impl Source for Snare {
    fn trigger(&mut self, ctx: &Ctx, puck: &Puck, p: &Params, ev: &NoteEvent) {
        if ev.off { return; }
        self.counter = self.counter.wrapping_add(1);
        let mut tp = Tp::new(self.sr, ctx, puck, ev, self.counter);
        let v = variant_l(p.c, lv::SNARE, SNARE_VARIANTS, puck);
        let hit = SnareHit::new(&mut tp, p.b, v, p.c);
        self.pool.start(ev.offset, hit);
    }
    fn render(&mut self, _ctx: &Ctx, puck: &Puck, _p: &Params, l: &mut [f32], r: &mut [f32]) {
        self.post.configure(puck);
        self.pool.render(l, r, &mut self.post);
    }
    fn silence(&mut self) { self.pool.clear(); }
    fn active(&self) -> bool { self.pool.active() }
}
// ================================================================================================ HAT
/// Appended variants (only through `ex.var`), `c` = character (0 = basic sound): tight closed brightness, open sizzle shimmer,
/// cabasa sharpness, ride bell pitch, gate hat length of the gate.
pub const HAT_VARIANTS: usize = 13;
pub const HAT_NAMES: [&str; HAT_VARIANTS] = [
    "808 (metallisch)", "909 (metallisch)", "Rausch-Hat", "Trap-Tick", "Shaker", "Ride", "Lo-Fi", "Pedal-Chick",
    "Tight-Closed", "Open-Sizzle", "Cabasa", "Ride-Bell", "Gate-Hat",
];
const BELL_R: [f32; 6] = [1.0, 2.41, 3.98, 5.52, 7.20, 9.10];
const BELL_A: [f32; 6] = [0.60, 0.45, 0.35, 0.25, 0.18, 0.12];
const BELL_T: [f32; 6] = [1.0, 0.75, 0.55, 0.42, 0.33, 0.25];
const HAT_808: [f32; 6] = [205.3, 304.4, 369.6, 522.7, 540.0, 800.0];
const HAT_909: [f32; 6] = [263.0, 400.0, 421.0, 474.0, 587.0, 845.0];
const RIDE_R: [f32; 10] = [1.0, 1.40, 1.93, 2.53, 3.12, 3.97, 4.65, 5.62, 6.70, 8.30];
const RIDE_A: [f32; 10] = [0.50, 0.40, 0.45, 0.40, 0.35, 0.30, 0.25, 0.20, 0.15, 0.10];
const RIDE_T: [f32; 10] = [1.0, 0.85, 0.80, 0.70, 0.60, 0.50, 0.45, 0.40, 0.33, 0.28];

pub struct HatHit {
    v: u8,
    sr: f32,
    sq: [Square; 6], fr: [f32; 6], metal_g: f32, nmetal: bool,
    noise: Noise, ng: f32, wc: f32, ws: f32,
    hp: [Svf; 2], hp2: [Svf; 2], bp: [Svf; 2], mhp: Svf, mbp: Svf, nbp_g: f32, nhp_g: f32,
    env: Env, bur: f32, bur_k: f32, bur_g: f32,
    lobe_at: u32, lobe: Env, lobe_g: f32,
    modal: Modal<10>, modal_g: f32,
    gate: Env, gate_on: bool,
    click: Env, cf: Svf, click_g: f32,
    thump: Env, tph: f32, tf: f32, thump_g: f32,
    crush: [Crush; 2], lofi: bool,
    t: u32,
    gain: f32, trim: f32,
    left: i64,
    fade: Fade,
    gl: f32, gr: f32,
}

impl HatHit {
    /// `ch` (0…1): character control `c` of the appended variants (from index 8), otherwise without effect
    pub fn new(tp: &mut Tp, b: f32, v: usize, ch: f32) -> HatHit {
        let sr = tp.sr;
        let b = b.clamp(0.0, 1.0);
        let ch = ch.clamp(0.0, 1.0);
        let is_ride = matches!(v, 5 | 11);
        let mut gate_s = 0.0f32;
        let mut lobe_s = 0.045f32;
        let open = b.powf(1.6);
        let dec = tp.dec * (1.0 + tp.jit(0.05));
        let vb = 0.85 + 0.3 * tp.vel;
        let mut tn = tp.tune;
        let mut t60 = lerp(0.035, 0.75, open);
        let mut fr = HAT_808;
        let (mut metal_g, mut nhp_g, mut nbp_g) = (0.0f32, 0.0f32, 0.0f32);
        let (mut hp_f, mut bp_f, mut bp_q) = (7000.0f32, 9000.0f32, 0.6f32);
        let (mut wid, mut trim) = (0.5f32, 0.9f32);
        let (mut att, mut bur_g, mut click_g) = (0.0008f32, 0.45f32, 0.0f32);
        let (mut lobe_g, mut modal_g, mut thump_g) = (0.0f32, 0.0f32, 0.0f32);
        let mut lofi = false;
        let mut modal = Modal::<10>::new();
        let mut ride_rd = 1.0;
        match v {
            0 => { metal_g = 2.1; hp_f = 7200.0; nhp_g = 0.0; trim = 1.3; } // trim +3.7 dB: the 808 hat was 5…9 dB below its neighbours (QA A2)
            1 => { fr = HAT_909; metal_g = 2.4; hp_f = 7800.0; nhp_g = 0.6; t60 *= 1.2; trim = 0.85; wid = 0.4; }
            2 => { nhp_g = 1.0; hp_f = 7500.0; wid = 0.7; bur_g = 0.35; trim = 0.78; } // +1.6 dB: the noise hat was the lowest
            3 => { for f in fr.iter_mut() { *f *= 2.1; } tn *= 1.0 + 0.04 * tp.ri as f32; metal_g = 2.8; hp_f = 8800.0; t60 = 0.015 + 0.12 * b; bur_g = 0.6; click_g = 0.35; trim = 0.85; }
            4 => { nbp_g = 1.4; bp_f = 6200.0; bp_q = 0.8; nhp_g = 0.0; hp_f = 2500.0; att = 0.008; t60 = 0.07 + 0.30 * b; wid = 0.9; lobe_g = 0.5; bur_g = 0.0; trim = 0.9; }
            5 => {
                ride_rd = lerp(0.6, 1.6, b);
                modal_g = 1.0; nhp_g = 0.22; hp_f = 5500.0; t60 = ride_rd * 0.6; wid = 0.7; click_g = 0.5; bur_g = 0.0; att = 0.0004; trim = 0.65;
            }
            6 => { nhp_g = 1.0; hp_f = 6000.0; lofi = true; wid = 0.3; bur_g = 0.3; trim = 0.95; }
            7 => { metal_g = 0.5; nbp_g = 1.1; bp_f = 2800.0; bp_q = 1.2; nhp_g = 0.0; hp_f = 4200.0; t60 = 0.04 + 0.04 * b; thump_g = 0.3; bur_g = 0.0; trim = 0.9; wid = 0.3; }
            // Tight-Closed: sehr kurzes, helles Closed-Hat; ch = Helligkeit (Hochpass 8,5…11 kHz)
            8 => { for f in fr.iter_mut() { *f *= 1.35; } metal_g = 2.4; hp_f = lerp(8500.0, 11000.0, ch); nhp_g = 0.5; t60 = 0.012 + 0.035 * b; bur_g = 0.5; click_g = 0.2; trim = 1.3; wid = 0.4; }
            // open sizzle: long open hat with a floating hiss (second wave after 45 ms); ch = shimmer
            9 => { fr = HAT_909; metal_g = 1.8; nhp_g = 0.8; hp_f = 7000.0; t60 = lerp(0.4, 1.5, open); bur_g = 0.15; lobe_g = lerp(0.1, 0.55, ch); trim = 0.6; wid = 0.7; }
            // cabasa: string of beads – sharp "tsch-ka", two waves; is not choked; ch = sharpness
            10 => { nbp_g = 1.2; bp_f = lerp(6000.0, 9500.0, ch); bp_q = 0.9; nhp_g = 0.5; hp_f = 5000.0; att = 0.003; t60 = 0.05 + 0.12 * b; wid = 0.9; lobe_g = 0.45; lobe_s = 0.02; bur_g = 0.0; click_g = 0.25; trim = 1.0; }
            // ride bell: bright, long bell strike on the ride; ch = pitch (×1…1.4)
            11 => { ride_rd = lerp(0.8, 1.9, b); modal_g = 1.0; nhp_g = 0.1; hp_f = 7000.0; t60 = ride_rd * 0.6; wid = 0.7; click_g = 0.7; bur_g = 0.0; att = 0.0004; trim = 0.6; }
            // gate hat: noise and metal cut off hard; ch = gate length (40…220 ms)
            12 => { metal_g = 1.2; nhp_g = 0.9; hp_f = 6500.0; gate_s = lerp(0.04, 0.22, ch); bur_g = 0.0; att = 0.0005; t60 = 0.02; trim = 0.5; wid = 0.8; }
            _ => {}
        }
        let accent = tp.accent;
        if accent { t60 *= 1.2; metal_g *= 1.15; nhp_g *= 1.15; }
        if tp.slide && !is_ride { t60 *= 2.0; }
        let t60 = (t60 * dec).clamp(0.01, 2.2);
        let hold = tp.hold.min(3.0) + gate_s;
        let mut sq = [Square::new(0.0); 6];
        for (i, q) in sq.iter_mut().enumerate() { q.ph = tp.rng.f01() * (i as f32 * 0.17 + 0.3); q.ph -= q.ph.floor(); }
        for f in fr.iter_mut() { *f *= tn * (1.0 + tp.jit(0.004)); }
        if v == 5 {
            let f0 = 410.0 * tn;
            for i in 0..10 {
                modal.set(i, f0 * RIDE_R[i] * (1.0 + tp.jit(0.005)), RIDE_A[i] * 0.55, RIDE_T[i] * ride_rd * dec, tp.rng.f01(), sr);
            }
        }
        if v == 11 {
            let f0 = 640.0 * tn * lerp(1.0, 1.4, ch);
            for i in 0..6 {
                modal.set(i, f0 * BELL_R[i] * (1.0 + tp.jit(0.005)), BELL_A[i] * 0.75, BELL_T[i] * ride_rd * dec, 0.0, sr);
            }
        }
        let wid = tp.wid.unwrap_or(wid);
        let (gl, gr) = pan_gains(tp.pan);
        let seed = tp.rng.u32();
        let gate_on = hold > 0.0 && is_ride;
        let life_s = if is_ride { ride_rd * dec * 1.6 + 0.1 } else { t60 * 1.6 + 0.05 } + hold;
        let mk = |f: f32, q: f32| Svf::with(f, q, sr);
        let hpf = hp_f * vb;
        HatHit {
            v: v as u8, sr,
            sq, fr, metal_g, nmetal: metal_g > 0.0,
            noise: Noise::new(seed, sr), ng: 1.0, wc: (1.0 - wid).sqrt(), ws: wid.sqrt(),
            hp: [mk(hpf, 0.7), mk(hpf, 0.7)], hp2: [mk(hpf, 0.7), mk(hpf, 0.7)], bp: [mk(bp_f * vb, bp_q), mk(bp_f * vb, bp_q)],
            mhp: mk(hpf, 0.8), mbp: mk(if v == 7 { 4200.0 } else { bp_f }, if v == 7 { 0.8 } else { 0.6 }),
            nbp_g, nhp_g,
            env: Env::new(sr, att, hold, t60).rel(sr, 0.012), bur: 1.0, bur_k: decay_k(0.018, sr), bur_g,
            lobe_at: (lobe_s * sr) as u32, lobe: Env::new(sr, 0.010, 0.0, t60 * 0.8), lobe_g,
            modal, modal_g,
            gate: Env::new(sr, 0.0005, hold, 4.0).rel(sr, 0.06), gate_on,
            click: Env::new(sr, 0.0002, 0.0, 0.0012), cf: mk(4500.0 * vb, 0.8), click_g: click_g * (0.4 + 0.6 * tp.vel) * 2.0,
            thump: Env::new(sr, 0.0005, 0.0, 0.025), tph: 0.0, tf: 130.0, thump_g,
            crush: [Crush::from_rate(6.0, 12_000.0, sr), Crush::from_rate(6.0, 12_000.0, sr)], lofi,
            t: 0,
            gain: tp.gain, trim,
            left: (life_s * sr) as i64,
            fade: Fade::new(),
            gl, gr,
        }
    }
    /// Do hits of this variant belong to the choke group (one hi-hat foot)?
    pub fn chokes(v: usize) -> bool { !matches!(v, 4 | 5 | 10 | 11) }
}

impl Hit for HatHit {
    #[inline]
    fn tick(&mut self) -> (f32, f32) {
        let sr = self.sr;
        let mut e = self.env.tick();
        if self.bur_g > 0.0 {
            e *= 1.0 - self.bur_g + self.bur_g * self.bur;
            self.bur *= self.bur_k;
        }
        if self.lobe_g > 0.0
            && self.t >= self.lobe_at { e += self.lobe_g * self.lobe.tick(); }
        self.t = self.t.wrapping_add(1);
        // Metall (sechs Rechtecke, PolyBLEP)
        let mut m = 0.0;
        if self.nmetal {
            for i in 0..6 { m += self.sq[i].tick(self.fr[i], sr); }
            m *= 1.0 / 6.0 * 2.2;
            if self.v == 7 { m = self.mbp.bp(m); } else { m = self.mhp.hp(m); }
            m *= self.metal_g;
        }
        // Rauschen
        let c = self.noise.white();
        let nl = self.noise.white();
        let nr = self.noise.white();
        let inl = self.wc * c + self.ws * nl;
        let inr = self.wc * c + self.ws * nr;
        let (mut xl, mut xr);
        if self.lofi {
            let a = self.crush[0].tick(inl);
            let b = self.crush[1].tick(inr);
            xl = self.hp[0].hp(a) * self.nhp_g;
            xr = self.hp[1].hp(b) * self.nhp_g;
        } else if self.nhp_g > 0.0 {
            let a = self.hp2[0].hp(self.hp[0].hp(inl));
            let b = self.hp2[1].hp(self.hp[1].hp(inr));
            xl = a * self.nhp_g;
            xr = b * self.nhp_g;
        } else { xl = 0.0; xr = 0.0; }
        if self.nbp_g > 0.0 {
            let (a, b) = (self.bp[0].bp(inl), self.bp[1].bp(inr));
            xl += a * self.nbp_g;
            xr += b * self.nbp_g;
        }
        let mut gl = 1.0;
        if self.gate_on { gl = self.gate.tick(); }
        let (mut ml, mut mr) = (m, m);
        if self.modal_g > 0.0 {
            let (a, b) = self.modal.tick_split();
            ml += (a * 0.85 + b * 0.45) * self.modal_g * gl;
            mr += (b * 0.85 + a * 0.45) * self.modal_g * gl;
        }
        let mut cl = 0.0;
        if self.click_g > 0.0 {
            let ce = self.click.tick();
            if ce > 1e-4 { cl = self.cf.hp(self.noise.white()) * ce * self.click_g; }
        }
        let mut th = 0.0;
        if self.thump_g > 0.0 {
            let te = self.thump.tick();
            self.tph += self.tf / sr;
            if self.tph >= 1.0 { self.tph -= 1.0; }
            th = sinp(self.tph) * te * self.thump_g;
        }
        let f = self.gain * self.trim * self.fade.tick();
        let (outl, outr);
        if matches!(self.v, 5 | 11) {
            // ride: modal part unenveloped (own decay times), noise with envelope
            outl = (xl * e * gl + ml + cl) * f;
            outr = (xr * e * gl + mr + cl) * f;
        } else {
            outl = ((xl + ml) * e + cl + th) * f;
            outr = ((xr + mr) * e + cl + th) * f;
        }
        self.left -= 1;
        (outl * self.gl, outr * self.gr)
    }
    fn alive(&self) -> bool {
        self.left > 0 && !self.fade.dead() && !(!matches!(self.v, 5 | 11) && self.env.dead() && self.t > (0.06 * self.sr) as u32)
    }
    fn choke(&mut self, secs: f32) { self.fade.start(secs, self.sr); }
}

pub struct HatSrc { sr: f32, pool: Pool<HatHit, 12>, post: Post, counter: u32 }
impl HatSrc {
    pub fn new(sr: f32) -> Self { HatSrc { sr, pool: Pool::new(), post: Post::new(sr), counter: 0 } }
}
impl Source for HatSrc {
    fn trigger(&mut self, ctx: &Ctx, puck: &Puck, p: &Params, ev: &NoteEvent) {
        if ev.off { return; }
        self.counter = self.counter.wrapping_add(1);
        let mut tp = Tp::new(self.sr, ctx, puck, ev, self.counter);
        let v = variant_l(p.c, lv::HAT, HAT_VARIANTS, puck);
        // one hi-hat foot: every new hit chokes sounding ones (not with slide = sizzle, not with shaker/ride)
        if HatHit::chokes(v) && !ev.slide { self.pool.choke_all(ev.offset, 0.010); }
        let hit = HatHit::new(&mut tp, p.b, v, p.c);
        self.pool.start(ev.offset, hit);
    }
    fn render(&mut self, _ctx: &Ctx, puck: &Puck, _p: &Params, l: &mut [f32], r: &mut [f32]) {
        self.post.configure(puck);
        self.pool.render(l, r, &mut self.post);
    }
    fn silence(&mut self) { self.pool.clear(); }
    fn active(&self) -> bool { self.pool.active() }
}

#[allow(unused)]
const _T: f32 = TAU;

#[cfg(test)]
mod tests {
    use super::super::noise::NOISE_VARIANTS;
    use super::super::perc::PERC_VARIANTS;
    use super::*;

    const TYPES: [(&str, usize); 5] = [("kick", KICK_VARIANTS), ("snare", SNARE_VARIANTS), ("hat", HAT_VARIANTS), ("perc", PERC_VARIANTS), ("noise", NOISE_VARIANTS)];

    fn ctx(sr: f32, rng: u32) -> Ctx {
        Ctx { sr, bpm: 120.0, step_secs: 0.125, key: 0, scale: "minor".into(), prog_shift: 0, bar: 0, step_global: 0, playing: true, rng }
    }
    fn ev(vel: f32) -> NoteEvent {
        NoteEvent { offset: 0, step: Some(0), note: 60.0, velocity: vel, accent: false, slide: false, hold_frames: 0, ratchet: (0, 1), off: false }
    }
    /// puck with variant `var`: original variants through the bands of `c` (like old scenes), appended ones through `ex.var`
    fn mkpuck(ty: &str, var: usize, _nvar: usize, b: f32) -> Puck {
        let mut puck = Puck::new(1, ty, 0.0, 0.0);
        let legacy = lv::count(ty);
        if var < legacy { puck.c = (var as f32 + 0.5) / legacy as f32; } else { puck.c = 0.0; puck.ex.insert("var".into(), serde_json::json!(var)); }
        puck.b = b;
        puck
    }
    /// renders `secs` seconds; events at absolute frames, in blocks of size `block`
    fn render_p(puck: &Puck, sr: f32, rng: u32, secs: f32, evs: &[(usize, NoteEvent)], block: usize) -> (Vec<f32>, Vec<f32>, bool) {
        let mut src = create(&puck.ty, sr).unwrap();
        let p = Params { a: puck.a, b: puck.b, c: puck.c, level: 0.8 };
        let c = ctx(sr, rng);
        let total = (secs * sr) as usize;
        let (mut l, mut r) = (vec![0.0f32; total], vec![0.0f32; total]);
        let mut pos = 0;
        while pos < total {
            let end = (pos + block).min(total);
            for (f, e) in evs {
                if *f >= pos && *f < end {
                    let mut e = e.clone();
                    e.offset = *f - pos;
                    src.trigger(&c, puck, &p, &e);
                }
            }
            src.render(&c, puck, &p, &mut l[pos..end], &mut r[pos..end]);
            pos = end;
        }
        let active = src.active();
        (l, r, active)
    }
    fn peak(l: &[f32], r: &[f32]) -> f32 { l.iter().chain(r.iter()).fold(0.0f32, |a, x| a.max(x.abs())) }
    fn check_ok(name: &str, l: &[f32], r: &[f32], sr: f32, active: bool) {
        assert!(l.iter().chain(r.iter()).all(|x| x.is_finite()), "{name}: NaN/Inf");
        let pk = peak(l, r);
        assert!(pk > 0.02, "{name}: leer (Spitze {pk})");
        assert!(pk <= 1.2, "{name}: Spitze {pk} > 1,2");
        let tail = (0.5 * sr) as usize;
        let tp = peak(&l[l.len() - tail..], &r[r.len() - tail..]);
        assert!(tp < 0.003 && tp < pk * 0.01, "{name}: Schwanz klingt nicht ab ({tp} bei Spitze {pk})");
        assert!(!active, "{name}: active() nach dem Ausklingen noch wahr");
    }

    #[test]
    fn jede_variante_rendert_sauber() {
        for sr in [44100.0f32, 48000.0, 96000.0] {
            for (ty, n) in TYPES {
                for v in 0..n {
                    for b in [0.1f32, 0.5, 0.95] {
                        let puck = mkpuck(ty, v, n, b);
                        let (l, r, act) = render_p(&puck, sr, 7, 7.0, &[(100, ev(0.9))], 256);
                        check_ok(&format!("{ty} v{v} b{b} @{sr}"), &l, &r, sr, act);
                    }
                }
            }
        }
    }

    #[test]
    fn deterministisch_und_humanize() {
        for (ty, n) in TYPES {
            for v in 0..n {
                let puck = mkpuck(ty, v, n, 0.4);
                let evs = [(50, ev(0.8)), (6000, ev(0.6))];
                let (a, _, _) = render_p(&puck, 48000.0, 42, 1.5, &evs, 200);
                let (b, _, _) = render_p(&puck, 48000.0, 42, 1.5, &evs, 200);
                assert!(a == b, "{ty} v{v}: nicht deterministisch");
                let (c, _, _) = render_p(&puck, 48000.0, 43, 1.5, &evs, 200);
                assert!(a != c, "{ty} v{v}: anderer rng ergibt identischen Klang (kein Humanize)");
                // humanize off: the same sound is not required, but remains valid
                let mut p0 = puck.clone();
                p0.ex.insert("hum".into(), serde_json::json!(0.0));
                let (d, e, _) = render_p(&p0, 48000.0, 5, 1.5, &evs, 200);
                assert!(d.iter().chain(e.iter()).all(|x| x.is_finite()));
            }
        }
    }

    #[test]
    fn blockgroesse_ist_egal() {
        for (ty, n) in TYPES {
            for v in 0..n {
                let puck = mkpuck(ty, v, n, 0.4);
                let evs = [(300, ev(0.8))];
                let (a, _, _) = render_p(&puck, 48000.0, 3, 1.0, &evs, 64);
                let (b, _, _) = render_p(&puck, 48000.0, 3, 1.0, &evs, 1000);
                let (c, _, _) = render_p(&puck, 48000.0, 3, 1.0, &evs, 333);
                let d1 = a.iter().zip(&b).fold(0.0f32, |m, (x, y)| m.max((x - y).abs()));
                let d2 = a.iter().zip(&c).fold(0.0f32, |m, (x, y)| m.max((x - y).abs()));
                assert!(d1 < 1e-5 && d2 < 1e-5, "{ty} v{v}: Blockgröße ändert den Klang ({d1}, {d2})");
            }
        }
    }

    #[test]
    fn varianten_klingen_verschieden() {
        for (ty, n) in TYPES {
            let outs: Vec<Vec<f32>> = (0..n).map(|v| render_p(&mkpuck(ty, v, n, 0.4), 48000.0, 1, 0.5, &[(0, ev(0.9))], 512).0).collect();
            for i in 0..n {
                for j in i + 1..n {
                    let d = outs[i].iter().zip(&outs[j]).fold(0.0f32, |m, (x, y)| m.max((x - y).abs()));
                    assert!(d > 0.02, "{ty}: Varianten {i} und {j} klingen gleich");
                }
            }
        }
    }

    #[test]
    fn anschlag_akzent_ratchet_hold_slide() {
        for (ty, n) in TYPES {
            for v in 0..n {
                let puck = mkpuck(ty, v, n, 0.5);
                let mut quiet = ev(0.3);
                quiet.velocity = 0.3;
                let (a, ar, _) = render_p(&puck, 48000.0, 1, 1.0, &[(10, quiet)], 256);
                let (b, br, _) = render_p(&puck, 48000.0, 1, 1.0, &[(10, ev(1.0))], 256);
                if !matches!(ty, "noise") || v < 7 {
                    assert!(peak(&b, &br) > peak(&a, &ar) * 1.2, "{ty} v{v}: Anschlagstärke wirkt nicht");
                }
                let mut e = ev(0.9);
                e.accent = true;
                e.slide = true;
                e.hold_frames = 6000;
                let evs = [(0, e.clone()), (4000, NoteEvent { ratchet: (1, 3), ..e.clone() }), (4500, NoteEvent { ratchet: (2, 3), ..ev(0.9) })];
                let (l, r, _) = render_p(&puck, 48000.0, 9, 8.0, &evs, 300);
                assert!(l.iter().chain(r.iter()).all(|x| x.is_finite()), "{ty} v{v}");
                assert!(peak(&l, &r) <= 1.2 && peak(&l, &r) > 0.02, "{ty} v{v}: Spitze {}", peak(&l, &r));
                assert!(peak(&l[l.len() - 24000..], &r[r.len() - 24000..]) < 0.003, "{ty} v{v}: kein Ausklingen mit Hold/Slide");
            }
        }
    }

    #[test]
    fn viele_gleichzeitige_schlaege_bleiben_begrenzt() {
        for (ty, n) in TYPES {
            let puck = mkpuck(ty, 0, n, 0.5);
            let evs: Vec<(usize, NoteEvent)> = (0..40).map(|i| (i * 20, ev(1.0))).collect();
            let (l, r, _) = render_p(&puck, 48000.0, 2, 4.0, &evs, 128);
            assert!(l.iter().chain(r.iter()).all(|x| x.is_finite()));
            assert!(peak(&l, &r) <= 1.2, "{ty}: Spitze {}", peak(&l, &r));
        }
    }

    #[test]
    fn ex_schluessel_kit_sat_var_pan() {
        for (ty, n) in TYPES {
            let base = mkpuck(ty, 0, n, 0.4);
            let (ref_l, _, _) = render_p(&base, 48000.0, 1, 1.0, &[(0, ev(0.9))], 256);
            for kit in 1..=3 {
                let mut p = base.clone();
                p.ex.insert("kit".into(), serde_json::json!(kit));
                let (l, r, _) = render_p(&p, 48000.0, 1, 3.0, &[(0, ev(0.9))], 256);
                check_ok(&format!("{ty} kit{kit}"), &l, &r, 48000.0, false);
                let d = l[..48000].iter().zip(&ref_l).fold(0.0f32, |m, (x, y)| m.max((x - y).abs()));
                assert!(d > 0.01, "{ty}: kit {kit} ändert nichts");
            }
            let mut p = base.clone();
            p.ex.insert("sat".into(), serde_json::json!(0.8));
            let (l, r, _) = render_p(&p, 48000.0, 1, 6.0, &[(0, ev(0.9))], 256);
            check_ok(&format!("{ty} sat"), &l, &r, 48000.0, false);
            // an explicit variant overrides c
            let mut p = base.clone();
            p.c = 0.0;
            p.ex.insert("var".into(), serde_json::json!(n - 1));
            let (a, _, _) = render_p(&p, 48000.0, 1, 0.5, &[(0, ev(0.9))], 256);
            let (b, _, _) = render_p(&mkpuck(ty, n - 1, n, 0.4), 48000.0, 1, 0.5, &[(0, ev(0.9))], 256);
            assert!(a == b, "{ty}: ex.var überschreibt c nicht");
            // Pan ganz links: rechts (fast) stumm
            let mut p = base.clone();
            p.ex.insert("pan".into(), serde_json::json!(-1.0));
            let (l, r, _) = render_p(&p, 48000.0, 1, 0.5, &[(0, ev(0.9))], 256);
            assert!(peak(&r, &r) < peak(&l, &l) * 0.05 + 1e-4, "{ty}: Pan links");
        }
    }

    #[test]
    fn note_off_stumm_silence_und_note_nur_bei_perc_noise() {
        for (ty, n) in TYPES {
            let puck = mkpuck(ty, 0, n, 0.4);
            let mut off = ev(0.9);
            off.off = true;
            let (l, r, act) = render_p(&puck, 48000.0, 1, 0.3, &[(0, off)], 256);
            assert!(peak(&l, &r) == 0.0 && !act, "{ty}: Note-Off löst aus");
            // silence
            let mut src = create(ty, 48000.0).unwrap();
            let p = Params { a: 0.5, b: 0.4, c: puck.c, level: 0.8 };
            src.trigger(&ctx(48000.0, 1), &puck, &p, &ev(0.9));
            assert!(src.active());
            src.silence();
            assert!(!src.active());
            let (mut l, mut r) = (vec![0.0; 512], vec![0.0; 512]);
            src.render(&ctx(48000.0, 1), &puck, &p, &mut l, &mut r);
            assert!(peak(&l, &r) == 0.0);
        }
        // zero-crossing rate of the tom: higher note → higher pitch; the kick ignores the note
        let zc = |l: &[f32]| l.windows(2).filter(|w| (w[0] < 0.0) != (w[1] < 0.0)).count();
        let mut tom = mkpuck("perc", 0, PERC_VARIANTS, 0.4);
        tom.notes = Some(vec![Some(0); 16]);
        let (lo, _, _) = render_p(&tom, 48000.0, 1, 0.3, &[(0, NoteEvent { note: 60.0, ..ev(0.9) })], 256);
        let (hi, _, _) = render_p(&tom, 48000.0, 1, 0.3, &[(0, NoteEvent { note: 72.0, ..ev(0.9) })], 256);
        assert!(zc(&hi) as f32 > zc(&lo) as f32 * 1.5, "Perc folgt der Note nicht ({} vs {})", zc(&hi), zc(&lo));
        let mut kick = mkpuck("kick", 0, KICK_VARIANTS, 0.4);
        kick.notes = Some(vec![Some(0); 16]);
        let (k1, _, _) = render_p(&kick, 48000.0, 1, 0.3, &[(0, NoteEvent { note: 60.0, ..ev(0.9) })], 256);
        let (k2, _, _) = render_p(&kick, 48000.0, 1, 0.3, &[(0, NoteEvent { note: 72.0, ..ev(0.9) })], 256);
        assert_eq!(k1, k2, "Kick darf nicht auf die Note reagieren");
        // without a set degree perc stays unchanged
        let plain = mkpuck("perc", 0, PERC_VARIANTS, 0.4);
        let (p1, _, _) = render_p(&plain, 48000.0, 1, 0.3, &[(0, NoteEvent { note: 60.0, ..ev(0.9) })], 256);
        let (p2, _, _) = render_p(&plain, 48000.0, 1, 0.3, &[(0, NoteEvent { note: 72.0, ..ev(0.9) })], 256);
        assert_eq!(p1, p2, "Perc ohne gesetzte Notenstufe soll die Note ignorieren");
    }

    #[test]
    fn hat_choke_schneidet_offenes_hat_ab() {
        let open = mkpuck("hat", 2, HAT_VARIANTS, 1.0);
        let sr = 48000.0;
        let (single, _, _) = render_p(&open, sr, 1, 1.0, &[(0, ev(0.9))], 256);
        // second hit at 100 ms with slide (no choke) against a normal second hit: hold makes it short
        let mut closing = ev(0.9);
        closing.hold_frames = 400;
        let (chk, _, _) = render_p(&open, sr, 1, 1.0, &[(0, ev(0.9)), (4800, closing)], 256);
        let e = |x: &[f32]| x.iter().map(|v| v * v).sum::<f32>();
        // after the second hit (held only 8 ms) the open tail is gone
        
        assert!(e(&chk[12000..40000]) < e(&single[12000..40000]) * 0.2, "Choke/Hold schließt das Hat nicht");
    }

    // ---------------------------------------------------------------- measurements (sound variant revision)
    /// metrics of a variant (mono mix, 48 kHz, hit at frame 100, velocity 0.9)
    struct M { peak: f32, rms300_db: f32, centroid: f32, t30: f32, dc: f32, start: f32, end: f32, secs: f32 }
    fn fft_power(x: &[f32]) -> Vec<f32> {
        // simple radix-2 FFT (length a power of two), power of the first half
        let n = x.len();
        let mut re: Vec<f64> = x.iter().enumerate().map(|(i, v)| *v as f64 * (0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / n as f64).cos())).collect();
        let mut im = vec![0.0f64; n];
        let mut j = 0;
        for i in 1..n { let mut bit = n >> 1; while j & bit != 0 { j ^= bit; bit >>= 1; } j ^= bit; if i < j { re.swap(i, j); im.swap(i, j); } }
        let mut len = 2;
        while len <= n {
            let ang = -std::f64::consts::TAU / len as f64;
            let (wr, wi) = (ang.cos(), ang.sin());
            for i in (0..n).step_by(len) {
                let (mut cr, mut ci) = (1.0f64, 0.0f64);
                for k in 0..len / 2 {
                    let (ur, ui) = (re[i + k], im[i + k]);
                    let (vr, vi) = (re[i + k + len / 2] * cr - im[i + k + len / 2] * ci, re[i + k + len / 2] * ci + im[i + k + len / 2] * cr);
                    re[i + k] = ur + vr; im[i + k] = ui + vi;
                    re[i + k + len / 2] = ur - vr; im[i + k + len / 2] = ui - vi;
                    let t = cr * wr - ci * wi; ci = cr * wi + ci * wr; cr = t;
                }
                len = len; // (length stays until the end of the loop)
            }
            len <<= 1;
        }
        (0..n / 2).map(|i| (re[i] * re[i] + im[i] * im[i]) as f32).collect()
    }
    fn measure(puck: &Puck, vel: f32) -> M {
        let sr = 48000.0f32;
        let (l, r, _) = render_p(puck, sr, 7, 4.0, &[(100, ev(vel))], 256);
        let x: Vec<f32> = l.iter().zip(&r).map(|(a, b)| 0.5 * (a + b)).collect();
        let pk = x.iter().fold(0.0f32, |a, v| a.max(v.abs())).max(1e-9);
        let n300 = (0.3 * sr) as usize;
        let rms = (x[100..100 + n300].iter().map(|v| v * v).sum::<f32>() / n300 as f32).sqrt();
        // spectral centroid of the first 340 ms
        let seg = &x[100..100 + 16384];
        let p = fft_power(seg);
        let (mut num, mut den) = (0.0f64, 0.0f64);
        for (i, v) in p.iter().enumerate().skip(1) { let f = i as f64 * sr as f64 / 16384.0; num += f * *v as f64; den += *v as f64; }
        let centroid = if den > 0.0 { (num / den) as f32 } else { 0.0 };
        // t30: last point in time (after the peak) at which the smoothed envelope (5 ms) is still above peak − 30 dB
        let w = (0.005 * sr) as usize;
        let env: Vec<f32> = x.chunks(w).map(|c| c.iter().fold(0.0f32, |a, v| a.max(v.abs()))).collect();
        let thr = pk * 0.0316;
        let last = env.iter().rposition(|v| *v > thr).unwrap_or(0);
        let t30 = (last * w) as f32 / sr - 100.0 / sr;
        let dc = (x.iter().sum::<f32>() / x.len() as f32).abs() / pk;
        // start: largest jump in the first 2 ms after the hit, relative to the peak (no crack at the onset)
        let start = x[100..100 + 96].windows(2).fold(0.0f32, |a, w| a.max((w[1] - w[0]).abs())) / pk;
        // end: magnitude of the last sample above −90 dB of the peak (no cutting off in the middle of the sound)
        let le = x.iter().rposition(|v| v.abs() > pk * 3.2e-5).unwrap_or(0);
        let end = x[le].abs() / pk;
        M { peak: pk, rms300_db: 20.0 * rms.max(1e-9).log10(), centroid, t30, dc, start, end, secs: le as f32 / sr }
    }

    /// Messtabelle aller Varianten (cargo test -p pt-audio --lib voices::drums::tests::messung -- --ignored --nocapture)
    #[test]
    #[ignore]
    fn messung() {
        for (ty, n) in TYPES {
            for v in 0..n {
                for (b, ch) in [(0.4f32, 0.0f32), (0.4, 1.0)] {
                    if ch > 0.0 && v < lv::count(ty) { continue; }
                    let mut p = mkpuck(ty, v, n, b);
                    if v >= lv::count(ty) { p.c = ch; }
                    let m = measure(&p, 0.9);
                    println!("{ty:6} v{v:<2} {:<20} ch{ch:.0} peak {:.2} rms300 {:6.1} dB cent {:6.0} Hz t30 {:.3} s dc {:.4} start {:.3} end {:.5} len {:.2}", match ty { "kick" => KICK_NAMES[v], "snare" => SNARE_NAMES[v], "hat" => HAT_NAMES[v], "perc" => super::super::perc::PERC_NAMES[v], _ => super::super::noise::NOISE_NAMES[v] }, m.peak, m.rms300_db, m.centroid, m.t30, m.dc, m.start, m.end, m.secs);
                }
            }
        }
    }

    fn name_of(ty: &str, v: usize) -> &'static str {
        match ty { "kick" => KICK_NAMES[v], "snare" => SNARE_NAMES[v], "hat" => HAT_NAMES[v], "perc" => super::super::perc::PERC_NAMES[v], _ => super::super::noise::NOISE_NAMES[v] }
    }
    /// puck with character control `c` (appended variants only) at velocity, depth `b`
    fn mk_ch(ty: &str, v: usize, b: f32, ch: f32) -> Puck {
        let mut p = mkpuck(ty, v, 0, b);
        if v >= lv::count(ty) { p.c = ch; }
        p
    }
    fn median(mut x: Vec<f32>) -> f32 { x.sort_by(|a, b| a.partial_cmp(b).unwrap()); x[x.len() / 2] }

    /// the original names (and with them the order of the variants, on which old scenes depend) stay the same forever
    #[test]
    fn urspruengliche_varianten_bleiben_vorn() {
        let old: [(&str, &[&str]); 5] = [
            ("kick", &["808-Sub", "909", "Techno-Punch", "Akustik", "Hardkick", "Sub-Boom", "Lo-Fi", "Elektro-Tight"]),
            ("snare", &["Analog", "808", "909", "Clap", "Rimshot", "Akustik", "Gated", "Lo-Fi"]),
            ("hat", &["808 (metallisch)", "909 (metallisch)", "Rausch-Hat", "Trap-Tick", "Shaker", "Ride", "Lo-Fi", "Pedal-Chick"]),
            ("perc", &["Tom", "Rimshot", "Cowbell", "Offenes Hat", "Clave", "Conga", "Bongo", "Tamburin", "Woodblock"]),
            ("noise", &["Weiß", "Bandpass (klassisch)", "Rosa", "Braun", "Sweep auf", "Sweep ab", "Riser", "Vinyl-Knistern", "Wind"]),
        ];
        for (ty, names) in old {
            assert_eq!(lv::count(ty), names.len(), "{ty}: Anzahl der ursprünglichen Varianten geändert");
            for (i, n) in names.iter().enumerate() { assert_eq!(name_of(ty, i), *n, "{ty} v{i}"); }
        }
        assert_eq!((KICK_VARIANTS, SNARE_VARIANTS, HAT_VARIANTS, super::super::perc::PERC_VARIANTS, super::super::noise::NOISE_VARIANTS), (14, 14, 13, 16, 14));
    }

    /// `c` chooses only among the original variants (also at the very top, c = 1); appended ones only through `ex.var`
    #[test]
    fn c_waehlt_nur_urspruengliche_varianten() {
        for (ty, n) in TYPES {
            let l = lv::count(ty);
            for v in 0..l {
                let a = render_p(&mkpuck(ty, v, n, 0.4), 48000.0, 1, 0.4, &[(0, ev(0.9))], 256).0;
                for c in [(v as f32 + 0.05) / l as f32, (v as f32 + 0.95) / l as f32] {
                    let mut p = Puck::new(1, ty, 0.0, 0.0);
                    p.b = 0.4; p.c = c.min(0.9999);
                    let b = render_p(&p, 48000.0, 1, 0.4, &[(0, ev(0.9))], 256).0;
                    assert!(a == b, "{ty}: c = {c} wählt nicht Variante {v}");
                }
            }
            // c = 1 lands in the last original one, not in an appended one
            let mut top = Puck::new(1, ty, 0.0, 0.0);
            top.b = 0.4; top.c = 1.0;
            let a = render_p(&top, 48000.0, 1, 0.4, &[(0, ev(0.9))], 256).0;
            let b = render_p(&mkpuck(ty, l - 1, n, 0.4), 48000.0, 1, 0.4, &[(0, ev(0.9))], 256).0;
            assert!(a == b, "{ty}: c = 1 wählt nicht die letzte ursprüngliche Variante");
        }
    }

    /// appended variants: level, DC, no jumping in/cutting off, no clipping – at both ends of the character control
    #[test]
    fn neue_varianten_sauber_und_im_pegel() {
        for (ty, n) in TYPES {
            let l = lv::count(ty);
            let old_peaks: Vec<f32> = (0..l).map(|v| measure(&mkpuck(ty, v, n, 0.4), 0.9).peak).collect();
            let med_db = 20.0 * median(old_peaks).log10();
            for v in l..n {
                for ch in [0.0f32, 0.5, 1.0] {
                    for b in [0.1f32, 0.5, 0.95] {
                        let p = mk_ch(ty, v, b, ch);
                        let m = measure(&p, 0.9);
                        let who = format!("{ty} v{v} {} ch{ch} b{b}", name_of(ty, v));
                        assert!(m.peak <= 1.0, "{who}: Spitze {} über 1,0 beim Standardanschlag", m.peak);
                        assert!(m.peak >= 0.2, "{who}: zu leise (Spitze {})", m.peak);
                        assert!(m.dc * m.peak < 0.02, "{who}: Gleichanteil {}", m.dc * m.peak);
                        assert!(m.end < 0.01, "{who}: Schwanz wird abgeschnitten (Rest {})", m.end);
                        let db = 20.0 * m.peak.log10();
                        // peak close to the median of the old variants (±4 dB; a little more room at extreme values of b)
                        if b == 0.5 { assert!((db - med_db).abs() <= 4.0, "{who}: Spitze {db:.1} dB, Median der alten {med_db:.1} dB"); }
                    }
                }
            }
        }
    }

    /// no crack at the onset: the first sample after the trigger jumps at most 30 % of the peak (only variants with a soft onset)
    #[test]
    fn neue_varianten_setzen_ohne_sprung_ein() {
        for (ty, n) in TYPES {
            for v in lv::count(ty)..n {
                let p = mk_ch(ty, v, 0.4, 0.5);
                let (l, r, _) = render_p(&p, 48000.0, 3, 0.3, &[(100, ev(0.9))], 256);
                let pk = peak(&l, &r);
                let first = l[100].abs().max(r[100].abs());
                assert!(first < 0.3 * pk, "{ty} v{v} {}: erstes Sample {first} bei Spitze {pk}", name_of(ty, v));
                // davor: absolute Stille
                assert!(l[..100].iter().chain(&r[..100]).all(|x| *x == 0.0), "{ty} v{v}: Ton vor dem Auslösen");
            }
        }
    }

    /// the character control `c` audibly acts on every appended variant (different signals) and stays finite
    #[test]
    fn charakter_regler_wirkt() {
        for (ty, n) in TYPES {
            for v in lv::count(ty)..n {
                let a = render_p(&mk_ch(ty, v, 0.4, 0.0), 48000.0, 1, 1.0, &[(0, ev(0.9))], 256).0;
                let b = render_p(&mk_ch(ty, v, 0.4, 1.0), 48000.0, 1, 1.0, &[(0, ev(0.9))], 256).0;
                let d: f32 = a.iter().zip(&b).map(|(x, y)| (x - y) * (x - y)).sum::<f32>().sqrt();
                let e: f32 = a.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-6);
                assert!(d / e > 0.05, "{ty} v{v} {}: c ändert den Klang nicht (Abstand {:.3})", name_of(ty, v), d / e);
            }
        }
    }

    /// spectral distinguishability: 24 octave bands + decay time; every variant differs clearly from every other of the type
    fn band_db(puck: &Puck) -> (Vec<f32>, f32) {
        let sr = 48000.0f32;
        let (l, r, _) = render_p(puck, sr, 7, 3.0, &[(100, ev(0.9))], 256);
        let x: Vec<f32> = l.iter().zip(&r).map(|(a, b)| 0.5 * (a + b)).collect();
        let m = measure(puck, 0.9);
        let p = fft_power(&x[100..100 + 16384]);
        let mut bands = vec![];
        for k in 0..16 {
            let (lo, hi) = (40.0 * (20000.0f32 / 40.0).powf(k as f32 / 16.0), 40.0 * (20000.0f32 / 40.0).powf((k + 1) as f32 / 16.0));
            let (i0, i1) = ((lo * 16384.0 / sr) as usize, ((hi * 16384.0 / sr) as usize).max((lo * 16384.0 / sr) as usize + 1));
            let e: f32 = p[i0..i1.min(p.len())].iter().sum::<f32>() / (i1 - i0) as f32;
            bands.push(10.0 * e.max(1e-12).log10());
        }
        let top = bands.iter().cloned().fold(-200.0f32, f32::max);
        (bands.iter().map(|b| (b - top).max(-70.0)).collect(), m.t30)
    }
    fn dist(a: &(Vec<f32>, f32), b: &(Vec<f32>, f32)) -> f32 {
        let s = a.0.iter().zip(&b.0).map(|(x, y)| (x - y) * (x - y)).sum::<f32>() / a.0.len() as f32;
        s.sqrt() + 10.0 * (a.1.max(0.01) / b.1.max(0.01)).ln().abs()
    }
    #[test]
    fn alle_varianten_eines_typs_sind_unterscheidbar() {
        for (ty, n) in TYPES {
            let ms: Vec<(Vec<f32>, f32)> = (0..n).map(|v| band_db(&mk_ch(ty, v, 0.4, 0.0))).collect();
            let mut worst = (f32::MAX, 0, 0);
            for i in 0..n { for j in i + 1..n { let d = dist(&ms[i], &ms[j]); if d < worst.0 { worst = (d, i, j); } } }
            println!("{ty}: engstes Paar {} / {} (Abstand {:.1})", name_of(ty, worst.1), name_of(ty, worst.2), worst.0);
            assert!(worst.0 >= 3.0, "{ty}: {} und {} klingen zu ähnlich (Abstand {:.1})", name_of(ty, worst.1), name_of(ty, worst.2), worst.0);
        }
    }

    /// level overview (cargo test -- --ignored --nocapture kalibrierung)
    #[test]
    #[ignore]
    fn kalibrierung() {
        for (ty, n) in TYPES {
            for v in 0..n {
                for b in [0.15f32, 0.5, 0.9] {
                    let (l, r, _) = render_p(&mkpuck(ty, v, n, b), 48000.0, 1, 3.0, &[(100, ev(1.0))], 256);
                    let rms = (l[..14400].iter().map(|x| x * x).sum::<f32>() / 14400.0).sqrt();
                    println!("{ty} v{v} b{b}: peak {:.3} rms300 {rms:.3}", peak(&l, &r));
                }
            }
        }
    }
}
