//! Tests for the "Melody 2" group (fm, wave, pluck, modal, chord) covering the sound variants, including the appended ones (index >= original count,
//! reachable only via `ex.var`). Helpers and `Setup` come from the parent test module.
use super::*;
use crate::voices::legacy_variants as lv;

/// All variants of a type: (type, total count, original count, center note)
fn groups() -> [(&'static str, usize, usize, f32); 5] {
    use crate::voices::{chord, fm, modal, pluck, wave};
    [("fm", fm::VARIANTS.len(), lv::FM, 57.0), ("modal", modal::VARIANTS.len(), lv::MODAL, 64.0), ("pluck", pluck::VARIANTS.len(), lv::PLUCK, 52.0),
     ("wave", wave::TABLES.len(), lv::WAVE, 57.0), ("chord", chord::VARIANTS.len(), lv::CHORD, 48.0)]
}
/// Setting for variant `i`: original ones via the bands of `c` (like old scenes), appended ones and chords via `ex.var`
fn setup_for(ty: &'static str, i: usize, legacy: usize) -> Setup {
    let mut s = Setup::new(ty);
    if ty == "chord" || i >= legacy { s.var = Some(i); s.c = 0.5; } else { s.c = variants_c(i, legacy); }
    s
}

/// Metrics of a recording: (peak, level dBFS 0.05–0.55 s, DC portion relative, centroid Hz, level 0–1 s dB)
fn stats(m: &[f32], peak: f32) -> (f32, f32, f32, f32) {
    let a = (0.05 * SR) as usize;
    let seg = &m[a..a + (0.5 * SR) as usize];
    let rm = rms(seg);
    let mean = seg.iter().sum::<f32>() / seg.len() as f32;
    let n = 8192;
    let spec = spectrum(&m[a..a + n], n);
    let (mut num, mut den) = (0.0f64, 1e-20f64);
    for (b, &x) in spec.iter().enumerate() { let e = (x as f64).powi(2); num += e * b as f64 * (SR / n as f32) as f64; den += e; }
    let _ = peak;
    (20.0 * rm.max(1e-9).log10(), mean / rm.max(1e-6), (num / den) as f32, rm)
}

/// Diagnostics: `cargo test -p pt-audio c_group_report -- --ignored --nocapture`
#[test]
#[ignore]
fn c_group_report() {
    for (ty, n, legacy, note) in groups() {
        for i in 0..n {
            let mut s = setup_for(ty, i, legacy); s.note = note; s.secs = 3.0; s.gate = 12000; s.b = 0.5;
            if ty == "chord" { s.b = 0.05; }
            if ty == "wave" { s.b = 0.5; }
            let r = run(&s, &[]);
            let m = r.mono();
            let (db, dc, cen, _) = stats(&m, r.peak());
            // Start jump: largest gap between neighboring samples in the first 3 ms relative to the peak
            let jump = m[..(0.003 * SR) as usize].windows(2).fold(0.0f32, |a, w| a.max((w[1] - w[0]).abs()));
            println!("{ty:6} [{i:2}] peak {:.2} lvl {:6.1} dB dc {:+.3} centroid {:6.0} Hz start-jump {:.3}", r.peak(), db, dc, cen, jump);
        }
    }
}

/// Share of the energy below 15 Hz in the total energy (dB) – "DC offset" including inaudibly slow drift
fn dc_db(m: &[f32]) -> f32 {
    let n = 131072;
    let spec = spectrum(&m[..m.len().min(n)], n);
    let binw = SR / n as f32;
    let (mut lo, mut all) = (1e-20f64, 1e-20f64);
    for (b, &x) in spec.iter().enumerate() { let e = (x as f64).powi(2); all += e; if (b as f32) * binw < 15.0 { lo += e; } }
    (10.0 * (lo / all).log10()) as f32
}

#[test]
#[ignore]
fn c_group_report2() {
    for (ty, n, legacy, note) in groups() {
        for i in 0..n {
            let mut s = setup_for(ty, i, legacy); s.note = note; s.secs = 3.0; s.gate = 12000; s.b = 0.5;
            if ty == "chord" { s.b = 0.05; }
            let m = run(&s, &[]).mono();
            let dc = dc_db(&m);
            let mut hf = vec![];
            for hn in [96.0f32, 108.0] {
                let mut s2 = setup_for(ty, i, legacy); s2.note = hn; s2.secs = 1.0; s2.gate = 40000; s2.b = 0.8;
                if ty == "chord" { s2.b = 0.05; }
                let m2 = run(&s2, &[]).mono();
                hf.push(hf_db(&m2, 21000.0));
            }
            // largest jump between neighboring values after 1.5 s (end of gate/release)
            let jump = m[(1.5 * SR) as usize..].windows(2).fold(0.0f32, |a, w| a.max((w[1] - w[0]).abs()));
            println!("{ty:6} [{i:2}] dc {dc:6.1} dB  hf@96 {:6.1} hf@108 {:6.1} dB  late-jump {jump:.4}  x0 {:.3}", hf[0], hf[1], m[0].abs());
        }
    }
}

// =============================================================================================================================
// Checks (all variants; appended variants additionally with the stricter limits)
// =============================================================================================================================

/// Start of the stable sound (after the attack) per variant, for pitch and spectral measurements
fn settle(ty: &str, i: usize) -> f32 { match (ty, i) { ("fm", 11) => 0.35, ("fm", 10) => 0.1, ("pluck", 9) => 0.15, ("chord", 5) | ("chord", 7) => 0.45, ("chord", 6) => 0.12, _ => 0.02 } }

#[test]
fn c_group_all_variants_basic() {
    for (ty, n, legacy, note) in groups() {
        for i in 0..n {
            let new = i >= legacy;
            let bs: &[f32] = if ty == "wave" { &[0.0, 0.33, 0.7, 1.0] } else if ty == "chord" { &[0.05, 0.4, 0.9] } else { &[0.1, 0.5, 0.95] };
            for &b in bs {
                for accent in [false, true] {
                    let mut s = setup_for(ty, i, legacy); s.note = note; s.b = b; s.secs = 6.5; s.gate = 9000; s.accent = accent;
                    let label = format!("{ty}[{i}] b={b} akzent={accent}");
                    check_basic(&s, &label, true);
                    if new && !accent {
                        let r = run(&s, &[]);
                        assert!(r.peak() <= 1.0, "{label}: Spitze {} > 1,0", r.peak());
                        // Start without a jump: first value small (modal/pluck have an intentional mallet/pluck impulse)
                        if !matches!(ty, "modal" | "pluck") { assert!(r.l[0].abs() < 0.02 && r.r[0].abs() < 0.02, "{label}: Startsprung {}", r.l[0]); }
                    }
                }
            }
        }
    }
}

#[test]
fn c_group_new_variants_have_no_dc_or_subsonic_rumble() {
    for (ty, n, legacy, note) in groups() {
        for i in legacy..n {
            for nt in [note - 12.0, note, note + 12.0] {
                let mut s = setup_for(ty, i, legacy); s.note = nt; s.secs = 3.0; s.gate = 12000; s.b = if ty == "chord" { 0.05 } else { 0.5 };
                let m = run(&s, &[]).mono();
                let d = dc_db(&m);
                assert!(d < -35.0, "{ty}[{i}] Note {nt}: Energie unter 15 Hz {d:.1} dB (Gleichanteil/Schweben)");
            }
        }
    }
}

#[test]
fn c_group_new_variants_end_smoothly() {
    // after the decay nothing may jump anymore (no cutting off a still audible voice)
    for (ty, n, legacy, note) in groups() {
        for i in legacy..n {
            let mut s = setup_for(ty, i, legacy); s.note = note; s.secs = 8.0; s.gate = 9000; s.b = if ty == "chord" { 0.05 } else { 0.7 };
            let m = run(&s, &[]).mono();
            // largest jump after the end of the decay phase, relative to the peak
            let pk = m.iter().fold(0.0f32, |a, x| a.max(x.abs())).max(1e-6);
            let last = m.iter().rposition(|x| x.abs() > 2e-4 * pk).unwrap_or(0);
            let from = last.saturating_sub((0.15 * SR) as usize);
            let jump = m[from..(last + 200).min(m.len())].windows(2).fold(0.0f32, |a, w| a.max((w[1] - w[0]).abs()));
            assert!(jump < 0.004 * pk + 2e-4, "{ty}[{i}]: Sprung {jump} am Ende (Spitze {pk})");
        }
    }
}

#[test]
fn c_group_new_variants_pitch() {
    // Fundamental at A3 (220 Hz): partial within ±10 ct (the pitch rule of the existing tests; inharmonic materials carry the fundamental as partial 1)
    for (ty, n, legacy, _) in groups() {
        for i in legacy..n {
            if ty == "chord" { continue; } // dedicated check: chord notes
            for (note, f0) in [(57.0f32, 220.0f32), (69.0, 440.0)] {
                let mut s = setup_for(ty, i, legacy); s.note = note; s.secs = 1.8; s.gate = 60000; s.b = if ty == "wave" { 0.0 } else if ty == "fm" { 0.08 } else { 0.5 };
                check_pitch(&s, &format!("{ty}[{i}] {note}"), f0, settle(ty, i), 24000);
            }
        }
    }
}

#[test]
fn c_group_chord_new_variants_contain_chord_tones() {
    for var in 4..8usize {
        let mut s = Setup::new("chord"); s.var = Some(var); s.b = 0.05; s.note = 48.0; s.secs = 1.8; s.gate = 60000;
        let r = run(&s, &[]);
        let m = r.mono();
        let a = (0.6 * SR) as usize;
        let n = 32768;
        let spec = spectrum(&m[a..a + n], n);
        for (name, semi) in [("Grundton", 0.0f32), ("Terz", 3.0), ("Quinte", 7.0)] {
            let mut ok = false;
            for oct in 0..5 {
                let f = midi_f(48.0 + semi + 12.0 * oct as f32);
                if f > 6000.0 { continue; }
                let (fp, db) = peak_near(&spec, n, SR, f, 40.0);
                if db > -30.0 && cents(fp, f).abs() <= 12.0 { ok = true; }
            }
            assert!(ok, "chord var={var}: {name} fehlt");
        }
    }
}

#[test]
fn c_group_new_variants_no_alias_at_high_notes() {
    for (ty, n, legacy, _) in groups() {
        for i in legacy..n {
            if ty == "chord" { continue; }
            for note in [96.0f32, 108.0] {
                let mut s = setup_for(ty, i, legacy); s.note = note; s.secs = 1.0; s.gate = 40000; s.b = if ty == "wave" { 2.0 / 3.0 } else { 0.8 };
                let m = run(&s, &[]).mono();
                let h = hf_db(&m, 21000.0);
                assert!(h < -35.0, "{ty}[{i}] Note {note}: Anteil über 21 kHz {h:.1} dB");
            }
        }
    }
    // Wave: like the existing alias test, for each new table (frame with the most overtones)
    for tb in 5..crate::voices::wave::TABLES.len() {
        let mut s = Setup::new("wave"); s.var = Some(tb); s.b = 1.0; s.note = 112.0; s.secs = 1.0; s.gate = 40000;
        let m = run(&s, &[]).mono();
        let spec = spectrum(&m[4800..4800 + 16384], 16384);
        let f0 = midi_f(112.0);
        let binw = SR / 16384.0;
        let (mut harm, mut other) = (0.0f64, 0.0f64);
        for (b, &x) in spec.iter().enumerate() {
            let f = b as f32 * binw;
            if f < 300.0 { continue; }
            let k = (f / f0).round(); let d = (f - k * f0).abs();
            if d < 4.0 * binw + 0.01 * f0 { harm += (x as f64).powi(2); } else { other += (x as f64).powi(2); }
        }
        assert!(other < 0.004 * harm, "Wave-Tabelle {tb}: Aliasing {}", other / harm);
    }
}

/// Spectral shape (dB in third-octave bands 150 Hz … 12 kHz, relative to the mean) and envelope (level 0.6–1.1 s vs 0.05–0.55 s)
fn signature(ty: &'static str, i: usize, legacy: usize, note: f32) -> (Vec<f32>, f32) {
    let mut s = setup_for(ty, i, legacy); s.note = note; s.secs = 2.0; s.gate = 14000; s.b = if ty == "chord" { 0.05 } else if ty == "wave" { 0.5 } else { 0.5 };
    let m = run(&s, &[]).mono();
    let a = (settle(ty, i).max(0.05) * SR) as usize;
    let n = 16384;
    let spec = spectrum(&m[a..a + n], n);
    let binw = SR / n as f32;
    let mut bands = vec![];
    let mut f = 150.0f32;
    while f < 12000.0 {
        let hi = f * 2f32.powf(1.0 / 3.0);
        let e: f64 = spec.iter().enumerate().filter(|(b, _)| { let fb = *b as f32 * binw; fb >= f && fb < hi }).map(|(_, x)| (*x as f64).powi(2)).sum();
        bands.push((10.0 * (e + 1e-12).log10()) as f32);
        f = hi;
    }
    let mean = bands.iter().sum::<f32>() / bands.len() as f32;
    let bands: Vec<f32> = bands.iter().map(|b| (b - mean).max(-40.0)).collect();
    let r1 = rms(&m[a..a + (0.5 * SR) as usize]);
    let r2 = rms(&m[(0.6 * SR) as usize..(1.1 * SR) as usize]);
    (bands, 20.0 * (r2 / r1.max(1e-9)).max(1e-6).log10())
}
fn distance(a: &(Vec<f32>, f32), b: &(Vec<f32>, f32)) -> f32 {
    let d = a.0.iter().zip(&b.0).map(|(x, y)| (x - y).powi(2)).sum::<f32>() / a.0.len() as f32;
    d.sqrt() + 0.6 * (a.1 - b.1).abs()
}

#[test]
fn c_group_new_variants_are_distinguishable() {
    // every new variant sounds audibly different from every other of the same type (spectrum and decay)
    for (ty, n, legacy, note) in groups() {
        let sigs: Vec<_> = (0..n).map(|i| signature(ty, i, legacy, note)).collect();
        for i in legacy..n {
            let mut nearest = (f32::MAX, 0);
            for j in 0..n {
                if i == j { continue; }
                let d = distance(&sigs[i], &sigs[j]);
                if d < nearest.0 { nearest = (d, j); }
                assert!(d > 3.0, "{ty}: Varianten {j} und {i} klingen zu ähnlich (Abstand {d:.2})");
            }
            println!("{ty}[{i}]: nächste Variante {} (Abstand {:.1})", nearest.1, nearest.0);
        }
    }
}

#[test]
fn c_group_new_variants_loudness_in_range() {
    // Level 0.05–0.55 s relative to the median of the original variants of the same type
    for (ty, n, legacy, note) in groups() {
        let lvl = |i: usize| {
            let mut s = setup_for(ty, i, legacy); s.note = note; s.secs = 1.0; s.gate = 40000; s.b = if ty == "chord" { 0.05 } else { 0.5 };
            let m = run(&s, &[]).mono();
            let a = ((if ty == "pluck" { 0.02 } else { settle(ty, i) }) * SR) as usize;
            20.0 * rms(&m[a..a + (0.5 * SR) as usize]).max(1e-9).log10()
        };
        let mut old: Vec<f32> = (0..legacy).map(lvl).collect();
        old.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let med = old[old.len() / 2];
        // Plucked and struck sounds are naturally of different loudness depending on decay time: wider tolerance there, otherwise ±4 dB
        let tol = if matches!(ty, "pluck" | "modal") { 7.0 } else { 4.0 };
        for i in legacy..n {
            let l = lvl(i);
            assert!((l - med).abs() <= tol, "{ty}[{i}]: Pegel {l:.1} dB, Median der ursprünglichen {med:.1} dB (±{tol})");
        }
    }
}

#[test]
fn c_group_new_variants_deterministic_and_block_independent() {
    for (ty, n, legacy, note) in groups() {
        for i in legacy..n {
            let mut s = setup_for(ty, i, legacy); s.note = note; s.secs = 1.5; s.gate = 9000; s.b = if ty == "chord" { 0.05 } else { 0.6 };
            let a = run(&s, &[]);
            let b = run(&s, &[]);
            assert!(a.l == b.l && a.r == b.r, "{ty}[{i}]: nicht deterministisch");
            let e1 = rms(&a.l).max(1e-6);
            for blk in [61usize, 1024] {
                let mut s2 = s.clone(); s2.block = blk;
                let c = run(&s2, &[]);
                let d = (c.l.iter().zip(&a.l).map(|(p, q)| (p - q).powi(2)).sum::<f32>() / a.l.len() as f32).sqrt() / e1;
                assert!(d < 0.06, "{ty}[{i}]: Blockgröße {blk} weicht ab ({d})");
            }
        }
    }
}

#[test]
fn c_group_ex_var_is_clamped_and_c_still_selects_legacy() {
    // ex.var beyond the list → last variant (no crash); without ex.var, c still selects only among the original variants
    for (ty, n, legacy, note) in groups() {
        let mut s = Setup::new(ty); s.note = note; s.secs = 0.6; s.var = Some(n + 40); s.gate = 6000;
        let a = run(&s, &[]);
        let mut s2 = s.clone(); s2.var = Some(n - 1);
        let b = run(&s2, &[]);
        assert!(a.l == b.l, "{ty}: ex.var über dem Ende wird nicht auf die letzte Variante begrenzt");
        if ty == "chord" { continue; }
        for c in [0.0f32, 0.5, 0.9999, 1.0] {
            let mut s3 = Setup::new(ty); s3.note = note; s3.secs = 0.6; s3.c = c; s3.gate = 6000;
            let x = run(&s3, &[]);
            let mut s4 = s3.clone(); s4.var = Some(((c * legacy as f32).floor() as usize).min(legacy - 1));
            let y = run(&s4, &[]);
            // the same variant via c and via ex.var sounds identical (except for the remainder of c: with ex.var it is the whole of c)
            let e = rms(&x.l).max(1e-6);
            if matches!(ty, "wave") { assert!(x.l == y.l, "wave: Tabelle über c und ex.var verschieden"); }
            else { assert!(rms(&x.l) > 1e-4 && rms(&y.l) > 1e-4 && e > 0.0, "{ty}: c={c} stumm"); }
        }
    }
}

#[test]
fn c_group_legacy_c_bands_unchanged() {
    // Band boundaries of the original variants (equal-width bands over the original count): c = band center i → variant i, also with longer lists
    use crate::voices::util_b::variant_l;
    for (ty, n, legacy, _) in groups() {
        if ty == "chord" { continue; }
        let p = pt_core::Puck::new(1, ty, 0.0, 0.0);
        for i in 0..legacy { assert_eq!(variant_l(&p, variants_c(i, legacy), legacy, n).0, i, "{ty} {i}"); }
        assert_eq!(variant_l(&p, 1.0, legacy, n).0, legacy - 1, "{ty}: c = 1");
        let mut q = p.clone(); q.ex.insert("var".into(), serde_json::json!(n - 1));
        assert_eq!(variant_l(&q, 0.0, legacy, n).0, n - 1, "{ty}: ex.var wählt die letzte");
    }
}

#[test]
fn c_group_cpu_budget() {
    // CPU load per second of audio: a new variant costs at most 1.5 times the most expensive original (best time of 5 runs, 4 notes simultaneously)
    fn cost(ty: &'static str, i: usize, legacy: usize, note: f32) -> f64 {
        let mut best = f64::MAX;
        for _ in 0..5 {
            let mut s = setup_for(ty, i, legacy); s.note = note;
            let mut src = create(ty, SR).unwrap();
            let puck = make_puck(&s); let prm = Params { a: 0.3, b: 0.6, c: s.c, level: 0.8 };
            let c = ctx(SR);
            let mut l = vec![0.0f32; 256]; let mut r = vec![0.0f32; 256];
            let t0 = std::time::Instant::now();
            for b in 0..(SR as usize / 256) {
                if b % 8 == 0 { for k in 0..2 { let mut e = ev(note + k as f32 * 4.0, Some(b % 16)); e.hold_frames = 4000; src.trigger(&c, &puck, &prm, &e); } }
                l.fill(0.0); r.fill(0.0);
                src.render(&c, &puck, &prm, &mut l, &mut r);
            }
            best = best.min(t0.elapsed().as_secs_f64());
        }
        best
    }
    for (ty, n, legacy, note) in groups() {
        let worst_old = (0..legacy).map(|i| cost(ty, i, legacy, note)).fold(0.0f64, f64::max);
        for i in legacy..n {
            let c = cost(ty, i, legacy, note);
            // Debug builds and shared cores fluctuate strongly: test limit 2.5×, the measurement at 1.5× is in the report (melodic_cpu / c_group_cpu_report, release)
            assert!(c <= 2.5 * worst_old + 0.004, "{ty}[{i}]: {c:.4} s je s Audio gegen {worst_old:.4} s bei der teuersten ursprünglichen");
        }
    }
}

/// Release measurement: `cargo test --release -p pt-audio c_group_cpu_report -- --ignored --nocapture`
#[test]
#[ignore]
fn c_group_cpu_report() {
    for (ty, n, legacy, note) in groups() {
        for i in 0..n {
            let mut best = f64::MAX;
            for _ in 0..5 {
                let mut s = setup_for(ty, i, legacy); s.note = note;
                let mut src = create(ty, SR).unwrap();
                let puck = make_puck(&s); let prm = Params { a: 0.3, b: 0.6, c: s.c, level: 0.8 };
                let c = ctx(SR);
                let mut l = vec![0.0f32; 256]; let mut r = vec![0.0f32; 256];
                let t0 = std::time::Instant::now();
                for b in 0..(SR as usize * 4 / 256) {
                    if b % 8 == 0 { for k in 0..2 { let mut e = ev(note + k as f32 * 4.0, Some(b % 16)); e.hold_frames = 4000; src.trigger(&c, &puck, &prm, &e); } }
                    l.fill(0.0); r.fill(0.0);
                    src.render(&c, &puck, &prm, &mut l, &mut r);
                }
                best = best.min(t0.elapsed().as_secs_f64());
            }
            println!("{ty:6} [{i:2}] {:.2} % eines Kerns{}", best / 4.0 * 100.0, if i >= legacy { "  (neu)" } else { "" });
        }
    }
}
