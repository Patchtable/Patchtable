//! WAVE: wavetable synth, four voices, with band-limited tables (computed additively per octave band only up to just below Nyquist,
//! no aliasing). Nine tables from TABLES (Classic, Organ, Vocal, Glass, Digital; appended through `ex.var`: Vocal 2, Sync, Resonance, Reed), four frames each; b = morph
//! (continuous blending between the frames, live-modulatable), c = table, a = fundamental (sequencer).
//! Two slightly detuned oscillators per note (±3 cents) in the stereo image, low-pass with filter envelope.
use super::util_b::*;
use crate::api::{Ctx, Params};
use pt_core::Puck;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

pub const TABLES: [(&str, [&str; 4]); 9] = [
    ("Klassik", ["Sinus", "Dreieck", "Sägezahn", "Rechteck"]),
    ("Orgel", ["Flöte", "Register 8′ 4′", "Volles Werk", "Schnarre"]),
    ("Vokal", ["U", "O", "A", "I"]),
    ("Glas", ["Grundton", "Glocke", "Glas", "Funkeln"]),
    ("Digital", ["Puls 50 %", "Puls 25 %", "Puls 12 %", "Puls 6 %"]),
    // appended tables (index ≥ 5, only through ex.var)
    ("Vokal 2", ["E", "Ö", "Ü", "Ä"]),
    ("Sync", ["Sync 1,5×", "Sync 2,3×", "Sync 3,4×", "Sync 4,8×"]),
    ("Resonanz", ["Tief", "Mitte", "Hoch", "Schrill"]),
    ("Rohrblatt", ["Klarinette", "Oboe", "Harmonium", "Akkordeon"]),
];
/// names of the tables (for displaying the sound variant)
pub const TABLE_NAMES: [&str; 9] = ["Klassik", "Orgel", "Vokal", "Glas", "Digital", "Vokal 2", "Sync", "Resonanz", "Rohrblatt"];
const WAVE_H: usize = 48; // harmonics per frame
const TL: usize = 2048; // table length
const BANDS: usize = 10; // octave bands from 40 Hz
const NV: usize = 4;
const CI: u32 = 8;

/// harmonics (cos, sin) of a frame, peak normalised to 1 (port of waveSpec of the HTML version)
pub fn wave_spec(table: usize, frame: usize) -> ([f32; WAVE_H + 1], [f32; WAVE_H + 1]) {
    let mut re = [0.0f32; WAVE_H + 1];
    let mut im = [0.0f32; WAVE_H + 1];
    let gauss = |n: f32, c: f32, w: f32| (-((n - c) / w).powi(2)).exp();
    for n in 1..=WAVE_H {
        let nf = n as f32;
        let mut a = 0.0f32;
        let mut cosine = false;
        match table {
            0 => match frame {
                0 => a = if n == 1 { 1.0 } else { 0.0 },
                1 => a = if n % 2 == 1 { (if ((n - 1) / 2) % 2 == 1 { -1.0 } else { 1.0 }) * 8.0 / (PI * PI * nf * nf) } else { 0.0 },
                2 => a = 2.0 / (PI * nf),
                _ => a = if n % 2 == 1 { 4.0 / (PI * nf) } else { 0.0 },
            },
            1 => {
                let bars: &[usize] = [&[1usize][..], &[1, 2], &[1, 2, 3, 4, 6, 8], &[1, 3, 5, 6, 8, 10, 12, 16]][frame];
                let lv: &[f32] = [&[1.0f32][..], &[1.0, 0.7], &[1.0, 0.8, 0.6, 0.6, 0.45, 0.4], &[0.6, 0.5, 0.55, 0.4, 0.45, 0.35, 0.3, 0.25]][frame];
                if let Some(k) = bars.iter().position(|&b| b == n) { a = lv[k]; }
            }
            2 => {
                let f = [[2.3f32, 6.5], [3.8, 6.5], [5.5, 9.3], [2.3, 17.5]][frame];
                a = (gauss(nf, f[0], 1.3) + 0.6 * gauss(nf, f[1], 2.2)) / nf.sqrt() + if n == 1 { 0.25 } else { 0.0 };
            }
            3 => {
                let parts: &[(usize, f32)] = [&[(1usize, 1.0f32), (2, 0.15)][..], &[(1, 1.0), (4, 0.5), (7, 0.3)], &[(1, 0.8), (6, 0.55), (11, 0.4), (17, 0.25)], &[(1, 0.5), (13, 0.5), (19, 0.45), (27, 0.4), (37, 0.3)]][frame];
                for &(h, l) in parts { if h == n { a = l; } }
            }
            4 => {
                let d = [0.5f32, 0.25, 0.125, 0.0625][frame];
                a = 2.0 / (PI * nf) * (PI * nf * d).sin();
                cosine = true;
            }
            // Vocal 2: formants E, Ö, Ü, Ä (positions in harmonic numbers as for "Vocal", fundamental ≈ 110 Hz)
            5 => {
                let f = [[3.6f32, 20.0], [3.6, 13.6], [2.7, 17.0], [5.9, 16.4]][frame];
                a = (gauss(nf, f[0], 1.4) + 0.5 * gauss(nf, f[1], 2.4)) / nf.sqrt() + if n == 1 { 0.2 } else { 0.0 };
            }
            // Sync: hard sync – sawtooth with ratio r to the fundamental period, exact via DFT of the waveform (phase like a sawtooth: sin parts)
            6 => {
                let r = [1.5f32, 2.3, 3.4, 4.8][frame];
                const M: usize = 4096;
                let (mut sr_, mut sc_) = (0.0f32, 0.0f32);
                for i in 0..M {
                    let ph = i as f32 / M as f32;
                    let y = 2.0 * (ph * r).fract() - 1.0;
                    sr_ += y * (TAU * nf * ph).cos(); sc_ += y * (TAU * nf * ph).sin();
                }
                re[n] = 2.0 * sr_ / M as f32; im[n] = 2.0 * sc_ / M as f32;
                continue;
            }
            // Resonance: sawtooth through a second-order low-pass filter with resonance at harmonic h (filter sweep as a table)
            7 => {
                let h = [3.0f32, 6.0, 11.0, 18.0][frame];
                let x = nf / h;
                let q = 3.5f32;
                let mag = 1.0 / ((1.0 - x * x).powi(2) + (x / q).powi(2)).sqrt();
                a = mag / nf;
            }
            // Reed: clarinet (odd), oboe (nasal, formant around harmonic 9), harmonium (harmonics 3–5 emphasised), accordion (even harmonics damped)
            _ => match frame {
                0 => a = if n % 2 == 1 { 1.0 / nf.powf(0.9) } else { 0.06 / nf },
                1 => a = (1.0 / nf.powf(0.6) + 1.8 * gauss(nf, 9.0, 3.0) / nf.sqrt()) * (-nf / 24.0).exp(),
                2 => a = (1.0 + 1.5 * gauss(nf, 4.0, 2.0)) / nf * if n == 1 { 0.7 } else { 1.0 },
                _ => a = 1.0 / nf.powf(0.8) * if n % 2 == 0 { 0.55 } else { 1.0 },
            },
        }
        if cosine { re[n] = a; } else { im[n] = a; }
    }
    let mut peak = 0.0f32;
    for i in 0..512 {
        let ph = i as f32 / 512.0 * TAU;
        let mut y = 0.0;
        for n in 1..=WAVE_H { y += re[n] * (n as f32 * ph).cos() + im[n] * (n as f32 * ph).sin(); }
        peak = peak.max(y.abs());
    }
    let k = if peak > 1e-6 { 1.0 / peak } else { 1.0 };
    for n in 1..=WAVE_H { re[n] *= k; im[n] *= k; }
    (re, im)
}

/// band-limited tables: `[table][frame][band]` → TL+1 values (guard value for the interpolation)
pub struct Tables { pub t: Vec<Vec<Vec<Vec<f32>>>> }
fn build_tables(sr: f32) -> Tables {
    let sc: Vec<(f32, f32)> = (0..TL).map(|i| { let a = TAU * i as f32 / TL as f32; (a.cos(), a.sin()) }).collect();
    let mut t = Vec::new();
    for tb in 0..TABLES.len() {
        let mut frames = Vec::new();
        for fr in 0..4 {
            let (re, im) = wave_spec(tb, fr);
            let mut bands = Vec::new();
            for b in 0..BANDS {
                let fmax = 40.0 * 2f32.powi(b as i32);
                let h = ((0.46 * sr / fmax).floor() as usize).clamp(1, WAVE_H);
                let mut v = vec![0.0f32; TL + 1];
                for i in 0..TL {
                    let mut y = 0.0;
                    for n in 1..=h { let (c, s) = sc[(n * i) & (TL - 1)]; y += re[n] * c + im[n] * s; }
                    v[i] = y;
                }
                v[TL] = v[0];
                bands.push(v);
            }
            frames.push(bands);
        }
        t.push(frames);
    }
    Tables { t }
}
fn tables(sr: f32) -> Arc<Tables> {
    static CACHE: OnceLock<Mutex<HashMap<u32, Arc<Tables>>>> = OnceLock::new();
    let m = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let mut g = m.lock().unwrap();
    g.entry(sr as u32).or_insert_with(|| Arc::new(build_tables(sr))).clone()
}
#[inline] fn band_of(f: f32) -> usize { if f <= 40.0 { 0 } else { ((f / 40.0).log2().ceil() as usize).min(BANDS - 1) } }

#[derive(Clone)]
struct WVoice {
    ctl: Ctl, amp: Adsr, fenv: Adsr, gl: Glide,
    ph: [f32; 2], dts: [f32; 2], fl: Svf, fr: Svf, cc: u32, tb: usize, band: usize, vel: f32, acc: bool, since_off: i64, pan: [(f32, f32); 2],
}
impl WVoice {
    fn new() -> Self { WVoice { ctl: Ctl::new(), amp: Adsr::new(), fenv: Adsr::new(), gl: Glide::new(60.0), ph: [0.0; 2], dts: [0.0; 2], fl: Svf::new(), fr: Svf::new(), cc: 0, tb: 0, band: 0, vel: 1.0, acc: false, since_off: 0, pan: [(0.7, 0.7); 2] } }
}
pub struct Wave { sr: f32, tabs: Arc<Tables>, v: Vec<WVoice>, last: usize, age: u64, morph: Smooth, a_s: f32, bend: ModBus }
impl Wave {
    pub fn new(sr: f32) -> Self { Wave { sr, tabs: tables(sr), v: (0..NV).map(|_| WVoice::new()).collect(), last: 0, age: 0, morph: Smooth::new(0.25), a_s: coef(0.012, sr), bend: ModBus::new() } }
}
impl Synth for Wave {
    fn note_on(&mut self, _ctx: &Ctx, puck: &Puck, p: &Params, ev: &Ev) {
        let sr = self.sr;
        let (tb, _) = variant_l(puck, p.c, super::legacy_variants::WAVE, TABLES.len());
        let times = env_times(puck, EnvTimes::new(0.005, 0.30, 0.45, 0.14), 1.0);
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
        v.tb = tb; v.vel = gain; v.acc = ev.accent;
        v.ctl.start(ev.note, ev.gate, self.age);
        v.gl.jump(ev.note); v.gl.a = coef(0.03, sr);
        v.since_off = 0; v.cc = 0;
        v.ph = [0.0, 0.0];
        v.fl.reset(); v.fr.reset();
        v.pan = [pan_gains(-0.45), pan_gains(0.45)];
        v.amp.reset(); v.fenv.reset();
        v.amp.trigger(&times, sr);
        v.fenv.trigger(&EnvTimes::new(0.001, 0.3, 0.2, 0.1), sr);
        self.last = n;
    }
    fn note_off(&mut self, ev: &Ev) {
        let m = ev.note.round() as i32;
        for v in self.v.iter_mut() { if v.ctl.active && !v.ctl.released && v.ctl.midi_note == m && v.ctl.off() { v.amp.release(); v.fenv.release(); } }
    }
    fn render(&mut self, _ctx: &Ctx, _puck: &Puck, p: &Params, l: &mut [f32], r: &mut [f32]) {
        let sr = self.sr;
        let n = l.len().min(r.len());
        let tabs = self.tabs.clone();
        for i in 0..n {
            let m = self.morph.tick(p.b, self.a_s) * 3.0;
            let f0 = (m.floor() as usize).min(2);
            let fr = (m - f0 as f32).clamp(0.0, 1.0);
            let (mut yl, mut yr) = (0.0f32, 0.0f32);
            for v in self.v.iter_mut() {
                if !v.ctl.active { continue; }
                if v.cc == 0 {
                    let f = midi_hz(v.gl.tick_n(CI) + self.bend.semis(v.ctl.note));
                    let dt = f / sr;
                    v.dts = [dt * (-3.0f32 / 1200.0).exp2(), dt * (3.0f32 / 1200.0).exp2()];
                    v.band = band_of(f * 1.002);
                    let cut = (5200.0 * (1.0 + (1.2 + if v.acc { 1.0 } else { 0.0 }) * v.fenv.level)).min(0.4 * sr);
                    v.fl.set(cut, 0.7, sr); v.fr.set(cut, 0.7, sr);
                    v.cc = CI;
                }
                v.cc -= 1;
                if v.ctl.tick_gate() { v.amp.release(); v.fenv.release(); }
                if v.ctl.released { v.since_off += 1; }
                let a = v.amp.tick();
                v.fenv.tick();
                if v.amp.idle() { v.ctl.active = false; continue; }
                let tf = &tabs.t[v.tb];
                let mut s = [0.0f32; 2];
                for k in 0..2 {
                    let x = v.ph[k] * TL as f32;
                    let i0 = x as usize & (TL - 1);
                    let fx = x - x.floor();
                    let rd = |t: &Vec<f32>| t[i0] + (t[i0 + 1] - t[i0]) * fx;
                    let lo = rd(&tf[f0][v.band]);
                    s[k] = if fr > 1e-4 { lo + (rd(&tf[f0 + 1][v.band]) - lo) * fr } else { lo };
                    v.ph[k] += v.dts[k]; if v.ph[k] >= 1.0 { v.ph[k] -= 1.0; }
                }
                let sl = v.fl.lp(s[0] * v.pan[0].0 + s[1] * v.pan[1].0);
                let sr_ = v.fr.lp(s[0] * v.pan[0].1 + s[1] * v.pan[1].1);
                let g = a * v.vel * 0.42;
                yl += sl * g; yr += sr_ * g;
            }
            l[i] += soft_limit(yl); r[i] += soft_limit(yr);
        }
    }
    fn silence(&mut self) { for v in self.v.iter_mut() { v.ctl.active = false; v.amp.reset(); v.fenv.reset(); v.fl.reset(); v.fr.reset(); } }
    fn active(&self) -> bool { self.v.iter().any(|v| v.ctl.active) }
    fn bus(&mut self) -> Option<&mut ModBus> { Some(&mut self.bend) }
}
pub fn create(sr: f32) -> Box<dyn crate::api::Source> { Box::new(Driver::new(Wave::new(sr), sr)) }
