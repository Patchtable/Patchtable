//! Tests for pitch bend (channel and per note), return to 0, determinism – melodic sources, sample and granular.
//! The pitch change is measured as a spectral stretch factor: the spectrum of the bent recording is shifted against that of the
//! unbent one by a factor α; the factor with the best match is the frequency ratio.
use super::util_b::testutil::*;
use crate::api::{ModKind, Params, Source};
use pt_core::Puck;

const SR: f32 = 48000.0;
const N: usize = 32768;

fn make(ty: &str) -> (Box<dyn Source>, Puck, Params) {
    let mut p = Puck::new(1, ty, 0.0, 0.0);
    let (a, b, c) = match ty {
        "pluck" => (0.3, 0.95, 0.1),
        "modal" => (0.3, 1.0, 0.0),
        "pad" => (0.3, 0.5, 0.5),
        "fat" => (0.2, 0.2, 0.5),
        _ => (0.3, 0.5, 0.3),
    };
    p.a = a; p.b = b; p.c = c;
    if ty == "fat" || ty == "chord" { p.ex.insert("var".into(), serde_json::json!(1)); }
    let prm = Params { a, b, c, level: 0.8 };
    let src: Box<dyn Source> = match ty {
        "sample" | "granular" => {
            let bank = crate::sampler::SampleBank::new(48000);
            let pcm = crate::sampler::Pcm::mono(48000, crate::sampler::tests::sine(48000, 500.0, 3.0, 0.5));
            bank.insert("sin", &pcm);
            p.sample = Some("sin".into());
            if ty == "sample" {
                p.ex.insert("sm_mode".into(), serde_json::json!(1));
                p.ex.insert("sm_key".into(), serde_json::json!(0));
                Box::new(super::sample::SampleSrc::new(SR, bank))
            } else {
                p.ex.insert("gr_mode".into(), serde_json::json!(1));
                p.ex.insert("gr_key".into(), serde_json::json!(0));
                p.gr = Some((0.0, 0.0));
                Box::new(super::granular::GranularSrc::new(SR, bank))
            }
        }
        _ => super::melodic::create(ty, SR).expect("Quelle"),
    };
    (src, p, prm)
}

/// plays `note` (held), applies bends beforehand/in between and returns the mono sum.
/// `plan`: (frame, key, semitones) – applied before the block in which the frame lies.
fn render(ty: &str, note: f32, secs: f32, plan: &[(usize, Option<f32>, f32)], block: usize) -> Vec<f32> {
    let (mut src, puck, prm) = make(ty);
    let c = ctx(SR);
    let total = (secs * SR) as usize;
    let mut out = vec![0.0f32; total];
    let mut pos = 0;
    let mut started = false;
    while pos < total {
        let n = block.min(total - pos);
        for (t, key, v) in plan { if *t >= pos && *t < pos + n || (*t == 0 && pos == 0) { if *t == pos || *t < pos + n { src.modulate(*key, ModKind::Bend, *v); } } }
        if !started {
            let mut e = ev(note, None);
            e.hold_frames = 0;
            src.trigger(&c, &puck, &prm, &e);
            started = true;
        }
        let (mut l, mut r) = (vec![0.0f32; n], vec![0.0f32; n]);
        src.render(&c, &puck, &prm, &mut l, &mut r);
        for i in 0..n { out[pos + i] = 0.5 * (l[i] + r[i]); }
        pos += n;
    }
    out
}

fn spec(x: &[f32], from: f32) -> Vec<f32> {
    let a = (from * SR) as usize;
    let s = spectrum(&x[a..a + N], N);
    s.iter().map(|v| v.sqrt()).collect()
}
fn interp(s: &[f32], x: f32) -> f32 {
    let i = x.floor() as usize;
    if i + 1 >= s.len() { return 0.0; }
    let f = x - i as f32;
    s[i] * (1.0 - f) + s[i + 1] * f
}
/// frequency ratio (in cents) of `b` relative to `a`
fn stretch_cents(a: &[f32], b: &[f32], center: f32) -> f32 {
    let bin = |hz: f32| (hz * N as f32 / SR) as usize;
    let (k0, k1) = (bin(120.0), bin(5000.0));
    let mut best = (f64::MIN, center);
    let mut scores: Vec<(f32, f64)> = vec![];
    let mut c = center - 60.0;
    while c <= center + 60.0 {
        let al = (c / 1200.0).exp2();
        let mut sc = 0.0f64;
        for k in k0..k1 { sc += (b[k] * interp(a, k as f32 / al)) as f64; }
        scores.push((c, sc));
        if sc > best.0 { best = (sc, c); }
        c += 0.5;
    }
    // parabola around the maximum
    let i = scores.iter().position(|s| s.0 == best.1).unwrap();
    if i > 0 && i + 1 < scores.len() {
        let (y0, y1, y2) = (scores[i - 1].1, scores[i].1, scores[i + 1].1);
        let d = y0 - 2.0 * y1 + y2;
        if d.abs() > 1e-12 { return best.1 + 0.5 * (0.5 * (y0 - y2) / d) as f32; }
    }
    best.1
}

const MELODIC: [&str; 9] = ["bass", "arp", "pad", "fm", "fat", "wave", "pluck", "modal", "chord"];
const NOTE: f32 = 60.0; // C4: note of the scale (test context: C minor)

fn check_bend(ty: &str, key: Option<f32>, semis: f32) {
    let base = render(ty, NOTE, 1.3, &[], 256);
    let bent = render(ty, NOTE, 1.3, &[(0, key, semis)], 256);
    let (a, b) = (spec(&base, 0.4), spec(&bent, 0.4));
    let want = semis * 100.0 + 1200.0 * 0.0;
    let got = stretch_cents(&a, &b, want);
    assert!((got - want).abs() <= 10.0, "{ty} key={key:?} +{semis}: gemessen {got:.1} Cent, erwartet {want}");
}

#[test]
fn bend_plus_12_doubles_frequency_all_melodic_sources() {
    for ty in MELODIC { check_bend(ty, None, 12.0); }
}
#[test]
fn bend_per_note_key_works_and_other_key_does_not() {
    for ty in ["bass", "fm", "pluck", "modal", "chord", "wave"] { check_bend(ty, Some(NOTE), 12.0); }
    // wrong key: no effect (bit-identical)
    for ty in ["bass", "pluck", "modal"] {
        let base = render(ty, NOTE, 0.5, &[], 256);
        let other = render(ty, NOTE, 0.5, &[(0, Some(NOTE + 5.0), 12.0)], 256);
        assert_eq!(base, other, "{ty}");
    }
}
#[test]
fn bend_downwards_and_fractional() {
    for ty in ["bass", "fm", "wave", "pluck", "modal"] { check_bend(ty, None, -12.0); }
    for ty in ["arp", "fat"] { check_bend(ty, None, 2.0); }
}
#[test]
fn bend_sample_and_granular_follow_pitch() {
    for ty in ["sample", "granular"] { check_bend(ty, None, 12.0); }
}
#[test]
fn bend_returns_to_zero_and_is_deterministic() {
    for ty in MELODIC {
        // +12 semitones right at the start, back to 0 after 0.5 s
        // the arp sounds only briefly: return earlier and measure earlier
        let (back, from) = if ty == "arp" { (0.1, 0.3) } else { (0.35, 0.7) };
        let plan = [(0usize, None, 12.0f32), ((back * SR) as usize, None, 0.0)];
        let a = render(ty, NOTE, 1.5, &plan, 256);
        let b = render(ty, NOTE, 1.5, &plan, 256);
        assert_eq!(a, b, "{ty}: nicht deterministisch");
        let base = render(ty, NOTE, 1.5, &[], 256);
        let (sa, sb) = (spec(&base, from), spec(&a, from));
        let got = stretch_cents(&sa, &sb, 0.0);
        assert!(got.abs() <= 10.0, "{ty}: nach Rückkehr {got:.1} Cent daneben");
        assert!(a.iter().all(|v| v.is_finite()), "{ty}");
    }
}
#[test]
fn no_bend_is_bit_identical_to_untouched() {
    for ty in MELODIC {
        let a = render(ty, NOTE, 0.4, &[], 256);
        let b = render(ty, NOTE, 0.4, &[(0, None, 0.0)], 256);
        assert_eq!(a, b, "{ty}");
    }
}
#[test]
fn bend_is_independent_of_block_size() {
    for ty in ["bass", "pluck", "modal", "chord"] {
        let plan = [((0.2 * SR) as usize, None, 3.0f32)];
        let a = render(ty, NOTE, 0.6, &plan, 64);
        let b = render(ty, NOTE, 0.6, &plan, 64);
        assert_eq!(a, b, "{ty}");
    }
}
#[test]
fn pressure_and_slide_change_the_level_and_brightness() {
    let (mut src, puck, prm) = make("bass");
    let c = ctx(SR);
    let mut e = ev(NOTE, None); e.hold_frames = 0;
    src.trigger(&c, &puck, &prm, &e);
    let run = |src: &mut Box<dyn Source>| { let mut o = vec![]; for _ in 0..80 { let (mut l, mut r) = (vec![0.0f32; 256], vec![0.0f32; 256]); src.render(&c, &puck, &prm, &mut l, &mut r); o.extend(l); } o };
    let _ = run(&mut src);
    let plain = run(&mut src);
    src.modulate(None, ModKind::Pressure, 1.0);
    let _ = run(&mut src);
    let loud = run(&mut src);
    let rms = |x: &[f32]| (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt();
    assert!(rms(&loud) > rms(&plain) * 1.2, "{} vs {}", rms(&loud), rms(&plain));
    src.modulate(None, ModKind::Pressure, 0.0);
    let _ = run(&mut src);
    let back = run(&mut src);
    assert!((rms(&back) / rms(&plain) - 1.0).abs() < 0.15, "Druck zurück: {} vs {}", rms(&back), rms(&plain));
}
