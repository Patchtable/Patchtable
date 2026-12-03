//! BASS: monophonic bass with fourteen sound variants: sub sine, sawtooth, square, reese, acid, FM, saw stack, pluck (control c chooses these eight)
//! and appended sub reese, wobble, donk, Moog ladder, funk slap, detuned square (only through `ex["var"]`).
//! Slide = legato portamento without a new attack, accent = louder and (acid) more filter sweep. b = cutoff.
//! Variant `ex["var"]` overrides the choice through c (from index 8 only this way); the remainder of c within the variant (0..1) controls the character
//! (reese: detuning, saw stack: width, acid: resonance, FM: ratio, pluck: length; sub reese: beating, wobble: tempo, donk: resonance position,
//! Moog: filter sweep, slap: hit strength, detuned square: detuning; with `ex["var"]` the remainder is the whole c).
use super::util_b::*;
use crate::api::Ctx;
use crate::api::Params;
use pt_core::Puck;

pub const VARIANTS: [&str; 14] = ["Sub-Sinus", "Sägezahn + Sub", "Rechteck + Sub", "Reese", "Acid (303)", "FM-Bass", "Saw-Stack", "Pluck-Bass",
    "Sub-Reese", "Wobble", "Donk", "Moog-Leiter", "Funk-Slap", "Detune-Rechteck"];
const CI: u32 = 8; // control rate: every 8 samples
/// level matching of the variants
const VAR_GAIN: [f32; 14] = [0.75, 2.2, 0.85, 1.0, 1.7, 0.9, 1.4, 2.0, 0.9, 1.5, 1.8, 2.5, 2.3, 1.0];

const ENV_DEF: [EnvTimes; 14] = [
    EnvTimes::new(0.008, 0.60, 0.80, 0.10),
    EnvTimes::new(0.004, 0.45, 0.35, 0.09),
    EnvTimes::new(0.004, 0.45, 0.40, 0.09),
    EnvTimes::new(0.012, 0.50, 0.85, 0.14),
    EnvTimes::new(0.002, 0.50, 0.60, 0.04),
    EnvTimes::new(0.003, 0.50, 0.25, 0.10),
    EnvTimes::new(0.006, 0.40, 0.55, 0.10),
    EnvTimes::new(0.001, 0.22, 0.00, 0.06),
    EnvTimes::new(0.012, 0.50, 0.85, 0.16), // Sub-Reese
    EnvTimes::new(0.006, 0.50, 0.85, 0.12), // Wobble
    EnvTimes::new(0.001, 0.26, 0.00, 0.06), // Donk
    EnvTimes::new(0.004, 0.55, 0.60, 0.10), // Moog-Leiter
    EnvTimes::new(0.001, 0.30, 0.25, 0.07), // Funk-Slap
    EnvTimes::new(0.004, 0.45, 0.60, 0.09), // Detune-Rechteck
];

#[derive(Clone)]
struct BVoice {
    ctl: Ctl,
    amp: Adsr,
    fenv: Adsr,
    gl: Glide,
    ph: [Ph; 6],
    sub: Ph,
    mph: Ph,
    lad: Ladder,
    svf: Svf,
    lfo: Ph,
    cc: u32,
    var: usize,
    frac: f32,
    vel: f32,
    acc: bool,
    dts: [f32; 6],
    dt: f32,
    fm_y: f32,
    cut_hz: f32,
    bval: f32,
    lad2: Ladder,
    res: f32,
    times: EnvTimes,
    since_off: i64,
    rng: Rng,
    click: f32,
    /// DC blocker (square/acid variants): last input and output per channel
    dcx: [f32; 2],
    dcy: [f32; 2],
}
impl BVoice {
    fn new() -> Self {
        BVoice {
            ctl: Ctl::new(), amp: Adsr::new(), fenv: Adsr::new(), gl: Glide::new(36.0), ph: [Ph(0.0); 6], sub: Ph(0.0), mph: Ph(0.0),
            lad: Ladder::new(), svf: Svf::new(), lfo: Ph(0.0), cc: 0, var: 1, frac: 0.0, vel: 1.0, acc: false, dts: [0.0; 6], dt: 0.0,
            fm_y: 0.0, cut_hz: 1000.0, bval: 0.45, lad2: Ladder::new(), res: 0.3, times: ENV_DEF[1], since_off: 0, rng: Rng::new(1), click: 0.0, dcx: [0.0; 2], dcy: [0.0; 2],
        }
    }
    /// Steuerrate: Frequenz, Filter
    fn control(&mut self, sr: f32, b: f32, bend: f32) {
        let note = self.gl.tick_n(CI) + bend;
        let f = midi_hz(note);
        self.dt = f / sr;
        let fe = self.fenv.level;
        let acc = if self.acc { 1.0 } else { 0.0 };
        let cut;
        let res;
        match self.var {
            0 => { cut = exp_map(b, 250.0, 5000.0); res = 0.1; }
            1 => { cut = exp_map(b, 120.0, 3500.0) * (1.0 + 2.0 * fe * (1.0 + 0.5 * acc)); res = 0.30; }
            2 => { cut = exp_map(b, 100.0, 3000.0) * (1.0 + 2.0 * fe * (1.0 + 0.5 * acc)); res = 0.30; }
            3 => {
                let lf = (TAU * self.lfo.adv(0.25 * CI as f32 / sr)).sin();
                cut = exp_map(b, 150.0, 2500.0) * 2f32.powf(0.35 * lf + 0.6 * fe); res = 0.15 + 0.1 * acc;
                let d = (6.0 + self.frac * 20.0) / 1200.0; // Verstimmung in Oktaven
                let l1 = (TAU * (self.lfo.0 * 1.7)).sin() * 0.0015;
                self.dts[0] = dt_of(f, -d + l1, sr);
                self.dts[1] = dt_of(f, 0.0, sr);
                self.dts[2] = dt_of(f, d - l1, sr);
            }
            4 => {
                let amount = 3.0 + 1.4 * acc; // Oktaven
                cut = exp_map(b, 70.0, 1400.0) * 2f32.powf(amount * fe);
                res = (0.62 + 0.3 * self.frac + 0.12 * acc).min(1.0);
            }
            5 => { cut = 8000.0; res = 0.0; }
            6 => {
                cut = exp_map(b, 150.0, 4500.0) * (1.0 + 2.5 * fe); res = 0.22;
                let d = (8.0 + self.frac * 30.0) / 1200.0;
                for (k, x) in [-1.0f32, -0.5, 0.0, 0.5, 1.0].iter().enumerate() { self.dts[k] = dt_of(f, x * d, sr); }
            }
            7 => { cut = exp_map(b, 100.0, 1800.0) * 2f32.powf(3.0 * fe); res = 0.38; }
            8 => {
                // sub reese: two saws, slow beating (2…10 cents), dark low-pass
                cut = exp_map(b, 90.0, 900.0) * (1.0 + 0.8 * fe); res = 0.0;
                let d = (2.0 + self.frac * 8.0) / 1200.0;
                self.dts[0] = dt_of(f, -d, sr);
                self.dts[1] = dt_of(f, d, sr);
            }
            9 => {
                // wobble: low-pass sweep in time with an LFO (0.8…9 Hz depending on the character)
                let rate = exp_map(self.frac, 0.8, 9.0);
                let lf = 0.5 + 0.5 * (TAU * self.lfo.adv(rate * CI as f32 / sr)).sin();
                cut = exp_map(b, 120.0, 900.0) * 2f32.powf(3.2 * lf); res = 0.42;
            }
            10 => {
                // donk: resonant band-pass follows the note (factor 1.5…6), the envelope pulls it up briefly
                cut = (f * (1.5 + 4.5 * self.frac) * (0.6 + 0.8 * b) * (1.0 + 1.6 * fe)).min(0.3 * sr); res = 0.0;
            }
            11 => {
                // Moog ladder: moderate resonance, envelope sweep 1…2.5 octaves (character)
                cut = exp_map(b, 100.0, 2400.0) * 2f32.powf((1.0 + 1.5 * self.frac) * fe * (1.0 + 0.4 * acc)); res = 0.46;
            }
            12 => {
                // funk slap: very fast, large filter sweep (hit strength = character)
                cut = exp_map(b, 140.0, 2200.0) * 2f32.powf((2.5 + 2.0 * self.frac + 0.8 * acc) * fe); res = 0.22;
            }
            _ => {
                // Detune-Rechteck: zwei Rechtecke ±(4…28) Cent
                cut = exp_map(b, 150.0, 3600.0) * (1.0 + 1.2 * fe); res = 0.12;
                let d = (4.0 + self.frac * 24.0) / 1200.0;
                self.dts[0] = dt_of(f, -d, sr);
                self.dts[1] = dt_of(f, d, sr);
            }
        }
        self.cut_hz = cut;
        self.bval = b;
        self.res = res;
        match self.var {
            0 | 3 => self.svf.set(cut, if self.var == 3 { 1.1 } else { 0.7 }, sr),
            8 => self.svf.set(cut, 0.8, sr),
            10 => self.svf.set(cut, 3.2, sr),
            _ => { self.lad.set(cut, res, sr); self.lad2.set(cut, res, sr); }
        }
    }
    #[inline]
    fn gen(&mut self) -> (f32, f32) {
        let dt = self.dt;
        match self.var {
            0 => {
                let s = sine(self.ph[0].adv(dt));
                let y = 0.7 * s + 0.35 * tanh_fast(2.4 * s) * (0.3 + 0.7 * self.frac);
                let y = self.svf.lp(y);
                (y * 0.85, y * 0.85)
            }
            1 | 2 => {
                let p = self.ph[0].adv(dt);
                let o = if self.var == 1 { saw(p, dt) } else { pulse(p, dt, 0.5 - 0.3 * self.frac) };
                let sub = sine(self.sub.adv(dt));
                let y = self.lad.tick(0.5 * o) + 0.45 * sub;
                (y, y)
            }
            3 => {
                let a = saw(self.ph[0].adv(self.dts[0]), self.dts[0]);
                let b = saw(self.ph[1].adv(self.dts[1]), self.dts[1]);
                let c = saw(self.ph[2].adv(self.dts[2]), self.dts[2]);
                let sub = sine(self.sub.adv(dt));
                let (lp, _, _) = self.svf.tick(0.22 * (a + b + c));
                let y = lp + 0.5 * sub;
                (y, y)
            }
            4 => {
                let p = self.ph[0].adv(dt);
                let o = if self.frac > 0.5 { pulse(p, dt, 0.5) } else { saw(p, dt) };
                let y = self.lad.tick(0.9 * o * if self.acc { 1.25 } else { 1.0 });
                let y = tanh_fast(y * 1.3) * 0.78;
                (y, y)
            }
            5 => {
                // index and feedback shrink at high notes (from ~215 Hz), otherwise the FM bandwidth folds over Nyquist (aliasing)
                let bw = (0.0045 / dt).clamp(0.06, 1.0);
                let idx = (0.3 + (0.6 + 4.5 * self.frac) * (0.25 + 1.5 * self.bval)) * (0.25 + 0.75 * self.fenv.level) * bw;
                let m = sine(self.mph.adv(dt * (1.0 + (self.frac * 3.0).floor())) + 0.3 * bw * self.fm_y);
                self.fm_y = m;
                let c = (TAU * self.ph[0].adv(dt) + idx * m).sin();
                let sub = sine(self.sub.adv(dt));
                let y = 0.8 * c + 0.4 * sub;
                (y, y)
            }
            6 => {
                let mut l = 0.0; let mut r = 0.0;
                let pans = [-0.5f32, -0.25, 0.0, 0.25, 0.5];
                let w = 0.3 + 0.7 * self.frac;
                for k in 0..5 {
                    let o = saw(self.ph[k].adv(self.dts[k]), self.dts[k]);
                    let (gl, gr) = pan_gains(pans[k] * w);
                    l += o * gl; r += o * gr;
                }
                let sub = sine(self.sub.adv(dt));
                let yl = self.lad.tick(0.3 * l);
                let yr = self.lad2.tick(0.3 * r);
                (yl + 0.45 * sub, yr + 0.45 * sub)
            }
            8 => {
                let a = saw(self.ph[0].adv(self.dts[0]), self.dts[0]);
                let b = saw(self.ph[1].adv(self.dts[1]), self.dts[1]);
                let sub = sine(self.sub.adv(dt));
                let y = self.svf.lp(0.3 * (a + b)) + 0.55 * sub;
                (y, y)
            }
            9 => {
                let o = 0.55 * saw(self.ph[0].adv(dt), dt) + 0.3 * pulse(self.ph[1].adv(dt), dt, 0.5);
                let sub = sine(self.sub.adv(dt));
                let y = self.lad.tick(o) + 0.35 * sub;
                (y, y)
            }
            10 => {
                let o = pulse(self.ph[0].adv(dt), dt, 0.5);
                let (_, bp, _) = self.svf.tick(0.5 * o);
                let sub = sine(self.sub.adv(dt));
                let y = tanh_fast(bp * 1.6) * 0.8 + 0.3 * sub * (0.4 + 0.6 * self.amp.level);
                (y, y)
            }
            11 => {
                let a = saw(self.ph[0].adv(dt), dt);
                let b = saw(self.ph[1].adv(self.dts[0]), self.dts[0]);
                let c = pulse(self.ph[2].adv(dt * 0.5), dt * 0.5, 0.35);
                let y = self.lad.tick(0.22 * (a + b + c) * if self.acc { 1.2 } else { 1.0 });
                let y = tanh_fast(y * 1.15) * 0.9;
                (y, y)
            }
            12 => {
                let o = 0.55 * saw(self.ph[0].adv(dt), dt) + 0.35 * pulse(self.ph[1].adv(dt), dt, 0.4);
                let nz = self.rng.bi() * self.click * (0.4 + 0.8 * self.frac);
                self.click *= 0.97;
                let y = self.lad.tick(0.5 * o + 0.6 * nz);
                let sub = sine(self.sub.adv(dt)) * 0.3;
                (y + sub, y + sub)
            }
            13 => {
                let a = pulse(self.ph[0].adv(self.dts[0]), self.dts[0], 0.5);
                let b = pulse(self.ph[1].adv(self.dts[1]), self.dts[1], 0.5);
                let sub = sine(self.sub.adv(dt));
                let yl = self.lad.tick(0.3 * (a + 0.45 * b));
                let yr = self.lad2.tick(0.3 * (b + 0.45 * a));
                (yl + 0.4 * sub, yr + 0.4 * sub)
            }
            _ => {
                let p = self.ph[0].adv(dt);
                let o = 0.6 * saw(p, dt) + 0.4 * pulse(self.ph[1].adv(dt), dt, 0.35);
                let nz = self.rng.bi() * self.click;
                self.click *= 0.985;
                let y = self.lad.tick(0.55 * o + 0.5 * nz);
                let sub = sine(self.sub.adv(dt)) * (0.3 + 0.7 * self.amp.level);
                (y + 0.42 * sub, y + 0.42 * sub)
            }
        }
    }
}
#[inline] fn dt_of(f: f32, oct: f32, sr: f32) -> f32 { f * oct.exp2() / sr }

pub struct Bass {
    sr: f32,
    v: Vec<BVoice>,
    cur: usize,
    age: u64,
    b_s: Smooth,
    a_c: f32,
    bend: ModBus,
    /// control grid of the cutoff smoothing (block-independent)
    sm_cc: u32,
}
impl Bass {
    pub fn new(sr: f32) -> Self {
        Bass { sr, v: (0..3).map(|_| BVoice::new()).collect(), cur: 0, age: 0, b_s: Smooth::new(0.45), a_c: coef(0.02, sr / CI as f32), bend: ModBus::new(), sm_cc: 0 }
    }
}
impl Synth for Bass {
    fn note_on(&mut self, ctx: &Ctx, puck: &Puck, p: &Params, ev: &Ev) {
        let sr = self.sr;
        let (var, frac) = variant_l(puck, p.c, super::legacy_variants::BASS, VARIANTS.len());
        let times = env_times(puck, ENV_DEF[var], 1.0);
        self.age += 1;
        let gain = ev.vel * if ev.accent { ACCENT_GAIN } else { 1.0 };
        let _ = ctx;
        // slide: the last voice still sounds (gate running or just ended) → only glide
        let c = self.cur;
        let can_slide = ev.slide && self.v[c].ctl.active && !self.v[c].amp.idle() && (!self.v[c].ctl.released || self.v[c].since_off < (0.06 * sr) as i64);
        if can_slide {
            let v = &mut self.v[c];
            v.gl.tgt = ev.note;
            v.gl.a = coef(if var == 4 { 0.05 } else { 0.03 }, sr);
            v.ctl.start(ev.note, ev.gate, self.age);
            v.ctl.note = ev.note;
            v.vel = gain; v.acc = ev.accent; v.times = times;
            // strike again from the current level (short attack), filter envelope keeps running
            let mut t = times; t.a = 0.008;
            v.amp.trigger(&t, sr);
            return;
        }
        // new voice: fade out the old one briefly
        self.v[c].amp.kill(0.006, sr);
        self.v[c].fenv.release();
        let n = (0..self.v.len()).filter(|&i| i != c).min_by_key(|&i| (self.v[i].ctl.active as u8, self.v[i].age_key())).unwrap_or(0);
        let v = &mut self.v[n];
        v.var = var; v.frac = frac; v.vel = gain; v.acc = ev.accent; v.times = times;
        v.ctl.start(ev.note, ev.gate, self.age);
        v.gl.jump(ev.note);
        v.gl.a = coef(0.03, sr);
        v.since_off = 0;
        v.fm_y = 0.0;
        v.click = 1.0;
        v.lad.reset(); v.lad2.reset(); v.svf.reset();
        v.dcx = [0.0; 2]; v.dcy = [0.0; 2];
        v.lfo = Ph(if var == 9 { 0.75 } else { 0.0 }); // wobble starts at the low point: same attack for every note
        // deterministic but different start phases (stack/reese): fixed per variant
        let ph0 = |k: usize| -> f32 { ((k as f32) * 0.381966).fract() };
        for k in 0..6 { v.ph[k] = Ph(if matches!(var, 3 | 6 | 8 | 11 | 13) { ph0(k + 1) } else { 0.0 }); }
        v.sub = Ph(0.0); v.mph = Ph(0.0);
        v.rng = Rng::new(self.age as u32 * 7919 + ev.note as u32);
        v.amp.reset(); v.fenv.reset();
        v.amp.trigger(&times, sr);
        let fe = match var { 4 => if ev.accent { EnvTimes::new(0.001, 0.10, 0.0, 0.05) } else { EnvTimes::new(0.001, 0.20, 0.0, 0.05) },
            5 => EnvTimes::new(0.001, 0.18 + 0.4 * frac, 0.12, 0.1), 7 => EnvTimes::new(0.001, 0.05 + 0.25 * frac, 0.0, 0.05),
            6 => EnvTimes::new(0.001, 0.35, 0.2, 0.1), 3 => EnvTimes::new(0.02, 0.6, 0.4, 0.1),
            8 => EnvTimes::new(0.02, 0.6, 0.5, 0.1), 10 => EnvTimes::new(0.001, 0.12, 0.0, 0.05), 11 => EnvTimes::new(0.002, 0.40, 0.25, 0.1),
            12 => EnvTimes::new(0.001, 0.09, 0.05, 0.05), 13 => EnvTimes::new(0.004, 0.30, 0.35, 0.1), _ => EnvTimes::new(0.001, 0.25, 0.0, 0.05) };
        v.fenv.trigger(&fe, sr);
        v.cc = 0;
        self.cur = n;
    }
    fn note_off(&mut self, ev: &Ev) {
        let m = ev.note.round() as i32;
        for v in self.v.iter_mut() {
            if v.ctl.active && !v.ctl.released && v.ctl.midi_note == m && v.ctl.off() { v.amp.release(); v.fenv.release(); }
        }
    }
    fn render(&mut self, _ctx: &Ctx, _puck: &Puck, p: &Params, l: &mut [f32], r: &mut [f32]) {
        let sr = self.sr;
        let tgt_b = p.b;
        let n = l.len().min(r.len());
        for i in 0..n {
            let mut yl = 0.0; let mut yr = 0.0;
            for v in self.v.iter_mut() {
                if !v.ctl.active { continue; }
                if v.cc == 0 { let b = self.b_s.v; v.control(sr, b, self.bend.semis(v.ctl.note)); v.cc = CI; }
                v.cc -= 1;
                if v.ctl.tick_gate() { v.amp.release(); v.fenv.release(); }
                if v.ctl.released { v.since_off += 1; }
                let a = v.amp.tick();
                let _ = v.fenv.tick();
                if v.amp.idle() { v.ctl.active = false; continue; }
                let (mut gl_, mut gr_) = v.gen();
                if matches!(v.var, 2 | 4 | 11 | 12) {
                    // block DC (square with pulse width, acid with asymmetric saturation): high-pass at ~4 Hz
                    let (x0, x1) = (gl_, gr_);
                    gl_ = x0 - v.dcx[0] + 0.9995 * v.dcy[0]; v.dcx[0] = x0; v.dcy[0] = dn(gl_);
                    gr_ = x1 - v.dcx[1] + 0.9995 * v.dcy[1]; v.dcx[1] = x1; v.dcy[1] = dn(gr_);
                }
                let g = a * v.vel * 0.62 * VAR_GAIN[v.var];
                yl += gl_ * g; yr += gr_ * g;
            }
            if self.sm_cc == 0 { self.b_s.tick(tgt_b, self.a_c); self.sm_cc = CI; }
            self.sm_cc -= 1;
            l[i] += soft_limit(yl); r[i] += soft_limit(yr);
        }
    }
    fn silence(&mut self) { for v in self.v.iter_mut() { v.ctl.active = false; v.amp.reset(); v.fenv.reset(); v.lad.reset(); v.svf.reset(); } }
    fn active(&self) -> bool { self.v.iter().any(|v| v.ctl.active) }
    fn bus(&mut self) -> Option<&mut ModBus> { Some(&mut self.bend) }
}
impl BVoice { fn age_key(&self) -> u64 { self.ctl.age } }

pub fn create(sr: f32) -> Box<dyn crate::api::Source> { Box::new(Driver::new(Bass::new(sr), sr)) }
