//! Slice puck (`slicer`): cuts a sample into equally long parts (or at hit positions) and plays them step by step.
//!
//! Controls: `a` parts (2–16: `2 + round(a·14)`), `b` pitch (±12 semitones, whole semitones), `c` length of the played part
//! (8–100 % of the part). Which part is played: `Puck::notes[step]` (= part number, like "part per step" of the HTML version);
//! without an own value the order runs 0, 1, 2 … 7 (per active hit, restarts with every pattern pass), modulo parts.
//! MIDI play (without a step): key C2 (36) and upwards = part 0, 1, 2 …
//!
//! `ex`: `sl_start`/`sl_end` 0–1 (range, default 0/1), `sl_mode` 0 equal length / 1 at hit positions, `sl_rev` 0/1 reversed,
//! `sl_vel` velocity influence (0.5), `sl_pan` −1…1, `sl_mono` 0/1 (a new part fades out the old one).
//! Envelope: `Puck::env`, otherwise 1 ms attack and 8 ms fade-out at the cut (no clicks).
use crate::api::{Ctx, ModKind, NoteEvent, Params, Source};
use crate::sampler::*;
use pt_core::Puck;
use std::sync::Arc;

/// base level of the slicer: −2 dB (matching the other sources, QA A2)
const SLICER_TRIM: f32 = 0.79;
pub const DEFAULT_SAMPLE: &str = "builtin:kit";
const SEQ: i32 = 8; // order 0..7 like `slicer: { seq: [0..7] }` of the HTML version

pub struct SlicerSrc {
    bank: Arc<SampleBank>,
    pool: PlayerPool,
    hit: i32,
    last_step: i32,
}

impl SlicerSrc {
    pub fn new(sr: f32, bank: Arc<SampleBank>) -> Self { SlicerSrc { bank, pool: PlayerPool::new(12, sr), hit: 0, last_step: -1 } }
}

/// number of parts from control `a`
pub fn slices_of(a: f32) -> usize { 2 + (a.clamp(0.0, 1.0) * 14.0).round() as usize }

impl Source for SlicerSrc {
    fn trigger(&mut self, ctx: &Ctx, puck: &Puck, p: &Params, ev: &NoteEvent) {
        let n = slices_of(p.a);
        // Teilnummer bestimmen
        let idx: i32 = match ev.step {
            Some(s) => {
                if s as i32 <= self.last_step { self.hit = 0; }
                self.last_step = s as i32;
                match puck.notes.as_ref().and_then(|v| v.get(s)).copied().flatten() {
                    Some(v) => v.rem_euclid(n as i32),
                    None => { let k = self.hit % SEQ; self.hit += 1; k % n as i32 }
                }
            }
            None => (ev.note.round() as i32 - 36).rem_euclid(n as i32),
        };
        if ev.off { self.pool.release_key(idx, ev.offset); return; }
        let snap = self.bank.snapshot();
        let Some(s) = snap.resolve(puck.sample.as_deref(), DEFAULT_SAMPLE) else { return };
        let total = s.frames();
        if total < 16 { return; }
        let lo = (ex_f(puck, "sl_start", 0.0).clamp(0.0, 1.0) as f64 * total as f64) as usize;
        let hi = ((ex_f(puck, "sl_end", 1.0).clamp(0.0, 1.0) as f64 * total as f64) as usize).max(lo + 16).min(total);
        let mut b = [0usize; MAX_SLICES + 1];
        s.slice_bounds(lo, hi, n, ex_i(puck, "sl_mode", 0) == 1, &mut b);
        let i = idx as usize;
        let (s0, s1) = (b[i] as f64, b[i + 1] as f64);
        let len = 0.08 + 0.92 * p.c.clamp(0.0, 1.0) as f64;
        let play_hi = (s0 + (s1 - s0) * len).max(s0 + 8.0);

        let semis = ((p.b.clamp(0.0, 1.0) - 0.5) * 24.0).round();
        let rate = 2f64.powf(semis as f64 / 12.0) * (s.pcm.sr as f64 / ctx.sr as f64);
        let vs = ex_f(puck, "sl_vel", 0.5).clamp(0.0, 1.0);
        let mut v = ev.velocity.clamp(0.0, 1.0);
        if ev.accent { v = 1.0; }
        let mut gain = SLICER_TRIM * ((1.0 - vs) + vs * v);
        if ev.accent { gain *= 1.25; }
        if ev.ratchet.0 > 0 { gain *= 0.85; }
        let times = if puck.env.is_some() { AdsrTimes::from_puck(puck) } else { AdsrTimes { r: 0.008, ..AdsrTimes::DEFAULT } };
        let rev = ex_b(puck, "sl_rev", false);
        // reversed: the voice reads downwards from `hi`; the range is the part
        let mut cfg = PlayCfg::simple(s0, play_hi, rate);
        cfg.reverse = rev;
        cfg.gain = gain;
        cfg.pan = ex_f(puck, "sl_pan", 0.0);
        cfg.times = times;
        cfg.delay = ev.offset;
        cfg.key = idx;
        cfg.choke = ex_b(puck, "sl_mono", false);
        // length of the envelope: after the part the voice ends by itself
        self.pool.start(&cfg);
    }

    fn render(&mut self, _ctx: &Ctx, puck: &Puck, _p: &Params, l: &mut [f32], r: &mut [f32]) {
        if !self.pool.active() { return; }
        let snap = self.bank.snapshot();
        match snap.resolve(puck.sample.as_deref(), DEFAULT_SAMPLE) {
            Some(s) => self.pool.render(s, l, r),
            None => self.pool.silence(),
        }
    }
    fn silence(&mut self) { self.pool.silence(); self.hit = 0; self.last_step = -1; }
    fn modulate(&mut self, key: Option<f32>, kind: ModKind, value: f32) { self.pool.modulate(key, kind, value); }
    fn active(&self) -> bool { self.pool.active() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::voices::sample::tests::{bank_with, ctx, ev};

    /// four parts with constant level 0.1, 0.2, 0.3, 0.4 each (1000 frames each)
    fn staircase() -> Pcm {
        let mut v = vec![];
        for k in 1..=4 { v.extend(std::iter::repeat(k as f32 * 0.1).take(1000)); }
        Pcm::mono(48000, v)
    }
    fn block(s: &mut SlicerSrc, c: &Ctx, pk: &Puck, p: &Params, n: usize) -> Vec<f32> {
        let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
        s.render(c, pk, p, &mut l, &mut r);
        l
    }

    #[test]
    fn plays_slice_by_note_number() {
        let bank = bank_with("st", &staircase(), 48000);
        let mut pk = Puck::new(9, "slicer", 0.0, 0.0);
        pk.sample = Some("st".into());
        let c = ctx(48000.0);
        let p = Params { a: (4.0 - 2.0) / 14.0, b: 0.5, c: 1.0, level: 0.8 };
        assert_eq!(slices_of(p.a), 4);
        for (note, want) in [(36.0, 0.1), (37.0, 0.2), (38.0, 0.3), (39.0, 0.4), (40.0, 0.1)] {
            let mut s = SlicerSrc::new(48000.0, bank.clone());
            let mut e = ev(note);
            e.velocity = 1.0;
            s.trigger(&c, &pk, &p, &e);
            let l = block(&mut s, &c, &pk, &p, 600);
            assert!((l[300] - want * SLICER_TRIM).abs() < 0.02, "Note {note}: {} statt {want}", l[300]);
        }
    }

    #[test]
    fn step_notes_and_auto_sequence() {
        let bank = bank_with("st", &staircase(), 48000);
        let mut pk = Puck::new(9, "slicer", 0.0, 0.0);
        pk.sample = Some("st".into());
        pk.notes = Some(vec![None, Some(3), None, None, None, None, None, None]);
        let c = ctx(48000.0);
        let p = Params { a: 2.0 / 14.0, b: 0.5, c: 1.0, level: 0.8 };
        let mut s = SlicerSrc::new(48000.0, bank);
        let mut got = vec![];
        for step in [0usize, 1, 2, 0, 1] {
            s.silence_keep_counter();
            let mut e = ev(0.0);
            e.step = Some(step);
            s.trigger(&c, &pk, &p, &e);
            got.push(block(&mut s, &c, &pk, &p, 400)[200]);
        }
        let want = [0.1, 0.4, 0.2, 0.1, 0.4]; // auto 0, notes 3, auto 1, (neuer Durchlauf) auto 0, notes 3
        for (g, w) in got.iter().zip(want) { assert!((g - w * SLICER_TRIM).abs() < 0.03, "{got:?}"); }
    }

    impl SlicerSrc { fn silence_keep_counter(&mut self) { self.pool.silence(); } }

    #[test]
    fn length_knob_shortens_slice() {
        let bank = bank_with("st", &staircase(), 48000);
        let mut pk = Puck::new(1, "slicer", 0.0, 0.0);
        pk.sample = Some("st".into());
        let c = ctx(48000.0);
        let p = Params { a: 2.0 / 14.0, b: 0.5, c: 0.3, level: 0.8 }; // 8 % + 0.3·92 % of 1000 frames ≈ 356
        let mut s = SlicerSrc::new(48000.0, bank);
        s.trigger(&c, &pk, &p, &ev(36.0));
        let l = block(&mut s, &c, &pk, &p, 600);
        assert!(l[150] > 0.05);
        assert!(l[400..].iter().all(|x| x.abs() < 1e-6));
        assert!(!s.active());
    }

    #[test]
    fn default_kit_nan_free() {
        let bank = SampleBank::new(44100);
        let pk = Puck::new(1, "slicer", 0.0, 0.0);
        let c = ctx(44100.0);
        let p = Params { a: 0.4286, b: 0.5, c: 0.9, level: 0.8 };
        let mut s = SlicerSrc::new(44100.0, bank);
        let mut tot = 0.0f32;
        for step in 0..16usize {
            let mut e = ev(0.0);
            e.step = Some(step);
            s.trigger(&c, &pk, &p, &e);
            let l = block(&mut s, &c, &pk, &p, 2756);
            assert!(l.iter().all(|x| x.is_finite()));
            tot += l.iter().map(|x| x.abs()).sum::<f32>();
        }
        assert!(tot > 10.0);
    }
}
