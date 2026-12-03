//! Sample puck (`sample`): plays a sample from the `SampleBank` in time with the step ring.
//!
//! Controls: `a` beats (sequencer/Euclid only, the voice ignores it), `b` pitch (±24 semitones, whole semitones;
//! with `ex.sm_bmode = 1` start point in the sample instead), `c` mode (6 bands of equal width, `ex.sm_mode` overrides):
//! 0 one-shot · 1 loop · 2 gate (sounds as long as the note is held) · 3 reverse · 4 ping-pong loop · 5 random start.
//!
//! `ex` keys (all optional): `sm_start`/`sm_end` 0–1 (playback range, default 0/1), `sm_lstart`/`sm_lend` 0–1 (loop,
//! default = range), `sm_xf` loop crossfade in ms (8), `sm_dir` 0 forward / 1 backward / 2 ping-pong (only without a fixed mode),
//! `sm_root` root note (MIDI 60), `sm_key` keyboard pitch 0 off / 1 automatic / 2 always (1), `sm_fine` fine tuning in cents,
//! `sm_vel` influence of velocity 0–1 (0.7), `sm_gain` dB, `sm_pan` −1…1, `sm_rr` round-robin ranges (0/1 = off, 2–8),
//! `sm_rnd` random-start share 0–1, `sm_mono` 0/1 (loop modes: 1), `sm_loop` 0/1 (gate mode loops).
//! Envelope: `Puck::env` (A/D/S/R), otherwise a short onset protection and a 15 ms fade-out. Accent: +2 dB and full strength.
//! All randomness (random start) is deterministic (seed from the puck ID).
use crate::api::{Ctx, ModKind, NoteEvent, Params, Source};
use crate::sampler::*;
use pt_core::Puck;
use std::sync::Arc;

pub const SAMPLE_MODES: [&str; 6] = ["Ein-Schuss", "Schleife", "Gate", "Rückwärts", "Ping-Pong", "Zufallsstart"];
pub const DEFAULT_SAMPLE: &str = "builtin:clap";
/// base level of the sample puck: −3.5 dB, so that it is not louder than the other sources (QA A2: −20 versus −23 LUFS)
const SAMPLE_TRIM: f32 = 0.67;

pub struct SampleSrc {
    bank: Arc<SampleBank>,
    pool: PlayerPool,
    rng: Option<Rng>,
    rr: u32,
}

impl SampleSrc {
    pub fn new(sr: f32, bank: Arc<SampleBank>) -> Self {
        SampleSrc { bank, pool: PlayerPool::new(16, sr), rng: None, rr: 0 }
    }
}

/// mode 0..5 from control `c` or `ex.sm_mode`
pub fn mode_of(p: &Puck, c: f32) -> usize {
    let m = ex_i(p, "sm_mode", -1);
    if (0..6).contains(&m) { m as usize } else { ((c.clamp(0.0, 1.0) * 6.0) as usize).min(5) }
}

impl Source for SampleSrc {
    fn trigger(&mut self, ctx: &Ctx, puck: &Puck, p: &Params, ev: &NoteEvent) {
        let key = ev.note.round() as i32;
        if ev.off {
            // note-off: let gate and loop voices ring out (one-shots run to the end)
            self.pool.release_key(key, ev.offset);
            return;
        }
        let rng = self.rng.get_or_insert_with(|| Rng::for_puck(puck.id, 0x5a_3b1e));
        let snap = self.bank.snapshot();
        let Some(s) = snap.resolve(puck.sample.as_deref(), DEFAULT_SAMPLE) else { return };
        let total = s.frames() as f64;
        if total < 8.0 { return; }
        let mode = mode_of(puck, p.c);
        let bmode = ex_i(puck, "sm_bmode", 0);

        // Range
        let mut start = ex_f(puck, "sm_start", 0.0).clamp(0.0, 1.0) as f64;
        let end = (ex_f(puck, "sm_end", 1.0).clamp(0.0, 1.0) as f64).max(start + 16.0 / total).min(1.0);
        let start_in = start;
        if bmode == 1 { start += p.b.clamp(0.0, 1.0) as f64 * (end - start) * 0.95; }
        let (mut r_lo, mut r_hi) = (start, end);
        // round-robin: successive hits take successive sections
        let nrr = ex_i(puck, "sm_rr", 0).clamp(0, 8) as u32;
        if nrr >= 2 {
            let k = (self.rr % nrr) as f64;
            self.rr = self.rr.wrapping_add(1);
            let w = (end - start_in) / nrr as f64;
            r_lo = start_in + w * k;
            r_hi = r_lo + w;
        }
        // Zufallsstart
        let rnd = ex_f(puck, "sm_rnd", if mode == 5 { 1.0 } else { 0.0 }).clamp(0.0, 1.0) as f64;
        if rnd > 0.0 { r_lo += rng.next_f32() as f64 * rnd * (r_hi - r_lo) * 0.9; }
        let lo = r_lo * total;
        let hi = (r_hi * total).max(lo + 4.0);

        // direction and loop
        let dir = match mode { 3 => 1, 4 => 2, _ => ex_i(puck, "sm_dir", 0) };
        let looping = matches!(mode, 1 | 4) || (mode == 2 && ex_b(puck, "sm_loop", false));
        // `f64::clamp` panics when min > max (rounding: `hi - 4.0` can be 1 ulp below `lo`) – hence `clamp_safe`
        let ll = clamp_safe(ex_f(puck, "sm_lstart", r_lo as f32) as f64 * total, lo, hi - 4.0);
        let lh = clamp_safe(ex_f(puck, "sm_lend", r_hi as f32) as f64 * total, ll + 4.0, hi);

        // pitch
        let root = ex_f(puck, "sm_root", 60.0);
        let mut semis = ex_f(puck, "sm_fine", 0.0) / 100.0 + key_offset(puck, ev, root, ex_i(puck, "sm_key", 1));
        if bmode == 0 { semis += ((p.b.clamp(0.0, 1.0) - 0.5) * 48.0).round(); }
        let semis = semis.clamp(-120.0, 120.0); // extra values (ex) can be absurd: the rate stays finite
        let rate = 2f64.powf(semis as f64 / 12.0) * (s.pcm.sr as f64 / ctx.sr as f64);

        // volume
        let vs = ex_f(puck, "sm_vel", 0.7).clamp(0.0, 1.0);
        let mut v = ev.velocity.clamp(0.0, 1.0);
        if ev.accent { v = 1.0; }
        let mut gain = SAMPLE_TRIM * 10f32.powf(ex_f(puck, "sm_gain", 0.0).clamp(-96.0, 24.0) / 20.0) * ((1.0 - vs) + vs * v);
        if ev.accent { gain *= 1.25; }
        if ev.ratchet.0 > 0 { gain *= 0.85; }

        // Gate
        let times = AdsrTimes::from_puck(puck);
        let hold = ev.hold_frames;
        let gate_frames = match mode {
            1 | 4 => (hold > 0).then_some(hold),
            2 => Some(if hold > 0 { hold } else if ev.step.is_some() { (ctx.step_secs * ctx.sr * 0.95) as usize } else { usize::MAX / 4 }).filter(|g| *g < usize::MAX / 8),
            _ => {
                // one-shot with its own envelope: set the release so that it is finished at the end of the sample
                if puck.env.is_some() && !looping {
                    let play = (hi - lo) / rate.max(1e-4);
                    Some(((play - times.r as f64 * ctx.sr as f64).max(0.0)) as usize)
                } else { None }
            }
        };
        let choke = ex_b(puck, "sm_mono", matches!(mode, 1 | 4));
        self.pool.start(&PlayCfg {
            lo, hi, loop_lo: ll, loop_hi: lh, looping,
            pingpong: looping && dir == 2 || mode == 4,
            reverse: dir == 1,
            rate, gain,
            pan: ex_f(puck, "sm_pan", 0.0),
            times, gate_frames, delay: ev.offset, key,
            xfade: ex_f(puck, "sm_xf", 8.0) as f64 * 0.001 * s.pcm.sr as f64,
            choke,
        });
    }

    fn render(&mut self, _ctx: &Ctx, puck: &Puck, _p: &Params, l: &mut [f32], r: &mut [f32]) {
        if !self.pool.active() { return; }
        let snap = self.bank.snapshot();
        match snap.resolve(puck.sample.as_deref(), DEFAULT_SAMPLE) {
            Some(s) => self.pool.render(s, l, r),
            None => self.pool.silence(),
        }
    }
    fn silence(&mut self) { self.pool.silence(); }
    fn modulate(&mut self, key: Option<f32>, kind: ModKind, value: f32) { self.pool.modulate(key, kind, value); }
    fn active(&self) -> bool { self.pool.active() }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::sampler::tests::sine;

    pub fn ctx(sr: f32) -> Ctx {
        Ctx { sr, bpm: 120.0, step_secs: 0.125, key: 0, scale: "minor".into(), prog_shift: 0, bar: 0, step_global: 0, playing: true, rng: 1 }
    }
    pub fn ev(note: f32) -> NoteEvent {
        NoteEvent { offset: 0, step: None, note, velocity: 1.0, accent: false, slide: false, hold_frames: 0, ratchet: (0, 1), off: false }
    }
    pub fn bank_with(name: &str, pcm: &Pcm, sr: u32) -> Arc<SampleBank> {
        let b = SampleBank::new(sr);
        b.insert(name, pcm);
        b
    }
    fn run(src: &mut SampleSrc, c: &Ctx, pk: &Puck, p: &Params, blocks: usize, n: usize) -> (Vec<f32>, Vec<f32>) {
        let (mut ol, mut or_) = (vec![], vec![]);
        for _ in 0..blocks {
            let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
            src.render(c, pk, p, &mut l, &mut r);
            ol.extend(l);
            or_.extend(r);
        }
        (ol, or_)
    }
    fn setup(name: &str) -> (Arc<SampleBank>, Puck, Params, Ctx) {
        let pcm = Pcm::mono(48000, sine(48000, 440.0, 0.5, 0.5));
        let bank = bank_with(name, &pcm, 48000);
        let mut pk = Puck::new(5, "sample", 0.0, 0.0);
        pk.sample = Some(name.to_string());
        let p = Params { a: 0.3, b: 0.5, c: 0.0, level: 0.8 };
        (bank, pk, p, ctx(48000.0))
    }

    #[test]
    fn oneshot_plays_sample_and_stops() {
        let (bank, pk, p, c) = setup("t");
        let mut s = SampleSrc::new(48000.0, bank);
        s.trigger(&c, &pk, &p, &ev(60.0));
        let (l, r) = run(&mut s, &c, &pk, &p, 80, 512);
        assert!(l.iter().all(|x| x.is_finite()));
        let pk_l = l.iter().fold(0.0f32, |m, x| m.max(x.abs()));
        assert!(pk_l > 0.3 && pk_l < 0.6, "{pk_l}");
        assert_eq!(l, r);
        assert!(!s.active(), "Ein-Schuss muss enden");
        // pitch: root note → 440 Hz
        let f = crate::sampler::tests::est_freq(&l[2000..20000], 48000);
        assert!((f - 440.0).abs() < 5.0, "{f}");
    }

    #[test]
    fn pitch_by_note_and_knob() {
        let (bank, mut pk, p, c) = setup("t");
        let mut s = SampleSrc::new(48000.0, bank);
        s.trigger(&c, &pk, &p, &ev(72.0)); // one octave above the root note (MIDI play: step None)
        let (l, _) = run(&mut s, &c, &pk, &p, 40, 512);
        let f = crate::sampler::tests::est_freq(&l[1000..9000], 48000);
        assert!((f - 880.0).abs() < 12.0, "{f}");
        // control b at the very top: +24 semitones (root note without keyboard)
        pk.ex.insert("sm_key".into(), serde_json::json!(0));
        let p2 = Params { b: 1.0, ..p };
        s.trigger(&c, &pk, &p2, &ev(40.0));
        let (l, _) = run(&mut s, &c, &pk, &p2, 10, 512);
        let f = crate::sampler::tests::est_freq(&l[500..4000], 48000);
        assert!((f - 1760.0).abs() < 30.0, "{f}");
    }

    #[test]
    fn loop_runs_until_note_off() {
        let (bank, pk, mut p, c) = setup("t");
        p.c = 0.2; // Schleife
        let mut s = SampleSrc::new(48000.0, bank);
        s.trigger(&c, &pk, &p, &ev(60.0));
        let (l, _) = run(&mut s, &c, &pk, &p, 200, 512); // 2 s > Sample (0,5 s)
        assert!(s.active());
        assert!(l[l.len() - 1000..].iter().any(|x| x.abs() > 0.2));
        let mut off = ev(60.0);
        off.off = true;
        s.trigger(&c, &pk, &p, &off);
        run(&mut s, &c, &pk, &p, 10, 512);
        assert!(!s.active());
    }

    #[test]
    fn reverse_and_start_range() {
        // ramp: rising forwards, falling backwards
        let ramp: Vec<f32> = (0..4800).map(|i| i as f32 / 4800.0).collect();
        let bank = bank_with("r", &Pcm::mono(48000, ramp), 48000);
        let mut pk = Puck::new(2, "sample", 0.0, 0.0);
        pk.sample = Some("r".into());
        let c = ctx(48000.0);
        let mut s = SampleSrc::new(48000.0, bank.clone());
        let fwd = Params { a: 0.3, b: 0.5, c: 0.0, level: 0.8 };
        s.trigger(&c, &pk, &fwd, &ev(60.0));
        let (l, _) = run(&mut s, &c, &pk, &fwd, 1, 1000);
        assert!(l[800] > l[400]);
        let rev = Params { c: 0.55, ..fwd }; // reverse
        s.silence();
        s.trigger(&c, &pk, &rev, &ev(60.0));
        let (l, _) = run(&mut s, &c, &pk, &rev, 1, 1000);
        assert!(l[400] > l[800], "{} {}", l[400], l[800]);
        // Startpunkt per ex
        pk.ex.insert("sm_start".into(), serde_json::json!(0.5));
        s.silence();
        s.trigger(&c, &pk, &fwd, &ev(60.0));
        let (l, _) = run(&mut s, &c, &pk, &fwd, 1, 600);
        assert!(l[300] > 0.45 * SAMPLE_TRIM, "{}", l[300]);
    }

    #[test]
    fn velocity_accent_roundrobin_and_determinism() {
        let (bank, mut pk, p, c) = setup("t");
        let mut quiet = ev(60.0);
        quiet.velocity = 0.2;
        let mut s = SampleSrc::new(48000.0, bank.clone());
        s.trigger(&c, &pk, &p, &quiet);
        let (a, _) = run(&mut s, &c, &pk, &p, 4, 512);
        s.silence();
        let mut acc = quiet.clone();
        acc.accent = true;
        s.trigger(&c, &pk, &p, &acc);
        let (b, _) = run(&mut s, &c, &pk, &p, 4, 512);
        let m = |v: &[f32]| v.iter().fold(0.0f32, |m, x| m.max(x.abs()));
        assert!(m(&b) > 2.0 * m(&a));
        // random start is repeatable
        pk.ex.insert("sm_rnd".into(), serde_json::json!(1.0));
        let mut r1 = vec![];
        for _ in 0..2 {
            let mut s = SampleSrc::new(48000.0, bank.clone());
            s.trigger(&c, &pk, &p, &ev(60.0));
            s.trigger(&c, &pk, &p, &ev(60.0));
            r1.push(run(&mut s, &c, &pk, &p, 8, 256).0);
        }
        assert_eq!(r1[0], r1[1]);
        // missing sample: fall back to the built-in one, no crash
        pk.sample = Some("gibts-nicht".into());
        let mut s = SampleSrc::new(48000.0, bank);
        s.trigger(&c, &pk, &p, &ev(60.0));
        let (l, _) = run(&mut s, &c, &pk, &p, 8, 256);
        assert!(l.iter().all(|x| x.is_finite()) && m(&l) > 0.0);
    }

    /// F2 (QA 24 Nov): a very narrow playback range + round-robin/random start must never panic (`clamp` with min > max)
    #[test]
    fn narrow_range_roundrobin_never_panics() {
        let (bank, pk0, p, c) = setup("t");
        let cases: Vec<Vec<(&str, f64)>> = vec![
            vec![("sm_rr", 8.0), ("sm_start", 0.5), ("sm_end", 0.5)],
            vec![("sm_rr", 7.0), ("sm_end", 0.0), ("sm_rnd", 1.0)],
            vec![("sm_rr", 8.0)],
            vec![("sm_rnd", 1.0), ("sm_start", 0.9), ("sm_end", 0.9)],
            vec![("sm_start", 1.0), ("sm_end", 1.0)],
            vec![("sm_lstart", 0.99), ("sm_lend", 0.0), ("sm_loop", 1.0)],
            vec![("sm_rr", 3.0), ("sm_start", 0.3), ("sm_end", 0.3), ("sm_lstart", 0.31), ("sm_lend", 0.29)],
        ];
        for (i, kv) in cases.iter().enumerate() {
            for mode in 0..6 {
                let mut pk = pk0.clone();
                for (k, v) in kv { pk.ex.insert((*k).into(), serde_json::json!(*v)); }
                pk.ex.insert("sm_mode".into(), serde_json::json!(mode));
                let mut s = SampleSrc::new(48000.0, bank.clone());
                for _ in 0..12 { s.trigger(&c, &pk, &p, &ev(60.0)); }
                let (l, r) = run(&mut s, &c, &pk, &p, 4, 256);
                assert!(l.iter().chain(r.iter()).all(|x| x.is_finite()), "Fall {i} Modus {mode}");
            }
        }
    }

    /// absurd `ex` values (file, fuzzer) must produce neither a panic (index/overflow in `cubic`) nor NaN/Inf
    #[test]
    fn extreme_ex_values_stay_finite() {
        let (bank, pk0, p, c) = setup("t");
        let vals = [-1e30f64, -1000.0, -1.0, 0.0, 0.5, 1.0, 7.0, 1000.0, 1e30];
        for key in ["sm_root", "sm_fine", "sm_xf", "sm_pan", "sm_gain", "sm_vel", "sm_start", "sm_end", "sm_lstart", "sm_lend", "sm_rr", "sm_rnd", "sm_key", "sm_dir", "sm_bmode"] {
            for v in vals {
                for mode in [0, 1, 2, 3, 4, 5] {
                    let mut pk = pk0.clone();
                    pk.ex.insert(key.into(), serde_json::json!(v));
                    pk.ex.insert("sm_mode".into(), serde_json::json!(mode));
                    let mut s = SampleSrc::new(48000.0, bank.clone());
                    s.trigger(&c, &pk, &p, &ev(60.0));
                    let (l, r) = run(&mut s, &c, &pk, &p, 3, 256);
                    assert!(l.iter().chain(r.iter()).all(|x| x.is_finite()), "{key}={v} Modus {mode}");
                }
            }
        }
    }

    #[test]
    fn clamp_safe_never_panics() {
        assert_eq!(clamp_safe(5.0, 0.0, 3.0), 3.0);
        assert_eq!(clamp_safe(-5.0, 0.0, 3.0), 0.0);
        // min > max (even by only 1 ulp) → lower bound
        let lo = 0.1 + 0.2;
        assert_eq!(clamp_safe(1.0, lo, lo - 1e-16), lo);
        assert_eq!(clamp_safe(1.0, 2.0, 1.0), 2.0);
        assert_eq!(clamp_safe(f64::NAN, 1.0, 2.0), 1.0);
        assert!(clamp_safe(1.0, f64::NAN, 2.0).is_finite());
        assert!(clamp_safe(1.0, 0.0, f64::NAN).is_finite());
    }

    #[test]
    fn event_offset_delays_start() {
        let (bank, pk, p, c) = setup("t");
        let mut s = SampleSrc::new(48000.0, bank);
        let mut e = ev(60.0);
        e.offset = 300;
        s.trigger(&c, &pk, &p, &e);
        let (l, _) = run(&mut s, &c, &pk, &p, 1, 512);
        assert!(l[..300].iter().all(|x| *x == 0.0));
        assert!(l[300..].iter().any(|x| x.abs() > 0.01));
    }
}
