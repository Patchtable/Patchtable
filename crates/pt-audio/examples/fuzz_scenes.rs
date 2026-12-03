//! QA: fuzz-like robustness tests.
//!
//!   cargo run --release -p pt-audio --example fuzz_scenes -- [--mode scenes|ptable|json|all] [--n 200] [--seed 1] [--out /tmp/qa/fuzz.json]
//!
//! * scenes: random tables (all types, controls 0/1, pattern length 2–64, cable cycles, many slaves, also uncleaned), rendered offline;
//!   checked: no panic, no NaN/Inf, peak limited, run time.
//! * ptable: damage valid .ptbl files (bit flips, truncation, length fields, insertion, duplication) and load them – must never
//!   panic or hang; loaded tables are rendered briefly.
//! * json: damage HTML JSON scenes (v4) character by character and import them.
//! Before every load attempt the case is in /tmp/qa/current_case.bin (for crashes that no catch_unwind catches: memory bombs, stack overflow).
#[path = "common/mod.rs"]
mod common;

use common::*;
use pt_audio::export::{render_scene, RenderOptions};
use pt_core::{catalog, format, legacy, templates, Scene};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::Mutex;
use std::time::Instant;

static LAST_PANIC: Mutex<String> = Mutex::new(String::new());
/// counter of all panics (also those that the engine catches itself and reports as the event `Fault`)
static PANICS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

#[derive(Default)]
struct Stats { cases: usize, panics: BTreeMap<String, (usize, String)>, nonfinite: Vec<String>, loud: Vec<String>, slow: Vec<String>, load_ok: usize, load_err: usize }
impl Stats {
    fn panic(&mut self, case: String) {
        let site = LAST_PANIC.lock().unwrap().clone();
        let e = self.panics.entry(site).or_insert((0, case.clone()));
        e.0 += 1;
    }
}

fn guarded<T>(f: impl FnOnce() -> T) -> Result<T, ()> { catch_unwind(AssertUnwindSafe(f)).map_err(|_| ()) }

fn render_checked(st: &mut Stats, label: String, scene: &Scene, bars: u32) {
    let t0 = Instant::now();
    let o = RenderOptions { bars, tail_secs: 0.3, ..Default::default() };
    let before = PANICS.load(std::sync::atomic::Ordering::Relaxed);
    match guarded(|| render_scene(scene, &o)) {
        Err(()) => st.panic(label),
        Ok(r) => {
            // the engine catches panics of voices/effects (source muted): still count it as a finding
            if PANICS.load(std::sync::atomic::Ordering::Relaxed) != before { st.panic(format!("{label} (von der Engine abgefangen)")); }
            let bad = r.l.iter().chain(r.r.iter()).filter(|v| !v.is_finite()).count();
            if bad > 0 { st.nonfinite.push(format!("{label}: {bad} NaN/Inf")); }
            let pk = r.peak();
            if pk > 3.0 { st.loud.push(format!("{label}: Spitze {pk:.2}")); }
            let dt = t0.elapsed().as_secs_f64();
            // time per audio second > 1.0 = slower than real time (offline!)
            if dt > r.seconds() * 1.0 + 1.0 { st.slow.push(format!("{label}: {dt:.1}s für {:.1}s Audio (langsamer als Echtzeit)", r.seconds())); }
        }
    }
}

fn mutate(bytes: &[u8], rng: &mut Rng) -> Vec<u8> {
    let mut b = bytes.to_vec();
    if b.is_empty() { return b; }
    let pos = |rng: &mut Rng, len: usize| -> usize { if rng.chance(0.35) { rng.below(len.min(96)) } else { rng.below(len) } };
    match rng.below(8) {
        0 => { for _ in 0..rng.range(1, 8) { let p = pos(rng, b.len()); b[p] ^= 1 << rng.below(8); } }
        1 => { let p = rng.below(b.len()); b.truncate(p); }
        2 => { let p = pos(rng, b.len()); let n = rng.range(1, 64).min(b.len() - p); for x in &mut b[p..p + n] { *x = 0; } }
        3 => { let p = pos(rng, b.len().saturating_sub(4).max(1)); let v = *rng.pick(&[0xFFu8, 0x7F, 0x80, 0x00]); for k in 0..4.min(b.len() - p) { b[p + k] = v; } }
        4 => { let p = rng.below(b.len()); let n = rng.range(1, 32); for _ in 0..n { b.insert(p, rng.below(256) as u8); } }
        5 => { let p = rng.below(b.len()); let n = rng.range(1, 256).min(b.len() - p); let seg = b[p..p + n].to_vec(); let q = rng.below(b.len()); for (k, x) in seg.into_iter().enumerate() { b.insert(q + k, x); } }
        6 => { for _ in 0..rng.range(1, 200) { let p = rng.below(b.len()); b[p] = rng.below(256) as u8; } }
        _ => { let p = pos(rng, b.len()); b.drain(p..(p + rng.range(1, 128)).min(b.len())); }
    }
    b
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (mut mode, mut n, mut seed, mut out) = ("all".to_string(), 200usize, 1u64, "/tmp/qa/fuzz.json".to_string());
    let mut only_case: Option<usize> = None;
    let mut i = 0;
    while i < a.len() { match a[i].as_str() { "--mode" => { mode = a[i + 1].clone(); i += 1; } "--n" => { n = a[i + 1].parse().unwrap(); i += 1; } "--seed" => { seed = a[i + 1].parse().unwrap(); i += 1; } "--out" => { out = a[i + 1].clone(); i += 1; } "--case" => { only_case = a[i + 1].parse().ok(); i += 1; } _ => {} } i += 1; }
    std::panic::set_hook(Box::new(|info| {
        let loc = info.location().map(|l| format!("{}:{}", l.file(), l.line())).unwrap_or_default();
        let msg = info.payload().downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| info.payload().downcast_ref::<String>().cloned()).unwrap_or_default();
        // first frame from the project (pt_audio/pt_core) → the actual location of the finding
        let bt = std::backtrace::Backtrace::force_capture().to_string();
        let mut here = String::new();
        let lines: Vec<&str> = bt.lines().collect();
        for (i, l) in lines.iter().enumerate() {
            if (l.contains("pt_audio::") || l.contains("pt_core::")) && !l.contains("render_demo") && !l.contains("fuzz_scenes::") {
                here = format!("{} @ {}", l.trim(), lines.get(i + 1).map(|x| x.trim()).unwrap_or(""));
                break;
            }
        }
        PANICS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        *LAST_PANIC.lock().unwrap() = format!("{loc}: {msg}  [{here}]");
    }));
    std::fs::create_dir_all("/tmp/qa").ok();
    let want = |m: &str| mode == "all" || mode == m;
    let mut report = json!({});

    // ------------------------------------------------------------------------------------ Gezielte Reproduktionen bekannter Funde
    if mode == "repro" {
        let mut st = Stats::default();
        // F1: sample puck, round-robin with a very narrow range → clamp(min > max) in voices/sample.rs (trigger)
        for (name, kv) in [
            ("sample sm_rr=8, sm_start=0.5, sm_end=0.5", vec![("sm_rr", json!(8)), ("sm_start", json!(0.5)), ("sm_end", json!(0.5))]),
            ("sample sm_rr=7, sm_end=0 (Fund seed 9000147)", vec![("sm_rr", json!(7)), ("sm_end", json!(0.0)), ("sm_rnd", json!(1.0))]),
            ("sample sm_rr=8", vec![("sm_rr", json!(8))]),
            ("sample sm_rnd=1, sm_start=0.9, sm_end=0.9", vec![("sm_rnd", json!(1.0)), ("sm_start", json!(0.9)), ("sm_end", json!(0.9))]),
            ("sample sm_start=1, sm_end=1", vec![("sm_start", json!(1.0)), ("sm_end", json!(1.0))]),
            ("sample sm_lstart/lend extrem", vec![("sm_lstart", json!(0.99)), ("sm_lend", json!(0.0)), ("sm_loop", json!(true))]),
        ] {
            let mut sc = base_scene("repro");
            let id = sc.add_puck("sample", 0.0, 0.0);
            { let p = sc.puck_mut(id).unwrap(); p.to = pt_core::Target::Master; p.steps = Some(vec![true; 16]); for (k, v) in kv { p.ex.insert(k.into(), v); } }
            sc.sync_master();
            st.cases += 1;
            render_checked(&mut st, format!("F1 {name}"), &sc, 2);
        }
        report["repro"] = stats_json(&st);
        print_stats("repro", &st);
    }

    // ------------------------------------------------------------------------------------ Szenen
    if want("scenes") {
        let mut st = Stats::default();
        let t0 = Instant::now();
        for k in 0..n {
            if only_case.map_or(false, |c| c != k) { continue; }
            let s = seed * 1_000_003 + k as u64;
            let mut rng = Rng::new(s);
            let count = *rng.pick(&[3usize, 8, 15, 30, 60]);
            let extreme = k % 2 == 0;
            let manual = k % 3 != 0;
            let mut scene = random_scene(&mut rng, count, extreme, manual);
            // additional cases: many slaves, cycles
            if k % 7 == 0 { for q in 0..12 { let id = scene.add_puck("bus", 0.0, 0.0); scene.puck_mut(id).unwrap().slot = Some(2 + (q % 8) as u8); } }
            if k % 11 == 0 {
                // Kabelzyklus fx → fx → fx → erster
                let fx: Vec<u32> = scene.pucks.iter().filter(|p| catalog::is_fx(&p.ty)).map(|p| p.id).collect();
                for (j, id) in fx.iter().enumerate() { let nxt = fx[(j + 1) % fx.len()]; scene.puck_mut(*id).unwrap().to = pt_core::Target::Puck(nxt); }
            }
            if only_case.is_some() { for p in scene.pucks.iter().filter(|p| p.ty == "sample") { eprintln!("sample-Puck {}: a={} b={} c={} len={} steps={:?} notes={:?} to={:?} ex={}", p.id, p.a, p.b, p.c, p.len, p.steps, p.notes, p.to, serde_json::to_string(&p.ex).unwrap()); } }
            st.cases += 1;
            let label = format!("scenes seed={s} (roh, {} Pucks, extrem={extreme}, manuell={manual})", scene.pucks.len());
            render_checked(&mut st, label.clone(), &scene, 2 + (k % 3) as u32);
            // cleaned version (this is how the table comes from file/UI)
            let mut clean = scene.clone();
            let _ = guarded(|| clean.sanitize());
            render_checked(&mut st, label.replace("roh", "bereinigt"), &clean, 2);
            if k % 25 == 0 { eprintln!("scenes {k}/{n}  Panics {}  NaN {}  laut {}  langsam {}  ({:.0}s)", st.panics.values().map(|p| p.0).sum::<usize>(), st.nonfinite.len(), st.loud.len(), st.slow.len(), t0.elapsed().as_secs_f64()); }
        }
        // special cases: empty table, master only, length 2 and 64 with all steps, all 48 types in one table, pucks on top of each other
        let mut specials: Vec<(String, Scene)> = vec![("leer".into(), templates::empty())];
        for len in [2u8, 64] { let mut s = base_scene("len"); for ty in catalog::type_ids().into_iter().filter(|t| catalog::has_pattern(t)) { let id = s.add_puck(ty, 0.0, 0.0); let p = s.puck_mut(id).unwrap(); p.len = len; p.steps = Some(vec![true; len as usize]); p.to = pt_core::Target::Master; } s.sync_master(); specials.push((format!("alle Muster voll, Länge {len}"), s)); }
        { let mut s = base_scene("alle"); for ty in catalog::type_ids().into_iter().filter(|t| *t != "master") { let id = s.add_puck(ty, 0.0, 0.0); s.puck_mut(id).unwrap().to = pt_core::Target::Auto; } s.manual_cables = false; s.sync_master(); specials.push(("alle 48 Typen auf einem Punkt (Auto-Kabel)".into(), s)); }
        { let mut s = base_scene("ext"); for ty in catalog::type_ids().into_iter().filter(|t| *t != "master") { let id = s.add_puck(ty, 0.0, 0.0); let p = s.puck_mut(id).unwrap(); p.a = 1.0; p.b = 1.0; p.c = 1.0; p.level = 1.2; p.to = pt_core::Target::Master; } s.sync_master(); s.master.a = 1.0; s.master.b = 1.0; specials.push(("alle Typen a=b=c=1, Pegel 1,2, Tempo max".into(), s)); }
        { let mut s = base_scene("ext0"); for ty in catalog::type_ids().into_iter().filter(|t| *t != "master") { let id = s.add_puck(ty, 0.0, 0.0); let p = s.puck_mut(id).unwrap(); p.a = 0.0; p.b = 0.0; p.c = 0.0; p.to = pt_core::Target::Master; } s.sync_master(); s.master.a = 0.0; s.master.b = 0.0; specials.push(("alle Typen a=b=c=0, Tempo min".into(), s)); }
        for (name, s) in specials { st.cases += 1; render_checked(&mut st, format!("Sonderfall: {name}"), &s, 4); }
        report["scenes"] = stats_json(&st);
        print_stats("scenes", &st);
    }

    // ------------------------------------------------------------------------------------ .ptbl
    if want("ptable") {
        let mut st = Stats::default();
        let mut sources: Vec<Vec<u8>> = vec![];
        for id in templates::ids() { if let Some(s) = templates::build(id) { if let Ok(b) = format::save_bytes(&s, &format::SaveOptions::default()) { sources.push(b); } } }
        for k in 0..6 { let s = random_scene(&mut Rng::new(77 + k), 25, k % 2 == 0, true); let mut s2 = s; s2.sanitize(); if let Ok(b) = format::save_bytes(&s2, &format::SaveOptions::default()) { sources.push(b); } }
        // scene with an embedded sample
        { let mut s = base_scene("mit Sample"); let id = s.add_puck("sample", 0.0, 0.0); s.puck_mut(id).unwrap().to = pt_core::Target::Master;
          s.puck_mut(id).unwrap().sample = Some("eigen".into());
          s.samples.insert("eigen".into(), pt_core::SampleData { name: "eigen".into(), sample_rate: 44100, channels: 1, data: (0..4410).map(|i| (i as f32 * 0.05).sin() * 0.5).collect() });
          if let Ok(b) = format::save_bytes(&s, &format::SaveOptions::default()) { sources.push(b); } }
        // basic check: intact files must load
        for (i, b) in sources.iter().enumerate() { if guarded(|| format::load_bytes(b)).map_or(true, |r| r.is_err()) { st.nonfinite.push(format!("Quelldatei {i} lädt unbeschädigt nicht!")); } }
        let t0 = Instant::now();
        for k in 0..n * 10 {
            let s = seed * 7919 + k as u64;
            let mut rng = Rng::new(s);
            let src = &sources[rng.below(sources.len())];
            let mut data = mutate(src, &mut rng);
            if rng.chance(0.3) { data = mutate(&data, &mut rng); }
            std::fs::write("/tmp/qa/current_case.bin", &data).ok();
            st.cases += 1;
            let label = format!("ptable seed={s} ({} Bytes)", data.len());
            let t = Instant::now();
            match guarded(|| format::load_bytes(&data)) {
                Err(()) => st.panic(label.clone()),
                Ok(Err(_)) => st.load_err += 1,
                Ok(Ok(l)) => { st.load_ok += 1; render_checked(&mut st, label.clone(), &l.scene, 1); }
            }
            // load_any (also detects JSON) and peek
            if guarded(|| { let _ = format::peek(&data); let _ = format::load_any(&data, &legacy::BuiltinHook); }).is_err() { st.panic(format!("{label} (peek/load_any)")); }
            if t.elapsed().as_secs_f64() > 3.0 { st.slow.push(format!("{label}: {:.1}s zum Laden", t.elapsed().as_secs_f64())); }
            if k % 500 == 0 { eprintln!("ptable {k}/{}  ok {} Fehler {} Panics {}  ({:.0}s)", n * 10, st.load_ok, st.load_err, st.panics.values().map(|p| p.0).sum::<usize>(), t0.elapsed().as_secs_f64()); }
        }
        // truncation at every position (first file, every 7th position) and all single-bit flips of the first 200 bytes
        let b0 = &sources[0];
        for cut in (0..b0.len()).step_by(7) { st.cases += 1; if guarded(|| format::load_bytes(&b0[..cut])).is_err() { st.panic(format!("ptable abgeschnitten bei {cut} von {}", b0.len())); } }
        for p in 0..200.min(b0.len()) { for bit in 0..8 { let mut d = b0.clone(); d[p] ^= 1 << bit; st.cases += 1;
            match guarded(|| format::load_bytes(&d)) { Err(()) => st.panic(format!("ptable Bit {bit} an Byte {p}")), Ok(Ok(l)) => { st.load_ok += 1; let _ = l; } Ok(Err(_)) => st.load_err += 1 } } }
        report["ptable"] = stats_json(&st);
        print_stats("ptable", &st);
    }

    // ------------------------------------------------------------------------------------ model (behind the checksum)
    // structure-aware: damage the JSON of the model, rebuild checksums and zlib correctly → reaches parsing, `sanitize` and the engine
    if want("model") {
        let mut st = Stats::default();
        let mut models: Vec<Value> = vec![];
        for id in templates::ids() { if let Some(sc) = templates::build(id) { models.push(serde_json::to_value(&sc).unwrap()); } }
        for k in 0..6 { let mut sc = random_scene(&mut Rng::new(55 + k), 25, k % 2 == 0, true); sc.sanitize(); models.push(serde_json::to_value(&sc).unwrap()); }
        { // basic check: an undamaged model in the self-built container must load
            let json = models[0].to_string().into_bytes();
            let data = build_ptable(&[(*b"MODL", zlib_store(&json))], 1);
            match format::load_bytes(&data) { Ok(_) => eprintln!("model: Grundprobe ok"), Err(e) => { eprintln!("model: Grundprobe FEHLER: {e}"); st.nonfinite.push(format!("Grundprobe des Modell-Fuzzers: {e}")); } }
        }
        let t0 = Instant::now();
        for k in 0..n * 10 {
            let s = seed * 15485863 + k as u64;
            let mut rng = Rng::new(s);
            let mut v = models[rng.below(models.len())].clone();
            let nn = count_nodes(&v) as f32; let want_mut = rng.range(1, 4) as f32; fuzz_value_p(&mut v, &mut rng, 0, want_mut / nn);
            let json = v.to_string().into_bytes();
            let mut chunks: Vec<([u8; 4], Vec<u8>)> = vec![(*b"MODL", zlib_store(&json))];
            if rng.chance(0.5) { chunks.push((*b"SMPL", smpl_payload(&mut rng))); }
            if rng.chance(0.3) { let mut m = br#"{"name":"x","author":"y","tags":["a","b"],"created":1,"modified":2,"app":"z"}"#.to_vec(); if rng.chance(0.5) { m = mutate(&m, &mut rng); } chunks.push((*b"META", m)); }
            if rng.chance(0.3) { let mut t = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]; for _ in 0..rng.below(100) { t.push(rng.below(256) as u8); } chunks.push((*b"THMB", t)); }
            if rng.chance(0.1) { chunks.push((*b"XXXX", vec![1, 2, 3])); }
            let data = build_ptable(&chunks, 1);
            std::fs::write("/tmp/qa/current_case.bin", &data).ok();
            st.cases += 1;
            let label = format!("model seed={s}");
            match guarded(|| format::load_bytes(&data)) {
                Err(()) => st.panic(label.clone()),
                Ok(Err(_)) => st.load_err += 1,
                Ok(Ok(l)) => { st.load_ok += 1; render_checked(&mut st, label.clone(), &l.scene, 1);
                    // and save + load again
                    if guarded(|| { let b = format::save_bytes(&l.scene, &format::SaveOptions::default()); if let Ok(b) = b { let _ = format::load_bytes(&b); } }).is_err() { st.panic(format!("{label} (erneut speichern/laden)")); } }
            }
            if k % 500 == 0 { eprintln!("model {k}/{}  ok {} Fehler {} Panics {}  ({:.0}s)", n * 10, st.load_ok, st.load_err, st.panics.values().map(|p| p.0).sum::<usize>(), t0.elapsed().as_secs_f64()); }
        }
        report["model"] = stats_json(&st);
        print_stats("model", &st);
    }

    // ------------------------------------------------------------------------------------ JSON (HTML-Szenen)
    if want("json") {
        let mut st = Stats::default();
        let mut sources: Vec<String> = vec![];
        for id in templates::ids() { if let Some(v) = templates::to_v4(id) { sources.push(v.to_string()); } }
        for k in 0..4 { let mut s = random_scene(&mut Rng::new(31 + k), 20, true, true); s.sanitize(); if let Ok(v) = legacy::export_v4(&s) { sources.push(v.to_string()); } }
        let t0 = Instant::now();
        for k in 0..n * 10 {
            let s = seed * 104729 + k as u64;
            let mut rng = Rng::new(s);
            let src = sources[rng.below(sources.len())].clone();
            let mut bytes = src.into_bytes();
            match rng.below(5) {
                0 => { for _ in 0..rng.range(1, 6) { let p = rng.below(bytes.len()); bytes[p] = *rng.pick(b"{}[]\":,0123456789-.eE nulltruefalse\\"); } }
                1 => { let p = rng.below(bytes.len()); bytes.truncate(p); }
                2 => { let p = rng.below(bytes.len()); let n = rng.range(1, 40).min(bytes.len() - p); bytes.drain(p..p + n); }
                3 => { // replace numbers with extreme values
                    let mut t = String::from_utf8_lossy(&bytes).to_string();
                    let ext = *rng.pick(&["1e308", "-1e308", "99999999999", "-1", "0", "1e-320", "4294967296", "-9007199254740993", "null", "\"x\"", "[]", "{}"]);
                    let idxs: Vec<usize> = t.match_indices(|c: char| c.is_ascii_digit()).map(|(i, _)| i).collect();
                    for _ in 0..rng.range(1, 5) { if idxs.is_empty() { break; } let i = *rng.pick(&idxs); if t.is_char_boundary(i) && t.is_char_boundary(i + 1) { t.replace_range(i..i + 1, ext); } }
                    bytes = t.into_bytes(); }
                _ => { let v: Result<Value, _> = serde_json::from_slice(&bytes);
                    if let Ok(mut v) = v { fuzz_value(&mut v, &mut rng, 0); bytes = v.to_string().into_bytes(); } }
            }
            std::fs::write("/tmp/qa/current_case.json", &bytes).ok();
            st.cases += 1;
            let label = format!("json seed={s}");
            match guarded(|| format::load_any(&bytes, &legacy::BuiltinHook)) {
                Err(()) => st.panic(label.clone()),
                Ok(Err(_)) => st.load_err += 1,
                Ok(Ok(l)) => { st.load_ok += 1; render_checked(&mut st, label.clone(), &l.scene, 1); }
            }
            if k % 500 == 0 { eprintln!("json {k}/{}  ok {} Fehler {} Panics {}  ({:.0}s)", n * 10, st.load_ok, st.load_err, st.panics.values().map(|p| p.0).sum::<usize>(), t0.elapsed().as_secs_f64()); }
        }
        report["json"] = stats_json(&st);
        print_stats("json", &st);
    }
    write_json(std::path::Path::new(&out), &report);
}

fn crc32(parts: &[&[u8]]) -> u32 {
    let mut c = 0xFFFF_FFFFu32;
    for p in parts { for &b in *p { c ^= b as u32; for _ in 0..8 { c = if c & 1 != 0 { (c >> 1) ^ 0xEDB8_8320 } else { c >> 1 }; } } }
    !c
}
/// zlib stream from stored (uncompressed) blocks
fn zlib_store(data: &[u8]) -> Vec<u8> {
    let mut o = vec![0x78, 0x01];
    let mut chunks: Vec<&[u8]> = data.chunks(65535).collect();
    if chunks.is_empty() { chunks.push(&[]); }
    let n = chunks.len();
    for (i, c) in chunks.into_iter().enumerate() {
        o.push(if i + 1 == n { 1 } else { 0 });
        o.extend_from_slice(&(c.len() as u16).to_le_bytes());
        o.extend_from_slice(&(!(c.len() as u16)).to_le_bytes());
        o.extend_from_slice(c);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &x in data { a = (a + x as u32) % 65521; b = (b + a) % 65521; }
    o.extend_from_slice(&((b << 16) | a).to_be_bytes());
    o
}
fn build_ptable(chunks: &[([u8; 4], Vec<u8>)], version: u16) -> Vec<u8> {
    let mut o = b"PTBL".to_vec();
    o.extend_from_slice(&version.to_le_bytes()); o.extend_from_slice(&0u16.to_le_bytes());
    o.extend_from_slice(&(chunks.len() as u32).to_le_bytes());
    for (t, p) in chunks {
        o.extend_from_slice(t); o.extend_from_slice(&(p.len() as u32).to_le_bytes());
        o.extend_from_slice(&crc32(&[t, p]).to_le_bytes()); o.extend_from_slice(p);
    }
    o
}
fn smpl_payload(rng: &mut Rng) -> Vec<u8> {
    let key = b"eigen"; let name = b"Name";
    let mut v = vec![key.len() as u8]; v.extend_from_slice(key);
    v.extend_from_slice(&(name.len() as u16).to_le_bytes()); v.extend_from_slice(name);
    let rate = *rng.pick(&[44100u32, 48000, 8000, 999, 384001, 0, u32::MAX]);
    v.extend_from_slice(&rate.to_le_bytes());
    v.push(*rng.pick(&[1u8, 2, 0, 3, 8, 9, 255]));
    let fmt = *rng.pick(&[0u8, 1, 2]); v.push(fmt);
    let n = rng.below(2000);
    for _ in 0..n { match fmt { 1 => v.extend_from_slice(&((rng.below(65536) as i32 - 32768) as i16).to_le_bytes()),
        _ => v.extend_from_slice(&f32::from_bits(rng.next_u64() as u32).to_le_bytes()) } }
    if rng.chance(0.3) { v.push(7); }
    v
}

/// randomly replace values in the JSON tree with foreign types/extreme values
fn fuzz_value(v: &mut Value, rng: &mut Rng, depth: usize) { fuzz_value_p(v, rng, depth, 0.06) }
fn count_nodes(v: &Value) -> usize { 1 + match v { Value::Array(a) => a.iter().map(count_nodes).sum(), Value::Object(m) => m.values().map(count_nodes).sum(), _ => 0 } }
fn fuzz_value_p(v: &mut Value, rng: &mut Rng, depth: usize, p: f32) {
    if depth > 12 { return; }
    if rng.chance(p) {
        *v = match rng.below(9) { 0 => Value::Null, 1 => json!(1e308), 2 => json!(-1), 3 => json!("text"), 4 => json!([]), 5 => json!({}), 6 => json!(true), 7 => json!(4294967296u64), _ => json!(0.5) };
        return;
    }
    match v {
        Value::Array(a) => { if rng.chance(p / 2.0) && !a.is_empty() { let i = rng.below(a.len()); a.remove(i); } for x in a.iter_mut() { fuzz_value_p(x, rng, depth + 1, p); } }
        Value::Object(m) => { if rng.chance(p / 2.0) && !m.is_empty() { let k = m.keys().nth(rng.below(m.len())).cloned().unwrap(); m.remove(&k); } for (_, x) in m.iter_mut() { fuzz_value_p(x, rng, depth + 1, p); } }
        _ => {}
    }
}

fn stats_json(st: &Stats) -> Value {
    json!({
        "cases": st.cases, "load_ok": st.load_ok, "load_err": st.load_err,
        "panics": st.panics.iter().map(|(k, v)| json!({ "site": k, "count": v.0, "first_case": v.1 })).collect::<Vec<_>>(),
        "nonfinite": st.nonfinite, "loud": st.loud, "slow": st.slow,
    })
}
fn print_stats(name: &str, st: &Stats) {
    println!("== {name}: {} Fälle, geladen {} / abgelehnt {}", st.cases, st.load_ok, st.load_err);
    println!("   Panics: {}", st.panics.len());
    for (k, v) in &st.panics { println!("     {}x  {k}\n         erster Fall: {}", v.0, v.1); }
    println!("   NaN/Inf: {}  laut (>3): {}  langsam: {}", st.nonfinite.len(), st.loud.len(), st.slow.len());
    for x in st.nonfinite.iter().take(8) { println!("     NaN: {x}"); }
    for x in st.loud.iter().take(8) { println!("     laut: {x}"); }
    for x in st.slow.iter().take(8) { println!("     langsam: {x}"); }
}
