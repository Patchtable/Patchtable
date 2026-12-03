//! Tests of the new effect variants (`cargo test -p pt-audio fx::variants_tests`): every variant is stable, bounded, DC-free,
//! deterministic, block-independent and sounds different from the default; plus targeted frequency-response/behavior checks and backward compatibility
//! (without the key the effect sounds as before, i.e. the key's default value changes nothing).
use super::util_fx::testkit::*;
use super::*;
use crate::api::{Effect, Params};
use pt_core::Puck;

fn mk(ty: &str) -> Box<dyn Effect> { create(ty, SR).unwrap_or_else(|| panic!("{ty} fehlt")) }
fn pk(ty: &str, kv: &[(&str, f64)]) -> Puck { let mut p = puck(ty); for (k, v) in kv { p.ex.insert(k.to_string(), serde_json::json!(v)); } p }
fn go(ty: &str, kv: &[(&str, f64)], p: &Params, x: &[f32], block: usize) -> (Vec<f32>, Vec<f32>) { let mut fx = mk(ty); run(fx.as_mut(), &pk(ty, kv), p, x, x, block) }
fn dc(x: &[f32]) -> f32 { x.iter().map(|v| *v as f64).sum::<f64>() as f32 / x.len().max(1) as f32 }
fn peak(x: &[f32]) -> f32 { x.iter().fold(0.0f32, |m, v| m.max(v.abs())) }
fn seg(x: &[f32], a: f32, b: f32) -> &[f32] { &x[(a * SR) as usize..(b * SR) as usize] }

/// (type, key, value) of every new variant with a suitable base setting (a, b, c)
fn cases() -> Vec<(&'static str, &'static str, Vec<f64>, (f32, f32, f32))> {
    vec![
        ("filter", "fkind", vec![1., 2., 3., 4., 5.], (0.55, 0.45, 0.1)),
        ("dist", "dkind", vec![1., 2., 3., 4.], (0.6, 0.7, 0.1)),
        ("delay", "mode", vec![3., 4., 5., 6.], (0.4, 0.6, 0.5)),
        ("reverb", "room", vec![4., 5., 6., 7.], (0.5, 0.5, 0.5)),
        ("shimmer", "ival", vec![1., 2., 3., 4.], (0.5, 0.5, 0.0)),
        ("reso", "mode", vec![3., 4., 5., 6.], (0.3, 0.5, 0.6)),
        ("formant", "voice", vec![3., 4.], (0.3, 0.5, 0.8)),
        ("phaser", "stages", vec![10., 12.], (0.4, 0.7, 0.8)),
        ("chorus", "voices", vec![6.], (0.4, 0.6, 0.7)),
        ("tremolo", "shape", vec![3., 4., 5., 6.], (0.5, 0.8, 0.2)),
        ("flanger", "fwave", vec![1.], (0.4, 0.5, 0.7)),
        ("autofilter", "type", vec![3., 4.], (0.5, 0.7, 0.4)),
        ("crush", "cmode", vec![1., 2., 3.], (0.7, 0.4, 0.9)),
    ]
}
fn signal(n: usize) -> Vec<f32> {
    let mut x = noise(n, 0.25, 21);
    let s = sine(220.0, 0.35, n);
    for i in 0..n { x[i] += s[i]; }
    x
}

#[test]
fn neue_varianten_endlich_beschraenkt_ohne_gleichanteil() {
    let n = SR as usize;
    let x = signal(n);
    let sweep: Vec<f32> = (0..n).map(|i| { let t = i as f32 / SR; 0.4 * (2.0 * std::f32::consts::PI * (40.0 * t + 9000.0 * t * t)).sin() }).collect();
    let mut imp = vec![0.0f32; n]; imp[100] = 1.0;
    for (ty, key, vals, (a, b, c)) in cases() {
        for v in vals {
            for inp in [&x, &sweep, &imp] {
                for ps in [(a, b, c), (0.0, 0.0, c), (1.0, 1.0, c), (0.99, 0.0, c)] {
                    let (l, r) = go(ty, &[(key, v)], &params(ps.0, ps.1, ps.2), inp, 128);
                    let m = peak(&l).max(peak(&r));
                    assert!(l.iter().chain(r.iter()).all(|u| u.is_finite()), "{ty} {key}={v} {ps:?}: nicht endlich");
                    assert!(m < 16.0, "{ty} {key}={v} {ps:?}: Spitze {m}");
                }
            }
            // DC in the settled part (sine + noise, medium setting)
            let (l, r) = go(ty, &[(key, v)], &params(a, b, c), &x, 256);
            for ch in [&l, &r] { assert!(dc(seg(ch, 0.5, 1.0)).abs() < 0.02, "{ty} {key}={v}: Gleichanteil {}", dc(seg(ch, 0.5, 1.0))); }
        }
    }
}

#[test]
fn neue_varianten_stille_determinismus_bloecke() {
    let n = SR as usize / 2;
    let z = vec![0.0f32; n];
    let x = signal(n);
    for (ty, key, vals, (a, b, c)) in cases() {
        for v in vals {
            let (l, r) = go(ty, &[(key, v)], &params(a, b, c), &z, 512);
            assert!(peak(&l).max(peak(&r)) < 1e-6, "{ty} {key}={v}: rauscht bei Stille");
            let (l1, r1) = go(ty, &[(key, v)], &params(a, b, c), &x, 64);
            let (l2, r2) = go(ty, &[(key, v)], &params(a, b, c), &x, 64);
            assert!(l1 == l2 && r1 == r2, "{ty} {key}={v}: nicht deterministisch");
            let (l3, r3) = go(ty, &[(key, v)], &params(a, b, c), &x, 512);
            let d = l1.iter().zip(&l3).chain(r1.iter().zip(&r3)).fold(0.0f32, |m, (u, w)| m.max((u - w).abs()));
            assert!(d < 1e-4, "{ty} {key}={v}: Blockgrößen 64/512 weichen ab ({d})");
        }
    }
}

#[test]
fn neue_varianten_klingen_anders_als_die_vorgabe() {
    let x = signal(SR as usize);
    for (ty, key, vals, (a, b, c)) in cases() {
        let (base, _) = go(ty, &[], &params(a, b, c), &x, 256);
        let mut outs = vec![base];
        for v in &vals { outs.push(go(ty, &[(key, *v)], &params(a, b, c), &x, 256).0); }
        for i in 0..outs.len() { for j in i + 1..outs.len() {
            let (u, w) = (seg(&outs[i], 0.3, 1.0), seg(&outs[j], 0.3, 1.0));
            let diff = (u.iter().zip(w).map(|(p, q)| ((p - q) as f64).powi(2)).sum::<f64>() / u.len() as f64).sqrt() as f32;
            let rel = diff / rms(u).max(rms(w)).max(1e-6);
            assert!(rel > 0.04, "{ty} {key}: Variante {i} und {j} klingen fast gleich (rel {rel:.3})");
        } }
    }
}

#[test]
fn vorgabewert_des_schluessels_aendert_nichts() {
    // Old scenes do not have the keys: the default value must yield exactly the same as "missing"
    let x = signal(SR as usize / 2);
    for (ty, key, def) in [("filter", "fkind", 0.0), ("dist", "dkind", 0.0), ("delay", "mode", 0.0), ("reverb", "room", 0.0), ("shimmer", "ival", 0.0), ("reso", "mode", 0.0),
        ("formant", "voice", 0.0), ("phaser", "stages", 4.0), ("chorus", "voices", 2.0), ("tremolo", "shape", 0.0), ("flanger", "fwave", 0.0), ("autofilter", "type", 0.0), ("crush", "cmode", 0.0)] {
        for ps in [(0.3, 0.5, 0.1), (0.7, 0.2, 0.6), (0.5, 0.5, 0.95)] {
            let p = params(ps.0, ps.1, ps.2);
            let a = go(ty, &[], &p, &x, 128);
            let b = go(ty, &[(key, def)], &p, &x, 128);
            assert!(a == b, "{ty} {key}={def}: weicht von „Schlüssel fehlt“ ab");
        }
    }
}

#[test]
fn ausklang_nach_dem_signal() {
    // After the end of the input + reported tail it is silent (only effects with a tail ≤ 4 s)
    let n = SR as usize / 4;
    let x = noise(n, 0.5, 31);
    for (ty, key, vals, (a, b, c)) in cases() {
        for v in vals {
            let mut fx = mk(ty);
            let p = pk(ty, &[(key, v)]);
            let ps = params(a, b, c);
            let (_, _) = run(fx.as_mut(), &p, &ps, &x, &x, 256);
            let tail = fx.tail_secs();
            if tail > 4.0 { continue; }
            let z = vec![0.0f32; ((tail + 0.5) * SR) as usize];
            let (l, r) = run(fx.as_mut(), &p, &ps, &z, &z, 256);
            let k = (tail * SR) as usize + (0.1 * SR) as usize;
            assert!(peak(&l[k..]).max(peak(&r[k..])) < 0.02, "{ty} {key}={v}: nach {tail:.2} s Ausklang noch {}", peak(&l[k..]).max(peak(&r[k..])));
        }
    }
}

#[test]
fn filter_notch_peak_comb_und_24db() {
    let n = SR as usize;
    let a = ((1000.0f32 / 80.0).ln() / (14000.0f32 / 80.0).ln()).clamp(0.0, 1.0);
    let lvl = |fk: f64, b: f32, f: f32| { let x = sine(f, 0.1, n); let (l, _) = go("filter", &[("fkind", fk)], &params(a, b, 0.1), &x, 256); db(rms(seg(&l, 0.5, 1.0)) / rms(seg(&x, 0.5, 1.0))) };
    // Notch: deep at 1 kHz, ≈ 0 dB next to it
    assert!(lvl(1.0, 0.3, 1000.0) < -15.0, "Kerbe Mitte {}", lvl(1.0, 0.3, 1000.0));
    assert!(lvl(1.0, 0.3, 120.0).abs() < 1.5 && lvl(1.0, 0.3, 9000.0).abs() < 1.5);
    // Peak: raised at 1 kHz, ≈ 0 dB outside
    assert!(lvl(2.0, 0.6, 1000.0) > 6.0, "Spitze Mitte {}", lvl(2.0, 0.6, 1000.0));
    assert!(lvl(2.0, 0.6, 120.0).abs() < 2.0);
    // 24 dB low-pass falls off more steeply than the SVF low-pass (12 dB)
    let lp12 = { let x = sine(4000.0, 0.1, n); let (l, _) = go("filter", &[], &params(a, 0.0, 0.1), &x, 256); db(rms(seg(&l, 0.5, 1.0)) / rms(seg(&x, 0.5, 1.0))) };
    assert!(lvl(5.0, 0.0, 4000.0) < lp12 - 8.0, "24 dB {} gegen 12 dB {lp12}", lvl(5.0, 0.0, 4000.0));
    assert!(lvl(5.0, 0.0, 120.0).abs() < 1.5);
    // Comb: peaks at multiples of fc (1 kHz), valleys in between (reversed for −)
    let (hi, lo) = (lvl(3.0, 0.8, 2000.0), lvl(3.0, 0.8, 1500.0));
    assert!(hi > lo + 10.0, "Kamm+ Spitze {hi} Tal {lo}");
    let (hi, lo) = (lvl(4.0, 0.8, 1500.0), lvl(4.0, 0.8, 2000.0));
    assert!(hi > lo + 10.0, "Kamm− Spitze {hi} Tal {lo}");
    // Comb feedback stays bounded even at b = 1 (+10 dB)
    assert!(lvl(3.0, 1.0, 2000.0) < 14.0);
}

#[test]
fn dist_neue_kennlinien_obertoene() {
    let n = SR as usize;
    let x = sine(440.0, 0.5, n);
    let h = |dk: f64, f: f32| { let (l, _) = go("dist", &[("dkind", dk)], &params(0.6, 1.0, 0.1), &x, 256); mag_at(seg(&l, 0.3, 0.9), f) };
    // Tube: even harmonic (2nd = 880 Hz) clearly present, soft (tanh) almost only odd ones
    let fund = |dk: f64| h(dk, 440.0);
    assert!(h(1.0, 880.0) / fund(1.0) > 0.03, "Röhre 2. Oberwelle {}", h(1.0, 880.0) / fund(1.0));
    let soft_h2 = { let (l, _) = go("dist", &[], &params(0.6, 1.0, 0.1), &x, 256); mag_at(seg(&l, 0.3, 0.9), 880.0) / mag_at(seg(&l, 0.3, 0.9), 440.0) };
    assert!(soft_h2 < 0.01, "Weich 2. Oberwelle {soft_h2}");
    // Rectifier: octave
    assert!(h(2.0, 880.0) / fund(2.0) > 0.1, "Gleichrichter {}", h(2.0, 880.0) / fund(2.0));
    // Band saturation: softer than hard – 3rd harmonic smaller than with the clip
    let clip3 = { let (l, _) = go("dist", &[], &params(0.6, 1.0, 0.3), &x, 256); mag_at(seg(&l, 0.3, 0.9), 1320.0) / mag_at(seg(&l, 0.3, 0.9), 440.0) };
    assert!(h(3.0, 1320.0) / fund(3.0) < clip3, "Band {} gegen Clip {clip3}", h(3.0, 1320.0) / fund(3.0));
    // All curves: silence stays silence, no excursion above 1.3 at full drive
    for dk in 1..=4 { let (l, _) = go("dist", &[("dkind", dk as f64)], &params(1.0, 1.0, 0.0), &sine(100.0, 1.0, n), 256); assert!(peak(&l) < 1.3, "dkind {dk}: {}", peak(&l)); }
}

#[test]
fn delay_neue_modi_verhalten() {
    let n = SR as usize * 2;
    let mut x = vec![0.0f32; n]; x[10] = 1.0; x[11] = -0.8; x[12] = 0.6;
    // Dub: repeats darker than in stereo mode (share above 3 kHz smaller)
    let hf = |mode: f64| { let (l, _) = go("delay", &[("mode", mode)], &params(0.3, 0.7, 0.5), &x, 256); let l = &l[SR as usize / 2..]; let a = l.iter().map(|v| v * v).sum::<f32>(); let lp: f32 = { let mut z = 0.0f32; l.iter().map(|v| { z += (v - z) * 0.3; (v - z).powi(2) }).sum() }; lp / a.max(1e-9) };
    assert!(hf(4.0) < hf(0.0), "Dub nicht dunkler: {} gegen {}", hf(4.0), hf(0.0));
    // Tape echo: echo time fluctuates – the spacing of the echoes is not constant as in stereo mode
    let first_echoes = |mode: f64| { let (l, _) = go("delay", &[("mode", mode)], &params(0.3, 0.8, 0.5), &x, 256); let mut pk: Vec<usize> = vec![]; let th = 0.05; let mut i = 2000; while i < l.len() - 1 { if l[i].abs() > th { let w = &l[i..(i + 600).min(l.len())]; let m = w.iter().enumerate().fold((0, 0.0f32), |a, (j, v)| if v.abs() > a.1 { (j, v.abs()) } else { a }); pk.push(i + m.0); i += 3000; } else { i += 1; } } pk };
    let (st, tp) = (first_echoes(0.0), first_echoes(3.0));
    assert!(st.len() >= 2 && tp.len() >= 2);
    let (d0, d1) = (st[1] - st[0], tp[1] - tp[0]);
    assert!(d0 != d1 || tp != st, "Tape-Echo ohne Zeitmodulation");
    // Ducked: during a sustained tone the echo is quieter than in stereo mode, afterwards equally loud
    let tone = { let mut t = sine(300.0, 0.4, n); for v in t[SR as usize..].iter_mut() { *v = 0.0; } t };
    let (ls, _) = go("delay", &[("mode", 0.0)], &params(0.3, 0.6, 0.5), &tone, 256);
    let (ld, _) = go("delay", &[("mode", 5.0)], &params(0.3, 0.6, 0.5), &tone, 256);
    let wet = |o: &[f32]| rms(&seg(o, 0.5, 0.95).iter().zip(seg(&tone, 0.5, 0.95)).map(|(y, d)| y - d).collect::<Vec<_>>());
    assert!(wet(&ld) < wet(&ls) * 0.6, "Ducked drückt das Echo nicht: {} gegen {}", wet(&ld), wet(&ls));
    // Dotted: left ¾ of the time
    let (l, r) = go("delay", &[("mode", 6.0)], &params(0.3, 0.0, 0.5), &x, 256);
    let first = |v: &[f32]| (2000..v.len()).find(|&i| v[i].abs() > 0.2).unwrap();
    let (fl, fr) = (first(&l) as f32, first(&r) as f32);
    assert!((fl / fr - 0.75).abs() < 0.03, "Punktiert L {fl} R {fr}");
}

#[test]
fn reverb_raeume_unterscheiden_sich_in_ausklang() {
    let n = SR as usize * 3;
    let mut x = vec![0.0f32; n]; x[10] = 1.0;
    let ring = |room: f64| { let (l, _) = go("reverb", &[("room", room)], &params(0.6, 0.4, 0.0), &x, 512); (rms(seg(&l, 1.0, 1.5)) / rms(seg(&l, 0.1, 0.4)).max(1e-9), l) };
    let (studio, _) = ring(4.0); let (tunnel, _) = ring(7.0); let (hall, _) = ring(0.0);
    assert!(studio < hall && hall < tunnel * 1.01 + 1.0, "Studio {studio} Hall {hall} Tunnel {tunnel}");
    assert!(studio < tunnel, "Studio muss kürzer klingen als Tunnel");
    // string name and number equivalent
    let mut p1 = puck("reverb"); p1.ex.insert("room".into(), serde_json::json!("ambient"));
    let mut p2 = puck("reverb"); p2.ex.insert("room".into(), serde_json::json!(5));
    let (mut f1, mut f2) = (mk("reverb"), mk("reverb"));
    let a = run(f1.as_mut(), &p1, &params(0.5, 0.5, 0.0), &x, &x, 256);
    let b = run(f2.as_mut(), &p2, &params(0.5, 0.5, 0.0), &x, &x, 256);
    assert!(a == b);
}

#[test]
fn reso_modi_setzen_die_teiltoene() {
    let n = SR as usize;
    let x = noise(n, 0.3, 77);
    // f0 from a: choose a value and infer from the response to the peaks – fifths (1.5) and major (1.25) are compared at the same fundamental
    let spec = |mode: f64, ratio: f32| { let (l, _) = go("reso", &[("mode", mode)], &params(0.2, 0.6, 1.0), &x, 256); let f0 = { let mut best = (0.0, 0.0); for f in (60..400).step_by(2) { let m = mag_at(seg(&l, 0.3, 0.9), f as f32); if m > best.1 { best = (f as f32, m); } } best.0 }; (f0, mag_at(seg(&l, 0.3, 0.9), f0 * ratio), mag_at(seg(&l, 0.3, 0.9), f0 * (ratio + 0.17))) };
    let (_, on, off) = spec(3.0, 1.5);
    assert!(on > off * 1.5, "Quinten: 1,5 f0 {on} gegen daneben {off}");
    let (_, on, off) = spec(4.0, 1.25);
    assert!(on > off * 1.3, "Dur: 1,25 f0 {on} gegen daneben {off}");
}

#[test]
fn tremolo_formen_lfo_verlauf() {
    // Constant input: output = envelope of the LFO; saw down falls monotonically within a cycle, saw up rises
    let n = SR as usize * 3;
    let x = vec![0.5f32; n];
    let a = ((2.0f32 / 0.5).ln() / (16.0f32 / 0.5).ln()).clamp(0.0, 1.0); // 2 Hz
    let env = |shape: f64| { let (l, _) = go("tremolo", &[("shape", shape)], &params(a, 1.0, 0.0), &x, 256); l };
    let down = env(3.0);
    let w = &down[(0.05 * SR) as usize..(0.45 * SR) as usize];
    assert!(w.windows(64).all(|q| q[63] <= q[0] + 1e-3), "Säge ab steigt");
    let up = env(4.0);
    let w = &up[(0.05 * SR) as usize..(0.45 * SR) as usize];
    assert!(w.windows(64).all(|q| q[63] >= q[0] - 1e-3), "Säge auf fällt");
    // Pulse: short part high, long part low – mean below the mean of the square
    let (p, q) = (dc(&env(5.0)), dc(&env(2.0)));
    assert!(p < q, "Puls {p} nicht kleiner als Rechteck {q}");
    // Random: changing target values (at least three different levels in 1 s at 2 Hz → > 1 cycle)
    let r = env(6.0);
    let lv: Vec<i32> = (0..6).map(|i| (r[i * 24000 + 12000] * 100.0).round() as i32).collect();
    assert!(lv.iter().collect::<std::collections::BTreeSet<_>>().len() >= 3, "Zufall variiert nicht: {lv:?}");
}

#[test]
fn crush_modi() {
    let n = SR as usize;
    let x = sine(300.0, 0.6, n);
    let ps = params(0.8, 0.3, 1.0); // few bits, coarse hold, wet only
    let (hart, _) = go("crush", &[], &ps, &x, 256);
    let (weich, _) = go("crush", &[("cmode", 2.0)], &ps, &x, 256);
    // Soft has fewer jumps between samples (smaller maximum difference)
    let jump = |v: &[f32]| v.windows(2).fold(0.0f32, |m, w| m.max((w[1] - w[0]).abs()));
    assert!(jump(&weich) < jump(&hart), "Weich {} gegen Hart {}", jump(&weich), jump(&hart));
    // µ-law: quiet signals are resolved more finely → smaller error with a quiet sine
    let quiet = sine(300.0, 0.02, n);
    let err = |kv: &[(&str, f64)]| { let (l, _) = go("crush", kv, &params(0.55, 0.0, 1.0), &quiet, 256); rms(&l.iter().zip(&quiet).map(|(a, b)| a - b).collect::<Vec<_>>()) };
    assert!(err(&[("cmode", 3.0)]) < err(&[]), "µ-Law {} gegen linear {}", err(&[("cmode", 3.0)]), err(&[]));
}

#[test]
fn reichweite_der_schluessel_im_katalog() {
    use pt_core::catalog::EX_INT_KEYS;
    for (key, hi) in [("fkind", 5), ("dkind", 4), ("cmode", 3), ("ival", 4), ("fwave", 1), ("mode", 6), ("room", 7), ("voice", 4), ("type", 4), ("stages", 12), ("voices", 6), ("shape", 8), ("gr_win", 9)] {
        let k = EX_INT_KEYS.iter().find(|k| k.0 == key).unwrap_or_else(|| panic!("{key} fehlt"));
        assert_eq!(k.2, hi, "{key}");
    }
    let mut m = std::collections::BTreeMap::new();
    for (k, v) in [("fkind", 3), ("dkind", 4), ("cmode", 2), ("room", 6), ("stages", 12)] { m.insert(k.to_string(), serde_json::json!(v)); }
    m.insert("room".into(), serde_json::json!("tunnel"));
    let c = pt_core::catalog::clean_ex(&m);
    assert_eq!(c.len(), m.len(), "{:?}", c.keys().collect::<Vec<_>>());
}

/// Runtime of the new modes relative to the most expensive old mode (only meaningful in release):
/// `cargo test --release -p pt-audio fx::variants_tests::bench -- --ignored --nocapture`
#[test]
#[ignore]
fn bench_neue_modi() {
    let n = SR as usize * 4;
    let x = noise(n, 0.3, 5);
    let time = |ty: &str, kv: &[(&str, f64)], ps: &Params| { let mut best = f32::MAX; for _ in 0..3 { let mut fx = mk(ty); let p = pk(ty, kv); let t0 = std::time::Instant::now(); let _ = run(fx.as_mut(), &p, ps, &x, &x, 512); best = best.min(t0.elapsed().as_secs_f32()); } best / 4.0 * 100.0 };
    for (ty, key, vals, (a, b, c)) in cases() {
        let ps = params(a, b, c);
        let base = time(ty, &[], &ps);
        let mut line = format!("{ty:<11} {key:<7} alt {base:>5.2} %");
        for v in vals { line += &format!("  {v}: {:>5.2} %", time(ty, &[(key, v)], &ps)); }
        eprintln!("{line}");
    }
}

#[test]
fn dist_pegel_der_kennlinien_liegen_nah_beieinander() {
    // Chebyshev used to drop by up to 15 dB with the harmonic amount (peak normalization); now compensated: all curves at a ≥ 0.2 within 8 dB of the soft level
    let x = sine(440.0, 0.4, SR as usize);
    for a in [0.2f32, 0.6, 1.0] {
        let lv = |kv: &[(&str, f64)], c: f32| { let (l, _) = go("dist", kv, &params(a, 0.8, c), &x, 256); db(rms(seg(&l, 0.3, 1.0))) };
        let soft = lv(&[], 0.1);
        for (label, v) in [("Hart", lv(&[], 0.3)), ("Fold", lv(&[], 0.6)), ("Cheb", lv(&[], 0.9)), ("Röhre", lv(&[("dkind", 1.0)], 0.1)), ("Gleichr.", lv(&[("dkind", 2.0)], 0.1)),
            ("Band", lv(&[("dkind", 3.0)], 0.1)), ("Dreieck", lv(&[("dkind", 4.0)], 0.1))] {
            assert!((v - soft).abs() < 8.0, "a={a}: {label} {v:.1} dB gegen Weich {soft:.1} dB");
        }
    }
}

/// Level measurements per curve/mode (output for the fragment; no pass/fail): `cargo test -p pt-audio fx::variants_tests::messung -- --ignored --nocapture`
#[test]
#[ignore]
fn messung_pegel() {
    let n = SR as usize;
    let s = sine(440.0, 0.4, n);
    let nz = noise(n, 0.3, 3);
    for (label, kv, c) in [("dist Weich", vec![], 0.1f32), ("dist Hart", vec![], 0.3), ("dist Fold", vec![], 0.6), ("dist Cheb", vec![], 0.9),
        ("dist Röhre", vec![("dkind", 1.0)], 0.1), ("dist Gleichr.", vec![("dkind", 2.0)], 0.1), ("dist Band", vec![("dkind", 3.0)], 0.1), ("dist Dreieck", vec![("dkind", 4.0)], 0.1)] {
        for a in [0.2f32, 0.6, 1.0] {
            let (l, _) = go("dist", &kv, &params(a, 0.8, c), &s, 256);
            eprintln!("{label:<14} a={a:.1}: rms {:+.1} dB  peak {:.2}", db(rms(seg(&l, 0.3, 1.0))), peak(&l));
        }
    }
    for (label, kv) in [("filter SVF-TP", vec![]), ("filter Kerbe", vec![("fkind", 1.0)]), ("filter Spitze", vec![("fkind", 2.0)]), ("filter Kamm+", vec![("fkind", 3.0)]), ("filter Kamm−", vec![("fkind", 4.0)]), ("filter TP24", vec![("fkind", 5.0)])] {
        let (l, _) = go("filter", &kv, &params(0.6, 0.3, 0.1), &nz, 256);
        eprintln!("{label:<14} Rauschen: {:+.1} dB", db(rms(seg(&l, 0.3, 1.0)) / rms(seg(&nz, 0.3, 1.0))));
    }
    for m in 0..7 { let (l, _) = go("delay", &[("mode", m as f64)], &params(0.3, 0.6, 0.5), &nz, 256); eprintln!("delay mode {m}: {:+.1} dB", db(rms(seg(&l, 0.3, 1.0)) / rms(seg(&nz, 0.3, 1.0)))); }
    for m in 0..8 { let mut x = vec![0.0f32; 2 * n]; x[10] = 0.5; let (l, _) = go("reverb", &[("room", m as f64)], &params(0.6, 0.4, 0.0), &x, 256); eprintln!("reverb room {m}: Energie 0,05–1 s {:+.1} dB, Rest 1–2 s {:+.1} dB", db(rms(seg(&l, 0.05, 1.0))), db(rms(seg(&l, 1.0, 2.0)))); }
    for m in 0..7 { let (l, _) = go("reso", &[("mode", m as f64)], &params(0.3, 0.5, 0.7), &nz, 256); eprintln!("reso mode {m}: {:+.1} dB", db(rms(seg(&l, 0.3, 1.0)) / rms(seg(&nz, 0.3, 1.0)))); }
    for m in 0..5 { let (l, _) = go("formant", &[("voice", m as f64)], &params(0.3, 0.5, 0.9), &nz, 256); eprintln!("formant voice {m}: {:+.1} dB", db(rms(seg(&l, 0.3, 1.0)) / rms(seg(&nz, 0.3, 1.0)))); }
    for m in 0..5 { let (l, _) = go("autofilter", &[("type", m as f64)], &params(0.5, 0.6, 0.4), &nz, 256); eprintln!("autofilter type {m}: {:+.1} dB", db(rms(seg(&l, 0.3, 1.0)) / rms(seg(&nz, 0.3, 1.0)))); }
    for m in 0..4 { let (l, _) = go("crush", &[("cmode", m as f64)], &params(0.7, 0.3, 1.0), &s, 256); eprintln!("crush cmode {m}: {:+.1} dB", db(rms(seg(&l, 0.3, 1.0)) / rms(seg(&s, 0.3, 1.0)))); }
    // Distortion aliasing: 5.3 kHz sine, hard/soft, share at 5.3·k mod fs/2 alias frequencies
    let hi = sine(5300.0, 0.5, n);
    for (label, kv, c) in [("Weich", vec![], 0.1f32), ("Hart", vec![], 0.3), ("Fold", vec![], 0.6), ("Cheb", vec![], 0.9), ("Röhre", vec![("dkind", 1.0)], 0.1), ("Dreieck", vec![("dkind", 4.0)], 0.1)] {
        let (l, _) = go("dist", &kv, &params(0.9, 1.0, c), &hi, 256);
        let w = seg(&l, 0.3, 0.9);
        let harm: f32 = (1..=4).map(|k| mag_at(w, 5300.0 * k as f32).powi(2)).sum();
        // Alias of the 5th harmonic (26.5 kHz → 48000−26500 = 21.5 kHz) and 6th (31.8 → 16.2 kHz)
        let alias = mag_at(w, 21500.0).powi(2) + mag_at(w, 16200.0).powi(2);
        eprintln!("dist {label:<8} Alias gegen Nutz: {:+.1} dB", db((alias / harm.max(1e-12)).sqrt()));
    }
}

#[test]
#[ignore]
fn messung_rt60() {
    for (i, (size, dd, pre, bw)) in reverb::ROOMS.iter().enumerate() {
        let mut d = reverb::Dattorro::new(SR);
        let decay = (util_fx::lerp(0.25, 0.9, 0.35) + dd).clamp(0.1, 0.95);
        d.set(*size, decay, 8000.0, *pre, *bw, 0.5, true);
        eprintln!("Raum {i} {:<13} RT60 ≈ {:.2} s", reverb::ROOM_NAMES[i], d.rt60());
    }
}
