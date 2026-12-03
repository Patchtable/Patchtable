//! QA: renders all templates, one test table per puck type and per sound variant offline, writes WAV files and
//! metrics (NaN/Inf, peak, RMS, LUFS, DC, silence, spectral centroid, clicks, clipping).
//!
//!   cargo run --release -p pt-audio --example render_demo -- [--out demos] [--var-dir /tmp/qa/var] [--only templates|types|variants] [--bars 8]
//!
//! Result: `<out>/kennzahlen.json` (processed by `tools/qa_report.py` into images and `KENNZAHLEN.md`).
#[path = "common/mod.rs"]
mod common;

use common::*;
use pt_audio::export::{render_scene, write_wav, RenderOptions, WavFormat, WavOptions};
use pt_core::{catalog, templates};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::time::Instant;

fn rms(a: &[f32]) -> f64 { (a.iter().map(|v| (*v as f64).powi(2)).sum::<f64>() / a.len().max(1) as f64).sqrt() }

fn main() {
    let mut out = PathBuf::from("demos");
    let mut var_dir = PathBuf::from("/tmp/qa/var");
    let mut only = String::from("all");
    let mut bars_types = 8u32;
    let a: Vec<String> = std::env::args().skip(1).collect();
    let mut i = 0;
    while i < a.len() {
        match a[i].as_str() {
            "--out" => { out = a[i + 1].clone().into(); i += 1; }
            "--var-dir" => { var_dir = a[i + 1].clone().into(); i += 1; }
            "--only" => { only = a[i + 1].clone(); i += 1; }
            "--bars" => { bars_types = a[i + 1].parse().unwrap_or(8); i += 1; }
            _ => {}
        }
        i += 1;
    }
    std::fs::create_dir_all(&out).unwrap();
    std::fs::create_dir_all(&var_dir).unwrap();
    let want = |g: &str| only == "all" || only == g;
    let mut result = json!({ "templates": [], "types": [], "variants": [], "variant_pairs": [], "determinism": [] });
    // continue an existing file when only part of the run is active
    let jp = out.join("kennzahlen.json");
    if only != "all" { if let Ok(t) = std::fs::read_to_string(&jp) { if let Ok(v) = serde_json::from_str::<Value>(&t) { result = v; } } }

    // ---------------------------------------------------------------------------------------------- Templates
    if want("templates") {
        let mut list = vec![];
        for id in templates::ids() {
            let scene = templates::build(id).expect("Vorlage");
            let o = RenderOptions { bars: 32, tail_secs: 4.0, ..Default::default() };
            let t0 = Instant::now();
            let r = render_scene(&scene, &o);
            let dt = t0.elapsed().as_secs_f64();
            let file = format!("vorlage_{id}.wav");
            write_wav(&out.join(&file), &r.l, &r.r, r.sample_rate, &WavOptions { format: WavFormat::Pcm24, ..Default::default() }).unwrap();
            let m = analyze(&r.l, &r.r, r.sample_rate);
            let flags = m.flags(true);
            let src = scene.pucks.iter().filter(|p| catalog::is_source(&p.ty)).count();
            eprintln!("vorlage {id:<14} {:.1}s Audio in {:.2}s ({:.1}x)  {:.1} LUFS  peak {:.1}  {:?}", r.seconds(), dt, r.seconds() / dt, m.lufs.unwrap_or(-99.0), m.peak_db, flags);
            let mut e = json!({ "group": "templates", "name": id, "file": file, "pucks": scene.pucks.len(), "sources": src,
                "bpm": r.bpm, "bars": 32, "render_secs": dt, "rt_factor": r.seconds() / dt, "metrics": m.to_json(), "flags": flags });
            // Determinism: second run over 8 bars, bit comparison
            let o8 = RenderOptions { bars: 8, tail_secs: 1.0, ..Default::default() };
            let (r1, r2) = (render_scene(&scene, &o8), render_scene(&scene, &o8));
            let same = r1.l == r2.l && r1.r == r2.r;
            e["deterministic"] = json!(same);
            result["determinism"].as_array_mut().unwrap().push(json!({ "name": id, "same": same }));
            list.push(e);
        }
        result["templates"] = Value::Array(list);
    }

    // ---------------------------------------------------------------------------------------------- Types
    if want("types") {
        let mut list = vec![];
        for ty in catalog::type_ids() {
            let scene = type_scene(ty);
            let o = RenderOptions { bars: bars_types, tail_secs: 2.0, ..Default::default() };
            let t0 = Instant::now();
            let r = render_scene(&scene, &o);
            let dt = t0.elapsed().as_secs_f64();
            let file = format!("typ_{ty}.wav");
            write_wav(&out.join(&file), &r.l, &r.r, r.sample_rate, &WavOptions { format: WavFormat::Pcm16, ..Default::default() }).unwrap();
            let m = analyze(&r.l, &r.r, r.sample_rate);
            let kind = format!("{:?}", catalog::kind(ty).unwrap());
            let expect_audio = ty != "vst" && ty != "touch";
            let mut flags = m.flags(expect_audio);
            let mut e = json!({ "group": "types", "name": ty, "kind": kind, "file": file, "render_secs": dt, "rt_factor": r.seconds() / dt });
            // Null test against a reference without the type (effect/bus bypass, modulator without target)
            if let Some(dry) = type_scene_dry(ty) {
                let rd = render_scene(&dry, &o);
                let n = r.l.len().min(rd.l.len());
                let diff: Vec<f32> = (0..n).map(|i| r.l[i] - rd.l[i]).collect();
                let rel = 20.0 * (rms(&diff) / rms(&rd.l[..n]).max(1e-12)).max(1e-9).log10();
                e["vs_dry_db"] = json!((rel * 10.0).round() / 10.0);
                if rel < -60.0 && ty != "touch" { flags.push(format!("WIRKUNGSLOS (Unterschied zur trockenen Fassung {rel:.0} dB)")); }
                else if rel < -40.0 { flags.push(format!("kaum hörbare Wirkung ({rel:.0} dB gegen trocken)")); }
            }
            if ty == "vst" { flags.push("erwartet stumm: kein Plugin geladen".into()); }
            eprintln!("typ {ty:<11} {kind:<6} {:.1}s in {:.2}s ({:.0}x)  {:.1} LUFS  peak {:.1}  hf16 {:.0}  {:?}", r.seconds(), dt, r.seconds() / dt, m.lufs.unwrap_or(-99.0), m.peak_db, m.hf16_db, flags);
            e["metrics"] = m.to_json(); e["flags"] = json!(flags);
            list.push(e);
        }
        result["types"] = Value::Array(list);
    }

    // ---------------------------------------------------------------------------------------------- Variants
    if want("variants") {
        let mut list = vec![];
        let mut pairs = vec![];
        for ty in ["kick", "snare", "hat", "perc", "noise", "bass", "arp", "pad", "fm", "fat", "wave", "pluck", "modal", "chord"] {
            let names = variant_names(ty);
            let n = names.len();
            let mut rendered: Vec<(Vec<f32>, Vec<f32>)> = vec![];
            let mut specs: Vec<Vec<f64>> = vec![];
            for (v, name) in names.iter().enumerate() {
                let scene = variant_scene(ty, v, n);
                let o = RenderOptions { bars: 4, tail_secs: 1.5, ..Default::default() };
                let r = render_scene(&scene, &o);
                let file = format!("var_{ty}_{v}.wav");
                write_wav(&var_dir.join(&file), &r.l, &r.r, r.sample_rate, &WavOptions { format: WavFormat::Pcm16, ..Default::default() }).unwrap();
                let m = analyze(&r.l, &r.r, r.sample_rate);
                let flags = m.flags(true);
                eprintln!("var {ty:<6} {v} {name:<24} {:.1} LUFS peak {:.1} centroid {:.0} Hz {:?}", m.lufs.unwrap_or(-99.0), m.peak_db, m.centroid_hz, flags);
                specs.push(band_spectrum(&r.l, &r.r));
                list.push(json!({ "group": "variants", "type": ty, "index": v, "name": name, "file": file, "metrics": m.to_json(), "flags": flags }));
                rendered.push((r.l, r.r));
            }
            // pairwise comparison: null test and distance of the band spectra
            for i in 0..n {
                for j in i + 1..n {
                    let (a, b) = (&rendered[i], &rendered[j]);
                    let len = a.0.len().min(b.0.len());
                    let diff: Vec<f32> = (0..len).map(|k| a.0[k] - b.0[k]).collect();
                    let rel = 20.0 * (rms(&diff) / rms(&a.0[..len]).max(1e-12)).max(1e-9).log10();
                    let sd = (specs[i].iter().zip(&specs[j]).map(|(x, y)| (x - y).powi(2)).sum::<f64>() / specs[i].len() as f64).sqrt();
                    if rel < -50.0 || sd < 1.5 {
                        pairs.push(json!({ "type": ty, "a": i, "b": j, "a_name": names[i], "b_name": names[j], "null_db": (rel * 10.0).round() / 10.0, "spec_dist_db": (sd * 100.0).round() / 100.0 }));
                    }
                }
            }
        }
        result["variants"] = Value::Array(list);
        result["variant_pairs"] = Value::Array(pairs);
    }
    // ---------------------------------------------------------------------------------------------- Aliasing probe
    // highest notes (root a = 1, all steps on, level +14) of the sources with overtones; WAV to <var-dir>/alias_*.wav
    if only == "alias" {
        std::fs::create_dir_all(&var_dir).unwrap();
        let cases: &[(&str, usize)] = &[("arp", 1), ("arp", 2), ("arp", 3), ("arp", 7), ("bass", 1), ("bass", 2), ("bass", 3), ("bass", 6), ("fat", 0), ("fat", 2), ("fat", 3),
            ("fm", 4), ("fm", 6), ("fm", 7), ("pluck", 2), ("modal", 2), ("modal", 6), ("chord", 0), ("chord", 3), ("pad", 1)];
        for (ty, v) in cases {
            let n = variant_names(ty).len();
            let mut sc = variant_scene(ty, *v, n);
            for p in sc.pucks.iter_mut() { if p.ty == *ty { p.a = 1.0; p.len = 16; p.steps = Some(vec![true; 16]); p.notes = Some(vec![Some(14); 16]); p.hold = None; } }
            let r = render_scene(&sc, &RenderOptions { bars: 2, tail_secs: 0.5, ..Default::default() });
            write_wav(&var_dir.join(format!("alias_{ty}_{v}.wav")), &r.l, &r.r, r.sample_rate, &WavOptions { format: WavFormat::Pcm16, ..Default::default() }).unwrap();
            let m = analyze(&r.l, &r.r, r.sample_rate);
            eprintln!("alias {ty} {v}: peak {:.1} LUFS {:.1} centroid {:.0} Hz hf16 {:.0} dB", m.peak_db, m.lufs.unwrap_or(-99.0), m.centroid_hz, m.hf16_db);
        }
        return;
    }
    // ---------------------------------------------------------------------------------------------- Extras
    if want("types") {
        // Granular without a step ring: audible in drone mode?
        let mut sc = type_scene("granular");
        for p in sc.pucks.iter_mut() { if p.ty == "granular" { p.ex.insert("gr_mode".into(), json!(1)); } }
        let r = render_scene(&sc, &RenderOptions { bars: 4, tail_secs: 1.0, ..Default::default() });
        let m = analyze(&r.l, &r.r, r.sample_rate);
        write_wav(&out.join("typ_granular_drohne.wav"), &r.l, &r.r, r.sample_rate, &WavOptions { format: WavFormat::Pcm16, ..Default::default() }).unwrap();
        eprintln!("extra granular (Drohne): {:.1} LUFS peak {:.1} {:?}", m.lufs.unwrap_or(-99.0), m.peak_db, m.flags(true));
        result["extras"] = json!([{ "name": "granular_drohne", "file": "typ_granular_drohne.wav", "metrics": m.to_json(), "flags": m.flags(true) }]);
        // Modulation matrix: does an LFO act on the default input of each type?
        let mut mm = vec![];
        for ty in catalog::type_ids() {
            if matches!(catalog::kind(ty), Some(catalog::Kind::Mod) | Some(catalog::Kind::Master) | None) { continue; }
            let o = RenderOptions { bars: 4, tail_secs: 0.5, ..Default::default() };
            let (w, d) = (render_scene(&modmatrix_scene(ty, false), &o), render_scene(&modmatrix_scene(ty, true), &o));
            let n = w.l.len().min(d.l.len());
            let diff: Vec<f32> = (0..n).map(|i| w.l[i] - d.l[i]).collect();
            let rel = 20.0 * (rms(&diff) / rms(&d.l[..n]).max(1e-12)).max(1e-9).log10();
            let inp = catalog::mod_in(ty).map_or("-".to_string(), |m| format!("{} ({})", m.d, m.k));
            eprintln!("modmatrix lfo -> {ty:<10} Eingang {inp:<12} Wirkung {rel:.1} dB");
            mm.push(json!({ "type": ty, "input": inp, "effect_db": (rel * 10.0).round() / 10.0 }));
        }
        result["modmatrix"] = Value::Array(mm);
    }
    write_json(&jp, &result);
    eprintln!("fertig -> {}", jp.display());
}

/// Mean spectrum in 40 logarithmic bands (dB), for the variant comparison
fn band_spectrum(l: &[f32], r: &[f32]) -> Vec<f64> {
    let nf = 4096usize;
    let n = l.len().min(r.len());
    let mut pw = vec![0.0f64; nf / 2 + 1];
    let (mut re, mut im) = (vec![0.0; nf], vec![0.0; nf]);
    let mut pos = 0usize;
    while pos + nf <= n {
        let mut e = 0.0;
        for i in 0..nf {
            let w = 0.5 - 0.5 * (2.0 * std::f64::consts::PI * i as f64 / nf as f64).cos();
            let v = (l[pos + i] as f64 + r[pos + i] as f64) * 0.5; re[i] = v * w; im[i] = 0.0; e += v * v;
        }
        if e / nf as f64 > 1e-9 { fft(&mut re, &mut im); for k in 0..=nf / 2 { pw[k] += re[k] * re[k] + im[k] * im[k]; } }
        pos += nf / 2;
    }
    let tot: f64 = pw.iter().sum::<f64>().max(1e-30);
    (0..40).map(|b| {
        let (f0, f1) = (30.0 * (18000.0f64 / 30.0).powf(b as f64 / 40.0), 30.0 * (18000.0f64 / 30.0).powf((b + 1) as f64 / 40.0));
        let (k0, k1) = ((f0 / 48000.0 * nf as f64) as usize, ((f1 / 48000.0 * nf as f64) as usize).max((f0 / 48000.0 * nf as f64) as usize + 1));
        let e: f64 = pw[k0.min(nf / 2)..k1.min(nf / 2 + 1)].iter().sum::<f64>() / tot;
        10.0 * e.max(1e-12).log10()
    }).collect()
}
