//! PLUCK: Karplus-Strong string, eight voices. Six variants through c (nylon guitar, harp, steel string, muted/palm mute,
//! kalimba, sitar) and four appended through `ex.var` (banjo, clean electric guitar, harpsichord, koto); the rest of c within the variant is the brightness. b = decay time (0.2…3 s, scaled per variant).
//! Loop: delay line with all-pass fine tuning, two-point damping (brightness), optional dispersion all-passes
//! (inharmonicity for steel/kalimba) and soft limiting in the loop (sitar buzz). Attack shape and plucking position per variant.
use super::util_b::*;
use crate::api::{Ctx, Params};
use pt_core::Puck;

pub const VARIANTS: [&str; 10] = ["Nylon-Gitarre", "Harfe", "Stahlsaite", "Gedämpft (Palm-Mute)", "Kalimba", "Sitar", "Banjo", "E-Gitarre (clean)", "Cembalo", "Koto"];
const NV: usize = 8;

#[derive(Clone)]
struct PVoice {
    buf: Vec<f32>, mask: usize, w: usize, li: usize,
    ap_x: f32, ap_y: f32, eta: f32,
    lp_x: f32, a_lp: f32, g: f32,
    disp: [(f32, f32); 4], nd: usize, dc: f32,
    sat: bool, ctl: Ctl, gain: f32, pan: (f32, f32), env: f32, quiet: u32, on: bool,
    /// total length of the loop in samples (unbent) and additional delay from pitch bend (negative = higher)
    d_total: f32, dd: f32,
    /// string tension at the attack (koto): additional, decaying shortening of the loop in samples (negative = higher) and its decay factor per sample
    tdd: f32, tdd_c: f32,
    /// damping time on release (s)
    rel_t: f32,
    /// DC blocker in the loop (koto: the decaying shortening of the loop changes its content and would otherwise create a DC offset) and its state
    dcb: bool, dcx: f32, dcy: f32,
}
impl PVoice {
    fn new(sr: f32) -> Self {
        let n = ((sr / 20.0) as usize + 64).next_power_of_two();
        PVoice { buf: vec![0.0; n], mask: n - 1, w: 0, li: 100, ap_x: 0.0, ap_y: 0.0, eta: 0.0, lp_x: 0.0, a_lp: 0.8, g: 0.99, disp: [(0.0, 0.0); 4], nd: 0, dc: 0.0, sat: false, ctl: Ctl::new(), gain: 1.0, pan: (0.7, 0.7), env: 0.0, quiet: 0, on: false, d_total: 100.0, dd: 0.0, tdd: 0.0, tdd_c: 1.0, rel_t: 0.12, dcb: false, dcx: 0.0, dcy: 0.0 }
    }
}
pub struct Pluck { sr: f32, v: Vec<PVoice>, age: u64, rng: Rng, bend: ModBus }
impl Pluck { pub fn new(sr: f32) -> Self { Pluck { sr, v: (0..NV).map(|_| PVoice::new(sr)).collect(), age: 0, rng: Rng::new(0xa11ce), bend: ModBus::new() } } }

impl Synth for Pluck {
    fn note_on(&mut self, _ctx: &Ctx, puck: &Puck, p: &Params, ev: &Ev) {
        let sr = self.sr;
        let (var, br) = variant_l(puck, p.c, super::legacy_variants::PLUCK, VARIANTS.len());
        self.age += 1;
        let f = midi_hz(ev.note).clamp(25.0, 0.4 * sr);
        let vel = ev.vel * if ev.accent { ACCENT_GAIN } else { 1.0 };
        let bright = (br + if ev.accent { 0.15 } else { 0.0 } + 0.2 * (ev.vel - 0.8)).clamp(0.0, 1.0);
        // decay time and loop brightness per variant
        let t60 = exp_map(p.b, 0.2, 3.0) * [1.0, 1.4, 1.1, 0.3, 0.8, 1.2, 0.55, 1.6, 0.9, 1.3][var];
        let (a_lp, nd, dcoef, sat, pickpos) = match var {
            0 => (0.55 + 0.4 * bright, 0, 0.0, false, 0.18),
            1 => (0.8 + 0.2 * bright, 0, 0.0, false, 0.12),
            2 => (0.75 + 0.25 * bright, 2, -0.12, false, 0.13),
            3 => (0.5 + 0.2 * bright, 0, 0.0, false, 0.2),
            4 => (0.55 + 0.2 * bright, 4, 0.55, false, 0.3),
            5 => (0.7 + 0.3 * bright, 1, -0.2, true, 0.1),
            6 => (0.82 + 0.18 * bright, 1, -0.1, false, 0.07),   // Banjo: hell, Steg nah, leicht inharmonisch
            7 => (0.5 + 0.35 * bright, 0, 0.0, false, 0.22),     // electric guitar: neck pickup (comb filter at 0.22), long
            8 => (0.88 + 0.1 * bright, 0, 0.0, false, 0.14),     // harpsichord: quill – almost undamped loop, very bright
            _ => (0.72 + 0.28 * bright, 1, -0.05, false, 0.09),  // Koto: Plektrum nahe Steg
        };
        let n = pick_voice(NV, |i| (self.v[i].on, self.v[i].ctl.released, self.v[i].ctl.age));
        let rng = &mut self.rng;
        let v = &mut self.v[n];
        // loop length: sr/f minus delays of damping and dispersion
        let gd = if nd > 0 { nd as f32 * (1.0 - dcoef) / (1.0 + dcoef) } else { 0.0 };
        let d_total = (sr / f).max(4.0);
        let rest = (d_total - (1.0 - a_lp) - gd).max(2.0);
        let li = ((rest - 0.5).floor() as usize).max(2).min(v.mask - 2);
        let frac = rest - li as f32;
        v.li = li;
        v.d_total = d_total; v.dd = 0.0;
        v.eta = (1.0 - frac) / (1.0 + frac);
        v.a_lp = a_lp;
        v.g = (-6.9078 / (f * t60)).exp();
        v.nd = nd; v.dc = dcoef; v.sat = sat;
        v.rel_t = if var == 8 { 0.04 } else { 0.12 };
        v.dcb = var == 9; v.dcx = 0.0; v.dcy = 0.0;
        // koto: string tension – the note starts about 15 ct too high and falls into tune within ~30 ms
        if var == 9 { v.tdd = -0.009 * d_total * (0.5 + 0.5 * ev.vel.min(1.2)); v.tdd_c = (-1.0 / (0.03 * sr)).exp(); } else { v.tdd = 0.0; v.tdd_c = 1.0; }
        v.ap_x = 0.0; v.ap_y = 0.0; v.lp_x = 0.0; v.disp = [(0.0, 0.0); 4];
        // write the excitation into the line: positions 0..li, write pointer afterwards
        match var {
            1 => { // Harfe: dreieckige Auslenkung + wenig Rauschen
                let pk = ((pickpos * li as f32) as usize).clamp(1, li - 1);
                for i in 0..li { let t = if i < pk { i as f32 / pk as f32 } else { (li - i) as f32 / (li - pk) as f32 }; v.buf[i] = t + 0.05 * rng.bi(); }
            }
            4 => { // kalimba: tine – windowed burst around the 3rd harmonic, little noise
                for i in 0..li { let w = (PI * i as f32 / li as f32).sin(); v.buf[i] = w * (TAU * 3.0 * i as f32 / li as f32).sin() + 0.1 * rng.bi() * w; }
            }
            _ => { // noise impulse, low-pass filtered (brightness), with plucking-position comb
                let k = 0.25 + 0.75 * if var == 8 { 0.5 + 0.5 * bright } else { bright };
                let mut z = 0.0;
                for i in 0..li { z += (rng.bi() - z) * k; v.buf[i] = z; }
                let pp = ((pickpos * li as f32) as usize).clamp(1, li - 1);
                for i in (pp..li).rev() { v.buf[i] -= v.buf[i - pp]; }
            }
        }
        // remove DC offset, normalise to a peak of 0.8
        let mean = v.buf[..li].iter().sum::<f32>() / li as f32;
        let mut pk = 1e-6f32;
        for i in 0..li { v.buf[i] -= mean; pk = pk.max(v.buf[i].abs()); }
        let nrm = 0.8 / pk;
        for i in 0..li { v.buf[i] *= nrm; }
        v.w = li;
        // high notes: short loop → the attack is almost entirely swallowed by damping and plucking comb; compensation measured by ear
        // (QA A4: "Steel string" at the highest notes −35 LUFS versus −20 otherwise)
        // palm mute was ≈ 9 dB below the other variants (QA A2): +4 dB
        let var_gain = match var { 3 => 1.6, 6 => 1.4, _ => 1.0 };
        let hi_boost = (f / 1500.0).max(1.0).powf(1.1).min(8.0);
        v.gain = vel * 0.8 * hi_boost * var_gain;
        v.pan = pan_gains(0.35 * ((self.age as f32) * 2.399963).sin() * if var == 1 { 1.4 } else { 1.0 });
        v.ctl.start(ev.note, None, self.age);
        v.on = true; v.env = 1.0; v.quiet = 0;
    }
    fn note_off(&mut self, ev: &Ev) {
        let m = ev.note.round() as i32;
        let sr = self.sr;
        for v in self.v.iter_mut() {
            if v.on && !v.ctl.released && v.ctl.midi_note == m {
                v.ctl.released = true;
                let f = midi_hz(v.ctl.note);
                v.g = v.g.min((-6.9078 / (f * v.rel_t)).exp()); // damp
                let _ = sr;
            }
        }
    }
    fn render(&mut self, _ctx: &Ctx, _puck: &Puck, _p: &Params, l: &mut [f32], r: &mut [f32]) {
        let n = l.len().min(r.len());
        let thr = (1.0e-4 * self.sr / 48000.0).min(1e-4);
        // pitch bend: the loop length changes continuously (fractional read position, linearly interpolated)
        for v in self.v.iter_mut().filter(|v| v.on) {
            let ratio = self.bend.ratio(v.ctl.note);
            v.dd = if ratio == 1.0 { 0.0 } else {
                let lo = -(v.li as f32 - 2.0).max(0.0);
                let hi = (v.mask as f32 - 3.0 - v.li as f32).max(0.0);
                (v.d_total * (1.0 / ratio - 1.0)).clamp(lo, hi)
            };
        }
        for i in 0..n {
            let (mut yl, mut yr) = (0.0f32, 0.0f32);
            for v in self.v.iter_mut() {
                if !v.on { continue; }
                let mask = v.mask;
                let dd = if v.tdd != 0.0 { v.tdd *= v.tdd_c; if v.tdd.abs() < 1e-5 { v.tdd = 0.0; } v.dd + v.tdd } else { v.dd };
                let out = if dd == 0.0 { v.buf[(v.w.wrapping_sub(v.li)) & mask] } else {
                    let fl = dd.floor();
                    let fr = dd - fl;
                    let i0 = v.w as isize - v.li as isize - fl as isize;
                    let (a, b) = (v.buf[(i0 as usize) & mask], v.buf[((i0 - 1) as usize) & mask]);
                    a + (b - a) * fr
                };
                // damping (two-point average)
                let mut x = v.a_lp * out + (1.0 - v.a_lp) * v.lp_x;
                v.lp_x = out;
                for k in 0..v.nd {
                    let (xp, yp) = v.disp[k];
                    let y = v.dc * x + xp - v.dc * yp;
                    v.disp[k] = (x, y);
                    x = y;
                }
                // Feinabstimmung (Allpass)
                let y = v.eta * x + v.ap_x - v.eta * v.ap_y;
                v.ap_x = x; v.ap_y = dn(y);
                let mut fb = y * v.g;
                if v.sat { fb = tanh_fast(fb * 1.6) / 1.6; }
                if v.dcb { let hp = fb - v.dcx + 0.9995 * v.dcy; v.dcx = fb; v.dcy = dn(hp); fb = hp; }
                v.buf[v.w & mask] = dn(fb);
                v.w = (v.w + 1) & mask;
                v.env = v.env.max(out.abs()) * 0.9995;
                if v.env < thr { v.quiet += 1; if v.quiet > 2000 { v.on = false; v.ctl.active = false; } } else { v.quiet = 0; }
                let o = out * v.gain;
                yl += o * v.pan.0; yr += o * v.pan.1;
            }
            l[i] += soft_limit(yl); r[i] += soft_limit(yr);
        }
    }
    fn silence(&mut self) { for v in self.v.iter_mut() { v.on = false; v.ctl.active = false; for x in v.buf.iter_mut() { *x = 0.0; } } }
    fn active(&self) -> bool { self.v.iter().any(|v| v.on) }
    fn bus(&mut self) -> Option<&mut ModBus> { Some(&mut self.bend) }
}
pub fn create(sr: f32) -> Box<dyn crate::api::Source> { Box::new(Driver::new(Pluck::new(sr), sr)) }
