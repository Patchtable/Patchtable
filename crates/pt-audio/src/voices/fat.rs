//! FAT: fat unison synth, four voices. b = detune (±0…45 cents), c = cutoff (300…9000 Hz), width from `ex["un"]`
//! (0…1, middle = like the HTML version; 0 = mono, 1 = twice as wide).
//! Since c already controls the cutoff, `ex["var"]` chooses the sound variant: 0 Supersaw (7 saws), 1 Classic (5 saws), 2 Hoover (rave stab with pitch dive), 3 Pulse stack (PWM),
//! 4 Trance lead (5 saws + 2 saws one octave higher), 5 Growl (filter LFO, high resonance, saturation), 6 Hyper-detune (7 extremely wide saws), 7 Reese stack (4 dark, strongly beating saws).
//! Always included: sine sub one octave lower. Slide = legato, accent = louder and brighter (filter boost).
use super::util_b::*;
use crate::api::{Ctx, Params};
use pt_core::Puck;

pub const VARIANTS: [&str; 8] = ["Supersaw (7)", "Klassisch (5 Sägen)", "Hoover", "Pulse-Stack (PWM)", "Trance-Lead", "Growl", "Hyper-Detune", "Reese-Stack"];
const NV: usize = 4;
const CI: u32 = 8;
const MAXO: usize = 7;
const ENV_DEF: [EnvTimes; 8] = [
    EnvTimes::new(0.006, 0.30, 0.35, 0.14),
    EnvTimes::new(0.006, 0.30, 0.30, 0.12),
    EnvTimes::new(0.004, 0.45, 0.45, 0.16),
    EnvTimes::new(0.008, 0.35, 0.40, 0.14),
    EnvTimes::new(0.004, 0.40, 0.55, 0.14), // Trance-Lead
    EnvTimes::new(0.004, 0.50, 0.70, 0.12), // Growl
    EnvTimes::new(0.006, 0.35, 0.40, 0.14), // Hyper-Detune
    EnvTimes::new(0.015, 0.55, 0.80, 0.18), // Reese-Stack
];
const X7: [f32; 7] = [-1.0, -0.63, -0.27, 0.0, 0.27, 0.65, 1.0];
const X5: [f32; 5] = [-1.0, -0.5, 0.0, 0.5, 1.0];
const X4: [f32; 4] = [-1.0, -0.33, 0.33, 1.0];

#[derive(Clone)]
struct FatVoice {
    ctl: Ctl, amp: Adsr, fenv: Adsr, gl: Glide,
    ph: [Ph; MAXO], dts: [f32; MAXO], sub: Ph, lfo: [Ph; MAXO],
    fl: Svf, fr: Svf, cc: u32, var: usize, vel: f32, acc: bool, since_off: i64,
    t: f32, dt: f32, pan: [(f32, f32); MAXO], no: usize, base_cut: f32,
    /// Hyper-detune: high-pass (bass removed) per channel
    hp: [Lp1; 2],
    /// pulse widths (pulse stack), computed at control rate instead of per sample
    pw: [f32; MAXO],
}
impl FatVoice {
    fn new() -> Self {
        FatVoice { ctl: Ctl::new(), amp: Adsr::new(), fenv: Adsr::new(), gl: Glide::new(48.0), ph: [Ph(0.0); MAXO], dts: [0.0; MAXO], sub: Ph(0.0), lfo: [Ph(0.0); MAXO],
            fl: Svf::new(), fr: Svf::new(), cc: 0, var: 0, vel: 1.0, acc: false, since_off: 0, t: 0.0, dt: 0.0, pan: [(0.7, 0.7); MAXO], no: 7, base_cut: 3000.0, hp: [Lp1::default(); 2], pw: [0.5; MAXO] }
    }
}
pub struct Fat { sr: f32, v: Vec<FatVoice>, last: usize, age: u64, detune: Smooth, cutoff: Smooth, width: f32, a_s: f32, bend: ModBus, sm_cc: u32 }
impl Fat { pub fn new(sr: f32) -> Self { Fat { sr, v: (0..NV).map(|_| FatVoice::new()).collect(), last: 0, age: 0, detune: Smooth::new(0.4), cutoff: Smooth::new(0.55), width: 1.0, a_s: coef(0.02, sr / CI as f32), bend: ModBus::new(), sm_cc: 0 } } }

impl Synth for Fat {
    fn begin_block(&mut self, _ctx: &Ctx, puck: &Puck, p: &Params) {
        self.width = ex_f(puck, "un").map(|u| (u * 2.0).clamp(0.0, 2.0)).unwrap_or(1.0);
        let _ = p;
    }
    fn note_on(&mut self, _ctx: &Ctx, puck: &Puck, _p: &Params, ev: &Ev) {
        let sr = self.sr;
        let var = ex_variant(puck, VARIANTS.len());
        let mut times = env_times(puck, ENV_DEF[var], 1.0);
        if puck.env.is_none() { if let Some(g) = ev.gate { times.d = times.d.max(g as f32 / sr * 0.9); } }
        self.age += 1;
        let gain = ev.vel * if ev.accent { ACCENT_GAIN } else { 1.0 };
        let c = self.last;
        let can_slide = ev.slide && self.v[c].ctl.active && !self.v[c].amp.idle() && (!self.v[c].ctl.released || self.v[c].since_off < (0.06 * sr) as i64);
        if can_slide {
            let v = &mut self.v[c];
            v.gl.tgt = ev.note; v.gl.a = coef(0.03, sr);
            v.ctl.start(ev.note, ev.gate, self.age);
            v.vel = gain; v.acc = ev.accent;
            let mut t = times; t.a = 0.008; v.amp.trigger(&t, sr);
            return;
        }
        let n = pick_voice(NV, |i| (self.v[i].ctl.active, self.v[i].ctl.released, self.v[i].ctl.age));
        let v = &mut self.v[n];
        if v.ctl.active && !v.amp.idle() { v.amp.kill(0.003, sr); }
        v.var = var; v.vel = gain; v.acc = ev.accent;
        v.no = match var { 0 | 4 | 6 => 7, 2 => 6, 7 => 4, _ => 5 };
        v.ctl.start(ev.note, ev.gate, self.age);
        v.gl.jump(ev.note); v.gl.a = coef(0.03, sr);
        v.since_off = 0; v.cc = 0; v.t = 0.0;
        v.fl.reset(); v.fr.reset();
        for k in 0..MAXO {
            // fixed but different start phases – sounds wide from the first moment and stays reproducible
            v.ph[k] = Ph(((k as f32 + 1.0) * 0.381966 + (self.age % 16) as f32 * 0.0625).fract());
            v.lfo[k] = Ph(((k as f32) * 0.2718).fract());
        }
        v.sub = Ph(0.0);
        v.hp = [Lp1::default(); 2];
        for h in v.hp.iter_mut() { h.set_cut(280.0, sr); }
        v.amp.reset(); v.fenv.reset();
        v.amp.trigger(&times, sr);
        let fe = match var { 2 => EnvTimes::new(0.001, 0.25, 0.3, 0.1), 4 => EnvTimes::new(0.001, 0.30, 0.35, 0.12), 5 => EnvTimes::new(0.001, 0.40, 0.5, 0.1),
            7 => EnvTimes::new(0.02, 0.60, 0.5, 0.12), _ => EnvTimes::new(0.001, 0.35, 0.25, 0.12) };
        v.lfo[0] = Ph(0.75); // Growl starts at the low point of the LFO: every hit sounds the same
        v.fenv.trigger(&fe, sr);
        self.last = n;
    }
    fn note_off(&mut self, ev: &Ev) {
        let m = ev.note.round() as i32;
        for v in self.v.iter_mut() { if v.ctl.active && !v.ctl.released && v.ctl.midi_note == m && v.ctl.off() { v.amp.release(); v.fenv.release(); } }
    }
    fn render(&mut self, _ctx: &Ctx, _puck: &Puck, p: &Params, l: &mut [f32], r: &mut [f32]) {
        let sr = self.sr;
        let n = l.len().min(r.len());
        let width = self.width;
        for i in 0..n {
            if self.sm_cc == 0 { self.detune.tick(p.b, self.a_s); self.cutoff.tick(p.c, self.a_s); self.sm_cc = CI; }
            self.sm_cc -= 1;
            let det = self.detune.v * 45.0;
            let (mut yl, mut yr) = (0.0f32, 0.0f32);
            for v in self.v.iter_mut() {
                if !v.ctl.active { continue; }
                if v.cc == 0 {
                    let mut note = v.gl.tick_n(CI);
                    v.t += CI as f32 / sr;
                    if v.var == 2 { note += 4.0 * (-v.t / 0.07).exp(); }
                    note += self.bend.semis(v.ctl.note);
                    let f = midi_hz(note);
                    v.dt = f / sr;
                    let fe = v.fenv.level;
                    let base = exp_map(self.cutoff.v, 300.0, 9000.0);
                    v.base_cut = base;
                    let mut cut = base * (1.0 + (match v.var { 2 => 2.5, 7 => 0.8, _ => 1.6 } + if v.acc { 1.2 } else { 0.0 }) * fe);
                    if v.var == 4 { cut *= 1.6; } // Trance-Lead: heller
                    if v.var == 6 { cut *= 1.5; } // Hyper-detune: open and airy
                    if v.var == 5 {
                        // Growl: low-pass boost at 4.5 Hz
                        v.lfo[0].0 = (v.lfo[0].0 + 4.5 * CI as f32 / sr).fract();
                        cut *= 2f32.powf(2.2 * (0.5 + 0.5 * (TAU * v.lfo[0].0).sin()) - 1.1);
                    }
                    if v.var == 7 { v.lfo[0].0 = (v.lfo[0].0 + 0.3 * CI as f32 / sr).fract(); cut *= 2f32.powf(0.5 * (TAU * v.lfo[0].0).sin() - 0.5); }
                    let q = match v.var { 5 => 2.6, 7 => 0.9, _ => 1.2 };
                    v.fl.set(cut, q, sr); v.fr.set(cut, q, sr);
                    let (xs, no): (&[f32], usize) = match v.var { 0 | 6 => (&X7, 7), 2 => (&X7[..], 6), 4 => (&X7[..], 7), 7 => (&X4, 4), _ => (&X5, 5) };
                    let det_v = match v.var { 6 => det * 2.0 + 10.0, 7 => det * 1.4 + 6.0, _ => det };
                    if v.var == 3 {
                        // pulse-width LFOs at control rate (0.31 … 1.3 Hz): saves a sine per sample and oscillator
                        for k in 0..v.no {
                            v.lfo[k].0 = (v.lfo[k].0 + (0.31 + 0.17 * k as f32) * CI as f32 / sr).fract();
                            v.pw[k] = 0.5 + 0.28 * (TAU * v.lfo[k].0).sin();
                        }
                    }
                    for k in 0..no.min(xs.len()) {
                        let x = if v.var == 2 && no == 6 { [-1.0, -0.6, -0.2, 0.2, 0.6, 1.0][k] } else { xs[k] };
                        v.dts[k] = v.dt * ((x * det_v) / 1200.0).exp2();
                        // Trance lead: the last two saws sound one octave higher
                        if v.var == 4 && k >= 5 { v.dts[k] *= 2.0; }
                        v.pan[k] = pan_gains((x * if v.var == 6 { 1.0 } else { 0.7 } * width).clamp(-1.0, 1.0));
                    }
                    v.cc = CI;
                }
                v.cc -= 1;
                if v.ctl.tick_gate() { v.amp.release(); v.fenv.release(); }
                if v.ctl.released { v.since_off += 1; }
                let a = v.amp.tick();
                v.fenv.tick();
                if v.amp.idle() { v.ctl.active = false; continue; }
                let (mut sl, mut sr_) = (0.0f32, 0.0f32);
                match v.var {
                    0 | 1 | 2 | 4 | 5 | 6 | 7 => {
                        for k in 0..v.no {
                            let o = saw(v.ph[k].adv(v.dts[k]), v.dts[k]);
                            let w = if v.var == 0 && k == 3 { 1.2 } else if v.var == 4 && k >= 5 { 1.5 } else { 1.0 };
                            sl += o * v.pan[k].0 * w; sr_ += o * v.pan[k].1 * w;
                        }
                        let norm = match v.var { 0 => 0.17, 2 => 0.2, 4 => 0.13, 5 => 0.22, 6 => 0.17, 7 => 0.15, _ => 0.24 };
                        sl *= norm; sr_ *= norm;
                    }
                    _ => {
                        for k in 0..v.no {
                            let pw = v.pw[k];
                            let o = pulse(v.ph[k].adv(v.dts[k]), v.dts[k], pw) - (2.0 * pw - 1.0); // subtract the DC part of the pulse width
                            sl += o * v.pan[k].0; sr_ += o * v.pan[k].1;
                        }
                        sl *= 0.22; sr_ *= 0.22;
                    }
                }
                let sub = sine(v.sub.adv(v.dt * 0.5)) * if v.var == 7 { 0.28 } else { 0.35 };
                let (mut yl_, mut yr_) = (v.fl.lp(sl), v.fr.lp(sr_));
                if v.var == 5 { yl_ = tanh_fast(yl_ * 2.0) * 0.5; yr_ = tanh_fast(yr_ * 2.0) * 0.5; }
                if v.var == 6 {
                    // Hyper-detune: filter the bass away (as with the classic hyper-saw), no sub
                    yl_ -= v.hp[0].tick(yl_); yr_ -= v.hp[1].tick(yr_);
                    yl_ *= 1.9; yr_ *= 1.9;
                } else { yl_ += sub; yr_ += sub; }
                let g = a * v.vel * 0.9;
                yl += yl_ * g; yr += yr_ * g;
            }
            l[i] += soft_limit(yl); r[i] += soft_limit(yr);
        }
    }
    fn silence(&mut self) { for v in self.v.iter_mut() { v.ctl.active = false; v.amp.reset(); v.fenv.reset(); v.fl.reset(); v.fr.reset(); } }
    fn active(&self) -> bool { self.v.iter().any(|v| v.ctl.active) }
    fn bus(&mut self) -> Option<&mut ModBus> { Some(&mut self.bend) }
}
pub fn create(sr: f32) -> Box<dyn crate::api::Source> { Box::new(Driver::new(Fat::new(sr), sr)) }
