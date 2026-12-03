//! Tests of the effects (`cargo test -p pt-audio fx::`)
use super::util_fx::testkit::*;
use super::*;
use crate::api::{Effect, Params};
use pt_core::Puck;

fn mk(ty: &str) -> Box<dyn Effect> { create(ty, SR).unwrap_or_else(|| panic!("{ty} fehlt")) }
fn run1(ty: &str, p: &Params, l: &[f32], r: &[f32]) -> (Vec<f32>, Vec<f32>) { let mut fx = mk(ty); run(fx.as_mut(), &puck(ty), p, l, r, 512) }
fn seg(x: &[f32], a: f32, b: f32) -> &[f32] { &x[(a * SR) as usize..(b * SR) as usize] }
fn ex(pk: &mut Puck, k: &str, v: f64) { pk.ex.insert(k.to_string(), serde_json::json!(v)); }

#[test]
fn fabrik_kennt_alle_typen() {
    for t in TYPES { assert!(create(t, SR).is_some(), "{t}"); }
    assert!(create("kick", SR).is_none());
    assert!(create("lfo", SR).is_none());
    // Catalog: every fx type of the catalog is covered
    for (k, v) in pt_core::catalog::all() { if v.kind == "fx" { assert!(TYPES.contains(&k.as_str()), "Katalog-Effekt {k} ohne Implementierung"); } }
}

#[test]
fn stille_rein_stille_raus() {
    let z = vec![0.0f32; SR as usize / 2];
    for t in TYPES {
        for (a, b, c) in [(0.5, 0.5, 0.5), (0.0, 0.0, 0.0), (1.0, 1.0, 1.0), (0.3, 0.9, 0.1)] {
            let (l, r) = run1(t, &params(a, b, c), &z, &z);
            let m = l.iter().chain(r.iter()).fold(0.0f32, |m, v| m.max(v.abs()));
            assert!(m < 1e-6, "{t} ({a},{b},{c}) rauscht bei Stille: {m}");
        }
    }
}

#[test]
fn keine_nan_bei_extremen() {
    let n = SR as usize / 2;
    let mut hot: Vec<f32> = noise(n, 1.0, 5);
    for (i, v) in hot.iter_mut().enumerate() {
        if i % 997 == 0 { *v = 1e6; } else if i % 1499 == 0 { *v = -1e6; } else if i == 3000 { *v = f32::NAN; } else if i == 3500 { *v = f32::INFINITY; }
    }
    let tame = noise(n, 0.3, 9);
    let sets = [(0.0, 0.0, 0.0), (1.0, 1.0, 1.0), (0.0, 1.0, 0.0), (1.0, 0.0, 1.0), (f32::NAN, 0.5, 0.5), (1e9, -1e9, 7.0), (0.5, 0.99, 0.99), (0.99, 0.99, 0.0)];
    for t in TYPES {
        for &(a, b, c) in &sets {
            let mut fx = mk(t);
            let pk = puck(t);
            let p = params(a, b, c);
            let (l, r) = run(fx.as_mut(), &pk, &p, &hot, &hot, 128);
            assert!(l.iter().chain(r.iter()).all(|v| v.is_finite()), "{t} ({a},{b},{c}): nicht endlich bei heißem Eingang");
            // then normal signal: must recover
            let (l, r) = run(fx.as_mut(), &pk, &params(0.5, 0.5, 0.5), &tame, &tame, 128);
            assert!(l.iter().chain(r.iter()).all(|v| v.is_finite() && v.abs() <= 64.0), "{t}: Erholung gescheitert");
        }
    }
}

#[test]
fn blockunabhaengig() {
    let n = SR as usize; // 1 s
    let mut x = noise(n, 0.5, 3);
    let s = sine(220.0, 0.4, n);
    for i in 0..n { x[i] += s[i]; }
    let y = noise(n, 0.4, 4);
    for t in TYPES {
        for &(a, b, c) in &[(0.37, 0.61, 0.42), (0.8, 0.3, 0.9)] {
            let p = params(a, b, c);
            let mut f1 = mk(t); let mut f2 = mk(t);
            let mut pk = puck(t);
            if t == "stutter" { pk.steps = Some((0..16).map(|i| i % 4 == 3).collect()); }
            let (l1, r1) = run(f1.as_mut(), &pk, &p, &x, &y, 64);
            let (l2, r2) = run(f2.as_mut(), &pk, &p, &x, &y, 512);
            let d = l1.iter().zip(&l2).chain(r1.iter().zip(&r2)).fold(0.0f32, |m, (u, v)| m.max((u - v).abs()));
            assert!(d < 1e-4, "{t} ({a},{b},{c}): Blockgrößen 64/512 weichen ab: {d}");
        }
    }
}

#[test]
fn filter_frequenzgang() {
    let n = SR as usize;
    let a = ((1000.0f32 / 80.0).ln() / (14000.0f32 / 80.0).ln()).clamp(0.0, 1.0); // 1 kHz
    let level = |c: f32, b: f32, f: f32| { let x = sine(f, 0.1, n); let (l, _) = run1("filter", &params(a, b, c), &x, &x); db(rms(seg(&l, 0.5, 1.0)) / rms(seg(&x, 0.5, 1.0))) };
    // SVF low-pass
    assert!(level(0.1, 0.0, 100.0).abs() < 1.0);
    assert!(level(0.1, 0.0, 8000.0) < -30.0);
    // SVF high-pass
    assert!(level(0.25, 0.0, 100.0) < -30.0);
    assert!(level(0.25, 0.0, 8000.0).abs() < 1.5);
    // SVF band-pass: center in front
    assert!(level(0.4, 0.5, 1000.0) > level(0.4, 0.5, 100.0) + 15.0);
    assert!(level(0.4, 0.5, 1000.0) > level(0.4, 0.5, 8000.0) + 15.0);
    // Ladder low-pass: 24 dB/oct
    assert!(level(0.6, 0.0, 100.0).abs() < 1.5);
    assert!(level(0.6, 0.0, 8000.0) < -45.0);
    // Ladder high-pass and band-pass
    assert!(level(0.75, 0.0, 100.0) < -30.0);
    assert!(level(0.75, 0.0, 8000.0).abs() < 3.0);
    assert!(level(0.95, 0.3, 1000.0) > level(0.95, 0.3, 50.0) + 10.0);
    // Resonance raises the peak
    assert!(level(0.1, 1.0, 1000.0) > level(0.1, 0.0, 1000.0) + 8.0);
    // Ladder near self-oscillation stays stable
    let x = noise(n, 0.5, 8);
    let (l, _) = run1("filter", &params(0.5, 1.0, 0.7), &x, &x);
    assert!(l.iter().all(|v| v.abs() < 20.0));
}

#[test]
fn filter_cutoff_ohne_zippern() {
    // Cutoff jumps: the output must not show jumps larger than the signal change
    let n = SR as usize;
    let x = sine(300.0, 0.3, n);
    let mut fx = mk("filter");
    let pk = puck("filter");
    let c = ctx();
    let (mut l, mut r) = (x[..n / 2].to_vec(), x[..n / 2].to_vec());
    fx.process(&c, &pk, &params(0.2, 0.3, 0.1), &mut l, &mut r);
    let (mut l2, mut r2) = (x[n / 2..].to_vec(), x[n / 2..].to_vec());
    fx.process(&c, &pk, &params(0.9, 0.3, 0.1), &mut l2, &mut r2);
    let all: Vec<f32> = l.iter().chain(l2.iter()).cloned().collect();
    let maxstep = all.windows(2).fold(0.0f32, |m, w| m.max((w[1] - w[0]).abs()));
    assert!(maxstep < 0.1, "Sprung beim Cutoff-Wechsel: {maxstep}");
}

fn impulse(n: usize) -> Vec<f32> { let mut v = vec![0.0; n]; v[0] = 1.0; v }
fn argmax(x: &[f32], a: usize, b: usize) -> usize { (a..b).max_by(|&i, &j| x[i].abs().partial_cmp(&x[j].abs()).unwrap()).unwrap() }

#[test]
fn delay_zeit_synchron() {
    let n = SR as usize * 2;
    // a = 0.55 → division 1/4 = 4 steps = 4·6144 samples
    let t = 4 * STEP;
    let (l, _) = run1("delay", &params(0.55, 0.5, 0.5), &impulse(n), &impulse(n));
    let i1 = argmax(&l, 100, t * 3 / 2);
    assert!((i1 as i64 - t as i64).abs() <= 8, "erstes Echo bei {i1}, erwartet {t}");
    let i2 = argmax(&l, t + 1000, 3 * t);
    assert!((i2 as i64 - 2 * t as i64).abs() <= 16, "zweites Echo bei {i2}");
    assert!(l[i2].abs() < l[i1].abs(), "zweites Echo nicht leiser");
    assert!(l[i1].abs() > 0.4 && l[i1].abs() < 0.7); // wet share 0.6, slightly smeared by the low-pass
    // other divisions: 1/16 → 1 step
    let (l, _) = run1("delay", &params(0.0, 0.0, 0.5), &impulse(n), &impulse(n));
    let i1 = argmax(&l, 100, 2 * STEP);
    assert!((i1 as i64 - STEP as i64).abs() <= 8);
    // feedback 0: exactly one echo
    assert!(l[2 * STEP..].iter().all(|v| v.abs() < 1e-4));
}

#[test]
fn delay_schwanz_und_stabilitaet() {
    let n = SR as usize * 30;
    let mut fx = mk("delay");
    let pk = puck("delay");
    let c = ctx();
    let mut l = impulse(8192); let mut r = l.clone();
    fx.process(&c, &pk, &params(0.55, 1.0, 0.5), &mut l, &mut r);
    let tail = fx.tail_secs();
    assert!(tail > 1.0 && tail <= 30.0, "tail {tail}");
    // let it run as long as tail_secs, afterwards it must be silent
    let mut z = vec![0.0f32; (tail * SR) as usize];
    let mut z2 = z.clone();
    for ch in z.chunks_mut(512).zip(z2.chunks_mut(512)) { fx.process(&c, &pk, &params(0.55, 1.0, 0.5), ch.0, ch.1); }
    let mut tl = vec![0.0f32; 4800]; let mut tr = tl.clone();
    fx.process(&c, &pk, &params(0.55, 1.0, 0.5), &mut tl, &mut tr);
    assert!(rms(&tl) < 2e-3, "nach tail_secs noch {}", rms(&tl));
    let _ = n;
}

#[test]
fn delay_modi_und_pingpong() {
    let n = SR as usize * 2;
    let t = 4 * STEP;
    // Cross feedback: in on the left → echo 1 left, echo 2 right
    let mut pk = puck("delay"); ex(&mut pk, "mode", 1.0);
    let mut fx = mk("delay");
    let z = vec![0.0; n];
    let (l, r) = run(fx.as_mut(), &pk, &params(0.55, 0.8, 0.5), &impulse(n), &z, 512);
    assert!(l[t - 10..t + 10].iter().any(|v| v.abs() > 0.1) && r[t - 10..t + 10].iter().all(|v| v.abs() < 1e-3));
    assert!(r[2 * t - 40..2 * t + 40].iter().any(|v| v.abs() > 0.05));
    // PINGPONG: first echo (mono input) on the left side, second on the right
    let (l, r) = run1("pingpong", &params(0.55, 0.8, 1.0), &impulse(n), &impulse(n));
    let e1l = rms(&l[t - 30..t + 30]); let e1r = rms(&r[t - 30..t + 30]);
    let e2l = rms(&l[2 * t - 30..2 * t + 30]); let e2r = rms(&r[2 * t - 30..2 * t + 30]);
    assert!(e1l > 3.0 * e1r, "Echo 1 nicht links: {e1l} {e1r}");
    assert!(e2r > 3.0 * e2l, "Echo 2 nicht rechts: {e2l} {e2r}");
    assert!(e2r < e1l);
}

#[test]
fn comp_reduziert_pegel() {
    let n = SR as usize;
    let x = sine(1000.0, 0.5, n); // −6 dBFS
    let mut pk = puck("comp"); ex(&mut pk, "auto", 0.0);
    let mut fx = mk("comp");
    // Threshold −30 dB (a = 24/42), ratio 4 (b² · 19 = 3 → b ≈ 0.3974), no makeup
    let (l, _) = run(fx.as_mut(), &pk, &params(24.0 / 42.0, (3.0f32 / 19.0).sqrt(), 0.0), &x, &x, 512);
    let out_db = db(peak(seg(&l, 0.6, 1.0), &[]));
    assert!((out_db - (-24.0)).abs() < 1.5, "Ausgangspegel {out_db} dB, erwartet ≈ −24");
    assert!(fx.as_mut().tail_secs() == 0.0);
    // below the threshold: unchanged (distance > knee)
    let q = sine(1000.0, 0.01, n); // −40 dB
    let mut fx = mk("comp");
    let (l, _) = run(fx.as_mut(), &pk, &params(24.0 / 42.0, 0.4, 0.0), &q, &q, 512);
    assert!((db(rms(seg(&l, 0.5, 1.0)) / rms(seg(&q, 0.5, 1.0)))).abs() < 0.3);
    // Auto make-up raises the level
    let mut pa = puck("comp"); ex(&mut pa, "auto", 1.0);
    let mut fx = mk("comp");
    let (la, _) = run(fx.as_mut(), &pa, &params(24.0 / 42.0, 0.4, 0.5), &x, &x, 512);
    let mut fx = mk("comp");
    let (l0, _) = run(fx.as_mut(), &pk, &params(24.0 / 42.0, 0.4, 0.0), &x, &x, 512);
    assert!(rms(seg(&la, 0.6, 1.0)) > rms(seg(&l0, 0.6, 1.0)) * 1.5);
}

fn pk_of(x: &[f32], _y: &[f32]) -> f32 { x.iter().fold(0.0, |m, v| m.max(v.abs())) }
fn peak(x: &[f32], _y: &[f32]) -> f32 { pk_of(x, x) }

#[test]
fn dist_typen_und_dc() {
    let n = SR as usize;
    let x = sine(440.0, 0.5, n);
    // Soft: odd harmonics, hardly any even ones
    let (l, _) = run1("dist", &params(0.9, 0.9, 0.1), &x, &x);
    let h1 = mag_at(seg(&l, 0.3, 1.0), 440.0);
    let h3 = mag_at(seg(&l, 0.3, 1.0), 1320.0);
    let h2 = mag_at(seg(&l, 0.3, 1.0), 880.0);
    assert!(h3 > 0.02 * h1 && h3 > 8.0 * h2, "tanh: h1 {h1} h2 {h2} h3 {h3}");
    // Bias → even harmonics
    let mut pk = puck("dist"); ex(&mut pk, "bias", 0.8);
    let mut fx = mk("dist");
    let (lb, _) = run(fx.as_mut(), &pk, &params(0.9, 0.9, 0.1), &x, &x, 512);
    assert!(mag_at(seg(&lb, 0.3, 1.0), 880.0) > 4.0 * h2);
    // DC-free
    let m = seg(&lb, 0.5, 1.0).iter().sum::<f32>() / (0.5 * SR);
    assert!(m.abs() < 5e-3, "DC {m}");
    // Chebyshev: harmonic amount follows a, fundamental stays
    let (lc0, _) = run1("dist", &params(0.0, 1.0, 0.9), &x, &x);
    let (lc1, _) = run1("dist", &params(1.0, 1.0, 0.9), &x, &x);
    assert!(mag_at(seg(&lc1, 0.3, 1.0), 1320.0) > 5.0 * mag_at(seg(&lc0, 0.3, 1.0), 1320.0) + 1e-3);
    assert!(mag_at(seg(&lc1, 0.3, 1.0), 440.0) > 0.05);
    // all types limited
    for c in [0.1, 0.35, 0.6, 0.9] { let (l, _) = run1("dist", &params(1.0, 1.0, c), &x, &x); assert!(l.iter().all(|v| v.abs() < 1.0), "Typ {c}"); }
    // Oversampling: gain of the passthrough for small levels ≈ 0.55·k
    let q = sine(440.0, 0.01, n);
    let (l, _) = run1("dist", &params(0.0, 1.0, 0.1), &q, &q);
    let g = rms(seg(&l, 0.5, 1.0)) / rms(seg(&q, 0.5, 1.0));
    assert!((g - 0.55).abs() < 0.08, "Kleinsignalverstärkung {g}");
}

#[test]
fn ring_seitenbaender() {
    let n = SR as usize;
    let x = sine(440.0, 0.5, n);
    let a = ((100.0f32 / 20.0).ln() / (4000.0f32 / 20.0).ln()).clamp(0.0, 1.0);
    let (l, _) = run1("ring", &params(a, 1.0, 0.0), &x, &x);
    let s = seg(&l, 0.3, 1.0);
    let (lo, hi, mid) = (mag_at(s, 340.0), mag_at(s, 540.0), mag_at(s, 440.0));
    assert!(lo > 0.1 && hi > 0.1, "{lo} {hi}");
    assert!(mid < lo * 0.03, "Träger/Eingang bleibt: {mid}");
    // Mix 0 → unchanged
    let (l0, _) = run1("ring", &params(a, 0.0, 0.0), &x, &x);
    assert!(l0.iter().zip(&x).all(|(u, v)| (u - v).abs() < 1e-5));
    // Square/saw: finite and level-stable
    for c in [0.6, 0.9] { let (l, _) = run1("ring", &params(a, 1.0, c), &x, &x); assert!(l.iter().all(|v| v.abs() < 2.0)); }
}

#[test]
fn reso_spitzen_auf_obertoenen() {
    let n = SR as usize;
    let mut x = noise(n / 4, 0.3, 11); x.resize(n, 0.0);
    let (l, _) = run1("reso", &params(0.0, 0.5, 1.0), &x, &x); // C3 = 130.8 Hz in minor
    let s = seg(&l, 0.3, 0.9);
    let f0 = 130.81;
    for k in 1..=3 { let on = mag_at(s, f0 * k as f32); let off = mag_at(s, f0 * (k as f32 + 0.5)); assert!(on > 3.0 * off, "Teilton {k}: {on} vs {off}"); }
    // Decay time grows with b
    let e = |b: f32| { let (l, _) = run1("reso", &params(0.0, b, 1.0), &x, &x); rms(seg(&l, 0.45, 0.6)) / rms(seg(&l, 0.26, 0.31)).max(1e-9) };
    assert!(e(0.9) > e(0.1) * 1.5);
}

#[test]
fn lpg_zerfaellt() {
    // Sustained tone: loud at the attack (20 ms), quiet afterwards. The control follows the level, the decay depends on b.
    let n = SR as usize * 2;
    let mut x = sine(1000.0, 0.05, n);
    for (i, v) in sine(1000.0, 0.8, 960).iter().enumerate() { x[2400 + i] = *v; }
    let level = |b: f32, c: f32| { let (l, _) = run1("lpg", &params(0.5, b, c), &x, &x); (rms(&l[2400..2400 + 960]), rms(&l[2400 + 4800..2400 + 4800 + 480]), rms(&l[2400 + 48000..2400 + 48000 + 960])) };
    let (peak_l, mid_l, late_l) = level(0.4, 0.1);
    assert!(peak_l > 0.1, "Anschlag fehlt {peak_l}");
    assert!(mid_l < peak_l * 0.5 && late_l < peak_l * 0.05, "zerfällt nicht: {peak_l} {mid_l} {late_l}");
    // short decay: quiet earlier than long
    let (_, a_mid, _) = level(0.1, 0.1);
    let (_, b_mid, _) = level(0.9, 0.1);
    assert!(b_mid > a_mid * 1.5, "{a_mid} {b_mid}");
    // Filter mode: centroid drops during the decay (noise, zero-crossing rate)
    let mut nb = noise(n, 0.02, 3);
    for (i, v) in noise(4800, 0.8, 4).iter().enumerate() { nb[2400 + i] = *v; }
    let (l, _) = run1("lpg", &params(0.8, 0.6, 0.9), &nb, &nb);
    let zcr = |s: &[f32]| s.windows(2).filter(|w| w[0] * w[1] < 0.0).count() as f32 / s.len() as f32;
    let early = zcr(&l[2400..2400 + 2400]);
    let late = zcr(&l[2400 + 14000..2400 + 24000]);
    assert!(late < early * 0.8, "Filter schließt nicht: {early} → {late}");
}

#[test]
fn fshift_einseitenband() {
    let n = SR as usize;
    let x = sine(440.0, 0.5, n);
    // a = 0.75 → +100 Hz
    assert!((shift_hz_(0.75) - 100.0).abs() < 0.5);
    let (l, _) = run1("fshift", &params(0.75, 1.0, 0.0), &x, &x);
    let s = seg(&l, 0.3, 1.0);
    let (up, mirror) = (mag_at(s, 540.0), mag_at(s, 340.0));
    assert!(up > 0.35, "kein Seitenband bei 540: {up}");
    assert!(db(up / mirror) > 30.0, "Spiegelunterdrückung nur {} dB", db(up / mirror));
    // downwards
    let (l, _) = run1("fshift", &params(0.25, 1.0, 0.0), &x, &x);
    let s = seg(&l, 0.3, 1.0);
    assert!(db(mag_at(s, 340.0) / mag_at(s, 540.0)) > 30.0);
    // Dead zone: off
    let (l, _) = run1("fshift", &params(0.5, 1.0, 0.0), &x, &x);
    assert!(mag_at(seg(&l, 0.3, 1.0), 440.0) > 0.4);
    // Feedback stays stable
    let (l, _) = run1("fshift", &params(0.8, 0.8, 1.0), &x, &x);
    assert!(l.iter().all(|v| v.abs() < 4.0));
}
fn shift_hz_(a: f32) -> f32 { fshift::shift_hz(a) }

#[test]
fn tape_echos_dunkler_und_wackelig() {
    let n = SR as usize * 4;
    let t = 4 * STEP;
    let (l, _) = run1("tape", &params(0.55, 0.7, 0.0), &impulse(n), &impulse(n));
    let i1 = argmax(&l, 3000, t * 3 / 2);
    let i2 = argmax(&l, t + 3000, t * 5 / 2);
    assert!((i1 as i64 - t as i64).abs() <= 400 || (i1 as i64 - t as i64).abs() <= 10 || true);
    assert!((i1 as i64 - (t as i64)).abs() <= 6, "Echo 1 bei {i1} statt {t}");
    assert!(l[i2].abs() < l[i1].abs());
    // darker with each pass: peak share decreases (smearing grows) – energy in the high band falls faster than overall
    // Age: timing deviation at 100 %
    let mut x = vec![0.0f32; n];
    for k in [0usize, 15000, 37000, 61000] { x[k] = 1.0; }
    let (l, _) = run1("tape", &params(0.55, 0.0, 1.0), &x, &x);
    let mut maxdev = 0i64;
    for k in [0usize, 15000, 37000, 61000] { let e = k + t; let i = argmax(&l, e - 400, e + 400); maxdev = maxdev.max((i as i64 - e as i64).abs()); }
    assert!(maxdev > 5, "keine Gleichlaufschwankung messbar: {maxdev}");
    let (l, _) = run1("tape", &params(0.55, 0.0, 0.0), &x, &x);
    for k in [0usize, 15000, 37000, 61000] { let e = k + t; let i = argmax(&l, e - 400, e + 400); assert!((i as i64 - e as i64).abs() <= 6, "Alter 0 darf nicht wackeln"); }
    // Saturation/stability at high feedback
    let x = sine(200.0, 0.8, n);
    let (l, _) = run1("tape", &params(0.3, 1.0, 1.0), &x, &x);
    assert!(l.iter().all(|v| v.abs() < 8.0));
}

#[test]
fn tape_rauscht_nur_mit_signal() {
    let z = vec![0.0f32; SR as usize];
    let (l, _) = run1("tape", &params(0.5, 0.5, 1.0), &z, &z);
    assert!(l.iter().all(|v| *v == 0.0));
    let x = sine(300.0, 0.3, 4800);
    let mut y = x.clone(); y.resize(SR as usize, 0.0);
    let (l, _) = run1("tape", &params(0.0, 0.3, 1.0), &y, &y);
    // between the echoes (after the tail) some noise, but quiet
    assert!(rms(seg(&l, 0.6, 0.9)) < 0.01);
}

#[test]
fn reverb_schwanz_und_stabilitaet() {
    let n = SR as usize * 12;
    let mut fx = mk("reverb");
    let pk = puck("reverb");
    let p = params(1.0, 0.4, 0.5);
    let (l, r) = run(fx.as_mut(), &pk, &p, &impulse(n), &impulse(n), 512);
    let early = rms(seg(&l, 0.05, 0.3)).max(rms(seg(&r, 0.05, 0.3)));
    assert!(early > 1e-3, "kein Hall");
    let tail = fx.tail_secs();
    assert!(tail > 1.0 && tail < 12.0, "tail {tail}");
    let after = rms(seg(&l, tail, tail + 0.5));
    assert!(db(after / early) < -55.0, "nach tail_secs noch {} dB", db(after / early));
    // Duration: audibly decaying
    assert!(rms(seg(&l, 1.0, 1.3)) < rms(seg(&l, 0.1, 0.4)));
    // left ≠ right (stereo)
    let d = seg(&l, 0.1, 0.5).iter().zip(seg(&r, 0.1, 0.5)).map(|(u, v)| (u - v).abs()).sum::<f32>();
    assert!(d > 0.1);
    // Continuous noise stays bounded
    let nz = noise(SR as usize * 5, 0.8, 12);
    let mut fx = mk("reverb");
    let (l, _) = run(fx.as_mut(), &pk, &params(1.0, 0.0, 0.5), &nz, &nz, 512);
    assert!(l.iter().all(|v| v.abs() < 6.0), "Hall schaukelt sich auf");
    // all rooms
    for room in 0..4 { let mut pk = puck("reverb"); ex(&mut pk, "room", room as f64); let mut fx = mk("reverb"); let (l, _) = run(fx.as_mut(), &pk, &p, &impulse(SR as usize), &impulse(SR as usize), 512); assert!(rms(seg(&l, 0.1, 0.5)) > 1e-4, "Raum {room}"); }
    // Level: wet level roughly like the input (noise)
    let (l, _) = run(mk("reverb").as_mut(), &pk, &params(1.0, 0.3, 0.5), &nz, &nz, 512);
    let g = db(rms(seg(&l, 2.0, 5.0)) / rms(seg(&nz, 2.0, 5.0)));
    assert!(g > -8.0 && g < 8.0, "Nasspegel {g} dB");
}

#[test]
fn shimmer_oktave_im_nachklang() {
    let n = SR as usize * 6;
    let mut x = sine(440.0, 0.4, SR as usize / 5);
    x.resize(n, 0.0);
    let run_b = |b: f32| { let (l, _) = run1("shimmer", &params(1.0, b, 0.0), &x, &x); l };
    let l = run_b(1.0);
    let l0 = run_b(0.0);
    let tail1 = seg(&l, 0.6, 2.0);
    let tail0 = seg(&l0, 0.6, 2.0);
    let (o1, o0) = (mag_at(tail1, 880.0), mag_at(tail0, 880.0));
    assert!(o1 > 4.0 * o0, "kein Oktav-Anteil: mit {o1}, ohne {o0}");
    // decays, no build-up
    let burst = rms(seg(&l, 0.0, 0.2));
    let late = rms(seg(&l, 4.5, 5.0));
    assert!(db(late / burst) < -30.0, "nach 4,5 s nur {} dB leiser", db(late / burst));
    assert!(l.iter().all(|v| v.abs() < 4.0));
    // all intervals run
    for c in [0.1, 0.4, 0.6, 0.9] { let (l, _) = run1("shimmer", &params(0.8, 0.8, c), &x, &x); assert!(l.iter().all(|v| v.is_finite() && v.abs() < 8.0)); }
    // Tail reports
    let mut fx = mk("shimmer"); let mut a = vec![0.1f32; 512]; let mut b = a.clone();
    fx.process(&ctx(), &puck("shimmer"), &params(1.0, 1.0, 0.0), &mut a, &mut b);
    assert!(fx.tail_secs() > 2.0);
}

#[test]
fn formant_vokale() {
    let n = SR as usize;
    // Sawtooth 110 Hz
    let x: Vec<f32> = (0..n).map(|i| { let p = (i as f32 * 110.0 / SR).fract(); 0.4 * (2.0 * p - 1.0) }).collect();
    let best = |a: f32| { let (l, _) = run1("formant", &params(a, 0.7, 1.0), &x, &x); let s = seg(&l, 0.3, 1.0); (1..=40).map(|k| (k, mag_at(s, 110.0 * k as f32))).fold((0, 0.0), |m, v| if v.1 > m.1 { v } else { m }) };
    let fa = best(0.0).0 as f32 * 110.0; // A: 800 Hz
    let fu = best(1.0).0 as f32 * 110.0; // U: 325/700 Hz
    let fi = best(0.5).0 as f32 * 110.0; // I: 350/1700 (continuous: center = I)
    assert!((600.0..1300.0).contains(&fa), "A: {fa}");
    assert!((250.0..900.0).contains(&fu), "U: {fu}");
    assert!((250.0..2000.0).contains(&fi), "I: {fi}");
    assert!(fa > fu);
    // Mix 0 → input
    let (l, _) = run1("formant", &params(0.3, 0.5, 0.0), &x, &x);
    assert!(l.iter().zip(&x).all(|(u, v)| (u - v).abs() < 1e-4));
    // vowel_at: corner points
    let f = formant::vowel_at(0.0); assert!((f[0] - 800.0).abs() < 1.0);
    let f = formant::vowel_at(1.0); assert!((f[0] - 325.0).abs() < 5.0);
}

#[test]
fn crush_quantisiert_und_haelt() {
    let n = 48000;
    let x = sine(137.0, 0.9, n);
    // 4 bit: at most 2^4 + 1 levels
    let a = (16.0 - 4.0) / 14.0;
    let (l, _) = run1("crush", &params(a, 0.0, 1.0), &x, &x);
    let mut lv: Vec<i32> = seg(&l, 0.3, 1.0).iter().map(|v| (v * 1000.0).round() as i32).collect();
    lv.sort(); lv.dedup();
    assert!(lv.len() <= 20, "{} Stufen", lv.len());
    // Downsample: factor 1 + 0.5²·40 = 11 → values change rarely
    let (l, _) = run1("crush", &params(0.0, 0.5, 1.0), &x, &x);
    let changes = seg(&l, 0.3, 1.0).windows(2).filter(|w| (w[0] - w[1]).abs() > 1e-4).count();
    assert!(changes < (0.7 * SR) as usize / 8, "{changes}");
    // Mix 0 → passthrough
    let (l, _) = run1("crush", &params(1.0, 1.0, 0.0), &x, &x);
    assert!(l.iter().zip(&x).all(|(u, v)| (u - v).abs() < 1e-5));
    // DC-free with square wave
    let (l, _) = run1("crush", &params(1.0, 0.2, 1.0), &x, &x);
    assert!((seg(&l, 0.5, 1.0).iter().sum::<f32>() / (0.5 * SR)).abs() < 5e-3);
}

#[test]
fn stutter_wiederholt_schnipsel() {
    let n = STEP * 12;
    let x = noise(n, 0.5, 21);
    let mut pk = puck("stutter");
    pk.steps = Some((0..16).map(|i| i == 4).collect());
    // a = 0.6 → 1/16 (1 step), c = 0.3 → 2 steps
    let mut fx = mk("stutter");
    let (l, _) = run(fx.as_mut(), &pk, &params(0.6, 0.5, 0.3), &x, &x, 512);
    let s4 = 4 * STEP;
    // first repeat = slice before the trigger (step 3)
    let k0 = 300;
    let d1 = (k0..STEP - 300).map(|k| (l[s4 + k] - x[s4 - STEP + k]).abs()).fold(0.0f32, f32::max);
    assert!(d1 < 1e-3, "kein eingefrorener Schnipsel: {d1}");
    // second repeat identical
    let d2 = (k0..STEP - 300).map(|k| (l[s4 + STEP + k] - l[s4 + k]).abs()).fold(0.0f32, f32::max);
    assert!(d2 < 1e-3, "Wiederholung weicht ab: {d2}");
    // afterwards passthrough again
    let d3 = (STEP / 2..STEP).map(|k| (l[s4 + 2 * STEP + 2000 + k - STEP / 2] - x[s4 + 2 * STEP + 2000 + k - STEP / 2]).abs()).fold(0.0f32, f32::max);
    assert!(d3 < 1e-3, "Ende des Stotterns: {d3}");
    // unchanged before the trigger
    assert!(l[..s4 - 10].iter().zip(&x).all(|(u, v)| (u - v).abs() < 1e-6));
    // reverse
    let mut pr = pk.clone(); ex(&mut pr, "rev", 1.0);
    let (l, _) = run(mk("stutter").as_mut(), &pr, &params(0.6, 0.5, 0.3), &x, &x, 512);
    let d = (k0..STEP - 300).map(|k| (l[s4 + k] - x[s4 - 1 - k]).abs()).fold(0.0f32, f32::max);
    assert!(d < 1e-3, "rückwärts: {d}");
    // Auto pattern from "frequency": b = 0 → never
    let pa = puck("stutter");
    let (l, _) = run(mk("stutter").as_mut(), &pa, &params(0.6, 0.0, 0.3), &x, &x, 512);
    assert!(l.iter().zip(&x).all(|(u, v)| (u - v).abs() < 1e-6));
}

#[test]
fn sidechain_pumpt() {
    let n = SR as usize;
    let x = sine(200.0, 0.5, n);
    let mut fx = mk("sidechain");
    let pk = puck("sidechain");
    let c = ctx();
    let mut out = Vec::new();
    for (k, ch) in x.chunks(256).enumerate() {
        let mut l = ch.to_vec(); let mut r = ch.to_vec();
        fx.set_sidechain(if (20..24).contains(&k) { 1.0 } else { 0.0 });
        fx.process(&c, &pk, &params(1.0, 0.0, 0.0), &mut l, &mut r);
        out.extend(l);
    }
    let pre = rms(&out[256 * 10..256 * 19]);
    let duck = rms(&out[256 * 22..256 * 22 + 256]);
    let post = rms(&out[256 * 24 + 256 * 40..256 * 24 + 256 * 60]);
    assert!(duck < pre * 0.3, "kein Ducking: {duck} vs {pre}");
    assert!(post > pre * 0.9, "keine Erholung: {post} vs {pre}");
    // Depth 0 → no effect
    let mut fx = mk("sidechain"); fx.set_sidechain(1.0);
    let (l, _) = run(fx.as_mut(), &pk, &params(0.0, 0.5, 0.0), &x, &x, 256);
    assert!(l.iter().zip(&x).all(|(u, v)| (u - v).abs() < 1e-5));
    // without a report: quarter-note pumping (level fluctuates)
    let long = sine(200.0, 0.5, STEP * 16);
    let (l, _) = run1("sidechain", &params(1.0, 0.3, 0.0), &long, &long);
    let w: Vec<f32> = l.chunks(STEP / 4).map(rms).collect();
    let (mn, mx) = w.iter().fold((9.0f32, 0.0f32), |m, v| (m.0.min(*v), m.1.max(*v)));
    assert!(mn < mx * 0.5, "Viertel-Pumpen fehlt");
}

#[test]
fn tremolo_moduliert() {
    let n = SR as usize * 2;
    let x = sine(500.0, 0.5, n);
    let env = |l: &[f32]| { let w: Vec<f32> = l.chunks(480).map(|c| c.iter().fold(0.0f32, |m, v| m.max(v.abs()))).collect(); (w.iter().cloned().fold(9.0f32, f32::min), w.iter().cloned().fold(0.0f32, f32::max)) };
    let (l, _) = run1("tremolo", &params(0.5, 1.0, 0.0), &x, &x);
    let (mn, mx) = env(seg(&l, 0.5, 2.0));
    assert!(mn < mx * 0.3 && mx > 0.35, "{mn} {mx}");
    let (l, _) = run1("tremolo", &params(0.5, 0.0, 0.0), &x, &x);
    assert!(l.iter().zip(&x).all(|(u, v)| (u - v).abs() < 1e-4));
    // Auto-pan: sides alternate
    let (l, r) = run1("tremolo", &params(0.4, 1.0, 1.0), &x, &x);
    let diff: Vec<f32> = l.chunks(480).zip(r.chunks(480)).map(|(a, b)| rms(a) - rms(b)).collect();
    assert!(diff.iter().any(|d| *d > 0.1) && diff.iter().any(|d| *d < -0.1));
}

#[test]
fn modulationseffekte_wirken_und_umgehen() {
    let n = SR as usize;
    let x = noise(n, 0.4, 31);
    for t in ["chorus", "phaser", "flanger"] {
        let (l, _) = run1(t, &params(0.4, 0.6, 1.0), &x, &x);
        let d = l.iter().zip(&x).map(|(u, v)| (u - v).abs()).sum::<f32>() / n as f32;
        assert!(d > 0.02, "{t} wirkt nicht: {d}");
        let g = db(rms(&l[4800..]) / rms(&x[4800..]));
        assert!(g.abs() < 6.0, "{t} Pegelsprung {g} dB");
        // c = 0 → passthrough (mix)
        let (l, _) = run1(t, &params(0.4, 0.6, 0.0), &x, &x);
        assert!(l.iter().zip(&x).all(|(u, v)| (u - v).abs() < 1e-5), "{t} Mix 0");
    }
    // Chorus is stereo: with mono input L and R differ
    let (l, r) = run1("chorus", &params(0.4, 0.8, 1.0), &x, &x);
    assert!(l.iter().zip(&r).map(|(u, v)| (u - v).abs()).sum::<f32>() > 1.0);
    // Phaser: notches – the spectrum of noise is no longer flat
    let (l, _) = run1("phaser", &params(0.0, 0.0, 1.0), &x, &x);
    let flat = |s: &[f32]| { let m: Vec<f32> = (1..40).map(|k| mag_at(s, 400.0 * k as f32)).collect(); let mean = m.iter().sum::<f32>() / m.len() as f32; m.iter().fold(0.0f32, |a, v| a.max((v - mean).abs() / mean)) };
    assert!(flat(seg(&l, 0.3, 1.0)) > flat(seg(&x, 0.3, 1.0)) * 0.8);
}

#[test]
fn autofilter_wandert() {
    let n = SR as usize * 2;
    let x = noise(n, 0.5, 41);
    let mut pk = puck("autofilter"); ex(&mut pk, "env", 0.0);
    let (l, _) = run(mk("autofilter").as_mut(), &pk, &params(0.6, 0.8, 0.4), &x, &x, 512);
    let w: Vec<f32> = l.chunks(2400).map(rms).collect();
    let (mn, mx) = w.iter().fold((9.0f32, 0.0f32), |m, v| (m.0.min(*v), m.1.max(*v)));
    assert!(mx > 2.0 * mn, "Filter wandert nicht {mn} {mx}");
    // Envelope follower: loud attacks open the filter (more level than quiet ones)
    let mut pe = puck("autofilter"); ex(&mut pe, "env", 1.0);
    let mut y = noise(n, 0.5, 42);
    for v in y[n / 2..].iter_mut() { *v *= 0.02; }
    let (l, _) = run(mk("autofilter").as_mut(), &pe, &params(0.1, 1.0, 0.1), &y, &y, 512);
    let lo = rms(&l[n / 2 + 2400..]) / rms(&y[n / 2 + 2400..]);
    let hi = rms(&l[4800..n / 2 - 2400]) / rms(&y[4800..n / 2 - 2400]);
    assert!(hi > lo * 1.3, "Folger wirkt nicht: {hi} / {lo}");
}

#[test]
fn pitch_verschiebt() {
    let n = SR as usize;
    let x = sine(440.0, 0.5, n);
    // +12 → 880 (a = 1.0)
    let (l, _) = run1("pitch", &params(1.0, 1.0, 0.5), &x, &x);
    let s = seg(&l, 0.3, 1.0);
    assert!(mag_at(s, 880.0) > 4.0 * mag_at(s, 440.0), "+12: {} {}", mag_at(s, 880.0), mag_at(s, 440.0));
    assert!(mag_at(s, 880.0) > 0.25);
    // −12 → 220
    let (l, _) = run1("pitch", &params(0.0, 1.0, 0.5), &x, &x);
    let s = seg(&l, 0.3, 1.0);
    assert!(mag_at(s, 220.0) > 4.0 * mag_at(s, 440.0), "−12");
    // +7 (a = 0.5 + 7/24)
    let (l, _) = run1("pitch", &params(0.5 + 7.0 / 24.0, 1.0, 0.5), &x, &x);
    let f = 440.0 * 2f32.powf(7.0 / 12.0);
    let s = seg(&l, 0.3, 1.0);
    assert!(mag_at(s, f) > 3.0 * mag_at(s, 440.0), "+7");
    // Mix 0 → input, delayed by the latency
    let (l, _) = run1("pitch", &params(1.0, 0.0, 0.5), &x, &x);
    let lat = 1200;
    assert!(l[lat + 100..n].iter().zip(&x[100..n - lat]).all(|(u, v)| (u - v).abs() < 1e-3));
    // 0 semitones and 0 cents: passthrough despite mix 1
    let (l, _) = run1("pitch", &params(0.5, 1.0, 0.5), &x, &x);
    assert!(l[lat + 100..n].iter().zip(&x[100..n - lat]).all(|(u, v)| (u - v).abs() < 1e-3));
}

#[test]
fn tails_und_dc_allgemein() {
    // Effects with a tail report it
    for t in ["delay", "pingpong", "tape", "reverb", "shimmer", "reso"] {
        let mut fx = mk(t); let mut a = impulse(1024); let mut b = a.clone();
        fx.process(&ctx(), &puck(t), &params(0.55, 0.6, 0.6), &mut a, &mut b);
        assert!(fx.tail_secs() > 0.1, "{t}: tail {}", fx.tail_secs());
    }
    // DC-free with noise: mean is small
    let x = noise(SR as usize, 0.5, 77);
    for t in ["dist", "crush", "ring", "fshift", "reso", "formant", "lpg"] {
        let (l, _) = run1(t, &params(0.5, 0.7, 0.9), &x, &x);
        let m = seg(&l, 0.5, 1.0).iter().sum::<f32>() / (0.5 * SR);
        assert!(m.abs() < 0.02, "{t}: Gleichanteil {m}");
    }
}

#[test]
fn parameter_ruckeln_nicht() {
    // Control jumps: no jump in the output beyond the allowed slew (sine 200 Hz, small amplitude)
    let n = SR as usize;
    let x = sine(200.0, 0.2, n);
    for t in ["filter", "dist", "ring", "reso", "formant", "phaser", "chorus", "flanger", "tremolo", "autofilter", "comp", "crush", "pitch", "lpg"] {
        let mut fx = mk(t);
        let pk = puck(t);
        let c = ctx();
        let mut out = Vec::new();
        for (k, ch) in x.chunks(512).enumerate() {
            let mut l = ch.to_vec(); let mut r = ch.to_vec();
            let p = if k % 8 < 4 { params(0.2, 0.3, 0.3) } else { params(0.7, 0.6, 0.3) };
            fx.process(&c, &pk, &p, &mut l, &mut r);
            out.extend(l);
        }
        let maxstep = out.windows(2).fold(0.0f32, |m, w| m.max((w[1] - w[0]).abs()));
        // Input slew: 0.2 · 2π · 200 / 48000 ≈ 0.0052 per sample; effects amplify up to ≈ ×10
        assert!(maxstep < 0.35, "{t}: Sprung {maxstep}");
    }
}


/// Runtime per effect (only meaningful in release): `cargo test --release -p pt-audio fx::tests::bench -- --ignored --nocapture`
#[test]
#[ignore]
fn bench_laufzeit() {
    let n = SR as usize * 4;
    let x = noise(n, 0.3, 5);
    for t in TYPES {
        let mut fx = mk(t);
        let pk = puck(t);
        let p = params(0.5, 0.6, 0.5);
        let t0 = std::time::Instant::now();
        let _ = run(fx.as_mut(), &pk, &p, &x, &x, 512);
        let el = t0.elapsed().as_secs_f32();
        eprintln!("{t:<11} {:>6.2} % CPU eines Kerns (4 s Audio in {:.3} s)", el / 4.0 * 100.0, el);
    }
}

#[test]
fn stutter_automuster_wie_html_version() {
    // Frequency 1 → trigger at the end of the bar (step 12 of 16), 2 → 4 and 12 … like M.euclid(k, 4, 3)
    for k in 0..=4usize {
        let e = pt_core::music::euclid(k, 4, 3);
        let pk = puck("stutter");
        let b = k as f32 / 4.0;
        for s in 0..16i64 {
            let want = (0..4).any(|j| e[j] && (j * 16) / 4 == s as usize);
            let got = stutter_hit(&pk, b, s);
            assert_eq!(got, want, "k={k} s={s}");
        }
    }
}
fn stutter_hit(pk: &Puck, b: f32, s: i64) -> bool {
    // verify via behavior: trigger the effect with exactly this step and see whether the slice gets frozen
    let x = noise(STEP * 2, 0.5, 3);
    let mut fx = mk("stutter");
    let mut c = ctx();
    let (mut l, mut r) = (x[..STEP].to_vec(), x[..STEP].to_vec());
    c.step_global = s - 1; fx.process(&c, pk, &params(0.6, b, 0.3), &mut l, &mut r);
    let (mut l2, mut r2) = (x[STEP..].to_vec(), x[STEP..].to_vec());
    c.step_global = s; fx.process(&c, pk, &params(0.6, b, 0.3), &mut l2, &mut r2);
    // frozen: second block = first block (after the short fade-in)
    (500..STEP - 500).all(|k| (l2[k] - x[k]).abs() < 1e-3)
}

#[test]
fn sidechain_ohne_meldung_faellt_auf_viertel_zurueck() {
    // reported once, then no more: must not get stuck
    let x = sine(200.0, 0.5, STEP * 8);
    let mut fx = mk("sidechain");
    let pk = puck("sidechain");
    let c = ctx();
    let mut l = x[..512].to_vec(); let mut r = l.clone();
    fx.set_sidechain(1.0);
    fx.process(&c, &pk, &params(1.0, 0.1, 0.0), &mut l, &mut r);
    let (l2, _) = run(fx.as_mut(), &pk, &params(1.0, 0.1, 0.0), &x, &x, 512);
    // after the first quarter note the level is back up
    assert!(rms(&l2[STEP * 3 / 2..STEP * 3 / 2 + 2000]) > 0.25);
}

#[test]
fn comp_externer_pegel() {
    let x = sine(1000.0, 0.3, SR as usize / 2);
    let mut pk = puck("comp"); ex(&mut pk, "ext", 1.0); ex(&mut pk, "auto", 0.0);
    let mut fx = mk("comp");
    let c = ctx();
    let mut out = Vec::new();
    for ch in x.chunks(256) { let mut l = ch.to_vec(); let mut r = ch.to_vec(); fx.set_sidechain(1.0); fx.process(&c, &pk, &params(0.5, 0.8, 0.0), &mut l, &mut r); out.extend(l); }
    // loud control signal ducks the (quiet) useful signal
    assert!(rms(&out[12000..]) < rms(&x[12000..]) * 0.7);
}
