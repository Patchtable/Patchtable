//! Granular puck (`granular`): a cloud of small grains from one spot of the sample.
//!
//! Controls: `a` position in the sample (within `gr_start`…`gr_end`), `b` grain size (15–400 ms, exponential),
//! `c` density (2–60 grains/s, exponential). `Puck::gr = (pitch in semitones, scatter 0–1)`: the scatter spreads
//! position (±12 % of the range), pitch (±0.6 semitone) and stereo position per grain (as in the HTML version).
//!
//! Every step of the step ring starts the cloud for the hold time (default: one step); in drone mode (`gr_mode = 1`)
//! it keeps running from the first trigger until note-off (MIDI) or `silence`.
//!
//! `ex`: `gr_win` grain window 0 Hann / 1 trapezoid / 2 Gauss / 3 triangle / 4 percussive (fast attack) / 5 reverse percussive / 6 Blackman / 7 narrow Gauss / 8 asymmetric (slow rise, fast fall) / 9 rectangle with 5 % ramps,
//! `gr_dir` 0 forward / 1 backward / 2 random, `gr_scan` drift of the position in fractions per second (−2…2, 0),
//! `gr_start`/`gr_end` 0–1 range, `gr_key` keyboard pitch 0 off / 1 automatic (root note 60) / 2 always,
//! `gr_mode` 0 per step / 1 drone, `gr_gain` dB. Loudness is normalised after the overlap (0.9/√(density·size)).
//! Randomness is deterministic (seed from the puck ID).
use crate::api::{Ctx, ModKind, NoteEvent, Params, Source};
use crate::sampler::*;
use pt_core::Puck;
use std::sync::Arc;

pub const DEFAULT_SAMPLE: &str = "builtin:clap";
pub const WINDOW_NAMES: [&str; 10] = ["Hann", "Trapez", "Gauß", "Dreieck", "Perkussiv", "Rückwärts", "Blackman", "Gauß schmal", "Asymmetrisch", "Rechteck"];
const WIN: usize = 512;
const MAX_GRAINS: usize = 128;

#[derive(Clone, Copy)]
struct Grain { on: bool, pos: f64, rate: f64, age: f32, inv_len: f32, gl: f32, gr: f32, rev: bool }
const G0: Grain = Grain { on: false, pos: 0.0, rate: 1.0, age: 0.0, inv_len: 0.0, gl: 0.0, gr: 0.0, rev: false };

pub struct GranularSrc {
    bank: Arc<SampleBank>,
    rng: Option<Rng>,
    grains: Vec<Grain>,
    win: Vec<[f32; WIN + 1]>,
    start_in: i64,
    cloud_left: i64,
    drone: bool,
    next_in: f32,
    cloud_gain: f32,
    key_semis: f32,
    scan: f64,
    /// note of the last trigger (key for per-note pitch bend) and bend storage
    key_note: f32,
    bus: crate::modbus::ModBus,
}

fn window_shape(kind: usize, x: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    match kind {
        0 => 0.5 - 0.5 * (TAU * x).cos(),
        1 => { if x < 0.25 { 0.5 - 0.5 * (PI * x / 0.25).cos() } else if x > 0.75 { 0.5 - 0.5 * (PI * (1.0 - x) / 0.25).cos() } else { 1.0 } }
        2 => { let t = (x - 0.5) / 0.17; ((-0.5 * t * t).exp() - 0.0068).max(0.0) / 0.9932 }
        3 => 1.0 - (2.0 * x - 1.0).abs(),
        4 => { if x < 0.04 { 0.5 - 0.5 * (PI * x / 0.04).cos() } else { (-5.0 * (x - 0.04) / 0.96).exp() * (1.0 - x * x * x * x) } }
        6 => (0.42 - 0.5 * (TAU * x).cos() + 0.08 * (2.0 * TAU * x).cos()).max(0.0),
        7 => { let t = (x - 0.5) / 0.09; (-0.5 * t * t).exp() * if x < 0.02 { x / 0.02 } else if x > 0.98 { (1.0 - x) / 0.02 } else { 1.0 } }
        8 => { if x < 0.7 { 0.5 - 0.5 * (PI * x / 0.7).cos() } else { 0.5 + 0.5 * (PI * (x - 0.7) / 0.3).cos() } }
        9 => { if x < 0.05 { 0.5 - 0.5 * (PI * x / 0.05).cos() } else if x > 0.95 { 0.5 - 0.5 * (PI * (1.0 - x) / 0.05).cos() } else { 1.0 } }
        _ => { let y = 1.0 - x; if y < 0.04 { 0.5 - 0.5 * (PI * y / 0.04).cos() } else { (-5.0 * (y - 0.04) / 0.96).exp() * (1.0 - y * y * y * y) } }
    }
}

impl GranularSrc {
    pub fn new(_sr: f32, bank: Arc<SampleBank>) -> Self {
        let win = (0..WINDOW_NAMES.len())
            .map(|k| { let mut t = [0.0f32; WIN + 1]; for i in 0..=WIN { t[i] = window_shape(k, i as f32 / WIN as f32); } t })
            .collect();
        GranularSrc { bank, rng: None, grains: vec![G0; MAX_GRAINS], win, start_in: 0, cloud_left: 0, drone: false,
            next_in: 0.0, cloud_gain: 0.0, key_semis: 0.0, scan: 0.0, key_note: 0.0, bus: crate::modbus::ModBus::new() }
    }
    pub fn grains_active(&self) -> usize { self.grains.iter().filter(|g| g.on).count() }
}

#[inline]
fn exp_map(t: f32, lo: f32, hi: f32) -> f32 { lo * (hi / lo).powf(t.clamp(0.0, 1.0)) }

impl Source for GranularSrc {
    fn trigger(&mut self, ctx: &Ctx, puck: &Puck, _p: &Params, ev: &NoteEvent) {
        if self.rng.is_none() { self.rng = Some(Rng::for_puck(puck.id, 0x6a_11e2)); }
        if ev.off {
            if ev.step.is_none() { self.cloud_left = 0; self.drone = false; self.start_in = 0; }
            return;
        }
        self.key_semis = key_offset(puck, ev, 60.0, ex_i(puck, "gr_key", 1));
        self.key_note = ev.note;
        let dur = if ev.hold_frames > 0 { ev.hold_frames } else { (ctx.step_secs * ctx.sr) as usize }.max(1) as i64;
        self.drone = ex_i(puck, "gr_mode", 0) == 1;
        let total = if self.drone { i64::MAX / 4 } else { dur };
        if ev.offset > 0 && self.cloud_left == 0 {
            self.start_in = ev.offset as i64;
            self.cloud_left = total;
        } else {
            self.cloud_left = total;
            if self.start_in == 0 { self.next_in = self.next_in.min(0.0); }
        }
    }

    fn render(&mut self, ctx: &Ctx, puck: &Puck, p: &Params, l: &mut [f32], r: &mut [f32]) {
        let n = l.len().min(r.len());
        if n == 0 { return; }
        let running = self.cloud_left > 0;
        if !running && self.cloud_gain < 1e-5 && self.grains_active() == 0 { return; }
        let snap = self.bank.snapshot();
        let Some(s) = snap.resolve(puck.sample.as_deref(), DEFAULT_SAMPLE) else { return };
        let frames = s.frames();
        if frames < 16 { return; }
        let total = frames as f64;
        let rng = self.rng.get_or_insert_with(|| Rng::for_puck(puck.id, 0x6a_11e2));

        let (pitch, spread) = puck.gr.map_or((0.0, 0.25), |(a, b)| (a.clamp(-24.0, 24.0), b.clamp(0.0, 1.0)));
        let size = exp_map(p.b, 15.0, 400.0) * 0.001;
        let dens = exp_map(p.c, 2.0, 60.0);
        let size_f = (size * ctx.sr).max(16.0);
        let amp = 0.9 / (dens * size).max(1.0).sqrt() * 10f32.powf(ex_f(puck, "gr_gain", 0.0) / 20.0);
        let wk = (ex_i(puck, "gr_win", 0).max(0) as usize).min(WINDOW_NAMES.len() - 1);
        let dir = ex_i(puck, "gr_dir", 0);
        let scan = ex_f(puck, "gr_scan", 0.0).clamp(-2.0, 2.0) as f64;
        let rlo = ex_f(puck, "gr_start", 0.0).clamp(0.0, 1.0) as f64;
        let rhi = (ex_f(puck, "gr_end", 1.0).clamp(0.0, 1.0) as f64).max(rlo + 0.002);
        let (lo, hi) = (rlo * total, rhi * total);
        let ratio = s.pcm.sr as f64 / ctx.sr as f64;
        // pitch bend: all grains read faster/slower (the pitch of the running cloud follows the wheel)
        self.bus.advance(n, ctx.sr);
        let br = if self.bus.bending() { self.bus.ratio(self.key_note) as f64 } else { 1.0 };
        let coef = 1.0 - (-1.0 / (0.004 * ctx.sr)).exp();
        let table = &self.win[wk];

        for i in 0..n {
            if self.start_in > 0 { self.start_in -= 1; }
            let active = self.cloud_left > 0 && self.start_in == 0;
            if active {
                self.cloud_left -= 1;
                self.scan = (self.scan + scan / ctx.sr as f64).rem_euclid(1.0);
                self.next_in -= 1.0;
                if self.next_in <= 0.0 {
                    // neues Korn
                    self.next_in += ctx.sr / dens * (0.75 + 0.5 * rng.next_f32());
                    if let Some(g) = self.grains.iter_mut().find(|g| !g.on) {
                        let rate = 2f64.powf((pitch + self.key_semis + rng.bipolar() * spread * 0.6) as f64 / 12.0) * ratio;
                        let need = size_f as f64 * rate;
                        let span = (hi - lo).max(1.0);
                        let pos_n = (p.a as f64 + self.scan + (rng.bipolar() * spread * 0.12) as f64).rem_euclid(1.0);
                        let start = (lo + pos_n * span).min((hi - need).max(lo)).max(lo);
                        let rev = match dir { 1 => true, 2 => rng.next_f32() < 0.5, _ => false };
                        let pan = (rng.bipolar() * spread).clamp(-1.0, 1.0);
                        let (gl, gr) = pan_gains(pan);
                        *g = Grain { on: true, pos: if rev { start + need } else { start }, rate, age: 0.0, inv_len: 1.0 / size_f, gl: gl * amp, gr: gr * amp, rev };
                    }
                }
            }
            let target = if active { 1.0 } else { 0.0 };
            self.cloud_gain += (target - self.cloud_gain) * coef;
            let cg = self.cloud_gain;
            let (mut sl, mut sr_) = (0.0f32, 0.0f32);
            for g in self.grains.iter_mut() {
                if !g.on { continue; }
                let x = g.age * g.inv_len;
                if x >= 1.0 { g.on = false; continue; }
                let fx = x * WIN as f32;
                let k = fx as usize;
                let w = table[k] + (table[(k + 1).min(WIN)] - table[k]) * (fx - k as f32);
                let ys = cubic(&s.pcm.l, g.pos) * w;
                let yr = cubic(&s.pcm.r, g.pos) * w;
                sl += ys * g.gl;
                sr_ += yr * g.gr;
                g.age += 1.0;
                if g.rev { g.pos -= g.rate * br; } else { g.pos += g.rate * br; }
            }
            l[i] += sl * cg;
            r[i] += sr_ * cg;
        }
    }

    fn silence(&mut self) {
        self.cloud_left = 0;
        self.start_in = 0;
        self.drone = false;
        self.cloud_gain = 0.0;
        for g in self.grains.iter_mut() { g.on = false; }
        self.bus.clear_keyed();
    }
    fn modulate(&mut self, key: Option<f32>, kind: ModKind, value: f32) {
        let idle = !self.active();
        self.bus.set(key, kind, value);
        if idle { self.bus.snap(); }
    }
    fn active(&self) -> bool { self.cloud_left > 0 || self.cloud_gain > 1e-4 || self.grains.iter().any(|g| g.on) }
}

#[cfg(test)]
mod tests {
    #[test]
    fn neue_kornfenster_formen() {
        // all windows: values 0..1.01, ≈ 0 at the edges (no click), clearly > 0 in the middle (or at the peak), finite
        for k in 0..WINDOW_NAMES.len() {
            let w: Vec<f32> = (0..=512).map(|i| window_shape(k, i as f32 / 512.0)).collect();
            assert!(w.iter().all(|v| v.is_finite() && *v >= -1e-6 && *v <= 1.01), "Fenster {k}: Bereich");
            if k != 5 { assert!(w[0] < 0.02, "Fenster {k}: Anfang {}", w[0]); }
            if k != 4 { assert!(w[512] < 0.02, "Fenster {k}: Ende {}", w[512]); }
            assert!(w.iter().cloned().fold(0.0, f32::max) > 0.9, "Fenster {k}: kein Gipfel");
        }
        let sum = |k: usize| (0..=512).map(|i| window_shape(k, i as f32 / 512.0)).sum::<f32>();
        // Blackman narrower than Hann, narrow Gauss narrower than Gauss, rectangle wider than Hann
        assert!(sum(6) < sum(0) && sum(7) < sum(2) && sum(9) > sum(0));
        // asymmetric: peak at 70 %
        let pk = (0..=512).max_by(|a, b| window_shape(8, *a as f32 / 512.0).partial_cmp(&window_shape(8, *b as f32 / 512.0)).unwrap()).unwrap() as f32 / 512.0;
        assert!((pk - 0.7).abs() < 0.02, "asymmetrisch: Gipfel {pk}");
    }
    use super::*;
    use crate::voices::sample::tests::{bank_with, ctx, ev};
    use crate::sampler::tests::sine;

    fn render(s: &mut GranularSrc, c: &Ctx, pk: &Puck, p: &Params, blocks: usize, n: usize) -> (Vec<f32>, Vec<f32>) {
        let (mut ol, mut or_) = (vec![], vec![]);
        for _ in 0..blocks {
            let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
            s.render(c, pk, p, &mut l, &mut r);
            ol.extend(l);
            or_.extend(r);
        }
        (ol, or_)
    }

    #[test]
    fn cloud_is_not_empty_and_finite() {
        let bank = SampleBank::new(48000);
        let pk = Puck::new(3, "granular", 0.0, 0.0);
        let c = ctx(48000.0);
        for win in 0..6 {
            let mut pk = pk.clone();
            pk.ex.insert("gr_win".into(), serde_json::json!(win));
            pk.gr = Some((3.0, 0.8));
            let p = Params { a: 0.3, b: 0.45, c: 0.55, level: 0.8 };
            let mut s = GranularSrc::new(48000.0, bank.clone());
            s.trigger(&c, &pk, &p, &ev(0.0));
            let (l, r) = render(&mut s, &c, &pk, &p, 40, 256);
            assert!(l.iter().chain(r.iter()).all(|x| x.is_finite()), "Fenster {win}");
            let e: f32 = l.iter().map(|x| x * x).sum();
            assert!(e > 1e-4, "Fenster {win}: leer ({e})");
            assert!(l.iter().chain(r.iter()).all(|x| x.abs() < 2.0));
        }
    }

    #[test]
    fn cloud_ends_after_hold_and_grains_finish() {
        let bank = SampleBank::new(48000);
        let pk = Puck::new(3, "granular", 0.0, 0.0);
        let c = ctx(48000.0); // Step 0.125 s = 6000 frames
        let p = Params { a: 0.1, b: 0.3, c: 0.7, level: 0.8 };
        let mut s = GranularSrc::new(48000.0, bank);
        s.trigger(&c, &pk, &p, &ev(0.0));
        let (l, _) = render(&mut s, &c, &pk, &p, 80, 256);
        assert!(!s.active(), "Wolke muss nach Schritt + Kornlänge enden");
        let tail = &l[l.len() - 2000..];
        assert!(tail.iter().all(|x| x.abs() < 1e-6));
        // density: higher density → more grains at once
        let mut dense = GranularSrc::new(48000.0, SampleBank::new(48000));
        let pd = Params { c: 1.0, b: 0.8, ..p };
        let mut long = ev(0.0);
        long.hold_frames = 48000;
        dense.trigger(&c, &pk, &pd, &long);
        let mut maxg = 0;
        for _ in 0..60 { let (mut l, mut r) = (vec![0.0; 256], vec![0.0; 256]); dense.render(&c, &pk, &pd, &mut l, &mut r); maxg = maxg.max(dense.grains_active()); }
        assert!(maxg >= 8, "{maxg}");
    }

    #[test]
    fn deterministic_and_pitch() {
        // sine 500 Hz, even; pitch +12 semitones without scatter → 1000 Hz
        let bank = bank_with("sin", &Pcm::mono(48000, sine(48000, 500.0, 1.0, 0.5)), 48000);
        let mut pk = Puck::new(4, "granular", 0.0, 0.0);
        pk.sample = Some("sin".into());
        pk.gr = Some((12.0, 0.0));
        pk.ex.insert("gr_mode".into(), serde_json::json!(1)); // Drohne
        pk.ex.insert("gr_key".into(), serde_json::json!(0));
        let c = ctx(48000.0);
        let p = Params { a: 0.2, b: 0.6, c: 1.0, level: 0.8 };
        let mut outs = vec![];
        for _ in 0..2 {
            let mut s = GranularSrc::new(48000.0, bank.clone());
            s.trigger(&c, &pk, &p, &ev(0.0));
            outs.push(render(&mut s, &c, &pk, &p, 100, 256).0);
        }
        assert_eq!(outs[0], outs[1]);
        // Spektrum grob: Nulldurchgangsrate ≈ 2000/s (1000 Hz)
        let x = &outs[0][12000..24000];
        let zc = x.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count() as f32 / (x.len() as f32 / 48000.0);
        assert!((zc - 1000.0).abs() < 120.0, "{zc}");
        // note-off ends the drone
        let mut off = ev(0.0);
        off.off = true;
        let mut s = GranularSrc::new(48000.0, bank);
        s.trigger(&c, &pk, &p, &ev(0.0));
        render(&mut s, &c, &pk, &p, 10, 256);
        s.trigger(&c, &pk, &p, &off);
        render(&mut s, &c, &pk, &p, 100, 256);
        assert!(!s.active());
    }
}
