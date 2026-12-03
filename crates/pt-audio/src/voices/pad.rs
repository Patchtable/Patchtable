//! PAD: pad sound (chord from scale degrees 1-3-5 above the root `a`), ten sound variants: warm drone, strings ensemble, analog (unison saw, filter LFO),
//! choir (formants, vibrato), glass (additive partials) – these five are chosen by control c – and appended ice, abyss, sweep, tape strings, morph
//! (only through `ex["var"]`; there the remainder is the whole c: ice = brightness of the highs, abyss = depth of the detuning, sweep/morph = tempo, tape = wow).
//! The envelope comes from `puck.env` (gate = one bar, restarts with every bar; times ×4). Without an envelope the pad sounds
//! continuously (fade-in in about 1.2 s). The chord follows key, scale and chord progression (`ctx`) and glides softly at the bar change.
//! A trigger (listening in the envelope editor) plays four steps with the default curve; MIDI play sets the chord to the played note.
use super::util_b::*;
use crate::api::{Ctx, Params};
use pt_core::Puck;

pub const VARIANTS: [&str; 10] = ["Warm-Drone", "Strings-Ensemble", "Analog", "Chor (Formanten)", "Glas", "Eis", "Abgrund", "Sweep", "Tape-Strings", "Morph"];
const CI: u32 = 8;
/// level matching of the variants (drone, strings, analog, choir, glass)
const VAR_GAIN: [f32; 10] = [0.6, 1.5, 1.0, 0.6, 3.0, 2.2, 0.85, 1.4, 1.4, 1.4];
const DEF_ENV: EnvTimes = EnvTimes::new(0.15, 1.1, 0.85, 1.0);
/// formants (Hz) of the vowels a e i o u
const VOWELS: [[f32; 3]; 5] = [[800.0, 1150.0, 2900.0], [400.0, 1700.0, 2600.0], [270.0, 2140.0, 2950.0], [450.0, 800.0, 2830.0], [325.0, 700.0, 2530.0]];
const GLASS_R: [f32; 5] = [1.0, 2.0, 3.01, 4.98, 7.04];
const GLASS_G: [f32; 5] = [1.0, 0.45, 0.55, 0.30, 0.22];

struct Ensemble { buf: Vec<f32>, w: usize, mask: usize, ph: [f32; 3], rate: [f32; 3], base: f32, depth: f32, sr: f32 }
impl Ensemble {
    fn new(sr: f32) -> Self {
        let n = ((0.06 * sr) as usize).next_power_of_two();
        Ensemble { buf: vec![0.0; n], w: 0, mask: n - 1, ph: [0.0, 0.33, 0.67], rate: [0.31, 0.47, 0.71], base: 0.014 * sr, depth: 0.0035 * sr, sr }
    }
    #[inline] fn tap(&self, d: f32) -> f32 {
        let pos = self.w as f32 - d;
        let i0 = pos.floor();
        let fr = pos - i0;
        let a = self.buf[(i0 as isize as usize) & self.mask];
        let b = self.buf[((i0 as isize + 1) as usize) & self.mask];
        a + (b - a) * fr
    }
    #[inline] fn tick(&mut self, x: f32) -> (f32, f32) {
        self.buf[self.w & self.mask] = x;
        self.w = (self.w + 1) & self.mask;
        let mut l = 0.0; let mut r = 0.0;
        for k in 0..3 {
            self.ph[k] += self.rate[k] / self.sr; if self.ph[k] >= 1.0 { self.ph[k] -= 1.0; }
            let ml = (TAU * self.ph[k]).sin();
            let mr = (TAU * (self.ph[k] + 0.5)).sin();
            l += self.tap(self.base + self.depth * ml * (1.0 + 0.2 * k as f32));
            r += self.tap(self.base + self.depth * mr * (1.0 + 0.2 * k as f32));
        }
        (l * 0.45 + x * 0.25, r * 0.45 + x * 0.25)
    }
    fn reset(&mut self) { for v in self.buf.iter_mut() { *v = 0.0; } }
}

#[derive(Clone, Copy)]
struct PNote { g: Glide, ph: [Ph; 10], ph2: [Ph; 5], dts: [f32; 10], on: bool }
impl PNote { fn new() -> Self { PNote { g: Glide::new(48.0), ph: [Ph(0.0); 10], ph2: [Ph(0.0); 5], dts: [0.0; 10], on: false } } }

pub struct Pad {
    sr: f32,
    n: [PNote; 4],
    nn: usize,
    var: usize,
    frac: f32,
    targets: [f32; 4],
    fl: [Svf; 2],
    form: [[Svf; 3]; 2],
    ens: Ensemble,
    amp: Adsr,
    drone: Smooth,
    drone_a: f32,
    last_bar: i64,
    gate_left: i64,
    aud_left: i64,
    run: f32,
    cut: Smooth,
    cut_a: f32,
    lfo: Ph,
    lfo2: Ph,
    vow: Ph,
    vib: Ph,
    cc: u32,
    times: EnvTimes,
    use_env: bool,
    midi_root: Option<i32>,
    held: usize,
    rng: Rng,
    breath: Lp1,
    dtg: f32,
    bright: f32,
    shimmer: [Ph; 5],
    bend: ModBus,
    /// ice: high-pass per channel; sweep/morph: slow sweep; tape: wow and flutter
    hp: [Lp1; 2],
    swp: Ph,
    wow: Ph,
    flut: Ph,
    /// cached (do not change per sample): breathing factor (control rate), pan gains per voice
    breathe: f32,
    pg0: [(f32, f32); 4],
    pg2: [(f32, f32); 3],
    /// glass: shimmer level per note and partial, computed at control rate
    sh: [[f32; 5]; 4],
}
impl Pad {
    pub fn new(sr: f32) -> Self {
        let mut p = Pad {
            sr, n: [PNote::new(); 4], nn: 3, var: 2, frac: 0.0, targets: [48.0; 4], fl: [Svf::new(); 2], form: [[Svf::new(); 3]; 2],
            ens: Ensemble::new(sr), amp: Adsr::new(), drone: Smooth::new(0.0), drone_a: coef(0.4, sr), last_bar: i64::MIN, gate_left: -1, aud_left: 0,
            run: 0.0, cut: Smooth::new(1500.0), cut_a: coef(0.03, sr / CI as f32), lfo: Ph(0.0), lfo2: Ph(0.3), vow: Ph(0.0), vib: Ph(0.0), cc: 0,
            times: DEF_ENV, use_env: false, midi_root: None, held: 0, rng: Rng::new(0x5ad), breath: Lp1::default(), dtg: 1.0, bright: 0.4, shimmer: [Ph(0.0); 5], bend: ModBus::new(), hp: [Lp1::default(); 2], swp: Ph(0.0), wow: Ph(0.0), flut: Ph(0.0),
            breathe: 1.0, pg0: [pan_gains(0.0), pan_gains(-0.3), pan_gains(0.3), pan_gains(0.0)], pg2: [(1.0, 0.0); 3], sh: [[1.0; 5]; 4],
        };
        p.breath.set_cut(2500.0, sr);
        for h in p.hp.iter_mut() { h.set_cut(600.0, sr); }
        p
    }
    fn chord_targets(&mut self, ctx: &Ctx, p: &Params) {
        let root_deg = match self.midi_root { Some(m) => note_to_deg(ctx, m as f32, 48), None => (p.a * 14.0).round() as i32 };
        // (degree offset, octave offset in semitones) per chord note
        let (offs, nn): ([(i32, f32); 4], usize) = match self.var {
            0 => ([(0, -12.0), (0, 0.0), (4, 0.0), (0, 12.0)], 4),
            1 => ([(0, 0.0), (2, 0.0), (4, 0.0), (0, -12.0)], 4),
            2 | 3 | 9 => ([(0, 0.0), (2, 0.0), (4, 0.0), (0, 0.0)], 3),
            4 => ([(0, 0.0), (2, 0.0), (4, 0.0), (0, 12.0)], 4),
            5 => ([(0, 12.0), (2, 12.0), (4, 12.0), (0, 0.0)], 3),
            6 => ([(0, -24.0), (0, -12.0), (4, -12.0), (0, 0.0)], 4),
            _ => ([(0, 0.0), (2, 0.0), (4, 0.0), (0, -12.0)], 4),
        };
        self.nn = nn;
        for k in 0..nn { self.targets[k] = deg_note(ctx, root_deg + offs[k].0, 48) + offs[k].1; }
    }
    fn start_env(&mut self, gate_frames: i64) {
        self.amp.trigger(&self.times, self.sr);
        self.gate_left = gate_frames.max(1);
    }
    fn control(&mut self) {
        let sr = self.sr;
        let dtc = 1.0 / sr * CI as f32;
        self.lfo.0 = (self.lfo.0 + 0.11 * dtc).fract();
        self.lfo2.0 = (self.lfo2.0 + 0.07 * dtc).fract();
        self.vow.0 = (self.vow.0 + 0.045 * dtc).fract();
        self.vib.0 = (self.vib.0 + 5.2 * dtc).fract();
        self.swp.0 = (self.swp.0 + if self.var == 7 { exp_map(self.frac, 0.02, 0.25) } else { exp_map(self.frac, 0.03, 0.4) } * dtc).fract();
        self.wow.0 = (self.wow.0 + (0.35 + 0.5 * self.frac) * dtc).fract();
        self.flut.0 = (self.flut.0 + 6.3 * dtc).fract();
        self.breathe = 1.0 + 0.12 * (TAU * self.lfo2.0).sin();
        let b = self.bright;
        let cut = match self.var {
            0 => exp_map(b, 150.0, 1800.0) * 2f32.powf(0.4 * (TAU * self.lfo.0).sin()),
            1 => exp_map(b, 500.0, 6500.0),
            2 => exp_map(b, 250.0, 5000.0) * 2f32.powf(0.35 * (TAU * self.lfo.0).sin()),
            3 => exp_map(b, 1500.0, 9000.0),
            4 => exp_map(b, 1500.0, 12000.0),
            5 => exp_map(b, 3000.0, 14000.0),
            6 => exp_map(b, 100.0, 1000.0) * 2f32.powf(0.3 * (TAU * self.lfo.0).sin()),
            7 => exp_map(b, 200.0, 1800.0) * 2f32.powf(3.2 * (0.5 + 0.5 * (TAU * self.swp.0).sin())),
            8 => exp_map(b, 700.0, 4500.0),
            _ => exp_map(b, 400.0, 6000.0),
        };
        if self.var == 5 { for h in self.hp.iter_mut() { h.set_cut(exp_map(self.frac, 250.0, 1600.0), sr); } }
        let cutv = self.cut.tick(cut, self.cut_a * 3.0);
        let q = match self.var { 2 => 0.9, 7 => 1.7, 6 => 0.8, _ => 0.7 };
        for f in self.fl.iter_mut() { f.set(cutv, q, sr); }
        let det = |ct: f32| (ct / 1200.0).exp2();
        let spread = self.dtg;
        // pitches
        let bs = self.bend.semis_opt(self.midi_root.map(|m| m as f32));
        for k in 0..self.nn {
            let note = self.n[k].g.tick_n(CI) + bs;
            let f = midi_hz(note);
            let dt = f / sr;
            let nt = &mut self.n[k];
            match self.var {
                0 => { nt.dts[0] = dt * det(-4.0 * spread); nt.dts[1] = dt * det(4.0 * spread); nt.dts[2] = dt; }
                1 => { for (j, c) in [-13.0f32, -5.0, 4.0, 12.0].iter().enumerate() { nt.dts[j] = dt * det(c * spread); } }
                2 => { for (j, c) in [-9.0f32, 0.0, 9.0].iter().enumerate() { nt.dts[j] = dt * det(c * spread); } }
                3 => {
                    let vib = 1.0 + 0.0022 * (TAU * self.vib.0).sin() * ((self.run / (0.8 * sr)).min(1.0));
                    nt.dts[0] = dt * det(-5.0 * spread) * vib; nt.dts[1] = dt * det(5.0 * spread) * vib;
                }
                4 => { for j in 0..5 { nt.dts[j] = dt * GLASS_R[j]; nt.dts[5 + j] = dt * GLASS_R[j] * det(3.0 + 2.0 * j as f32); } }
                5 => { nt.dts[0] = dt * det(-7.0 * spread); nt.dts[1] = dt * det(7.0 * spread); }
                6 => { let d = (3.0 + 5.0 * self.frac) * spread; nt.dts[0] = dt * det(-d); nt.dts[1] = dt * det(d); }
                7 => { for (j, c) in [-8.0f32, 0.0, 8.0].iter().enumerate() { nt.dts[j] = dt * det(c * spread); } }
                8 => {
                    // tape: wow (slow, up to ±0.25 %) plus flutter (fast, ±0.06 %)
                    let wow = 1.0 + (0.0010 + 0.0015 * self.frac) * (TAU * self.wow.0).sin() + 0.0006 * (TAU * self.flut.0).sin();
                    nt.dts[0] = dt * det(-6.0 * spread) * wow; nt.dts[1] = dt * det(6.0 * spread) * wow;
                }
                _ => { nt.dts[0] = dt * det(-5.0 * spread); nt.dts[1] = dt * det(5.0 * spread); nt.dts[2] = dt; }
            }
        }
        if self.var == 4 {
            for j in 0..5 { let rate = [0.13, 0.19, 0.27, 0.37, 0.53][j]; self.shimmer[j].0 = (self.shimmer[j].0 + rate * CI as f32 / sr).fract(); }
            for k in 0..4 { for j in 0..5 { self.sh[k][j] = 0.65 + 0.35 * (TAU * self.shimmer[j].0 + k as f32 * 1.3).sin(); } }
        }
        if self.var == 3 {
            // vowel cross-fade
            let x = self.vow.0 * 5.0;
            let i0 = x.floor() as usize % 5; let i1 = (i0 + 1) % 5; let fr = x - x.floor();
            let fr = fr * fr * (3.0 - 2.0 * fr);
            for ch in 0..2 {
                for k in 0..3 {
                    let f = lerp(VOWELS[i0][k], VOWELS[i1][k], fr) * (1.0 + 0.02 * if ch == 0 { 1.0 } else { -1.0 });
                    self.form[ch][k].set(f, [7.0, 9.0, 11.0][k], sr);
                }
            }
        }
    }
    #[inline]
    fn gen(&mut self) -> (f32, f32) {
        match self.var {
            0 => {
                let (mut l, mut r) = (0.0, 0.0);
                for k in 0..4 {
                    let nt = &mut self.n[k];
                    let (a, b, c) = (nt.ph[0].adv(nt.dts[0]), nt.ph[1].adv(nt.dts[1]), nt.ph[2].adv(nt.dts[2]));
                    let y = if k == 0 { 0.9 * sine(c) } else { 0.5 * (tri(a, nt.dts[0]) + tri(b, nt.dts[1])) + 0.25 * sine(c) };
                    let g = [0.9, 0.55, 0.45, 0.30][k];
                    let (gl, gr) = self.pg0[k];
                    l += y * g * gl; r += y * g * gr;
                }
                let breathe = self.breathe;
                let (l, r) = (self.fl[0].lp(l * breathe), self.fl[1].lp(r * breathe));
                (tanh_fast(l * 0.5) * 0.9, tanh_fast(r * 0.5) * 0.9)
            }
            1 => {
                let mut m = 0.0;
                for k in 0..4 {
                    let nt = &mut self.n[k];
                    let g = if k == 3 { 0.5 } else { 1.0 };
                    for j in 0..4 { m += saw(nt.ph[j].adv(nt.dts[j]), nt.dts[j]) * g; }
                }
                let m = self.fl[0].lp(m * 0.045);
                let (l, r) = self.ens.tick(m);
                (l, r)
            }
            2 => {
                let (mut l, mut r) = (0.0, 0.0);
                for k in 0..3 {
                    let nt = &mut self.n[k];
                    for j in 0..3 {
                        let o = saw(nt.ph[j].adv(nt.dts[j]), nt.dts[j]);
                        let (gl, gr) = self.pg2[(j + k) % 3];
                        l += o * gl; r += o * gr;
                    }
                }
                (self.fl[0].lp(l * 0.1), self.fl[1].lp(r * 0.1))
            }
            3 => {
                let (mut l, mut r) = (0.0, 0.0);
                for k in 0..3 {
                    let nt = &mut self.n[k];
                    l += saw(nt.ph[0].adv(nt.dts[0]), nt.dts[0]);
                    r += saw(nt.ph[1].adv(nt.dts[1]), nt.dts[1]);
                }
                let nz = self.breath.tick(self.rng.bi()) * 0.15;
                let (l, r) = (l * 0.3 + nz, r * 0.3 + nz);
                let mut yl = 0.0; let mut yr = 0.0;
                for k in 0..3 {
                    let g = [1.0, 0.55, 0.3][k];
                    yl += self.form[0][k].tick(l).1 * g; yr += self.form[1][k].tick(r).1 * g;
                }
                (self.fl[0].lp(yl * 0.55), self.fl[1].lp(yr * 0.55))
            }
            5 => {
                // ice: two saws per note one octave higher, lows filtered away, ensemble chorus
                let mut m = 0.0;
                for k in 0..3 { let nt = &mut self.n[k]; m += saw(nt.ph[0].adv(nt.dts[0]), nt.dts[0]) + saw(nt.ph[1].adv(nt.dts[1]), nt.dts[1]); }
                let m = self.fl[0].lp(m * 0.09);
                let (l, r) = self.ens.tick(m);
                (l - self.hp[0].tick(l), r - self.hp[1].tick(r))
            }
            6 => {
                // abyss: four deep notes, two slightly detuned saws each, dark low-pass, light saturation
                let (mut l, mut r) = (0.0, 0.0);
                for k in 0..4 {
                    let nt = &mut self.n[k];
                    let y = saw(nt.ph[0].adv(nt.dts[0]), nt.dts[0]) + saw(nt.ph[1].adv(nt.dts[1]), nt.dts[1]);
                    let g = [0.9, 0.8, 0.5, 0.35][k];
                    let (gl, gr) = self.pg0[k];
                    l += y * g * gl; r += y * g * gr;
                }
                (tanh_fast(self.fl[0].lp(l * 0.16) * 1.3) * 0.8, tanh_fast(self.fl[1].lp(r * 0.16) * 1.3) * 0.8)
            }
            7 => {
                // sweep: unison saws, the low-pass slowly sweeps up and down (resonance 1.7)
                let (mut l, mut r) = (0.0, 0.0);
                for k in 0..4 {
                    let nt = &mut self.n[k];
                    let g = if k == 3 { 0.6 } else { 1.0 };
                    for j in 0..3 {
                        let o = saw(nt.ph[j].adv(nt.dts[j]), nt.dts[j]) * g;
                        let (gl, gr) = self.pg2[(j + k) % 3];
                        l += o * gl; r += o * gr;
                    }
                }
                (self.fl[0].lp(l * 0.085), self.fl[1].lp(r * 0.085))
            }
            8 => {
                // tape strings: two saws per note with wow/flutter, soft low-pass, quiet tape noise
                let (mut l, mut r) = (0.0, 0.0);
                for k in 0..4 {
                    let nt = &mut self.n[k];
                    let g = if k == 3 { 0.5 } else { 1.0 };
                    l += saw(nt.ph[0].adv(nt.dts[0]), nt.dts[0]) * g; r += saw(nt.ph[1].adv(nt.dts[1]), nt.dts[1]) * g;
                }
                let nz = self.rng.bi() * 0.012;
                (self.fl[0].lp(l * 0.1 + nz), self.fl[1].lp(r * 0.1 + nz))
            }
            9 => {
                // morph: saw ↔ square with wandering pulse width, slowly cross-faded
                let m = 0.5 + 0.5 * (TAU * self.swp.0).sin();
                let pw = 0.5 - 0.38 * m;
                let (mut l, mut r) = (0.0, 0.0);
                for k in 0..3 {
                    let nt = &mut self.n[k];
                    let a = saw(nt.ph[0].adv(nt.dts[0]), nt.dts[0]);
                    let b = pulse(nt.ph[1].adv(nt.dts[1]), nt.dts[1], pw) - (2.0 * pw - 1.0); // subtract the DC part of the pulse width
                    let c = saw(nt.ph[2].adv(nt.dts[2]), nt.dts[2]);
                    l += lerp(a, b, m) + 0.4 * c; r += lerp(b, a, m) + 0.4 * c;
                }
                (self.fl[0].lp(l * 0.1), self.fl[1].lp(r * 0.1))
            }
            _ => {
                let (mut l, mut r) = (0.0, 0.0);
                for k in 0..4 {
                    let nt = &mut self.n[k];
                    let g = [1.0, 0.8, 0.7, 0.5][k];
                    for j in 0..5 {
                        let sh = self.sh[k][j];
                        l += sine(nt.ph[j].adv(nt.dts[j])) * GLASS_G[j] * sh * g;
                        r += sine(nt.ph2[j].adv(nt.dts[5 + j])) * GLASS_G[j] * sh * g;
                    }
                }
                (self.fl[0].lp(l * 0.045), self.fl[1].lp(r * 0.045))
            }
        }
    }
}
impl Synth for Pad {
    fn begin_block(&mut self, ctx: &Ctx, puck: &Puck, p: &Params) {
        let (var, frac) = variant_l(puck, p.c, super::legacy_variants::PAD, VARIANTS.len());
        if var != self.var {
            self.var = var;
            for k in 0..4 { self.n[k].g.jump(self.targets[k]); }
        }
        self.frac = frac;
        self.bright = p.b;
        self.dtg = ex_f(puck, "un").map(|u| (u * 2.0).clamp(0.0, 2.0)).unwrap_or(1.0);
        let m = self.dtg.min(1.5);
        self.pg2 = [pan_gains(-0.6f32 * m), pan_gains(0.0f32 * m), pan_gains(0.6f32 * m)];
        self.chord_targets(ctx, p);
        for k in 0..self.nn {
            self.n[k].g.a = coef(0.15, self.sr);
            if !self.n[k].on { self.n[k].g.jump(self.targets[k]); self.n[k].on = true; }
            self.n[k].g.tgt = self.targets[k];
        }
        self.use_env = puck.env.is_some();
        self.times = env_times(puck, DEF_ENV, 4.0);
        if self.use_env {
            if ctx.bar != self.last_bar { self.last_bar = ctx.bar; let g = (16.0 * ctx.step_secs * 0.97 * self.sr) as i64; self.start_env(g); }
        } else { self.last_bar = ctx.bar; }
    }
    fn note_on(&mut self, _ctx: &Ctx, _puck: &Puck, _p: &Params, ev: &Ev) {
        if ev.step.is_none() {
            self.midi_root = Some(ev.note.round() as i32); self.held += 1;
        } else if !self.use_env {
            // listen: default curve over four steps, afterwards continuous again
            let g = ev.gate.unwrap_or(24000) as i64 * 4;
            self.times = DEF_ENV;
            self.drone.v = 0.0;
            self.start_env(g);
            self.aud_left = g + (self.times.r * 1.5 * self.sr) as i64;
        }
    }
    fn note_off(&mut self, _ev: &Ev) {
        if self.held > 0 { self.held -= 1; }
        if self.held == 0 { self.midi_root = None; }
    }
    fn render(&mut self, ctx: &Ctx, _puck: &Puck, _p: &Params, l: &mut [f32], r: &mut [f32]) {
        let n = l.len().min(r.len());
        for i in 0..n {
            if self.cc == 0 { self.control(); self.cc = CI; }
            self.cc -= 1;
            self.run += 1.0;
            if self.gate_left > 0 { self.gate_left -= 1; if self.gate_left == 0 { self.amp.release(); } }
            let mode_env = self.use_env || self.aud_left > 0;
            if self.aud_left > 0 { self.aud_left -= 1; }
            let env_lv = self.amp.tick();
            let g = if mode_env { env_lv } else {
                // the drone sounds only while the clock runs (or while a MIDI key is held); on pause it fades out quickly
                let on = ctx.playing || self.held > 0;
                if on {
                    let a = if self.run > 2.2 * self.sr { coef(0.05, self.sr) } else { self.drone_a };
                    self.drone.tick(1.0, a)
                } else { self.drone.tick(0.0, coef(0.03, self.sr)) }
            };
            if mode_env { self.drone.v = 0.0; }
            if g < 1e-5 { continue; }
            let (yl, yr) = self.gen();
            let k = 0.8 * VAR_GAIN[self.var];
            l[i] += soft_limit(yl * g * k); r[i] += soft_limit(yr * g * k);
        }
    }
    fn silence(&mut self) {
        self.amp.reset(); self.drone.v = 0.0; self.aud_left = 0; self.gate_left = -1; self.ens.reset();
        for f in self.fl.iter_mut() { f.reset(); }
        for ch in self.form.iter_mut() { for f in ch.iter_mut() { f.reset(); } }
        self.run = 0.0; self.last_bar = i64::MIN;
    }
    fn active(&self) -> bool { !self.use_env || !self.amp.idle() || self.aud_left > 0 }
    fn bus(&mut self) -> Option<&mut ModBus> { Some(&mut self.bend) }
}
pub fn create(sr: f32) -> Box<dyn crate::api::Source> { Box::new(Driver::new(Pad::new(sr), sr)) }
