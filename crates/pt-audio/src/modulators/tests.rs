//! Modulator tests (`cargo test -p pt-audio modulators::`)
use super::*;
use crate::api::{Ctx, Modulator, Params};
use pt_core::Puck;

const SR: f32 = 48000.0;
const STEP: usize = 6144; // 0.128 s per 16th
fn ctx(gs: i64) -> Ctx { Ctx { sr: SR, bpm: 117.1875, step_secs: 0.128, key: 0, scale: "minor".into(), prog_shift: 0, bar: gs / 16, step_global: gs, playing: true, rng: 1 } }
fn pr(a: f32, b: f32, c: f32) -> Params { Params { a, b, c, level: 0.8 } }
fn puck(ty: &str) -> Puck { Puck::new(7, ty, 0.0, 0.0) }
fn ex(p: &mut Puck, k: &str, v: serde_json::Value) { p.ex.insert(k.to_string(), v); }
/// Run a modulator over `total` samples in blocks of `block`; value per block with step derived from the time
fn run(m: &mut dyn Modulator, pk: &Puck, p: &Params, total: usize, block: usize) -> Vec<f32> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < total { let c = ctx((i / STEP) as i64); out.push(m.next(&c, pk, p, block)); i += block; }
    out
}
fn mk(ty: &str) -> Box<dyn Modulator> { create(ty, SR).unwrap() }

#[test]
fn fabrik() {
    for t in TYPES { assert!(create(t, SR).is_some(), "{t}"); }
    assert!(create("filter", SR).is_none());
    for (k, v) in pt_core::catalog::all() { if v.kind == "mod" { assert!(TYPES.contains(&k.as_str()), "Katalog-Modulator {k} fehlt"); } }
}

#[test]
fn lfo_formen_und_rate() {
    let a5 = (100.0f32).ln() / (300.0f32).ln(); // 5 Hz
    let pk = puck("lfo");
    let v = run(mk("lfo").as_mut(), &pk, &pr(a5, 1.0, 0.0), SR as usize * 2, 64);
    assert!(v.iter().all(|x| x.abs() <= 1.0001));
    let zc = v.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count();
    assert!((9..=11).contains(&zc), "{zc} Zyklen in 2 s bei 5 Hz");
    // depth scales
    let v = run(mk("lfo").as_mut(), &pk, &pr(a5, 0.3, 0.0), SR as usize, 64);
    let mx = v.iter().fold(0.0f32, |m, x| m.max(x.abs()));
    assert!((mx - 0.3).abs() < 0.01);
    // shapes
    for shape in 0..5 {
        let mut p = puck("lfo"); ex(&mut p, "shape", serde_json::json!(shape));
        let v = run(mk("lfo").as_mut(), &p, &pr(0.7, 1.0, 0.0), SR as usize * 2, 64);
        let (mn, mx) = v.iter().fold((9.0f32, -9.0f32), |m, x| (m.0.min(*x), m.1.max(*x)));
        assert!(mn < -0.5 && mx > 0.5 && mn >= -1.0001 && mx <= 1.0001, "Form {shape}: {mn} {mx}");
    }
    // square only ±1, saw rises, S&H piecewise constant
    let mut p = puck("lfo"); ex(&mut p, "shape", serde_json::json!(3));
    assert!(run(mk("lfo").as_mut(), &p, &pr(0.5, 1.0, 0.0), 48000, 64).iter().all(|x| x.abs() == 1.0));
    let mut p = puck("lfo"); ex(&mut p, "shape", serde_json::json!(4));
    let v = run(mk("lfo").as_mut(), &p, &pr(0.6, 1.0, 0.0), SR as usize * 4, 64);
    let changes = v.windows(2).filter(|w| w[0] != w[1]).count();
    let hz = exp_map_(0.6);
    assert!((changes as f32) < hz * 4.0 + 3.0 && changes >= 1, "S&H wechselt {changes}× bei {hz} Hz");
    let v2 = run(mk("lfo").as_mut(), &p, &pr(0.6, 1.0, 0.0), SR as usize * 4, 64);
    assert_eq!(v, v2, "S&H nicht deterministisch");
    // unipolar
    let mut p = puck("lfo"); ex(&mut p, "uni", serde_json::json!(1));
    let mut m = mk("lfo");
    let v = run(m.as_mut(), &p, &pr(0.7, 0.8, 0.0), SR as usize, 64);
    assert!(m.unipolar() && v.iter().all(|x| *x >= -1e-6 && *x <= 0.8001));
}
fn exp_map_(a: f32) -> f32 { 0.05 * (15.0f32 / 0.05).powf(a) }

#[test]
fn lfo_synchron_und_blockunabhaengig() {
    let mut p = puck("lfo"); ex(&mut p, "sync", serde_json::json!(1));
    // a = 0.25 → zone 2 = 1 bar = 16 steps; sine: maximum at step 4, minimum at 12, zero at 0 and 8
    let mut m = mk("lfo");
    let at = |m: &mut dyn Modulator, gs: i64| m.next(&ctx(gs), &p, &pr(0.25, 1.0, 0.0), 64);
    assert!(at(m.as_mut(), 0).abs() < 1e-5);
    let mut m = mk("lfo");
    assert!((at(m.as_mut(), 4) - 1.0).abs() < 1e-5);
    let mut m = mk("lfo");
    assert!((at(m.as_mut(), 12) + 1.0).abs() < 1e-5);
    let mut m = mk("lfo");
    assert!((at(m.as_mut(), 16 + 8)).abs() < 1e-5);
    // transport jump: phase follows the step
    let mut m = mk("lfo");
    for gs in 0..40 { at(m.as_mut(), gs); }
    assert!((at(m.as_mut(), 4) - 1.0).abs() < 1e-5);
    // free-running: values at the same positions regardless of block size
    let pk = puck("lfo");
    let a = run(mk("lfo").as_mut(), &pk, &pr(0.8, 0.9, 0.0), SR as usize, 64);
    let b = run(mk("lfo").as_mut(), &pk, &pr(0.8, 0.9, 0.0), SR as usize, 512);
    for (k, v) in b.iter().enumerate() { assert!((a[k * 8] - v).abs() < 1e-4, "bei {k}"); }
}

#[test]
fn env_adsr() {
    let pk = puck("env");
    let fall = 0.05f32 * 0.0 + 0.02 * (2.0f32 / 0.02).powf(0.5); // a = 0.5 → ≈ 0.2 s
    let p = pr(0.5, 1.0, 0.0);
    let mut m = mk("env");
    assert_eq!(m.next(&ctx(0), &pk, &p, 64), 0.0); // without gate: silent
    m.gate(true);
    let mut vals = vec![];
    for _ in 0..(SR as usize / 64) { vals.push(m.next(&ctx(0), &pk, &p, 64)); }
    let at = |t: f32| vals[(t * SR / 64.0) as usize];
    assert!(at(0.01) > 0.8, "Anstieg {}", at(0.01));
    // time constant fall/4: at t = fall/4 + attack ≈ e⁻¹
    let t1 = fall / 4.0 + 0.002;
    assert!((at(t1) - (-1.0f32).exp()).abs() < 0.12, "Abfall {} bei {t1}", at(t1));
    assert!(at(fall * 1.5) < 0.05);
    assert!(vals.iter().all(|v| *v >= 0.0 && *v <= 1.0001));
    // negative depth
    let mut m = mk("env"); m.gate(true);
    let v = m.next(&ctx(0), &pk, &pr(0.5, 0.0, 0.0), 64); let v2 = m.next(&ctx(0), &pk, &pr(0.5, 0.0, 0.0), 64);
    assert!(v2 < 0.0 && !m.unipolar() && v <= 0.0);
    // sustain and release
    let mut ps = puck("env"); ex(&mut ps, "sus", serde_json::json!(0.5)); ex(&mut ps, "rel", serde_json::json!(0.1));
    let mut m = mk("env"); m.gate(true);
    let mut last = 0.0;
    for _ in 0..(SR as usize / 64 * 2) { last = m.next(&ctx(0), &ps, &p, 64); }
    assert!((last - 0.5).abs() < 0.03, "Sustain {last}");
    m.gate(false);
    let mut v = 0.0;
    for _ in 0..(SR as usize / 64) { v = m.next(&ctx(0), &ps, &p, 64); }
    assert!(v < 0.01, "Release {v}");
    // retrigger from the running level: no jump to 0
    let mut m = mk("env"); m.gate(true);
    for _ in 0..40 { m.next(&ctx(0), &pk, &p, 64); }
    let before = m.next(&ctx(0), &pk, &p, 64);
    m.gate(true);
    let after = m.next(&ctx(0), &pk, &p, 64);
    assert!((after - before).abs() < 0.3 && after > 0.0, "{before} → {after}");
    // attack c: slow attack takes longer
    let mut m = mk("env"); m.gate(true);
    let v: Vec<f32> = (0..20).map(|_| m.next(&ctx(0), &pk, &pr(0.8, 1.0, 1.0), 64)).collect();
    assert!(v[2] < 0.1 && v.windows(2).take(15).all(|w| w[1] >= w[0] - 1e-6));
}

#[test]
fn random_stufen_und_glaettung() {
    let a4 = 0.34; // zone 2 = 4 steps
    let pk = puck("random");
    let mut m = mk("random");
    let mut vals = vec![];
    for gs in 0..64i64 { vals.push(m.next(&ctx(gs), &pk, &pr(a4, 1.0, 0.0), 64)); }
    for g in 0..16 { assert!(vals[g * 4..g * 4 + 4].iter().all(|v| *v == vals[g * 4]), "Gruppe {g} nicht konstant"); }
    let diff = (1..16).filter(|g| vals[g * 4] != vals[g * 4 - 4]).count();
    assert!(diff >= 12, "zu wenig Wechsel {diff}");
    assert!(vals.iter().all(|v| v.abs() <= 1.0));
    // mean ≈ 0 over many values
    let mut m = mk("random");
    let s: f32 = (0..256i64).map(|gs| m.next(&ctx(gs), &pk, &pr(0.0, 1.0, 0.0), 64)).sum::<f32>() / 256.0;
    assert!(s.abs() < 0.12, "Mittelwert {s}");
    // deterministic, repeats after 256 steps
    let mut m2 = mk("random");
    assert_eq!(m2.next(&ctx(8), &pk, &pr(0.0, 1.0, 0.0), 64), mk("random").next(&ctx(8 + 256), &pk, &pr(0.0, 1.0, 0.0), 64));
    // smoothness: continuous across fine blocks
    let v = run(mk("random").as_mut(), &pk, &pr(a4, 1.0, 1.0), STEP * 40, 64);
    let mx = v.windows(2).fold(0.0f32, |m, w| m.max((w[1] - w[0]).abs()));
    assert!(mx < 0.02, "Sprung trotz Glätte {mx}");
    // depth
    let v = run(mk("random").as_mut(), &pk, &pr(a4, 0.25, 0.0), STEP * 40, 512);
    assert!(v.iter().all(|x| x.abs() <= 0.2501));
}

#[test]
fn stepcv_werte_halten_gleiten_quantisieren() {
    let pk = puck("stepcv");
    let p = pr(1.0, 0.0, 0.0);
    let mut m = mk("stepcv");
    let want = [0.0, 3.0 / 7.0, -2.0 / 7.0, 5.0 / 7.0, 1.0 / 7.0, -4.0 / 7.0, 2.0 / 7.0, 6.0 / 7.0];
    for (s, w) in want.iter().enumerate() { assert!((m.next(&ctx(s as i64), &pk, &p, 64) - w).abs() < 1e-6, "Schritt {s}"); }
    // length: repeats after puck.len
    assert!((m.next(&ctx(16), &pk, &p, 64) - want[0]).abs() < 1e-6);
    // depth
    assert!((mk("stepcv").next(&ctx(1), &pk, &pr(0.5, 0.0, 0.0), 64) - 1.5 / 7.0).abs() < 1e-6);
    // unipolar
    let mut m = mk("stepcv");
    let v = m.next(&ctx(2), &pk, &pr(1.0, 0.0, 1.0), 64);
    assert!((v - (1.0 - 2.0 / 7.0) * 0.5).abs() < 1e-6 && m.unipolar());
    // disabled steps hold the last value
    let mut ph = puck("stepcv"); ph.steps = Some((0..16).map(|i| i == 1 || i == 5).collect());
    let mut m = mk("stepcv");
    assert!((m.next(&ctx(2), &ph, &p, 64) - 3.0 / 7.0).abs() < 1e-6);
    assert!((m.next(&ctx(4), &ph, &p, 64) - 3.0 / 7.0).abs() < 1e-6);
    assert!((m.next(&ctx(6), &ph, &p, 64) + 4.0 / 7.0).abs() < 1e-6);
    // own values and length
    let mut pn = puck("stepcv"); pn.len = 4; pn.notes = Some(vec![Some(7), None, Some(-7), Some(0)]);
    let mut m = mk("stepcv");
    assert!((m.next(&ctx(0), &pn, &p, 64) - 1.0).abs() < 1e-6);
    assert!((m.next(&ctx(2), &pn, &p, 64) + 1.0).abs() < 1e-6);
    assert!((m.next(&ctx(5), &pn, &p, 64) - 3.0 / 7.0).abs() < 1e-6, "None → Vorgabefolge");
    // quantizer: level 3 in minor = 5 semitones
    let mut pq = puck("stepcv"); ex(&mut pq, "quant", serde_json::json!("minor"));
    assert!((mk("stepcv").next(&ctx(1), &pq, &p, 64) - 5.0 / 12.0).abs() < 1e-6);
    // glide: old value at step start, then ramp
    let mut m = mk("stepcv");
    m.next(&ctx(0), &pk, &pr(1.0, 1.0, 0.0), 64);
    let a = m.next(&ctx(1), &pk, &pr(1.0, 1.0, 0.0), 3072); // start of step 1: value of step 0
    let b = m.next(&ctx(1), &pk, &pr(1.0, 1.0, 0.0), 64); // half step
    assert!(a.abs() < 1e-6 && (b - 1.5 / 7.0).abs() < 0.01, "{a} {b}");
}

#[test]
fn follow_folgt_dem_pegel() {
    let pk = puck("follow");
    let mut m = mk("follow");
    let p = pr(0.4, 1.0, 0.3);
    let mut v = 0.0;
    for _ in 0..50 { m.feed(0.5); v = m.next(&ctx(0), &pk, &p, 256); }
    assert!(v > 0.5 && v <= 1.0, "{v}");
    let hi = v;
    for _ in 0..4 { v = m.next(&ctx(0), &pk, &p, 256); }
    assert!(v < hi);
    for _ in 0..200 { v = m.next(&ctx(0), &pk, &p, 256); }
    assert!(v < 0.01, "fällt nicht ab: {v}");
    // negative depth (ducking)
    let mut m = mk("follow");
    for _ in 0..50 { m.feed(0.8); v = m.next(&ctx(0), &pk, &pr(0.4, 0.0, 0.3), 256); }
    assert!(v < -0.5 && !m.unipolar());
    // sensitivity
    let lvl = |c: f32| { let mut m = mk("follow"); let mut v = 0.0; for _ in 0..50 { m.feed(0.05); v = m.next(&ctx(0), &pk, &pr(0.4, 1.0, c), 256); } v };
    assert!(lvl(1.0) > lvl(0.0) * 3.0);
    // NaN at the input is ignored
    let mut m = mk("follow"); m.feed(f32::NAN); assert!(m.next(&ctx(0), &pk, &p, 256).is_finite());
}

#[test]
fn gate_teiler_wahrscheinlichkeit() {
    let pk = puck("gate");
    let mut m = mk("gate");
    // all steps
    assert!((0..64).all(|gs| m.allow_step(&pk, &pr(1.0, 0.0, 0.0), gs)));
    // every 4th (b = 0.6), offset 0
    let ok: Vec<i64> = (0..64).filter(|gs| m.allow_step(&pk, &pr(1.0, 0.6, 0.0), *gs)).collect();
    assert_eq!(ok, (0..64).step_by(4).collect::<Vec<_>>());
    // offset 1 (c = 0.34 → round(0.34·3) = 1)
    let ok: Vec<i64> = (0..16).filter(|gs| m.allow_step(&pk, &pr(1.0, 0.6, 0.34), *gs)).collect();
    assert_eq!(ok, vec![1, 5, 9, 13]);
    // probability 50 %
    let n = (0..4000).filter(|gs| m.allow_step(&pk, &pr(0.5, 0.0, 0.0), *gs)).count();
    assert!((1800..2200).contains(&n), "{n}");
    // deterministic
    let a: Vec<bool> = (0..200).map(|gs| mk("gate").allow_step(&pk, &pr(0.5, 0.0, 0.0), gs)).collect();
    let b: Vec<bool> = (0..200).map(|gs| mk("gate").allow_step(&pk, &pr(0.5, 0.0, 0.0), gs)).collect();
    assert_eq!(a, b);
    // probability 0 → never
    assert!(!(0..100).any(|gs| m.allow_step(&pk, &pr(0.0, 0.0, 0.0), gs)));
    // other modulators always allow
    assert!(mk("lfo").allow_step(&pk, &pr(0.0, 0.0, 0.0), 3));
    // next mirrors the state
    assert_eq!(m.next(&ctx(4), &pk, &pr(1.0, 0.6, 0.0), 64), 1.0);
    assert_eq!(m.next(&ctx(5), &pk, &pr(1.0, 0.6, 0.0), 64), 0.0);
}

#[test]
fn touch_glaettet_externen_wert() {
    let pk = puck("touch");
    let mut m = mk("touch");
    assert_eq!(m.next(&ctx(0), &pk, &pr(1.0, 0.3, 0.0), 256), 0.0);
    m.set_value_src(0, 1.0);
    let mut v = 0.0;
    let first = m.next(&ctx(0), &pk, &pr(1.0, 0.3, 0.0), 256);
    assert!(first > 0.0 && first < 1.0, "keine Glättung: {first}");
    for _ in 0..200 { v = m.next(&ctx(0), &pk, &pr(1.0, 0.3, 0.0), 256); }
    assert!((v - 1.0).abs() < 0.01, "{v}");
    // slide source is separate
    let s = m.next(&ctx(0), &pk, &pr(1.0, 0.3, 1.0), 256);
    assert!(s < v);
    m.set_value_src(1, 0.5);
    let mut s = 0.0; for _ in 0..200 { s = m.next(&ctx(0), &pk, &pr(1.0, 0.3, 1.0), 256); }
    assert!((s - 0.5).abs() < 0.01, "{s}");
    // set_value applies to the selected source
    m.set_value(0.25);
    for _ in 0..200 { s = m.next(&ctx(0), &pk, &pr(1.0, 0.3, 1.0), 256); }
    assert!((s - 0.25).abs() < 0.01);
    // bipolar depth (center = no effect, below = negative)
    assert!(m.next(&ctx(0), &pk, &pr(0.5, 0.3, 1.0), 256).abs() < 1e-3);
    assert!(m.next(&ctx(0), &pk, &pr(0.0, 0.3, 1.0), 256) < -0.1);
    // invalid values
    m.set_value(f32::NAN); m.set_value_src(0, f32::INFINITY);
    assert!(m.next(&ctx(0), &pk, &pr(1.0, 0.3, 0.0), 256).is_finite());
}

#[test]
fn extremwerte_ohne_nan() {
    let ex_ps = [pr(0.0, 0.0, 0.0), pr(1.0, 1.0, 1.0), pr(f32::NAN, f32::INFINITY, -f32::INFINITY), pr(1e9, -1e9, 7.0)];
    let ctxs = [ctx(0), ctx(i64::MAX / 4), ctx(i64::MIN / 4), Ctx { step_secs: 0.0, ..ctx(5) }, Ctx { step_secs: f32::NAN, ..ctx(5) }, Ctx { sr: 0.0, ..ctx(5) }];
    for t in TYPES {
        for p in &ex_ps {
            for c in &ctxs {
                let mut m = mk(t);
                let mut pk = puck(t);
                pk.len = 64;
                for n in [0usize, 1, 64, 100_000, 10_000_000] {
                    m.gate(true); m.feed(1e30); m.set_value_src(0, 1e30);
                    let v = m.next(c, &pk, p, n);
                    assert!(v.is_finite() && v.abs() <= 1.5, "{t}: {v} bei n={n}");
                    m.gate(false);
                }
                let v = m.next(&ctx(3), &pk, &pr(0.5, 0.5, 0.5), 64);
                assert!(v.is_finite(), "{t} Erholung");
            }
        }
    }
}

#[test]
fn reset_setzt_zurueck() {
    let pk = puck("env");
    let mut m = mk("env"); m.gate(true); m.next(&ctx(0), &pk, &pr(0.5, 1.0, 0.0), 6400);
    m.reset();
    assert_eq!(m.next(&ctx(0), &pk, &pr(0.5, 1.0, 0.0), 64), 0.0);
}

#[test]
fn touch_feed_der_engine() {
    // The engine feeds in the value of the selected source per block via feed()
    let pk = puck("touch");
    let mut m = mk("touch");
    let mut v = 0.0;
    for _ in 0..200 { m.feed(0.6); v = m.next(&ctx(0), &pk, &pr(1.0, 0.2, 1.0), 256); }
    assert!((v - 0.6).abs() < 0.01, "{v}");
    // without a further feed the value does not linger: the next block pulls toward the stored value (0)
    for _ in 0..200 { v = m.next(&ctx(0), &pk, &pr(1.0, 0.2, 1.0), 256); }
    assert!(v < 0.01);
}

#[test]
fn lfo_neue_formen() {
    // smooth random, staircase, exponential, skewed triangle: range ±1, continuous or stepped as described, deterministic
    for shape in 5..=8 {
        let mut p = puck("lfo"); ex(&mut p, "shape", serde_json::json!(shape));
        let v = run(mk("lfo").as_mut(), &p, &pr(0.7, 1.0, 0.0), SR as usize * 4, 64);
        let (mn, mx) = v.iter().fold((9.0f32, -9.0f32), |m, x| (m.0.min(*x), m.1.max(*x)));
        assert!(mn >= -1.0001 && mx <= 1.0001 && mx - mn > 0.8, "Form {shape}: {mn} {mx}");
        let v2 = run(mk("lfo").as_mut(), &p, &pr(0.7, 1.0, 0.0), SR as usize * 4, 64);
        assert_eq!(v, v2, "Form {shape} nicht deterministisch");
    }
    // smooth random: no jumps (continuous), unlike S&H
    let mut p = puck("lfo"); ex(&mut p, "shape", serde_json::json!(5));
    let v = run(mk("lfo").as_mut(), &p, &pr(0.7, 1.0, 0.0), SR as usize * 4, 16);
    let maxstep = v.windows(2).fold(0.0f32, |m, w| m.max((w[1] - w[0]).abs()));
    assert!(maxstep < 0.08, "Zufall weich springt: {maxstep}");
    // staircase: exactly four levels
    let mut p = puck("lfo"); ex(&mut p, "shape", serde_json::json!(6));
    let v = run(mk("lfo").as_mut(), &p, &pr(0.7, 1.0, 0.0), SR as usize * 2, 64);
    let mut lv: Vec<i32> = v.iter().map(|x| (x * 1000.0).round() as i32).collect(); lv.sort(); lv.dedup();
    assert_eq!(lv.len(), 4, "Treppe: {lv:?}");
    // exponential: falls quickly from +1 toward −1 within a cycle (continuous except for the jump at the cycle end)
    let mut p = puck("lfo"); ex(&mut p, "shape", serde_json::json!(7));
    let v = run(mk("lfo").as_mut(), &p, &pr(0.5, 1.0, 0.0), SR as usize * 2, 16);
    let ups = v.windows(2).filter(|w| w[1] - w[0] > 0.5).count();
    assert!(ups >= 1 && v.windows(2).filter(|w| w[1] > w[0] + 1e-4).count() == ups, "Exponential steigt außerhalb des Rücksprungs");
    // skewed triangle: rise much shorter than decay
    let mut p = puck("lfo"); ex(&mut p, "shape", serde_json::json!(8));
    let v = run(mk("lfo").as_mut(), &p, &pr(0.5, 1.0, 0.0), SR as usize * 4, 16);
    let (up, down) = (v.windows(2).filter(|w| w[1] > w[0]).count(), v.windows(2).filter(|w| w[1] < w[0]).count());
    assert!(down as f32 > up as f32 * 3.0, "schief: {up} auf, {down} ab");
}
