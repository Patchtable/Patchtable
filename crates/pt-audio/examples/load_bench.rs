//! QA: engine CPU load as a real-time factor (release). Per template, large tables (60/120 pucks) and per puck type.
//!
//!   cargo run --release -p pt-audio --example load_bench -- [--secs 6] [--out /tmp/qa/last.json]
//!
//! Measured with `Synth::standalone` in real-time mode (FTZ on), block size 256 frames (typical buffer). Load = compute time
//! divided by audio time (1.0 = one full core). The measurement is noisy when other programs are building on the machine.
#[path = "common/mod.rs"]
mod common;

use common::*;
use pt_audio::engine::Synth;
use pt_core::{catalog, templates, Scene, Target};
use serde_json::{json, Value};
use std::time::Instant;

const SR: f32 = 48000.0;
const BLK: usize = 256;

struct Load { load: f64, p99: f64, worst: f64 }

/// Renders `secs` seconds of audio; returns load (compute time/audio time), 99th percentile and worst block (as a fraction of the block duration)
fn measure(scene: &Scene, secs: f32) -> Load {
    let (mut syn, _sh) = Synth::standalone(SR);
    syn.set_realtime(true);
    syn.set_scene(scene);
    syn.set_playing(true);
    let (mut l, mut r) = (vec![0.0f32; BLK], vec![0.0f32; BLK]);
    // Warm-up (voices, reverb buffers, loading processes)
    for _ in 0..((SR * 1.5) as usize / BLK) { syn.process(&mut l, &mut r); }
    let blocks = (SR * secs) as usize / BLK;
    let mut times = Vec::with_capacity(blocks);
    let t_all = Instant::now();
    for _ in 0..blocks { let t = Instant::now(); syn.process(&mut l, &mut r); times.push(t.elapsed().as_secs_f64()); }
    let total = t_all.elapsed().as_secs_f64();
    let dur = BLK as f64 / SR as f64;
    times.sort_by(|a, b| a.partial_cmp(b).unwrap());
    Load { load: total / (blocks as f64 * dur), p99: times[(times.len() as f64 * 0.99) as usize] / dur, worst: times[times.len() - 1] / dur }
}
fn best_of(scene: &Scene, secs: f32, reps: usize) -> Load {
    let mut best: Option<Load> = None;
    for _ in 0..reps { let m = measure(scene, secs); if best.as_ref().map_or(true, |b| m.load < b.load) { best = Some(m); } }
    best.unwrap()
}
fn j(l: &Load) -> Value { json!({ "load_pct": (l.load * 1000.0).round() / 10.0, "rt_factor": (1.0 / l.load * 10.0).round() / 10.0, "p99_block_pct": (l.p99 * 1000.0).round() / 10.0, "worst_block_pct": (l.worst * 1000.0).round() / 10.0 }) }

/// 8 instances of one type (sources directly, effects with a shared input, modulators on one arp each)
fn k_scene(ty: &str, k: usize, with: bool) -> Scene {
    let mut s = base_scene(&format!("last {ty}"));
    let kind = catalog::kind(ty).unwrap();
    let add = |s: &mut Scene, t: &str, to: Target| { let id = s.add_puck(t, 0.0, 0.0); s.puck_mut(id).unwrap().to = to; id };
    match kind {
        catalog::Kind::Source => { for _ in 0..k { add(&mut s, if with { ty } else { "arp" }, Target::Master); } }
        catalog::Kind::Fx => {
            let fx: Vec<u32> = if with { (0..k).map(|_| add(&mut s, ty, Target::Master)).collect() } else { vec![] };
            for t in ["kick", "hat", "arp", "bass"] {
                let id = add(&mut s, t, fx.first().map_or(Target::Master, |f| Target::Puck(*f)));
                if with { s.puck_mut(id).unwrap().also = fx.iter().skip(1).map(|f| Target::Puck(*f)).collect(); }
            }
        }
        catalog::Kind::Mod => { for _ in 0..k { let a = add(&mut s, "arp", Target::Master); if with { add(&mut s, ty, Target::Puck(a)); } } }
        catalog::Kind::Bus => {
            let bs: Vec<u32> = if with { (0..k.min(8)).map(|i| { let b = add(&mut s, "bus", Target::Master); s.puck_mut(b).unwrap().slot = Some(2 + i as u8); b }).collect() } else { vec![] };
            for t in ["kick", "hat", "arp", "bass"] { add(&mut s, t, bs.first().map_or(Target::Master, |b| Target::Puck(*b))); }
        }
        catalog::Kind::Master => {}
    }
    s.sync_master();
    s
}

/// Dense table: n pucks, 55 % sources, 35 % effects, rest modulators/slaves; sources into effects, effects into chains
fn dense_scene(n: usize, seed: u64) -> Scene {
    let mut rng = Rng::new(seed);
    let mut s = base_scene(&format!("dicht {n}"));
    let srcs: Vec<&str> = catalog::type_ids().into_iter().filter(|t| catalog::is_source(t) && !matches!(*t, "vst")).collect();
    let fxs: Vec<&str> = catalog::type_ids().into_iter().filter(|t| catalog::is_fx(t)).collect();
    let mods: Vec<&str> = catalog::type_ids().into_iter().filter(|t| catalog::is_mod(t)).collect();
    let n_src = n * 55 / 100; let n_fx = n * 33 / 100;
    let mut fx_ids = vec![];
    for _ in 0..n_fx { let t = *rng.pick(&fxs); let id = s.add_puck(t, 0.0, 0.0); fx_ids.push(id); }
    // Effects in series in small chains (length ≤ 3) to the master
    for (i, id) in fx_ids.iter().enumerate() { let to = if i % 3 == 2 || i + 1 >= fx_ids.len() { Target::Master } else { Target::Puck(fx_ids[i + 1]) }; s.puck_mut(*id).unwrap().to = to; }
    let mut src_ids = vec![];
    for _ in 0..n_src {
        let t = *rng.pick(&srcs); let id = s.add_puck(t, 0.0, 0.0);
        let to = if rng.chance(0.7) && !fx_ids.is_empty() { Target::Puck(*rng.pick(&fx_ids)) } else { Target::Master };
        s.puck_mut(id).unwrap().to = to; src_ids.push(id);
    }
    for _ in 0..(n - n_src - n_fx) {
        let t = *rng.pick(&mods); let id = s.add_puck(t, 0.0, 0.0);
        let tgt = *rng.pick(&src_ids); s.puck_mut(id).unwrap().to = Target::Puck(tgt);
        if t == "gate" { /* Gate needs a step ring; target doesn't matter, may be ignored */ }
    }
    s.sync_master();
    s
}

fn main() {
    let mut secs = 6.0f32; let mut out = String::from("/tmp/qa/last.json");
    let a: Vec<String> = std::env::args().skip(1).collect();
    let mut i = 0; while i < a.len() { match a[i].as_str() { "--secs" => { secs = a[i + 1].parse().unwrap(); i += 1; } "--out" => { out = a[i + 1].clone(); i += 1; } _ => {} } i += 1; }
    let mut res = json!({ "templates": [], "big": [], "types": [] });
    println!("Blockgröße {BLK}, {SR} Hz, {secs} s je Messung (beste von 2)\n");
    println!("{:<22}{:>7}{:>9}{:>9}{:>10}{:>10}", "Vorlage", "Pucks", "Last %", "RT-Fakt", "p99 Blk%", "Worst Blk%");
    for id in templates::ids() {
        let s = templates::build(id).unwrap();
        let l = best_of(&s, secs, 2);
        println!("{:<22}{:>7}{:>9.1}{:>9.1}{:>10.1}{:>10.1}", id, s.pucks.len(), l.load * 100.0, 1.0 / l.load, l.p99 * 100.0, l.worst * 100.0);
        let mut e = j(&l); e["name"] = json!(id); e["pucks"] = json!(s.pucks.len()); res["templates"].as_array_mut().unwrap().push(e);
    }
    println!();
    for (name, s) in [("dicht 30", dense_scene(30, 1)), ("dicht 60", dense_scene(60, 2)), ("dicht 60 (Seed 3)", dense_scene(60, 3)), ("dicht 120", dense_scene(120, 4))] {
        let l = best_of(&s, secs, 2);
        println!("{:<22}{:>7}{:>9.1}{:>9.1}{:>10.1}{:>10.1}", name, s.pucks.len(), l.load * 100.0, 1.0 / l.load, l.p99 * 100.0, l.worst * 100.0);
        let mut e = j(&l); e["name"] = json!(name); e["pucks"] = json!(s.pucks.len()); res["big"].as_array_mut().unwrap().push(e);
    }
    // random tables, mixed as in the fuzz test (all types, extreme controls)
    for (name, n, extreme) in [("zufall 60", 60usize, false), ("zufall 60 extrem", 60, true)] {
        let mut worst: Option<(Load, u64)> = None;
        for seed in 0..4u64 {
            let s = random_scene(&mut Rng::new(900 + seed), n, extreme, true);
            let l = measure(&s, secs.min(4.0));
            if worst.as_ref().map_or(true, |w| l.load > w.0.load) { worst = Some((l, 900 + seed)); }
        }
        let (l, seed) = worst.unwrap();
        println!("{:<22}{:>7}{:>9.1}{:>9.1}{:>10.1}{:>10.1}   (schlechtester von 4, Seed {seed})", name, n, l.load * 100.0, 1.0 / l.load, l.p99 * 100.0, l.worst * 100.0);
        let mut e = j(&l); e["name"] = json!(name); e["pucks"] = json!(n); e["seed"] = json!(seed); res["big"].as_array_mut().unwrap().push(e);
    }
    println!("\nKosten je Typ: 8 Instanzen minus Bezug ohne den Typ, geteilt durch 8 = % eines Kerns je Instanz");
    println!("{:<12}{:<8}{:>12}{:>12}{:>12}", "Typ", "Art", "8x Last %", "je Inst. %", "worst Blk%");
    let mut rows = vec![];
    for ty in catalog::type_ids() {
        if ty == "master" { continue; }
        let k = 8usize;
        let with = measure(&k_scene(ty, k, true), secs.min(4.0));
        let base = measure(&k_scene(ty, k, false), secs.min(4.0));
        let per = ((with.load - base.load) / k as f64 * 100.0).max(0.0);
        println!("{:<12}{:<8}{:>12.1}{:>12.2}{:>12.1}", ty, format!("{:?}", catalog::kind(ty).unwrap()), with.load * 100.0, per, with.worst * 100.0);
        rows.push((ty, per, with));
    }
    for (ty, per, with) in rows { let mut e = j(&with); e["name"] = json!(ty); e["per_instance_pct"] = json!((per * 100.0).round() / 100.0); res["types"].as_array_mut().unwrap().push(e); }
    write_json(std::path::Path::new(&out), &res);
}
