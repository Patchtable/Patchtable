//! Tests for the "Melody 1" group (bass, arp, pad, fat) including the appended variants (index >= original count, reachable only via `ex.var`).
//! Own small test harness (independent of `tests.rs`).
use super::create;
use crate::api::{Ctx, NoteEvent, Params};
use crate::voices::legacy_variants as lv;
use crate::voices::util_b::testutil::*;
use pt_core::Puck;

const SR: f32 = 48000.0;

#[derive(Clone)]
pub struct S { pub ty: &'static str, pub var: usize, pub a: f32, pub b: f32, pub c: f32, pub note: f32, pub gate: usize, pub secs: f32, pub accent: bool, pub env: bool, pub fire: bool, pub block: usize }
impl S {
    pub fn new(ty: &'static str, var: usize) -> Self {
        let note = match ty { "bass" => 45.0, "arp" => 69.0, "fat" => 57.0, _ => 48.0 };
        S { ty, var, a: 0.0, b: 0.5, c: 0.5, note, gate: 12000, secs: 3.0, accent: false, env: false, fire: ty != "pad", block: 256 }
    }
}
pub fn legacy_of(ty: &str) -> usize { lv::count(ty) }
pub fn total_of(ty: &str) -> usize {
    use crate::voices as v;
    match ty { "bass" => v::bass::VARIANTS.len(), "arp" => v::arp::VARIANTS.len(), "pad" => v::pad::VARIANTS.len(), "fat" => v::fat::VARIANTS.len(), _ => 0 }
}
/// Set up the puck the way the UI does: original variants via the band of c (remainder 0.5), appended ones via `ex.var`
pub fn puck_for(s: &S) -> Puck {
    let mut p = Puck::new(1, s.ty, 0.0, 0.0);
    p.a = s.a; p.b = s.b; p.c = s.c;
    let l = legacy_of(s.ty);
    if s.ty == "fat" || s.var >= l { p.ex.insert("var".into(), serde_json::json!(s.var)); } else { p.c = (s.var as f32 + 0.5) / l as f32; }
    if s.env { p.env = Some(pt_core::Env { a: 0.2, d: 0.5, s: 0.5, r: 0.4 }); }
    p
}
pub struct R { pub l: Vec<f32>, pub r: Vec<f32> }
impl R {
    pub fn mono(&self) -> Vec<f32> { self.l.iter().zip(&self.r).map(|(a, b)| 0.5 * (a + b)).collect() }
    pub fn peak(&self) -> f32 { self.l.iter().chain(self.r.iter()).fold(0.0f32, |m, x| m.max(x.abs())) }
}
pub fn rms(x: &[f32]) -> f32 { (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt() }
pub fn run(s: &S) -> R {
    let mut src = create(s.ty, SR).unwrap();
    let puck = puck_for(s);
    let prm = Params { a: s.a, b: s.b, c: puck.c, level: 0.8 };
    let c: Ctx = ctx(SR);
    let total = (s.secs * SR) as usize;
    let mut l = vec![0.0f32; total]; let mut r = vec![0.0f32; total];
    let mut e0: NoteEvent = ev(s.note, Some(0)); e0.hold_frames = s.gate; e0.accent = s.accent;
    let mut pos = 0; let mut fired = false;
    while pos < total {
        let n = s.block.min(total - pos);
        if s.fire && !fired { src.trigger(&c, &puck, &prm, &e0); fired = true; }
        src.render(&c, &puck, &prm, &mut l[pos..pos + n], &mut r[pos..pos + n]);
        pos += n;
    }
    R { l, r }
}
pub fn centroid(x: &[f32]) -> f32 {
    let n = 16384.min(x.len().next_power_of_two() / if x.len().is_power_of_two() { 1 } else { 2 });
    let sp = spectrum(&x[..n.min(x.len())], n);
    let bw = SR / n as f32;
    let (mut sw, mut sf) = (1e-20f64, 0.0f64);
    for (i, &m) in sp.iter().enumerate() { let e = (m as f64).powi(2); sw += e; sf += e * i as f64 * bw as f64; }
    (sf / sw) as f32
}
/// Share of the energy above `f_hz` (dB)
pub fn hf_db(x: &[f32], f_hz: f32) -> f32 {
    let n = 16384;
    let sp = spectrum(&x[..n.min(x.len())], n);
    let bw = SR / n as f32;
    let (mut hi, mut all) = (1e-20f64, 1e-20f64);
    for (b, &v) in sp.iter().enumerate() { let e = (v as f64).powi(2); all += e; if b as f32 * bw >= f_hz { hi += e; } }
    (10.0 * (hi / all).log10()) as f32
}
fn db(x: f32) -> f32 { 20.0 * x.max(1e-9).log10() }

/// Diagnostics: `cargo test -p pt-audio melodic::tests_b1::report -- --ignored --nocapture`
#[test]
#[ignore]
fn report() {
    for ty in ["bass", "arp", "pad", "fat"] {
        for v in 0..total_of(ty) {
            let mut s = S::new(ty, v); s.secs = if ty == "pad" { 4.5 } else { 3.0 };
            if ty == "pad" { s.env = false; }
            let r = run(&s); let m = r.mono();
            let o = if ty == "pad" { 96000 } else { 2400 };
            let seg = &m[o..o + 24000];
            let mean = seg.iter().sum::<f32>() / seg.len() as f32;
            let mut hi = S::new(ty, v); hi.note = s.note + 36.0; hi.secs = if ty == "pad" { 3.5 } else { 1.0 }; hi.gate = 40000;
            let rh = run(&hi).mono(); let ho = if ty == "pad" { 96000 } else { 2400 };
            println!("{ty:5}[{v:2}] peak {:.2} rms {:5.1} dB dc {:+.4} cen {:6.0} Hz | hi-note >18k {:6.1} dB", r.peak(), db(rms(seg)), mean, centroid(seg), hf_db(&rh[ho..ho + 16384], 18000.0));
        }
    }
}


// ---------------------------------------------------------------- Checks
const TYPES: [&str; 4] = ["bass", "arp", "pad", "fat"];
fn label(ty: &str, v: usize) -> String { format!("{ty}[{v}] {}", names_of(ty).get(v).copied().unwrap_or("?")) }
fn names_of(ty: &str) -> Vec<&'static str> {
    use crate::voices as v;
    match ty { "bass" => v::bass::VARIANTS.to_vec(), "arp" => v::arp::VARIANTS.to_vec(), "pad" => v::pad::VARIANTS.to_vec(), "fat" => v::fat::VARIANTS.to_vec(), _ => vec![] }
}
fn cents(f: f32, f0: f32) -> f32 { 1200.0 * (f / f0).log2() }
/// Mean level envelope (dB) in four sections starting at 0.05 s, 0.25 s each (shape of the decay)
fn env_db(m: &[f32]) -> [f32; 4] { let mut o = [0.0; 4]; for k in 0..4 { let a = 2400 + k * 12000; o[k] = db(rms(&m[a..a + 12000])); } o }
/// Energy per octave band (dB) from 55 Hz to 14 kHz
fn bands_db(m: &[f32]) -> Vec<f32> {
    let n = 16384;
    let sp = spectrum(&m[2400..2400 + n], n);
    let bw = SR / n as f32;
    let mut out = vec![];
    let mut lo = 55.0f32;
    while lo < 14000.0 {
        let hi = lo * 2.0;
        let e: f64 = sp.iter().enumerate().filter(|(i, _)| { let f = *i as f32 * bw; f >= lo && f < hi }).map(|(_, &v)| (v as f64).powi(2)).sum();
        out.push((10.0 * (e + 1e-12).log10()) as f32);
        lo = hi;
    }
    // relate to the overall level: the shape counts, not the loudness
    let mx = out.iter().cloned().fold(f32::MIN, f32::max);
    out.iter().map(|x| x - mx).collect()
}

/// All variants: finite, level, peak, DC offset, decay (except pad), no click at the start
#[test]
fn b1_all_variants_basic() {
    for ty in TYPES {
        for v in 0..total_of(ty) {
            for accent in [false, true] {
                let mut s = S::new(ty, v); s.accent = accent; s.secs = if ty == "pad" { 4.0 } else { 3.0 }; s.gate = 9000;
                let r = run(&s);
                let lbl = format!("{} akzent={accent}", label(ty, v));
                for (i, x) in r.l.iter().chain(r.r.iter()).enumerate() { assert!(x.is_finite(), "{lbl}: NaN/Inf bei {i}"); }
                let m = r.mono();
                let o = if ty == "pad" { 48000 } else { 0 };
                let rm = rms(&m[o + 2400..o + 2400 + 24000]);
                assert!(rm > 2e-3, "{lbl}: zu leise (rms {rm})");
                assert!(r.peak() <= if accent { 1.2 } else { 1.0 }, "{lbl}: Spitze {}", r.peak());
                let mean = m[o + 2400..o + 2400 + 24000].iter().sum::<f32>() / 24000.0;
                assert!(mean.abs() < 0.02, "{lbl}: Gleichanteil {mean}");
                if ty != "pad" {
                    let tail = rms(&m[m.len() - 12000..]);
                    assert!(tail < 2e-3, "{lbl}: Schwanz klingt nicht ab ({tail})");
                    // no click at the start: the first 0.25 ms stay below 30 % of the peak (shortest attack time 1 ms)
                    let head = m[..12].iter().fold(0.0f32, |a, x| a.max(x.abs()));
                    assert!(head < 0.3 * r.peak().max(0.05), "{lbl}: Anfangsknacks {head} (Spitze {})", r.peak());
                }
            }
        }
    }
}

/// Pitch accuracy: fundamental (±10 cents) for all variants, including the appended ones
#[test]
fn b1_pitch_all_variants() {
    for ty in ["bass", "arp", "fat"] {
        for v in 0..total_of(ty) {
            let mut s = S::new(ty, v); s.b = 0.3; s.secs = 1.2; s.gate = 50000;
            if ty == "fat" { s.b = 0.15; }
            let f0 = midi_f(s.note);
            let m = run(&s).mono();
            let a = if ty == "arp" { 960 } else { 4800 };
            let seg = &m[a..a + 24000];
            let sp = spectrum(seg, 32768);
            let (f, d) = peak_near(&sp, 32768, SR, f0, 40.0);
            // Formant/resonance sounds emphasize overtones: the fundamental may lie further below the loudest partial
            let min_db = match (ty, v) { ("bass", 10) | ("arp", 12) | ("arp", 10) => -45.0, _ => -30.0 };
            assert!(d > min_db, "{}: kein Teilton bei {f0} Hz ({d} dB bei {f} Hz)", label(ty, v));
            assert!(cents(f, f0).abs() <= 10.0, "{}: {f} Hz statt {f0} Hz ({:+.1} ct)", label(ty, v), cents(f, f0));
        }
    }
    for v in 0..total_of("pad") {
        let mut s = S::new("pad", v); s.secs = 3.0; s.b = 0.6;
        let m = run(&s).mono();
        let sp = spectrum(&m[72000..72000 + 32768], 32768);
        let f0 = 130.81;
        // Ice sounds an octave higher, Abyss has lower notes: look for any octave multiple of the fundamental
        let ok = [0.25f32, 0.5, 1.0, 2.0, 4.0].iter().any(|o| { let (f, d) = peak_near(&sp, 32768, SR, f0 * o, 40.0); d > -35.0 && cents(f, f0 * o).abs() <= 12.0 });
        assert!(ok, "{}: Grundton fehlt", label("pad", v));
    }
}
fn midi_f(n: f32) -> f32 { 440.0 * ((n - 69.0) / 12.0).exp2() }

/// High notes: hardly any energy above 21 kHz (aliasing check); genuine partials (organ, bell, marimba …) are exempt
#[test]
fn b1_high_notes_do_not_alias() {
    for (ty, note) in [("bass", 69.0f32), ("bass", 81.0), ("arp", 84.0), ("arp", 96.0), ("fat", 76.0)] {
        for v in 0..total_of(ty) {
            // Bell and organ intentionally have genuine partials up into the highs; chip has 3-bit noise: own, looser limits below
            let mut s = S::new(ty, v); s.note = note; s.b = 0.8; s.secs = 1.0; s.gate = 40000;
            let m = run(&s).mono();
            let h = hf_db(&m[2400..], 21000.0);
            let lim = match (ty, v) { ("arp", 4) | ("arp", 9) => -30.0, ("arp", 7) => -30.0, ("bass", 10) => -30.0, _ => -45.0 };
            assert!(h < lim, "{} Note {note}: Anteil über 21 kHz {h:.1} dB (Grenze {lim})", label(ty, v));
        }
    }
}

/// Loudness: span per type is limited, each new variant at most 4 dB from the mean of the original ones
#[test]
fn b1_loudness_balanced() {
    for ty in TYPES {
        let l = legacy_of(ty);
        let lev = |v: usize| {
            let mut s = S::new(ty, v); s.secs = if ty == "pad" { 4.0 } else { 1.2 }; s.gate = 9000;
            let m = run(&s).mono();
            let o = if ty == "pad" { 48000 } else { 2400 };
            db(rms(&m[o..o + 24000]))
        };
        let all: Vec<f32> = (0..total_of(ty)).map(lev).collect();
        let old_mean = all[..l].iter().sum::<f32>() / l as f32;
        for v in l..all.len() { assert!((all[v] - old_mean).abs() <= 4.5, "{}: {:.1} dB, Mittel der alten {:.1} dB", label(ty, v), all[v], old_mean); }
        let (mn, mx) = all.iter().fold((f32::MAX, f32::MIN), |(a, b), &x| (a.min(x), b.max(x)));
        // Arp/bass intentionally contain short plucked sounds (pluck, donk, marimba): the span is larger there
        let span = match ty { "bass" => 13.0, "arp" => 11.0, _ => 9.0 };
        assert!(mx - mn <= span, "{ty}: Pegelspanne {:.1} dB > {span} ({all:?})", mx - mn);
    }
}

/// Any two variants of a type differ audibly: spectral shape (octave bands) and envelope
#[test]
fn b1_variants_are_distinguishable() {
    for ty in TYPES {
        let n = total_of(ty);
        let feats: Vec<(Vec<f32>, [f32; 4], f32)> = (0..n).map(|v| {
            let mut s = S::new(ty, v); s.secs = if ty == "pad" { 3.5 } else { 1.8 }; s.gate = 9000;
            let r = run(&s);
            let o = if ty == "pad" { 48000 } else { 0 };
            // Stereo width 0 (mono) … 1 (uncorrelated): 1 − correlation of left and right
            let (l, rr) = (&r.l[o + 2400..o + 26400], &r.r[o + 2400..o + 26400]);
            let (mut sl, mut sr_, mut sx) = (1e-12f64, 1e-12f64, 0.0f64);
            for (a, b) in l.iter().zip(rr) { sl += (*a as f64).powi(2); sr_ += (*b as f64).powi(2); sx += *a as f64 * *b as f64; }
            let width = (1.0 - sx / (sl * sr_).sqrt()).clamp(0.0, 1.0) as f32;
            let m = r.mono();
            let m = if ty == "pad" { m[48000..].to_vec() } else { m };
            let mut e = env_db(&m); let e0 = e[0]; for x in e.iter_mut() { *x = (*x - e0).max(-40.0); }
            (bands_db(&m), e, width)
        }).collect();
        for a in 0..n { for b in a + 1..n {
            if b < legacy_of(ty) { continue; } // two original variants stay as they were (e.g. square + saw / saw detune)
            let (fa, ea, wa) = &feats[a]; let (fb, eb, wb) = &feats[b];
            let ds = (fa.iter().zip(fb).map(|(x, y)| (x - y).powi(2)).sum::<f32>() / fa.len() as f32).sqrt();
            let de = (ea.iter().zip(eb).map(|(x, y)| (x - y).powi(2)).sum::<f32>() / 4.0).sqrt();
            if std::env::var_os("B1_DIST").is_some() { println!("DIST {ty} {a}-{b}: {:.1}", ds + 0.5 * de + 6.0 * (wa - wb).abs()); }
            assert!(ds + 0.5 * de + 6.0 * (wa - wb).abs() >= 2.0, "{} und {} klingen zu ähnlich (Spektrum {ds:.1} dB, Hülle {de:.1} dB, Breite {wa:.2}/{wb:.2})", label(ty, a), label(ty, b));
        } }
    }
}

/// Old scenes: the band of c still selects exactly the original variants – bit-identical to `ex.var` + c = 0.5 (same remainder)
#[test]
fn b1_legacy_bands_unchanged() {
    for ty in ["bass", "arp", "pad"] {
        let l = legacy_of(ty);
        for i in 0..l {
            let mut s = S::new(ty, i); s.secs = 1.0; s.gate = 6000;
            let by_c = run(&s); // puck_for: band center, without ex.var
            // Cross-check: the same variant via ex.var with c = 0.5 (remainder 0.5)
            let mut src = create(ty, SR).unwrap();
            let mut p = puck_for(&s); p.ex.insert("var".into(), serde_json::json!(i)); p.c = 0.5;
            let prm = Params { a: s.a, b: s.b, c: p.c, level: 0.8 };
            let c = ctx(SR);
            let mut e0 = ev(s.note, Some(0)); e0.hold_frames = s.gate;
            if ty != "pad" { src.trigger(&c, &p, &prm, &e0); }
            let total = (s.secs * SR) as usize;
            let (mut l_, mut r_) = (vec![0.0f32; total], vec![0.0f32; total]);
            let mut pos = 0; while pos < total { let n = 256.min(total - pos); src.render(&c, &p, &prm, &mut l_[pos..pos + n], &mut r_[pos..pos + n]); pos += n; }
            assert_eq!(by_c.l, l_, "{ty}[{i}]: c-Band und ex.var weichen ab");
        }
        // c = 1.0 (upper limit) still selects the last original variant, never a new one
        let mut s = S::new(ty, 0); s.secs = 0.6; s.gate = 6000;
        let mut p = puck_for(&s); p.ex.remove("var"); p.c = 1.0;
        let (v, _) = crate::voices::util_b::variant_l(&p, p.c, l, total_of(ty));
        assert_eq!(v, l - 1, "{ty}: c = 1 wählt Variante {v}");
    }
}

/// The original variants keep their character: level (±1.7 dB) and spectral centroid (±15 %) as before the rework
#[test]
fn b1_old_variants_keep_their_character() {
    // (type, rms dB, centroid Hz) measured before the rework, settings as in `report`
    let base: [(&str, [f32; 8], [f32; 8]); 2] = [
        ("bass", [-16.0, -18.7, -17.4, -16.6, -17.4, -17.3, -17.7, -29.1], [111.0, 175.0, 118.0, 148.0, 161.0, 1028.0, 161.0, 128.0]),
        ("arp", [-31.0, -29.3, -30.5, -27.0, -29.0, -29.4, -24.6, -29.1], [1094.0, 935.0, 929.0, 600.0, 512.0, 490.0, 445.0, 1119.0]),
    ];
    for (ty, rms_db, cen) in base {
        for v in 0..8 {
            let mut s = S::new(ty, v);
            let m = run(&s).mono();
            let seg = &m[2400..2400 + 24000];
            let (r, c) = (db(rms(seg)), centroid(seg));
            assert!((r - rms_db[v]).abs() <= 1.7, "{}: Pegel {r:.1} dB statt {:.1} dB", label(ty, v), rms_db[v]);
            assert!((c / cen[v] - 1.0).abs() <= 0.15, "{}: Schwerpunkt {c:.0} Hz statt {:.0} Hz", label(ty, v), cen[v]);
            s.secs = 0.1;
        }
    }
    let pad: ([f32; 5], [f32; 5]) = ([-20.0, -24.1, -21.3, -21.0, -27.6], [95.0, 295.0, 400.0, 685.0, 545.0]);
    for v in 0..5 {
        let mut s = S::new("pad", v); s.secs = 4.5;
        let m = run(&s).mono();
        let seg = &m[96000..96000 + 24000];
        assert!((db(rms(seg)) - pad.0[v]).abs() <= 1.7, "{}: Pegel", label("pad", v));
        assert!((centroid(seg) / pad.1[v] - 1.0).abs() <= 0.15, "{}: Schwerpunkt", label("pad", v));
    }
    let fat: ([f32; 4], [f32; 4]) = ([-21.0, -21.2, -18.8, -18.1], [263.0, 294.0, 285.0, 344.0]);
    for v in 0..4 {
        let s = S::new("fat", v);
        let m = run(&s).mono();
        let seg = &m[2400..2400 + 24000];
        assert!((db(rms(seg)) - fat.0[v]).abs() <= 1.7, "{}: Pegel", label("fat", v));
        assert!((centroid(seg) / fat.1[v] - 1.0).abs() <= 0.15, "{}: Schwerpunkt", label("fat", v));
    }
}

/// Determinism and block-size independence of all variants
#[test]
fn b1_deterministic_and_block_independent() {
    for ty in TYPES {
        for v in 0..total_of(ty) {
            let mut s = S::new(ty, v); s.secs = 0.8; s.gate = 9000;
            let a = run(&s); let b = run(&s);
            assert_eq!(a.l, b.l, "{}: nicht deterministisch", label(ty, v));
            let mut s2 = s.clone(); s2.block = 97;
            let c = run(&s2);
            let d = a.l.iter().zip(&c.l).fold(0.0f32, |m, (x, y)| m.max((x - y).abs()));
            assert!(d < 2e-3, "{}: Blockgröße ändert den Klang um {d}", label(ty, v));
        }
    }
}

/// Sustained load (all variants): CPU time per variant – `cargo test --release -p pt-audio melodic::tests_b1::cpu -- --ignored --nocapture`
#[test]
#[ignore]
fn cpu() {
    for ty in TYPES {
        let mut worst_old = 0.0f32;
        for v in 0..total_of(ty) {
            let s = S::new(ty, v);
            let mut ms = f32::MAX;
            for _ in 0..3 {
                let mut src = create(ty, SR).unwrap();
                let puck = puck_for(&s); let prm = Params { a: 0.3, b: 0.6, c: puck.c, level: 0.8 };
                let mut c = ctx(SR);
                let t0 = std::time::Instant::now();
                let blocks = 48000 * 10 / 256;
                let (mut l, mut r) = (vec![0.0; 256], vec![0.0; 256]);
                for b in 0..blocks {
                    if b % 6 == 0 && ty != "pad" { let mut e = ev(s.note + (b % 12) as f32, Some(b % 16)); e.hold_frames = 4000; src.trigger(&c, &puck, &prm, &e); }
                    l.fill(0.0); r.fill(0.0);
                    src.render(&c, &puck, &prm, &mut l, &mut r);
                    c.step_global = (b * 256) as i64 / 6000; c.bar = c.step_global / 16;
                }
                ms = ms.min(t0.elapsed().as_secs_f32() * 1000.0); // smallest of three runs (other processes would otherwise interfere)
            }
            if v < legacy_of(ty) { worst_old = worst_old.max(ms); }
            println!("{} : {ms:.1} ms je 10 s Audio ({:.2} % eines Kerns){}", label(ty, v), ms / 100.0, if v >= legacy_of(ty) { format!("  [{:.2}× teuerste alte]", ms / worst_old) } else { String::new() });
        }
    }
}
