//! ARP: arpeggio voice, six voices with stealing of the oldest voice, fourteen sound variants: PWM pulse, square+saw (classic), saw detune,
//! supersaw pluck, bell arp, triangle, sine, chip (these eight are chosen by control c) and appended FM pluck, organ, sync lead, marimba, vocal, electric piano
//! (only through `ex["var"]`; there the remainder is the whole c: FM index, drawbars, sync sweep, mallet hardness, vowel, strike hardness).
//! The pitch comes from the sequencer (`NoteEvent.note`). Slide = legato glide, accent = louder and brighter.
//! Every note travels across the stereo image (golden-angle sequence, deterministic).
use super::util_b::*;
use crate::api::{Ctx, Params};
use pt_core::Puck;

pub const VARIANTS: [&str; 14] = ["PWM-Puls", "Rechteck + Saw", "Saw-Detune", "Supersaw-Pluck", "Glocken-Arp", "Dreieck", "Sinus", "Chip",
    "FM-Pluck", "Orgel", "Sync-Lead", "Marimba", "Vokal (Formanten)", "E-Piano"];
const CI: u32 = 8;
const NV: usize = 6;
/// level matching of the variants
const VAR_GAIN: [f32; 14] = [0.7, 1.0, 1.0, 1.5, 1.2, 0.9, 0.8, 1.4, 0.6, 0.55, 1.0, 1.6, 3.0, 0.55];
const ENV_DEF: [EnvTimes; 14] = [
    EnvTimes::new(0.003, 0.22, 0.0, 0.10),
    EnvTimes::new(0.003, 0.22, 0.0, 0.10),
    EnvTimes::new(0.003, 0.22, 0.0, 0.10),
    EnvTimes::new(0.002, 0.30, 0.0, 0.12),
    EnvTimes::new(0.001, 0.80, 0.0, 0.25),
    EnvTimes::new(0.004, 0.25, 0.0, 0.12),
    EnvTimes::new(0.006, 0.30, 0.0, 0.14),
    EnvTimes::new(0.001, 0.16, 0.0, 0.04),
    EnvTimes::new(0.002, 0.32, 0.0, 0.10), // FM-Pluck
    EnvTimes::new(0.004, 0.25, 0.70, 0.05), // Orgel
    EnvTimes::new(0.003, 0.25, 0.0, 0.08), // Sync-Lead
    EnvTimes::new(0.001, 0.55, 0.0, 0.15), // Marimba
    EnvTimes::new(0.006, 0.25, 0.0, 0.10), // Vokal
    EnvTimes::new(0.002, 0.80, 0.0, 0.25), // E-Piano
];
/// marimba: tuning of the wooden bars (1 : 4 : 10), level and decay factor of the three partials
const MAR_R: [f32; 6] = [1.0, 3.98, 9.9, 0.0, 0.0, 0.0];
const MAR_G: [f32; 6] = [1.0, 0.45, 0.14, 0.0, 0.0, 0.0];
const MAR_T: [f32; 6] = [1.0, 0.30, 0.10, 1.0, 1.0, 1.0];
/// formants of the vowels a e i o u (Hz)
const VOW: [[f32; 2]; 5] = [[800.0, 1150.0], [400.0, 1700.0], [270.0, 2140.0], [450.0, 800.0], [325.0, 700.0]];
/// fade out the level of a partial near Nyquist (frequency as phase step per sample): fading starts at 0.40 · fs, it is silent at 0.47 · fs
#[inline] fn nyq_fade(dt: f32) -> f32 { ((0.47 - dt) / 0.07).clamp(0.0, 1.0) }
const BELL_R: [f32; 6] = [1.0, 2.0, 2.76, 4.07, 5.4, 8.93];
const BELL_G: [f32; 6] = [1.0, 0.30, 0.55, 0.28, 0.22, 0.12];
const BELL_T: [f32; 6] = [1.0, 0.70, 0.55, 0.40, 0.32, 0.20];

#[derive(Clone)]
struct AVoice {
    ctl: Ctl, amp: Adsr, fenv: Adsr, gl: Glide,
    ph: [Ph; 6], dts: [f32; 6], pe: [f32; 6], pd: [f32; 6],
    fl: Svf, fr: Svf, lfo: Ph, cc: u32, var: usize, frac: f32, vel: f32, acc: bool,
    pan: (f32, f32), dt: f32, since_off: i64, t: u32, count: u32, cut: f32, blip: f32,
    /// partial level (bell, marimba, organ) after Nyquist fade-out; sync: correction after the reset
    pg: [f32; 6], sync: f32,
}
impl AVoice {
    fn new() -> Self {
        AVoice { ctl: Ctl::new(), amp: Adsr::new(), fenv: Adsr::new(), gl: Glide::new(60.0), ph: [Ph(0.0); 6], dts: [0.0; 6], pe: [0.0; 6], pd: [0.0; 6],
            fl: Svf::new(), fr: Svf::new(), lfo: Ph(0.0), cc: 0, var: 1, frac: 0.0, vel: 1.0, acc: false, pan: (0.7, 0.7), dt: 0.0, since_off: 0, t: 0, count: 0, cut: 4000.0, blip: 0.0, pg: [1.0; 6], sync: 0.0 }
    }
    fn control(&mut self, sr: f32, bend: f32) {
        let mut note = self.gl.tick_n(CI) + bend;
        if self.var == 7 { note += self.blip; self.blip *= 0.82f32.powi(1); }
        let f = midi_hz(note);
        self.dt = f / sr;
        let fe = self.fenv.level;
        let acc = if self.acc { 1.0 } else { 0.0 };
        let c = |oct: f32| (oct / 12.0).exp2();
        let (cut, q) = match self.var {
            0 => (3600.0 * (1.0 + 0.8 * fe + 0.4 * acc), 1.6),
            1 => (4200.0 * (1.0 + 0.5 * acc), 2.0),
            2 => (3800.0 * (1.0 + 0.6 * fe + 0.4 * acc), 1.4),
            3 => (700.0 + (2500.0 + 5500.0 * self.frac) * fe * fe * (1.0 + 0.5 * acc), 1.3),
            5 => (5500.0, 0.8),
            7 => (14000.0, 0.7),
            10 => ((3200.0 + 3400.0 * self.frac) * (1.0 + 0.5 * fe + 0.3 * acc), 1.2),
            _ => (9000.0, 0.7),
        };
        self.cut = cut;
        if self.var == 12 {
            // vocal: two formants (a → e → i → o → u across the character), fixed per voice
            let x = self.frac.clamp(0.0, 0.999) * 4.0;
            let i0 = x.floor() as usize; let fr = x - x.floor();
            let f1 = lerp(VOW[i0][0], VOW[i0 + 1][0], fr); let f2 = lerp(VOW[i0][1], VOW[i0 + 1][1], fr);
            self.fl.set(f1, 7.0, sr); self.fr.set(f2, 9.0, sr);
        } else {
            self.fl.set(cut, q, sr);
            if self.var == 3 { self.fr.set(cut, q, sr); }
        }
        let _ = c;
        let det = |cents: f32| (cents / 1200.0).exp2();
        match self.var {
            0 => { self.lfo.0 = (self.lfo.0 + 0.7 * CI as f32 / sr).fract(); self.dts[0] = self.dt; self.dts[1] = self.dt * det(7.0); }
            1 => { self.dts[0] = self.dt; self.dts[1] = self.dt * det(7.0); }
            2 => { let d = 5.0 + 9.0 * self.frac; self.dts[0] = self.dt * det(-d); self.dts[1] = self.dt * det(d); }
            3 => { let d = 6.0 + 18.0 * self.frac; for (k, x) in [-1.0f32, -0.5, 0.0, 0.5, 1.0].iter().enumerate() { self.dts[k] = self.dt * det(x * d); } }
            4 => { for k in 0..6 { self.dts[k] = self.dt * BELL_R[k]; } }
            5 => { self.dts[0] = self.dt; self.dts[1] = self.dt * 2.0; }
            6 => {
                // vibrato sets in after 150 ms
                self.t = self.t.saturating_add(CI);
                let vib = if self.t as f32 > 0.15 * sr { ((self.t as f32 - 0.15 * sr) / (0.3 * sr)).min(1.0) * 0.0035 * (TAU * self.lfo.0).sin() } else { 0.0 };
                self.lfo.0 = (self.lfo.0 + 5.6 * CI as f32 / sr).fract();
                self.dts[0] = self.dt * (1.0 + vib); self.dts[1] = self.dt * 2.0 * (1.0 + vib);
            }
            7 => { self.dts[0] = self.dt; }
            8 => { self.dts[0] = self.dt; self.dts[1] = self.dt * 2.0; self.pg[0] = (0.022 / self.dt).clamp(0.1, 1.0); }
            9 => {
                // drawbars 8', 4', 2 2/3', 2', 1 1/3': share of the upper ones through the character
                for (k, r) in [1.0f32, 2.0, 3.0, 4.0, 6.0].iter().enumerate() { self.dts[k] = self.dt * r; }
                let br = self.frac;
                let g = [1.0f32, 0.75, 0.25 + 0.5 * br, 0.1 + 0.55 * br, 0.05 + 0.4 * br];
                for k in 0..5 { self.pg[k] = g[k] * nyq_fade(self.dts[k]); }
            }
            10 => {
                // hard sync: follower oscillator 1.5…4 × fundamental, the envelope pulls it down (sync sweep)
                let ratio = 1.5 + (0.5 + 2.5 * self.frac) * (0.2 + 0.8 * fe);
                self.dts[0] = self.dt; self.dts[1] = (self.dt * ratio).min(0.45);
            }
            11 => { for k in 0..3 { self.dts[k] = self.dt * MAR_R[k]; self.pg[k] = MAR_G[k] * nyq_fade(self.dts[k]); } self.pg[1] *= 0.3 + 1.4 * self.frac; self.pg[2] *= 0.1 + 1.8 * self.frac; }
            12 => { self.dts[0] = self.dt * (-4.0f32 / 1200.0).exp2(); self.dts[1] = self.dt * (4.0f32 / 1200.0).exp2(); }
            _ => {
                // electric piano: carrier 1 : modulator 1 and a short tine at 14 × (strike hardness = index)
                self.dts[0] = self.dt; self.dts[1] = self.dt; self.dts[2] = self.dt * 14.0;
                self.pg[0] = (0.03 / self.dt).clamp(0.1, 1.0); self.pg[2] = nyq_fade(self.dts[2]);
            }
        }
        if self.var == 4 { for k in 0..6 { self.pg[k] = nyq_fade(self.dts[k]); } }
    }
    #[inline]
    fn gen(&mut self) -> (f32, f32) {
        match self.var {
            0 => {
                let pw = 0.5 + 0.34 * (TAU * self.lfo.0).sin();
                let a = pulse(self.ph[0].adv(self.dts[0]), self.dts[0], pw);
                let b = pulse(self.ph[1].adv(self.dts[1]), self.dts[1], 1.0 - pw);
                let y = self.fl.lp(0.28 * (a + b));
                (y, y)
            }
            1 => {
                let a = pulse(self.ph[0].adv(self.dts[0]), self.dts[0], 0.5);
                let b = saw(self.ph[1].adv(self.dts[1]), self.dts[1]);
                let y = self.fl.lp(0.26 * (a + b));
                (y, y)
            }
            2 => {
                let a = saw(self.ph[0].adv(self.dts[0]), self.dts[0]);
                let b = saw(self.ph[1].adv(self.dts[1]), self.dts[1]);
                let y = self.fl.lp(0.28 * (a + b));
                (y, y)
            }
            3 => {
                let (mut l, mut r) = (0.0, 0.0);
                let w = [-0.9f32, -0.45, 0.0, 0.45, 0.9];
                for k in 0..5 {
                    let o = saw(self.ph[k].adv(self.dts[k]), self.dts[k]);
                    let (gl, gr) = pan_gains(w[k] * (0.4 + 0.6 * self.frac));
                    l += o * gl; r += o * gr;
                }
                (self.fl.lp(0.17 * l), self.fr.lp(0.17 * r))
            }
            4 => {
                let mut y = 0.0;
                for k in 0..6 {
                    self.pe[k] *= self.pd[k];
                    y += sine(self.ph[k].adv(self.dts[k])) * BELL_G[k] * self.pe[k] * self.pg[k];
                }
                // some metal content: light ring-mod character through FM of the second peak
                let y = 0.2 * y;
                (y, y)
            }
            5 => {
                let a = tri(self.ph[0].adv(self.dts[0]), self.dts[0]);
                let b = tri(self.ph[1].adv(self.dts[1]), self.dts[1]);
                let y = self.fl.lp(0.42 * a + 0.12 * b);
                (y, y)
            }
            6 => {
                let a = sine(self.ph[0].adv(self.dts[0]));
                let b = sine(self.ph[1].adv(self.dts[1]));
                let y = 0.5 * a + 0.09 * b * (0.5 + self.fenv.level);
                (y, y)
            }
            7 => {
                let duty = if self.count.is_multiple_of(2) { 0.125 } else { 0.25 };
                // subtract the DC part of the pulse (2·duty − 1) and match the AC level (QA A5: DC 0.018 on the chip arp)
                let p0 = pulse(self.ph[0].adv(self.dts[0]), self.dts[0], duty) - (2.0 * duty - 1.0);
                let y = 0.3 * p0 * if duty < 0.2 { 1.31 } else { 1.0 };
                let y = (y * 7.5).round() / 7.5;
                let y = self.fl.lp(y);
                (y, y)
            }
            8 => {
                let idx = (0.5 + 4.0 * self.frac) * (0.15 + 0.85 * self.fenv.level) * (1.0 + 0.3 * if self.acc { 1.0 } else { 0.0 }) * self.pg[0];
                let m = sine(self.ph[1].adv(self.dts[1]));
                let y = 0.6 * (TAU * self.ph[0].adv(self.dts[0]) + idx * m).sin();
                (y, y)
            }
            9 => {
                let perc = 0.5 * self.fenv.level; // short percussion portion of the 2nd harmonic (as on the Hammond organ)
                let mut y = 0.0;
                for k in 0..5 { y += sine(self.ph[k].adv(self.dts[k])) * (self.pg[k] + if k == 2 { perc } else { 0.0 }); }
                let y = 0.2 * y;
                (y, y)
            }
            10 => {
                let pm = self.ph[0].0;
                self.ph[0].adv(self.dts[0]);
                let mut corr = 0.0;
                if self.ph[0].0 < pm {
                    // master has wrapped: follower oscillator jumps back to 0 (jump −2·s), let the rest of the step run on
                    let s_pre = self.ph[1].0;
                    let tf = (self.ph[0].0 / self.dts[0]).clamp(0.0, 1.0);
                    self.ph[1].0 = tf * self.dts[1];
                    corr = -s_pre * blep(self.ph[0].0, self.dts[0]);
                }
                let s = saw(self.ph[1].adv(self.dts[1]), self.dts[1]) + corr;
                let y = self.fl.lp(0.4 * s);
                (y, y)
            }
            11 => {
                let mut y = 0.0;
                for k in 0..3 { self.pe[k] *= self.pd[k]; y += sine(self.ph[k].adv(self.dts[k])) * self.pg[k] * self.pe[k]; }
                let y = 0.3 * y;
                (y, y)
            }
            12 => {
                let s = 0.5 * (saw(self.ph[0].adv(self.dts[0]), self.dts[0]) + saw(self.ph[1].adv(self.dts[1]), self.dts[1]));
                let (_, b1, _) = self.fl.tick(s);
                let (_, b2, _) = self.fr.tick(s);
                let y = 0.16 * (b1 + 0.7 * b2);
                (y, y)
            }
            _ => {
                let fe = self.fenv.level;
                let idx = (0.4 + 1.8 * self.frac) * (0.3 + 0.7 * fe) * self.pg[0];
                let m = sine(self.ph[1].adv(self.dts[1]));
                let body = (TAU * self.ph[0].adv(self.dts[0]) + idx * m).sin();
                let tine = sine(self.ph[2].adv(self.dts[2])) * self.pg[2] * fe * fe * (0.15 + 0.5 * self.frac);
                self.pe[0] *= self.pd[0];
                let y = 0.5 * (body * (0.55 + 0.45 * self.pe[0]) + tine);
                (y, y)
            }
        }
    }
}

pub struct Arp { sr: f32, v: Vec<AVoice>, last: usize, age: u64, count: u32, bend: ModBus }
impl Arp { pub fn new(sr: f32) -> Self { Arp { sr, v: (0..NV).map(|_| AVoice::new()).collect(), last: 0, age: 0, count: 0, bend: ModBus::new() } } }
impl Synth for Arp {
    fn note_on(&mut self, ctx: &Ctx, puck: &Puck, p: &Params, ev: &Ev) {
        let sr = self.sr;
        let (var, frac) = variant_l(puck, p.c, super::legacy_variants::ARP, VARIANTS.len());
        let mut times = env_times(puck, ENV_DEF[var], 1.0);
        if puck.env.is_none() { if let Some(g) = ev.gate { times.d = times.d.max(g as f32 / sr * 0.8); } }
        self.age += 1;
        self.count += 1;
        let gain = ev.vel * if ev.accent { ACCENT_GAIN } else { 1.0 };
        let _ = ctx;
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
        v.var = var; v.frac = frac; v.vel = gain; v.acc = ev.accent; v.count = self.count; v.t = 0;
        v.ctl.start(ev.note, ev.gate, self.age);
        v.gl.jump(ev.note); v.gl.a = coef(0.03, sr);
        v.since_off = 0; v.cc = 0; v.blip = 1.0; v.lfo = Ph(((self.age as f32) * 0.618034).fract() * if var == 6 { 0.0 } else { 1.0 });
        // Stereo: goldener Winkel
        v.pan = pan_gains(0.5 * ((self.age as f32) * 2.399963).sin());
        v.pg = [1.0; 6]; v.sync = 0.0;
        v.fl.reset(); v.fr.reset();
        for k in 0..6 {
            v.ph[k] = Ph(if matches!(var, 3 | 2) { ((k as f32 + 1.0) * 0.381966 + self.age as f32 * 0.07).fract() } else { 0.0 });
            v.pe[k] = 1.0;
            // partial decays over BELL_T[k] · T (−60 dB after T): factor per sample
            let tt = (times.d * 1.6 * if var == 11 { MAR_T[k] } else if var == 13 { [1.0f32, 1.0, 0.18, 1.0, 1.0, 1.0][k] } else { BELL_T[k] }).max(0.02);
            v.pd[k] = (-6.9078 / (tt * sr)).exp();
        }
        v.amp.reset(); v.fenv.reset();
        v.amp.trigger(&times, sr);
        let fe = match var { 3 => EnvTimes::new(0.001, 0.12 + 0.2 * frac, 0.0, 0.1), 0 | 2 => EnvTimes::new(0.001, 0.18, 0.0, 0.1),
            8 => EnvTimes::new(0.001, 0.10 + 0.20 * frac, 0.0, 0.1), 9 => EnvTimes::new(0.001, 0.09, 0.0, 0.05), 10 => EnvTimes::new(0.001, 0.22, 0.0, 0.1),
            13 => EnvTimes::new(0.001, 0.35, 0.0, 0.1), _ => EnvTimes::new(0.001, 0.2, 0.0, 0.1) };
        v.fenv.trigger(&fe, sr);
        self.last = n;
    }
    fn note_off(&mut self, ev: &Ev) {
        let m = ev.note.round() as i32;
        for v in self.v.iter_mut() { if v.ctl.active && !v.ctl.released && v.ctl.midi_note == m && v.ctl.off() { v.amp.release(); v.fenv.release(); } }
    }
    fn render(&mut self, _ctx: &Ctx, _puck: &Puck, _p: &Params, l: &mut [f32], r: &mut [f32]) {
        let sr = self.sr;
        let n = l.len().min(r.len());
        for i in 0..n {
            let (mut yl, mut yr) = (0.0, 0.0);
            for v in self.v.iter_mut() {
                if !v.ctl.active { continue; }
                if v.cc == 0 { v.control(sr, self.bend.semis(v.ctl.note)); v.cc = CI; }
                v.cc -= 1;
                if v.ctl.tick_gate() { v.amp.release(); v.fenv.release(); }
                if v.ctl.released { v.since_off += 1; }
                let a = v.amp.tick();
                v.fenv.tick();
                if v.amp.idle() { v.ctl.active = false; continue; }
                let (gl, gr) = v.gen();
                let g = a * v.vel * 1.1 * VAR_GAIN[v.var];
                if v.var == 3 { yl += gl * g; yr += gr * g; } else { yl += gl * g * v.pan.0 * 1.2; yr += gr * g * v.pan.1 * 1.2; }
            }
            l[i] += soft_limit(yl); r[i] += soft_limit(yr);
        }
    }
    fn silence(&mut self) { for v in self.v.iter_mut() { v.ctl.active = false; v.amp.reset(); v.fenv.reset(); v.fl.reset(); v.fr.reset(); } }
    fn active(&self) -> bool { self.v.iter().any(|v| v.ctl.active) }
    fn bus(&mut self) -> Option<&mut ModBus> { Some(&mut self.bend) }
}
pub fn create(sr: f32) -> Box<dyn crate::api::Source> { Box::new(Driver::new(Arp::new(sr), sr)) }
