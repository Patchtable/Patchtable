//! QA: import scenes from the HTML version (JSON v4) from files/folders, clean them up, render briefly and report metrics;
//! also round-trip `.ptbl` (save → load) and `export_v4` → `import`.
//!
//!   cargo run --release -p pt-audio --example import_check -- [--bars 4] [--out /tmp/qa/import.json] PATH...
//!
//! PATH is a .json file or a folder (recursive). Recognized: scenes (`pucks` at top level) and lessons (`start`).
#[path = "common/mod.rs"]
mod common;

use common::*;
use pt_audio::export::{render_scene, RenderOptions};
use pt_core::{format, legacy};
use serde_json::{json, Value};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};

fn walk(p: &Path, out: &mut Vec<PathBuf>) {
    if p.is_dir() {
        if p.file_name().map_or(false, |n| n == "node_modules" || n == ".git") { return; }
        if let Ok(rd) = std::fs::read_dir(p) { let mut v: Vec<_> = rd.flatten().map(|e| e.path()).collect(); v.sort(); for q in v { walk(&q, out); } }
    } else if p.extension().map_or(false, |e| e == "json") { out.push(p.to_path_buf()); }
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let mut bars = 4u32; let mut out = "/tmp/qa/import.json".to_string(); let mut paths = vec![];
    let mut i = 0; while i < a.len() { match a[i].as_str() { "--bars" => { bars = a[i + 1].parse().unwrap(); i += 1; } "--out" => { out = a[i + 1].clone(); i += 1; } p => paths.push(PathBuf::from(p)) } i += 1; }
    let mut files = vec![]; for p in &paths { walk(p, &mut files); }
    std::panic::set_hook(Box::new(|info| { eprintln!("PANIK: {info}"); }));
    let mut rows = vec![];
    let (mut n_scene, mut n_skip, mut n_bad) = (0, 0, 0);
    println!("{:<58}{:>6}{:>8}{:>8}{:>8}  {}", "Datei", "Pucks", "Spitze", "LUFS", "Zentr.", "Befund");
    for f in &files {
        let text = match std::fs::read_to_string(f) { Ok(t) => t, Err(_) => continue };
        let v: Value = match serde_json::from_str(&text) { Ok(v) => v, Err(_) => continue };
        let scene_v = if v.get("pucks").is_some() { v.clone() } else if v.get("start").map_or(false, |s| s.get("pucks").is_some()) { v["start"].clone() } else { n_skip += 1; continue; };
        let short = f.to_string_lossy().to_string();
        let short = match std::env::var("HOME") { Ok(h) if !h.is_empty() => short.replace(&format!("{h}/"), ""), _ => short };
        let short = if short.len() > 56 { format!("…{}", &short[short.len() - 55..]) } else { short };
        n_scene += 1;
        let mut notes: Vec<String> = vec![];
        let r = catch_unwind(AssertUnwindSafe(|| -> Result<(usize, pt_audio::export::Rendered, Vec<String>), String> {
            let (mut scene, rep) = legacy::import_value(&scene_v).map_err(|e| format!("Import-Fehler: {e}"))?;
            let mut w: Vec<String> = vec![];
            if !rep.unknown_types.is_empty() { w.push(format!("unbekannte Typen {:?}", rep.unknown_types)); }
            if rep.dropped_samplers > 0 { w.push(format!("{} Sampler entfallen", rep.dropped_samplers)); }
            if !rep.missing_samples.is_empty() { w.push(format!("{} Samples fehlen", rep.missing_samples.len())); }
            w.extend(rep.warnings.iter().cloned());
            w.extend(scene.sanitize());
            // .ptbl round trip
            let b = format::save_bytes(&scene, &format::SaveOptions::default()).map_err(|e| format!("save: {e}"))?;
            let back = format::load_bytes(&b).map_err(|e| format!("load nach save: {e}"))?;
            if back.scene != scene { w.push("Rundlauf .ptbl: Tisch ändert sich beim Speichern/Laden".into()); }
            // export_v4 round trip
            match legacy::export_v4(&scene) { Ok(j) => match legacy::import_value(&j) { Ok((s2, _)) => { if s2.pucks.len() != scene.pucks.len() { w.push(format!("Rundlauf v4: {} statt {} Pucks", s2.pucks.len(), scene.pucks.len())); } } Err(e) => w.push(format!("Rundlauf v4: Import schlägt fehl: {e}")) }, Err(e) => w.push(format!("export_v4: {e}")) }
            let o = RenderOptions { bars, tail_secs: 1.0, ..Default::default() };
            let rendered = render_scene(&scene, &o);
            Ok((scene.pucks.len(), rendered, w))
        }));
        match r {
            Err(_) => { n_bad += 1; println!("{short:<58} PANIK"); rows.push(json!({ "file": short, "panic": true })); }
            Ok(Err(e)) => { n_bad += 1; println!("{short:<58} {e}"); rows.push(json!({ "file": short, "error": e })); }
            Ok(Ok((np, rd, w))) => {
                let m = analyze(&rd.l, &rd.r, rd.sample_rate);
                notes.extend(w); notes.extend(m.flags(false));
                println!("{short:<58}{np:>6}{:>8.1}{:>8.1}{:>8.0}  {}", m.peak_db, m.lufs.unwrap_or(-99.0), m.centroid_hz, notes.join("; "));
                rows.push(json!({ "file": short, "pucks": np, "metrics": m.to_json(), "notes": notes }));
            }
        }
    }
    println!("\n{n_scene} Szenen geprüft, {n_skip} JSON-Dateien ohne Szene übersprungen, {n_bad} mit Fehler/Panik");
    write_json(Path::new(&out), &json!({ "scenes": rows }));
}
