//! Performance measurement of the audio engine (offline, like the audio thread: fixed-size blocks, no device).
//!   cargo run --release -p pt-audio --example perf -- [template=techno] [seconds=20] [block size=256] [quality 0|1|2=2]
//! With the environment variable PERF_IDLE=1 the transport stays stopped (idle load).
//! Prints: real-time factor (audio seconds per compute second) and CPU load in % for 1 thread and several threads, then
//! per puck the time saved when it is missing ("cost" in percent of the total time). The numbers only apply to this machine.
use pt_audio::engine::Synth;
use pt_core::Scene;
use std::time::Instant;

fn run(scene: &Scene, secs: f32, block: usize, threads: usize) -> f64 {
    let sr = 48000.0f32;
    let (mut syn, _sh) = Synth::standalone(sr);
    syn.set_realtime(true);
    pt_audio::pool::set_threads(threads);
    syn.set_parallel(threads > 1);
    syn.set_scene(scene);
    syn.set_playing(std::env::var("PERF_IDLE").is_err());
    let mut l = vec![0.0f32; block];
    let mut r = vec![0.0f32; block];
    // Warm run (envelopes, caches), then measure; best of three runs to guard against outliers
    for _ in 0..(sr as usize / block) { syn.process(&mut l, &mut r); }
    let blocks = (secs * sr) as usize / block;
    let mut best = f64::MAX;
    for _ in 0..3 {
        let t = Instant::now();
        for _ in 0..blocks { syn.process(&mut l, &mut r); std::hint::black_box((&l, &r)); }
        best = best.min(t.elapsed().as_secs_f64());
    }
    best / (blocks * block) as f64 * sr as f64 // compute seconds per audio second = CPU share
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let id = a.get(1).map(|s| s.as_str()).unwrap_or("techno");
    let secs: f32 = a.get(2).and_then(|s| s.parse().ok()).unwrap_or(20.0);
    let block: usize = a.get(3).and_then(|s| s.parse().ok()).unwrap_or(256);
    if let Some(q) = a.get(4).and_then(|s| s.parse::<u8>().ok()) { pt_audio::dsp::set_quality(q); }
    let ids = pt_core::templates::ids();
    let id = if ids.contains(&id) { id.to_string() } else { ids.first().map(|s| s.to_string()).unwrap_or_default() };
    let scene = pt_core::templates::build(&id).expect("Vorlage");
    println!("Vorlage {id}: {} Pucks, Block {block}, {secs} s, Qualität {}", scene.pucks.len(), pt_audio::dsp::quality());
    if std::env::var("PERF_PROFILE").is_ok() { // single run only (for valgrind --tool=callgrind)
        run(&scene, secs, block, 1);
        return;
    }
    for t in [1usize, 2, 4] {
        let c = run(&scene, secs, block, t);
        println!("  {t} Thread(s): CPU {:5.1} %  (Echtzeitfaktor {:5.1}x)", c * 100.0, 1.0 / c);
    }
    // Per-node measurement (the engine times each node itself when multi-core mode is enabled)
    let (mut syn, _sh) = Synth::standalone(48000.0);
    syn.set_realtime(true);
    pt_audio::pool::set_threads(1);
    syn.set_scene(&scene);
    syn.set_playing(true);
    let (mut l, mut r) = (vec![0.0f32; block], vec![0.0f32; block]);
    let blocks = (secs * 48000.0) as usize / block;
    let mut sum = std::collections::BTreeMap::<pt_core::PuckId, (String, f64)>::new();
    for i in 0..blocks {
        syn.process(&mut l, &mut r);
        if i > 48000 / block {
            for (id, ty, ns) in syn.node_costs() { let e = sum.entry(id).or_insert((ty, 0.0)); e.1 += ns as f64; }
        }
    }
    let n = (blocks - 48000 / block - 1).max(1) as f64;
    let total: f64 = sum.values().map(|v| v.1 / n).sum();
    println!("Rechenzeit je Puck (µs je internem Block von 64 Frames; Anteil an der Summe der Knoten):");
    let mut rows: Vec<_> = sum.into_iter().map(|(id, (ty, t))| (ty, id, t / n)).collect();
    rows.sort_by(|x, y| y.2.partial_cmp(&x.2).unwrap());
    for (ty, id, ns) in rows { println!("  {ty:<12} #{id:<3} {:7.1} µs  {:5.1} %", ns / 1000.0, ns / total.max(1.0) * 100.0); }
    println!("  Summe der Knoten: {:.1} µs je Block ({:.1} % der Echtzeit)", total / 1000.0, total / (64.0 / 48000.0 * 1e9) * 100.0);
}
