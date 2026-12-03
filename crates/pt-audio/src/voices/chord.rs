//! CHORD: chord stabs on the scale (twelve voices = two chords overlapping). The sequencer supplies the root as a MIDI note;
//! from it the chord is built from the degrees of the CHORDS table (b: triad, seventh, sus2, sus4, add9, fifth) in key/scale/chord progression.
//! Voicing (`ex["voicing"]`): 0 voice leading (inversion with the smallest movement from the previous chord, position around C4), 1 open (drop 2),
//! 2 wide (root added one octave lower). Sound (`ex["var"]`, since c = rhythm): 0 stab (saw+square, filter envelope), 1 organ (drawbars),
//! 2 keys (FM electric piano), 3 super (three detuned saws per note, wide); appended: 4 pluck (plucked synth), 5 pad (soft, slow rise), 6 brass (opening filter),
//! 7 choir (ah formants). Notes are spread across the stereo image.
use super::util_b::*;
use crate::api::{Ctx, Params};
use pt_core::Puck;

pub const CHORDS: [(&str, &[i32]); 6] = [
    ("Dreiklang", &[0, 2, 4]), ("Septakkord", &[0, 2, 4, 6]), ("Sus2", &[0, 1, 4]), ("Sus4", &[0, 3, 4]), ("Add9", &[0, 2, 4, 8]), ("Quinte", &[0, 4, 7]),
];
pub const VARIANTS: [&str; 8] = ["Stab", "Orgel", "Keys (FM-E-Piano)", "Super (3 Sägen)", "Pluck (Zupf-Synth)", "Pad (weich)", "Brass-Stab", "Chor (Aah)"];
const NV: usize = 12;
const CI: u32 = 8;
const DRAW_R: [f32; 6] = [0.5, 1.5, 1.0, 2.0, 3.0, 4.0];
const DRAW_G: [f32; 6] = [0.6, 0.3, 1.0, 0.8, 0.4, 0.3];

#[derive(Clone)]
struct CVoice {
    ctl: Ctl, amp: Adsr, fenv: Adsr, ph: [Ph; 6], dts: [f32; 6], fl: Svf, fr: Svf, var: usize, vel: f32, acc: bool,
    pan: (f32, f32), f: f32, cc: u32, e: [f32; 2], d: [f32; 2], mph: [f32; 2], idx: f32,
    /// trigger note (key for per-note pitch bend), base values of the phase steps and current bend factor
    key: f32, base: [f32; 6], rat: f32,
}
impl CVoice {
    fn new() -> Self { CVoice { ctl: Ctl::new(), amp: Adsr::new(), fenv: Adsr::new(), ph: [Ph(0.0); 6], dts: [0.0; 6], fl: Svf::new(), fr: Svf::new(), var: 0, vel: 1.0, acc: false, pan: (0.7, 0.7), f: 0.0, cc: 0, e: [1.0; 2], d: [1.0; 2], mph: [0.0; 2], idx: 1.0, key: 0.0, base: [0.0; 6], rat: 1.0 } }
}
pub struct Chord { sr: f32, v: Vec<CVoice>, age: u64, center: f32, bend: ModBus }
impl Chord { pub fn new(sr: f32) -> Self { Chord { sr, v: (0..NV).map(|_| CVoice::new()).collect(), age: 0, center: 60.0, bend: ModBus::new() } } }

impl Synth for Chord {
    fn prepare(&mut self, ctx: &Ctx, puck: &Puck, p: &Params, ev: &mut Ev) {
        let ty = ((p.b.clamp(0.0, 1.0) * CHORDS.len() as f32).floor() as usize).min(CHORDS.len() - 1);
        let ty = puck.ex.get("chord").and_then(|v| v.as_u64()).map(|v| (v as usize).min(CHORDS.len() - 1)).unwrap_or(ty);
        let d0 = note_to_deg(ctx, ev.note, 48);
        let mut notes = [0.0f32; 6];
        let mut nn = 0;
        for &d in CHORDS[ty].1 { notes[nn] = deg_note(ctx, d0 + d, 48); nn += 1; }
        let voicing = ex_f(puck, "voicing").map(|v| v as usize).unwrap_or(0);
        match voicing {
            1 => { // drop 2: second-highest note one octave lower
                if nn >= 3 { let k = nn - 2; notes[k] -= 12.0; }
            }
            2 => { // wide: root added one octave lower
                if nn < 6 { for k in (0..nn).rev() { notes[k + 1] = notes[k]; } notes[0] = notes[1] - 12.0; nn += 1; }
            }
            _ => { // voice leading
                let mean = |n: &[f32; 6], c: usize| n[..c].iter().sum::<f32>() / c as f32;
                let mut best = notes; let mut be = (mean(&notes, nn) - self.center).abs();
                let mut cur = notes;
                for _ in 0..nn {
                    let lo = (0..nn).fold(0, |b, k| if cur[k] < cur[b] { k } else { b });
                    cur[lo] += 12.0;
                    let e = (mean(&cur, nn) - self.center).abs();
                    if e < be { be = e; best = cur; }
                }
                notes = best;
                let m = mean(&notes, nn);
                let sh = if m > 68.0 { -12.0 } else if m < 52.0 { 12.0 } else { 0.0 };
                for k in 0..nn { notes[k] += sh; }
                self.center = mean(&notes, nn);
            }
        }
        // sort by pitch (for the stereo spread)
        for i in 1..nn { let mut j = i; while j > 0 && notes[j - 1] > notes[j] { notes.swap(j - 1, j); j -= 1; } }
        ev.notes = notes; ev.nn = nn;
    }
    fn note_on(&mut self, _ctx: &Ctx, puck: &Puck, _p: &Params, ev: &Ev) {
        let sr = self.sr;
        let var = ex_variant(puck, VARIANTS.len());
        let def = match var {
            1 => EnvTimes::new(0.006, 0.10, 0.85, 0.09),
            2 => EnvTimes::new(0.003, 0.9, 0.0, 0.20),
            3 => EnvTimes::new(0.005, 0.55, 0.15, 0.14),
            4 => EnvTimes::new(0.002, 0.32, 0.0, 0.10),
            5 => EnvTimes::new(0.30, 0.6, 0.8, 0.70),
            6 => EnvTimes::new(0.03, 0.45, 0.65, 0.14),
            7 => EnvTimes::new(0.16, 0.5, 0.8, 0.45),
            _ => EnvTimes::new(0.004, 0.55, 0.0, 0.12),
        };
        let mut times = env_times(puck, def, 1.0);
        if puck.env.is_none() && !matches!(var, 1 | 5 | 6 | 7) { if let Some(g) = ev.gate { times.d = times.d.max(g as f32 / sr * 1.4); } }
        self.age += 1;
        let nn = ev.nn.max(1);
        let gain = ev.vel * if ev.accent { ACCENT_GAIN } else { 1.0 } * 0.9 / (nn as f32).sqrt();
        for k in 0..nn {
            let n = pick_voice(NV, |i| (self.v[i].ctl.active, self.v[i].ctl.released, self.v[i].ctl.age));
            let v = &mut self.v[n];
            if v.ctl.active && !v.amp.idle() { v.amp.kill(0.004, sr); }
            let note = ev.notes[k];
            v.var = var; v.vel = gain; v.acc = ev.accent;
            v.ctl.start(note, ev.gate, self.age);
            v.f = midi_hz(note);
            let det = |c: f32| (c / 1200.0).exp2();
            let dt = v.f / sr;
            match var {
                1 => for j in 0..6 { v.dts[j] = dt * DRAW_R[j]; },
                // modulator and carrier of the first stage run at exactly the same speed (before: 2 ct detuning, which created a DC offset that wobbled at 0.15 Hz)
                2 => { v.dts[0] = dt; v.dts[1] = dt; v.dts[2] = dt * 14.0; v.dts[3] = dt; }
                3 => { v.dts[0] = dt * det(-11.0); v.dts[1] = dt; v.dts[2] = dt * det(11.0); }
                4 => { v.dts[0] = dt; v.dts[1] = dt * det(5.0); }
                5 => { v.dts[0] = dt * det(-9.0); v.dts[1] = dt * det(9.0); v.dts[2] = dt * 0.5; }
                6 => { v.dts[0] = dt * det(-7.0); v.dts[1] = dt; v.dts[2] = dt * det(7.0); }
                7 => { v.dts[0] = dt * det(-6.0); v.dts[1] = dt * det(6.0); }
                _ => { v.dts[0] = dt; v.dts[1] = dt * det(8.0); }
            }
            v.key = ev.note; v.base = v.dts; v.rat = 1.0;
            for j in 0..6 { v.ph[j] = Ph(if matches!(var, 3 | 5 | 6 | 7) { ((j as f32 + 1.0) * 0.381966 + k as f32 * 0.13).fract() } else { 0.0 }); }
            v.mph = [0.0; 2]; v.e = [1.0; 2];
            v.d = [0.08f32.powf(1.0 / (1.1 * sr)), 0.08f32.powf(1.0 / (0.07 * sr))];
            v.idx = 1.0 + 0.5 * ev.vel.min(1.0);
            let pos = if nn > 1 { k as f32 / (nn - 1) as f32 * 2.0 - 1.0 } else { 0.0 };
            v.pan = pan_gains(pos * if matches!(var, 3 | 5 | 7) { 0.7 } else { 0.45 });
            v.cc = 0; v.fl.reset(); v.fr.reset();
            v.amp.reset(); v.fenv.reset();
            v.amp.trigger(&times, sr);
            v.fenv.trigger(&if var == 6 { EnvTimes::new(0.08, 0.5, 0.35, 0.15) } else { EnvTimes::new(0.001, if var == 3 { 0.4 } else if var == 4 { 0.12 } else { 0.28 }, 0.0, 0.1) }, sr);
        }
    }
    fn note_off(&mut self, ev: &Ev) {
        // MIDI: release all chord notes of this trigger (via root proximity: notes of the last group with the same age)
        let _ = ev;
        let newest = self.v.iter().filter(|v| v.ctl.active && !v.ctl.released).map(|v| v.ctl.age).max();
        if let Some(a) = newest { for v in self.v.iter_mut() { if v.ctl.active && !v.ctl.released && v.ctl.age == a && v.ctl.off() { v.amp.release(); v.fenv.release(); } } }
    }
    fn render(&mut self, _ctx: &Ctx, _puck: &Puck, _p: &Params, l: &mut [f32], r: &mut [f32]) {
        let sr = self.sr;
        let n = l.len().min(r.len());
        for i in 0..n {
            let (mut yl, mut yr) = (0.0f32, 0.0f32);
            for v in self.v.iter_mut() {
                if !v.ctl.active { continue; }
                if v.cc == 0 {
                    let ratio = self.bend.ratio(v.key);
                    if ratio != v.rat { v.rat = ratio; for j in 0..6 { v.dts[j] = v.base[j] * ratio; } }
                    let fe = v.fenv.level;
                    let ac = if v.acc { 1.0 } else { 0.0 };
                    let cut = match v.var { 3 => 3200.0 * (1.0 + (1.2 + ac) * fe), 2 => 6000.0, 1 => 7000.0, 4 => 700.0 * (1.0 + (3.5 + ac) * fe), 5 => 1700.0 + 600.0 * fe, 6 => 1000.0 * (1.0 + (3.0 + ac) * fe), 7 => 3600.0, _ => 1500.0 * (1.0 + (1.8 + ac) * fe) };
                    if v.var == 7 {
                        // choir: two formant filters (band-pass) for "ah" – F1 ≈ 750 Hz, F2 ≈ 1250 Hz
                        v.fl.set(750.0, 4.0, sr); v.fr.set(1250.0, 4.0, sr);
                    } else { v.fl.set(cut.min(0.4 * sr), 1.0, sr); v.fr.set(cut.min(0.4 * sr), 1.0, sr); }
                    v.cc = CI;
                }
                v.cc -= 1;
                if v.ctl.tick_gate() { v.amp.release(); v.fenv.release(); }
                let a = v.amp.tick();
                v.fenv.tick();
                if v.amp.idle() { v.ctl.active = false; continue; }
                let (sl, sr_) = match v.var {
                    1 => {
                        let mut s = 0.0;
                        for j in 0..6 { s += sine(v.ph[j].adv(v.dts[j])) * DRAW_G[j]; }
                        let s = v.fl.lp(s * 0.22);
                        (s, s)
                    }
                    2 => {
                        let mut y = [0.0f32; 2];
                        for st in 0..2 {
                            let (mi, ci) = if st == 0 { (0usize, 1usize) } else { (2, 3) };
                            let m = (TAU * v.ph[mi].adv(v.dts[mi])).sin() * v.e[st];
                            v.e[st] *= v.d[st];
                            y[st] = (TAU * v.ph[ci].adv(v.dts[ci]) + m * v.idx * if st == 0 { 1.0 } else { 1.3 }).sin();
                        }
                        let s = 0.6 * y[0] + 0.3 * y[1];
                        (s, s)
                    }
                    3 => {
                        let mut s = 0.0;
                        for j in 0..3 { s += saw(v.ph[j].adv(v.dts[j]), v.dts[j]); }
                        (v.fl.lp(s * 0.33), v.fr.lp(s * 0.33))
                    }
                    4 => {
                        // plucked synth: pulse (PW 0.35) + triangle, filter envelope falls quickly
                        let o = (pulse(v.ph[0].adv(v.dts[0]), v.dts[0], 0.35) + 0.3) * 0.5 + tri(v.ph[1].adv(v.dts[1]), v.dts[1]) * 0.6; // +0.3: DC offset of the pulse 0.35
                        let s = v.fl.lp(o);
                        (s, s)
                    }
                    5 => {
                        // pad: two detuned saws + sine one octave lower, soft filter
                        let o = saw(v.ph[0].adv(v.dts[0]), v.dts[0]) * 0.4 + saw(v.ph[1].adv(v.dts[1]), v.dts[1]) * 0.4 + sine(v.ph[2].adv(v.dts[2])) * 0.35;
                        (v.fl.lp(o), v.fr.lp(o))
                    }
                    6 => {
                        // brass: three saws, the filter opens after the attack (brass blow-in)
                        let mut s = 0.0;
                        for j in 0..3 { s += saw(v.ph[j].adv(v.dts[j]), v.dts[j]); }
                        let o = v.fl.lp(s * 0.36);
                        (o, o)
                    }
                    7 => {
                        // choir: two detuned saws through two band-pass formants (A), a little direct signal for the consonants
                        let o = saw(v.ph[0].adv(v.dts[0]), v.dts[0]) * 0.5 + saw(v.ph[1].adv(v.dts[1]), v.dts[1]) * 0.5;
                        let f1 = v.fl.tick(o).1;
                        let f2 = v.fr.tick(o).1;
                        let s = 0.9 * f1 + 0.7 * f2 + 0.06 * o;
                        (s, s)
                    }
                    _ => {
                        let o = saw(v.ph[0].adv(v.dts[0]), v.dts[0]) * 0.55 + pulse(v.ph[1].adv(v.dts[1]), v.dts[1], 0.5) * 0.45;
                        let s = v.fl.lp(o);
                        (s, s)
                    }
                };
                let g = a * v.vel * [0.8, 1.0, 0.85, 1.0, 0.55, 0.7, 0.95, 0.46][v.var];
                yl += sl * g * v.pan.0 * 1.3; yr += sr_ * g * v.pan.1 * 1.3;
            }
            l[i] += soft_limit(yl); r[i] += soft_limit(yr);
        }
    }
    fn silence(&mut self) { for v in self.v.iter_mut() { v.ctl.active = false; v.amp.reset(); v.fenv.reset(); v.fl.reset(); v.fr.reset(); } }
    fn active(&self) -> bool { self.v.iter().any(|v| v.ctl.active) }
    fn bus(&mut self) -> Option<&mut ModBus> { Some(&mut self.bend) }
}
pub fn create(sr: f32) -> Box<dyn crate::api::Source> { Box::new(Driver::new(Chord::new(sr), sr)) }
