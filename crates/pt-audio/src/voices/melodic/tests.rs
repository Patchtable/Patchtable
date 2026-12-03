//! Tests of the melodic sources: not empty, finite, level, decay, pitch, determinism, block-size independence.
use super::create;
use crate::api::{Ctx, NoteEvent, Params};
use crate::voices::util_b::testutil::*;
use pt_core::Puck;

const SR: f32 = 48000.0;

// tests of the group "Melody 2" (fm, wave, pluck, modal, chord): own file so that changes do not collide with the others
mod c_group;

struct Run { l: Vec<f32>, r: Vec<f32> }
impl Run {
    fn mono(&self) -> Vec<f32> { self.l.iter().zip(&self.r).map(|(a, b)| 0.5 * (a + b)).collect() }
    fn peak(&self) -> f32 { self.l.iter().chain(self.r.iter()).fold(0.0f32, |m, x| m.max(x.abs())) }
}
fn rms(x: &[f32]) -> f32 { (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt() }

#[derive(Clone)]
struct Setup { ty: &'static str, a: f32, b: f32, c: f32, var: Option<usize>, note: f32, gate: usize, secs: f32, block: usize, accent: bool, vel: f32, env: bool, fire: bool }
impl Setup {
    fn new(ty: &'static str) -> Self { Setup { ty, a: 0.3, b: 0.4, c: 0.3, var: None, note: 57.0, gate: 12000, secs: 6.0, block: 256, accent: false, vel: 1.0, env: false, fire: true } }
}
fn ctx(sr: f32) -> Ctx { ctx_from(sr) }
fn ctx_from(sr: f32) -> Ctx { super::super::util_b::testutil::ctx(sr) }

fn make_puck(s: &Setup) -> Puck {
    let mut p = Puck::new(1, s.ty, 0.0, 0.0);
    p.a = s.a; p.b = s.b; p.c = s.c;
    if let Some(v) = s.var { p.ex.insert("var".into(), serde_json::json!(v)); }
    if s.env { p.env = Some(pt_core::Env { a: 0.2, d: 0.5, s: 0.5, r: 0.4 }); }
    p
}
/// plays a note (optionally more at time `extra` = (offset, note)) and renders `secs` seconds in blocks
fn run(s: &Setup, extra: &[(usize, f32, bool)]) -> Run {
    let mut src = create(s.ty, SR).unwrap_or_else(|| panic!("keine Quelle {}", s.ty));
    let puck = make_puck(s);
    let prm = Params { a: s.a, b: s.b, c: s.c, level: 0.8 };
    let mut c = ctx(SR);
    let total = (s.secs * SR) as usize;
    let mut l = vec![0.0f32; total]; let mut r = vec![0.0f32; total];
    let mut evs: Vec<(usize, NoteEvent)> = vec![];
    let mut e0 = ev(s.note, Some(0)); e0.hold_frames = s.gate; e0.accent = s.accent; e0.velocity = s.vel;
    if s.fire { evs.push((0, e0)); }
    for &(off, n, sl) in extra { let mut e = ev(n, Some(1)); e.hold_frames = s.gate; e.slide = sl; evs.push((off, e)); }
    let mut pos = 0;
    while pos < total {
        let n = s.block.min(total - pos);
        for (t, e) in evs.iter() {
            if *t >= pos && *t < pos + n { let mut e = e.clone(); e.offset = *t - pos; src.trigger(&c, &puck, &prm, &e); }
        }
        src.render(&c, &puck, &prm, &mut l[pos..pos + n], &mut r[pos..pos + n]);
        pos += n;
        c.step_global = (pos as f32 / (SR * c.step_secs)) as i64;
        c.bar = c.step_global / 16;
    }
    Run { l, r }
}
fn cents(f: f32, f0: f32) -> f32 { 1200.0 * (f / f0).log2() }

/// checks level, finiteness, decay and pitch of a setting
fn check_basic(s: &Setup, label: &str, tail_check: bool) {
    let r = run(s, &[]);
    for (i, v) in r.l.iter().chain(r.r.iter()).enumerate() { assert!(v.is_finite(), "{label}: NaN/Inf an {i}"); }
    let m = r.mono();
    let rm = rms(&m[..(0.6 * SR) as usize]);
    assert!(rm > 2e-3, "{label}: zu leise/leer (rms {rm})");
    assert!(r.peak() <= 1.2, "{label}: Spitze {} > 1.2", r.peak());
    if tail_check {
        let tail = rms(&m[m.len() - (0.25 * SR) as usize..]);
        assert!(tail < 2e-3, "{label}: Schwanz klingt nicht ab (rms {tail})");
    }
}
fn check_pitch(s: &Setup, label: &str, f0: f32, from: f32, len: usize) {
    let r = run(s, &[]);
    let m = r.mono();
    let a = (from * SR) as usize;
    let seg = &m[a..(a + len).min(m.len())];
    let n = 32768;
    let spec = spectrum(seg, n);
    let (f, db) = peak_near(&spec, n, SR, f0, 40.0);
    assert!(db > -30.0, "{label}: kein Teilton bei {f0} Hz (bester {db} dB bei {f})");
    let ce = cents(f, f0);
    assert!(ce.abs() <= 10.0, "{label}: Tonhöhe {f} Hz statt {f0} Hz ({ce:+.1} ct)");
}

fn variants_c(i: usize, n: usize) -> f32 { (i as f32 + 0.5) / n as f32 }

// ---------------------------------------------------------------- Oszillatoren
#[test]
fn osc_bandlimited_vs_additive() {
    use crate::voices::util_b::*;
    // reference: additive series up to Nyquist
    let sr = 48000.0f32; let f = 3100.0f32; let dt = f / sr;
    let mut err_saw = 0.0f32; let mut err_sq = 0.0f32; let mut err_tri = 0.0f32; let mut e_naive = 0.0f32; let mut cnt = 0.0f32;
    let mut ph = 0.0f32;
    for i in 0..4000 {
        let p = ph; ph = (ph + dt).fract();
        if i < 200 { continue; }
        let mut rs = 0.0; let mut rq = 0.0; let mut rt = 0.0;
        let mut k = 1;
        while (k as f32) * f < 0.5 * sr {
            let a = TAU * k as f32 * p;
            rs -= 2.0 / (PI * k as f32) * a.sin();
            if k % 2 == 1 { rq += 4.0 / (PI * k as f32) * a.sin(); rt += 8.0 / (PI * PI * (k * k) as f32) * a.cos(); }
            k += 1;
        }
        // reference phase: saw falls at p=0 (−sin), square positive for p<0.5, triangle maximum at p=0
        err_saw += (saw(p, dt) - rs * -1.0 * -1.0).powi(2);
        err_sq += (pulse(p, dt, 0.5) - rq).powi(2);
        err_tri += (tri(p, dt) - rt).powi(2);
        e_naive += ((2.0 * p - 1.0) - rs).powi(2);
        cnt += 1.0;
    }
    let (es, eq, et) = ((err_saw / cnt).sqrt(), (err_sq / cnt).sqrt(), (err_tri / cnt).sqrt());
    let _ = e_naive;
    assert!(es < 0.2, "Saw weicht ab: {es}");
    assert!(eq < 0.25, "Rechteck weicht ab: {eq}");
    assert!(et < 0.02, "Dreieck weicht ab: {et}");
}

// ---------------------------------------------------------------- Bass
const BASS_NOTE: f32 = 45.0; // A2 = 110 Hz
#[test]
fn bass_variants_basic() {
    for i in 0..8 {
        let mut s = Setup::new("bass"); s.c = variants_c(i, 8); s.note = BASS_NOTE; s.secs = 3.0; s.gate = 9000;
        check_basic(&s, &format!("bass[{i}]"), true);
        s.accent = true;
        check_basic(&s, &format!("bass[{i}] akzent"), true);
    }
}
#[test]
fn bass_variants_pitch() {
    for i in 0..8 {
        let mut s = Setup::new("bass"); s.c = variants_c(i, 8); s.note = BASS_NOTE; s.b = 0.5; s.secs = 1.0; s.gate = 40000;
        check_pitch(&s, &format!("bass[{i}]"), 110.0, 0.1, 24000);
    }
}

// ---------------------------------------------------------------- Arp
#[test]
fn arp_variants_basic() {
    for i in 0..8 {
        let mut s = Setup::new("arp"); s.c = variants_c(i, 8); s.note = 69.0; s.secs = 3.0; s.gate = 6000;
        check_basic(&s, &format!("arp[{i}]"), true);
        s.accent = true;
        check_basic(&s, &format!("arp[{i}] akzent"), true);
    }
}
#[test]
fn arp_variants_pitch() {
    for i in 0..8 {
        let mut s = Setup::new("arp"); s.c = variants_c(i, 8); s.note = 69.0; s.secs = 1.0; s.gate = 40000;
        check_pitch(&s, &format!("arp[{i}]"), 440.0, 0.02, 12000);
    }
}

// ---------------------------------------------------------------- Pad
#[test]
fn pad_variants_basic() {
    for i in 0..5 {
        for env in [false, true] {
            let mut s = Setup::new("pad"); s.c = variants_c(i, 5); s.a = 0.0; s.b = 0.5; s.secs = 5.0; s.env = env;
            check_basic(&s, &format!("pad[{i}] env={env}"), false);
        }
    }
}
#[test]
fn pad_variants_pitch() {
    for i in 0..5 {
        let mut s = Setup::new("pad"); s.c = variants_c(i, 5); s.a = 0.0; s.b = 0.6; s.secs = 3.0;
        // C3 = 130.81 Hz (root of key C, degree 1)
        check_pitch(&s, &format!("pad[{i}]"), 130.81, 1.5, 32768);
    }
}
#[test]
fn pad_envelope_per_bar() {
    // with an envelope every bar restarts (2 s at 120 BPM): the level falls before the end of the bar and rises again afterwards
    let mut s = Setup::new("pad"); s.c = 0.5; s.a = 0.0; s.env = true; s.secs = 4.5;
    let r = run(&s, &[]);
    let m = r.mono();
    let at = |t: f32| rms(&m[(t * SR) as usize..((t + 0.1) * SR) as usize]);
    assert!(at(1.0) > 2e-3, "Pad in Takt 1 stumm");
    assert!(at(3.0) > 2e-3, "Pad in Takt 2 stumm");
}
#[test]
fn pad_drone_fades_in() {
    let mut s = Setup::new("pad"); s.c = 0.5; s.a = 0.0; s.secs = 4.0; s.fire = false;
    let r = run(&s, &[]);
    let m = r.mono();
    let e = |t: f32| rms(&m[(t * SR) as usize..((t + 0.1) * SR) as usize]);
    assert!(e(0.05) < 0.5 * e(3.0), "kein Einblenden");
    assert!(e(3.0) > 5e-3);
}

// ---------------------------------------------------------------- FM
#[test]
fn fm_variants_basic() {
    for i in 0..8 {
        for b in [0.1f32, 0.5, 1.0] {
            let mut s = Setup::new("fm"); s.c = variants_c(i, 8); s.b = b; s.note = 60.0; s.secs = 4.0; s.gate = 6000;
            check_basic(&s, &format!("fm[{i}] b={b}"), true);
        }
    }
}
#[test]
fn fm_variants_pitch() {
    for i in 0..8 {
        let mut s = Setup::new("fm"); s.c = variants_c(i, 8); s.b = 0.08; s.note = 57.0; s.secs = 1.0; s.gate = 40000;
        check_pitch(&s, &format!("fm[{i}]"), 220.0, 0.01, 12000);
    }
}

// ---------------------------------------------------------------- Fat
#[test]
fn fat_variants_basic() {
    for i in 0..4 {
        for (b, c) in [(0.1f32, 0.3f32), (0.4, 0.55), (1.0, 1.0)] {
            let mut s = Setup::new("fat"); s.var = Some(i); s.b = b; s.c = c; s.note = 45.0; s.secs = 4.0; s.gate = 9000;
            check_basic(&s, &format!("fat[{i}] b={b} c={c}"), true);
        }
    }
}
#[test]
fn fat_variants_pitch() {
    for i in 0..4 {
        let mut s = Setup::new("fat"); s.var = Some(i); s.b = 0.2; s.c = 0.5; s.note = 57.0; s.secs = 1.5; s.gate = 60000;
        check_pitch(&s, &format!("fat[{i}]"), 220.0, 0.4, 24000);
    }
}
#[test]
fn fat_width_from_ex() {
    // un = 0 → mono (L = R), un = 1 → breit
    let mut mono = Setup::new("fat"); mono.var = Some(0); mono.note = 45.0; mono.secs = 1.0;
    let side = |un: f64| {
        let mut p = make_puck(&mono); p.ex.insert("un".into(), serde_json::json!(un));
        let mut src = create("fat", SR).unwrap();
        let c = ctx(SR); let prm = Params { a: 0.3, b: 0.4, c: 0.55, level: 0.8 };
        let mut e = ev(45.0, Some(0)); e.hold_frames = 20000; src.trigger(&c, &p, &prm, &e);
        let mut l = vec![0.0; 24000]; let mut r = vec![0.0; 24000];
        src.render(&c, &p, &prm, &mut l, &mut r);
        let d: f32 = l.iter().zip(&r).map(|(a, b)| (a - b).powi(2)).sum::<f32>() / l.len() as f32;
        d.sqrt()
    };
    assert!(side(0.0) < 1e-4, "un=0 muss mono sein");
    assert!(side(1.0) > 10.0 * side(0.0).max(1e-5), "un=1 muss breit sein");
}

// ---------------------------------------------------------------- Wave
#[test]
fn wave_tables_basic() {
    for tb in 0..5 {
        for m in [0.0f32, 0.17, 0.5, 0.83, 1.0] {
            let mut s = Setup::new("wave"); s.c = variants_c(tb, 5); s.b = m; s.note = 57.0; s.secs = 4.0; s.gate = 9000;
            check_basic(&s, &format!("wave[{tb}] morph={m}"), true);
        }
    }
}
#[test]
fn wave_tables_pitch() {
    for tb in 0..5 {
        let mut s = Setup::new("wave"); s.c = variants_c(tb, 5); s.b = 0.0; s.note = 57.0; s.secs = 1.5; s.gate = 60000;
        check_pitch(&s, &format!("wave[{tb}]"), 220.0, 0.3, 24000);
    }
}
#[test]
fn wave_spec_normalized() {
    for tb in 0..5 { for fr in 0..4 {
        let (re, im) = super::super::wave::wave_spec(tb, fr);
        let mut pk = 0.0f32;
        for i in 0..1024 { let ph = i as f32 / 1024.0 * std::f32::consts::TAU; let mut y = 0.0; for n in 1..=48 { y += re[n] * (n as f32 * ph).cos() + im[n] * (n as f32 * ph).sin(); } pk = pk.max(y.abs()); }
        assert!((pk - 1.0).abs() < 0.05, "Tabelle {tb} Frame {fr}: Spitze {pk}");
    } }
}
#[test]
fn wave_high_notes_no_alias() {
    // sawtooth frame at 5 kHz: above the Nyquist limit nothing significant may arise (no aliasing below the fundamental)
    let mut s = Setup::new("wave"); s.c = variants_c(0, 5); s.b = 2.0 / 3.0; s.note = 112.0; s.secs = 1.0; s.gate = 40000;
    let r = run(&s, &[]);
    let m = r.mono();
    let spec = spectrum(&m[4800..4800 + 16384], 16384);
    let f0 = midi_f(112.0);
    // alias parts lie between the harmonics: energy in bins far away from k·f0 relative to the total energy
    let binw = SR / 16384.0;
    let (mut harm, mut other) = (0.0f64, 0.0f64);
    for (b, &x) in spec.iter().enumerate() {
        let f = b as f32 * binw;
        if f < 300.0 { continue; }
        let k = (f / f0).round(); let d = (f - k * f0).abs();
        if d < 4.0 * binw + 0.01 * f0 { harm += (x as f64).powi(2); } else { other += (x as f64).powi(2); }
    }
    assert!(other < 0.004 * harm, "Aliasing: {}", other / harm);
}
fn midi_f(m: f32) -> f32 { 440.0 * 2f32.powf((m - 69.0) / 12.0) }

// ---------------------------------------------------------------- Pluck
#[test]
fn pluck_variants_basic() {
    for i in 0..6 {
        for b in [0.1f32, 0.5, 0.9] {
            let mut s = Setup::new("pluck"); s.c = variants_c(i, 6); s.b = b; s.note = 52.0; s.secs = 6.5; s.gate = 6000;
            check_basic(&s, &format!("pluck[{i}] b={b}"), true);
        }
    }
}
#[test]
fn pluck_variants_pitch() {
    for i in 0..6 {
        for note in [40.0f32, 57.0, 76.0] {
            let mut s = Setup::new("pluck"); s.c = variants_c(i, 6); s.b = 0.5; s.note = note; s.secs = 1.2; s.gate = 6000;
            check_pitch(&s, &format!("pluck[{i}] note {note}"), midi_f(note), 0.05, 24000);
        }
    }
}

// ---------------------------------------------------------------- Modal
#[test]
fn modal_materials_basic() {
    for i in 0..8 {
        for b in [0.1f32, 0.5, 0.95] {
            let mut s = Setup::new("modal"); s.c = variants_c(i, 8); s.b = b; s.note = 64.0; s.secs = 6.5; s.gate = 6000;
            check_basic(&s, &format!("modal[{i}] b={b}"), true);
        }
    }
}
#[test]
fn modal_materials_pitch() {
    for i in 0..8 {
        for note in [52.0f32, 69.0, 84.0] {
            let mut s = Setup::new("modal"); s.c = variants_c(i, 8); s.b = 0.6; s.note = note; s.secs = 1.5; s.gate = 6000;
            check_pitch(&s, &format!("modal[{i}] note {note}"), midi_f(note), 0.05, 24000);
        }
    }
}

// ---------------------------------------------------------------- Chord
#[test]
fn chord_types_basic() {
    for var in 0..4 {
        for t in 0..6 {
            let mut s = Setup::new("chord"); s.var = Some(var); s.b = variants_c(t, 6); s.note = 48.0; s.secs = 4.0; s.gate = 9000;
            check_basic(&s, &format!("chord var={var} typ={t}"), true);
            s.accent = true;
            check_basic(&s, &format!("chord var={var} typ={t} akzent"), true);
        }
    }
}
#[test]
fn chord_contains_scale_degrees() {
    // C minor (key 0, "minor"): root C3, third E♭3, fifth G3 – triad, voice leading arbitrary (octaves do not matter → check pitch classes)
    for var in 0..4 {
        let mut s = Setup::new("chord"); s.var = Some(var); s.b = 0.05; s.note = 48.0; s.secs = 1.2; s.gate = 40000;
        let r = run(&s, &[]);
        let m = r.mono();
        let seg = &m[(0.05 * SR) as usize..(0.05 * SR) as usize + 32768.min(m.len() - 2400)];
        let n = 32768;
        let spec = spectrum(seg, n);
        for (name, semi) in [("Grundton", 0.0f32), ("Terz", 3.0), ("Quinte", 7.0)] {
            let mut ok = false;
            for oct in 3..7 {
                let f = midi_f(48.0 + semi + 12.0 * (oct as f32 - 3.0));
                if f > 6000.0 { continue; }
                let (fp, db) = peak_near(&spec, n, SR, f, 40.0);
                if db > -26.0 && cents(fp, f).abs() <= 10.0 { ok = true; }
            }
            assert!(ok, "chord var={var}: {name} fehlt");
        }
    }
}
#[test]
fn chord_follows_prog_shift() {
    // chord progression: prog_shift +3 degrees (minor: 3rd degree = F) shifts the root
    let mut s = Setup::new("chord"); s.var = Some(0); s.b = 0.05; s.note = 48.0; s.secs = 1.0; s.gate = 40000;
    let mut src = create("chord", SR).unwrap();
    let mut c = ctx(SR); c.prog_shift = 3;
    let puck = make_puck(&s); let prm = Params { a: 0.2, b: 0.05, c: 0.3, level: 0.8 };
    // the sequencer already delivers the note with offset: degree_to_midi(0, 48, 0, minor, 3) = 53 (F)
    let note = pt_core::music::degree_to_midi(0, 48, 0, "minor", 3) as f32;
    let mut e = ev(note, Some(0)); e.hold_frames = 40000; src.trigger(&c, &puck, &prm, &e);
    let mut l = vec![0.0; 48000]; let mut r = vec![0.0; 48000];
    src.render(&c, &puck, &prm, &mut l, &mut r);
    let m: Vec<f32> = l.iter().zip(&r).map(|(a, b)| 0.5 * (a + b)).collect();
    let spec = spectrum(&m[2400..2400 + 32768], 32768);
    let mut ok = false;
    for oct in 0..4 { let f = midi_f(53.0 + 12.0 * oct as f32); let (fp, db) = peak_near(&spec, 32768, SR, f, 40.0); if db > -26.0 && cents(fp, f).abs() <= 10.0 { ok = true; } }
    assert!(ok, "Grundton F fehlt");
}

// ---------------------------------------------------------------- general
const ALL: [&str; 9] = ["bass", "arp", "pad", "fm", "fat", "wave", "pluck", "modal", "chord"];
fn mid_note(ty: &str) -> f32 { match ty { "bass" | "fat" => 45.0, "modal" => 64.0, _ => 57.0 } }

#[test]
fn factory_knows_all_types() {
    for ty in ALL { assert!(create(ty, SR).is_some(), "{ty}"); }
    assert!(create("kick", SR).is_none());
    assert!(create("nonsense", SR).is_none());
}

#[test]
fn deterministic_and_block_independent() {
    for ty in ALL {
        let mut s = Setup::new(ty); s.note = mid_note(ty); s.secs = 1.5; s.gate = 9000; s.c = 0.62; s.fire = ty != "pad"; s.env = ty == "pad";
        let a = run(&s, &[]);
        let b = run(&s, &[]);
        assert!(a.l == b.l && a.r == b.r, "{ty}: nicht deterministisch");
        let mut s2 = s.clone(); s2.block = 61;
        let c = run(&s2, &[]);
        let mut s3 = s.clone(); s3.block = 1024;
        let d = run(&s3, &[]);
        let e1 = rms(&a.l).max(1e-6);
        let diff = |x: &Run| (x.l.iter().zip(&a.l).map(|(p, q)| (p - q).powi(2)).sum::<f32>() / a.l.len() as f32).sqrt() / e1;
        assert!(diff(&c) < 0.06, "{ty}: Blockgröße 61 weicht ab ({})", diff(&c));
        assert!(diff(&d) < 0.06, "{ty}: Blockgröße 1024 weicht ab ({})", diff(&d));
    }
}

#[test]
fn offsets_are_sample_accurate() {
    // an event at offset 100 must produce nothing before and start afterwards
    for ty in ["bass", "arp", "fm", "fat", "wave", "pluck", "modal", "chord"] {
        let mut src = create(ty, SR).unwrap();
        let mut s = Setup::new(ty); s.note = mid_note(ty);
        let puck = make_puck(&s); let prm = Params { a: 0.3, b: 0.4, c: 0.3, level: 0.8 };
        let c = ctx(SR);
        let mut e = ev(mid_note(ty), Some(0)); e.offset = 100; e.hold_frames = 4000;
        src.trigger(&c, &puck, &prm, &e);
        let mut l = vec![0.0; 512]; let mut r = vec![0.0; 512];
        src.render(&c, &puck, &prm, &mut l, &mut r);
        assert!(l[..100].iter().chain(r[..100].iter()).all(|x| *x == 0.0), "{ty}: Ton vor dem Offset");
        assert!(l[100..].iter().chain(r[100..].iter()).any(|x| x.abs() > 1e-4), "{ty}: kein Ton nach dem Offset");
    }
}

#[test]
fn source_goes_inactive_after_tail() {
    for ty in ["bass", "arp", "fm", "fat", "wave", "pluck", "modal", "chord"] {
        let mut src = create(ty, SR).unwrap();
        let mut s = Setup::new(ty); s.note = mid_note(ty);
        let puck = make_puck(&s); let prm = Params { a: 0.3, b: 0.4, c: 0.3, level: 0.8 };
        let c = ctx(SR);
        let mut e = ev(mid_note(ty), Some(0)); e.hold_frames = 3000;
        src.trigger(&c, &puck, &prm, &e);
        assert!(src.active(), "{ty}: nach Trigger nicht aktiv");
        let mut l = vec![0.0; 4800]; let mut r = vec![0.0; 4800];
        for _ in 0..(8 * 10) { l.fill(0.0); r.fill(0.0); src.render(&c, &puck, &prm, &mut l, &mut r); }
        assert!(!src.active(), "{ty}: nach 8 s noch aktiv");
        src.trigger(&c, &puck, &prm, &e);
        src.silence();
        assert!(!src.active(), "{ty}: nach silence aktiv");
        l.fill(0.0); r.fill(0.0);
        src.render(&c, &puck, &prm, &mut l, &mut r);
        assert!(l.iter().all(|x| *x == 0.0), "{ty}: Ton nach silence");
    }
}

#[test]
fn midi_note_off_releases() {
    for ty in ["bass", "arp", "fm", "fat", "wave", "chord"] {
        let mut src = create(ty, SR).unwrap();
        let mut s = Setup::new(ty); s.note = mid_note(ty); s.var = if ty == "chord" { Some(1) } else if ty == "fat" { Some(0) } else { None };
        s.c = 0.2;
        let mut puck = make_puck(&s);
        if ty == "bass" || ty == "fm" || ty == "arp" || ty == "wave" { puck.env = Some(pt_core::Env { a: 0.1, d: 0.3, s: 0.8, r: 0.3 }); }
        let prm = Params { a: 0.3, b: 0.4, c: 0.2, level: 0.8 };
        let c = ctx(SR);
        let mut e = ev(mid_note(ty), None); e.velocity = 0.9;
        src.trigger(&c, &puck, &prm, &e);
        let mut l = vec![0.0; 48000]; let mut r = vec![0.0; 48000];
        src.render(&c, &puck, &prm, &mut l, &mut r);
        let held = rms(&l[40000..]);
        assert!(held > 5e-3, "{ty}: gehaltener Ton verstummt von selbst (rms {held})");
        let mut off = ev(mid_note(ty), None); off.off = true;
        src.trigger(&c, &puck, &prm, &off);
        let mut l2 = vec![0.0; 48000]; let mut r2 = vec![0.0; 48000];
        src.render(&c, &puck, &prm, &mut l2, &mut r2);
        let after = rms(&l2[36000..]);
        assert!(after < 0.05 * held.max(1e-4) + 1e-4, "{ty}: Note-Off wirkt nicht (rms {after} vs {held})");
    }
}

#[test]
fn slide_glides_to_new_pitch() {
    for ty in ["bass", "arp", "fm", "fat", "wave"] {
        let mut s = Setup::new(ty); s.note = 45.0; s.gate = 20000; s.secs = 2.0; s.c = 0.2; s.var = if ty == "fat" { Some(1) } else { None };
        s.env = ty != "fm";
        let r = run(&s, &[(10000, 52.0, true)]);
        let m = r.mono();
        // shortly after the slide (~0.5 s) the new pitch sounds (fifth above the old one), without a pause in between
        let seg = &m[(0.5 * SR) as usize..(0.5 * SR) as usize + 16384];
        let spec = spectrum(seg, 32768);
        let f_new = midi_f(52.0);
        let (fp, db) = peak_near(&spec, 32768, SR, f_new, 40.0);
        assert!(db > -26.0 && cents(fp, f_new).abs() <= 12.0, "{ty}: kein Gleiten zum neuen Ton ({fp} Hz, {db} dB)");
        let gap = rms(&m[10000 + 200..10000 + 2000]);
        assert!(gap > 1e-3, "{ty}: Pause beim Slide (rms {gap}, davor {})", rms(&m[9000..10000]));
    }
}

#[test]
fn stress_many_events() {
    for ty in ALL {
        let mut src = create(ty, SR).unwrap();
        let mut s = Setup::new(ty); s.note = mid_note(ty);
        let puck = make_puck(&s); let prm = Params { a: 0.3, b: 0.9, c: 0.9, level: 1.2 };
        let mut c = ctx(SR);
        let mut peak = 0.0f32;
        for blk in 0..400 {
            for k in 0..3 {
                let mut e = ev(mid_note(ty) + ((blk * 7 + k * 5) % 24) as f32 - 6.0, Some(blk % 16)); e.offset = k * 40; e.hold_frames = 500 + (blk % 7) * 900; e.accent = blk % 3 == 0; e.slide = blk % 5 == 0;
                src.trigger(&c, &puck, &prm, &e);
            }
            let mut l = vec![0.0; 128]; let mut r = vec![0.0; 128];
            src.render(&c, &puck, &prm, &mut l, &mut r);
            for x in l.iter().chain(r.iter()) { assert!(x.is_finite(), "{ty}: NaN"); peak = peak.max(x.abs()); }
            c.step_global += 1;
        }
        assert!(peak <= 1.2, "{ty}: Spitze {peak}");
        assert!(peak > 0.01, "{ty}: stumm");
    }
}

#[test]
fn other_sample_rates_keep_pitch() {
    for sr in [44100.0f32, 96000.0] {
        for ty in ["bass", "arp", "fm", "fat", "wave", "pluck", "modal", "pad", "chord"] {
            let mut src = create(ty, sr).unwrap();
            let mut s = Setup::new(ty); s.note = if ty == "pad" || ty == "chord" { 48.0 } else { 57.0 }; s.a = 0.0; s.b = 0.1; s.var = if ty == "fat" { Some(1) } else if ty == "chord" { Some(0) } else { None };
            let puck = make_puck(&s); let prm = Params { a: 0.0, b: if ty == "chord" { 0.05 } else { 0.1 }, c: 0.3, level: 0.8 };
            let mut c = ctx(sr);
            c.step_secs = 0.125;
            let mut e = ev(s.note, Some(0)); e.hold_frames = (sr * 1.2) as usize;
            if ty != "pad" { src.trigger(&c, &puck, &prm, &e); }
            let total = (sr * 2.0) as usize;
            let mut l = vec![0.0; total]; let mut r = vec![0.0; total];
            let mut pos = 0;
            while pos < total { let n = 480.min(total - pos); src.render(&c, &puck, &prm, &mut l[pos..pos + n], &mut r[pos..pos + n]); pos += n; }
            let m: Vec<f32> = l.iter().zip(&r).map(|(a, b)| 0.5 * (a + b)).collect();
            let a0 = (sr * if ty == "pad" { 1.2 } else { 0.2 }) as usize;
            let spec = spectrum(&m[a0..a0 + 16384], 32768);
            let f0 = midi_f(s.note);
            // chord: voice leading may put the root into another octave
            let octs: &[f32] = if ty == "chord" { &[0.0, 12.0, 24.0] } else { &[0.0] };
            let ok = octs.iter().any(|o| { let f = midi_f(s.note + o); let (fp, db) = peak_near(&spec, 32768, sr, f, 40.0); db > -30.0 && cents(fp, f).abs() <= 10.0 });
            assert!(ok, "{ty}@{sr}: Grundton {f0} Hz fehlt");
            assert!(m.iter().all(|x| x.is_finite()) && m.iter().fold(0.0f32, |a, x| a.max(x.abs())) <= 1.2, "{ty}@{sr}: Pegel");
        }
    }
}

/// diagnosis (cargo test -- --ignored --nocapture melodic_report): level per type and variant
#[test]
#[ignore]
fn melodic_report() {
    let specs: [(&str, usize, bool); 9] = [("bass", 8, false), ("arp", 8, false), ("pad", 5, false), ("fm", 8, false), ("fat", 4, true), ("wave", 5, false), ("pluck", 6, false), ("modal", 8, false), ("chord", 4, true)];
    for (ty, n, by_var) in specs {
        for i in 0..n {
            let mut s = Setup::new(ty); s.note = mid_note(ty); s.secs = 3.0; s.gate = 12000; s.b = 0.5; s.fire = ty != "pad"; if ty == "pad" { s.secs = 3.5; }
            if by_var { s.var = Some(i); } else { s.c = variants_c(i, n); }
            let r = run(&s, &[]);
            let m = r.mono();
            let o = if ty == "pad" { 96000 } else { 2400 };
            let rr = rms(&m[o..o + 24000]);
            println!("{ty:6} [{i}] peak {:.2} rms(0.05-0.55s) {:.3}", r.peak(), rr);
        }
    }
}

/// CPU measurement (cargo test --release -p pt-audio melodic_cpu -- --ignored --nocapture): real-time factor per type in dense play
#[test]
#[ignore]
fn melodic_cpu() {
    for ty in ALL {
        for (var, nv) in [(0usize, 1usize), (3, 1)] {
            let _ = nv;
            let mut src = create(ty, SR).unwrap();
            let mut s = Setup::new(ty); s.var = Some(var); s.env = ty == "pad";
            let puck = make_puck(&s); let prm = Params { a: 0.3, b: 0.6, c: 0.5, level: 0.8 };
            let mut c = ctx(SR);
            let t0 = std::time::Instant::now();
            let blocks = 48000 * 10 / 256;
            let mut l = vec![0.0; 256]; let mut r = vec![0.0; 256];
            for b in 0..blocks {
                if b % 6 == 0 { let mut e = ev(mid_note(ty) + (b % 12) as f32, Some(b % 16)); e.hold_frames = 4000; src.trigger(&c, &puck, &prm, &e); }
                l.fill(0.0); r.fill(0.0);
                src.render(&c, &puck, &prm, &mut l, &mut r);
                c.step_global = (b * 256) as i64 / 6000; c.bar = c.step_global / 16;
            }
            let dt = t0.elapsed().as_secs_f32();
            println!("{ty:6} var {var}: {:.1} ms je 10 s Audio → {:.1} % CPU eines Kerns", dt * 1000.0, dt / 10.0 * 100.0);
        }
    }
}

/// QA A4: pluck "Steel string" (and the other variants) must not fall silent at high notes
#[test]
fn pluck_high_notes_stay_audible() {
    for var in 0..6usize {
        let level = |note: f32| {
            let mut s = Setup::new("pluck"); s.c = (var as f32 + 0.5) / 6.0; s.note = note; s.secs = 2.0; s.b = 0.4;
            let m = run(&s, &[]).mono();
            20.0 * rms(&m[..SR as usize]).max(1e-9).log10()
        };
        let mid = level(60.0);
        for note in [96.0f32, 108.0] {
            let hi = level(note);
            let tol = if var == 2 { 7.0 } else { 12.0 }; // steel string was the finding: stricter
            assert!(hi > mid - tol, "Pluck-Variante {var}: Note {note} nur {hi:.1} dB gegen {mid:.1} dB bei Note 60");
        }
    }
}

/// share of the energy above `f_hz` in the total energy (dB) of a recording
fn hf_db(m: &[f32], f_hz: f32) -> f32 {
    let n = 16384;
    let spec = spectrum(&m[2400..2400 + n], n);
    let binw = SR / n as f32;
    let (mut hi, mut all) = (1e-20f64, 1e-20f64);
    for (b, &x) in spec.iter().enumerate() { let e = (x as f64).powi(2); all += e; if b as f32 * binw >= f_hz { hi += e; } }
    (10.0 * (hi / all).log10()) as f32
}
/// QA A3: FM variants 4/6/7 and modal "Gong"/"Bell" no longer fold into the treble range at the highest notes
#[test]
fn high_notes_no_alias_fm_modal() {
    for var in [4usize, 6, 7] {
        for note in [96.0f32, 108.0] {
            let mut s = Setup::new("fm"); s.c = variants_c(var, 8); s.b = 0.8; s.note = note; s.secs = 1.0; s.gate = 40000;
            let m = run(&s, &[]).mono();
            let h = hf_db(&m, 21000.0);
            assert!(h < -35.0, "FM Variante {var} Note {note}: Anteil über 21 kHz {h:.1} dB");
        }
    }
    for var in [2usize, 6] {
        let mut s = Setup::new("modal"); s.c = variants_c(var, 8); s.b = 0.5; s.note = 108.0; s.secs = 1.0; s.gate = 40000;
        let m = run(&s, &[]).mono();
        let h = hf_db(&m, 21000.0);
        assert!(h < -35.0, "Modal Material {var}: Anteil über 21 kHz {h:.1} dB");
    }
}
/// QA A5: chip arp without DC offset
#[test]
fn chip_arp_has_no_dc() {
    let mut s = Setup::new("arp"); s.c = variants_c(7, 8); s.note = 60.0; s.secs = 2.0; s.gate = 20000;
    let m = run(&s, &[]).mono();
    let mean = m[2000..24000].iter().sum::<f32>() / 22000.0;
    let ac = rms(&m[2000..24000]);
    assert!(mean.abs() < 0.03 * ac.max(1e-3), "Mittelwert {mean} bei RMS {ac}");
}
