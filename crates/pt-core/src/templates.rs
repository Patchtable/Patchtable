//! Starter tables (templates): the 25 tables of the gallery and the empty table. Each template carries a level (`level`:
//! `beginner`, `advanced` or `expert`) that corresponds to the app's view level: beginner templates use only beginner pucks,
//! advanced ones also groups, names and the remaining classic pucks, expert templates Eurorack modules, modulator targets and ducking.
//! The level is checked in `pt-app` against `level::scene_needs`.
//!
//! The data comes mechanically from `js/presets.js` of the HTML version (script: see README, file `data/templates.json`).
//! `World.presetOpt`, `presetScenes` and `loadPreset` are re-implemented here and produce a JSON in scene format v4 from it,
//! which the normal import ([`crate::legacy`]) reads – so the same checks, conversions of old control values and
//! cable rules apply as for any file.
//!
//! Templates are shareable (no samples, no VST pucks).
use crate::legacy;
use crate::model::*;
use crate::world::{fit_camera, View};
use serde_json::{json, Map, Value};
use std::sync::OnceLock;

static RAW: &str = include_str!("../data/templates.json");
static DATA: OnceLock<Value> = OnceLock::new();

fn data() -> &'static Value { DATA.get_or_init(|| serde_json::from_str(RAW).expect("templates.json")) }

/// Identifiers of the gallery in their order
pub fn ids() -> Vec<&'static str> {
    data()["gallery"].as_array().map(|a| a.iter().filter_map(|v| v.as_str()).collect()).unwrap_or_default()
}
/// Identifier of the empty table
pub const EMPTY: &str = "empty";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplateInfo {
    pub id: String,
    pub name: String,
    /// one record for the gallery
    pub info: String,
    pub pucks: usize,
    pub scenes: usize,
    /// Level of the template: `beginner`, `advanced` or `expert` (`beginner` if not specified)
    pub level: String,
}

fn preset(id: &str) -> Option<&'static Value> { data()["presets"].get(id) }

pub fn info(id: &str) -> Option<TemplateInfo> {
    let p = preset(id)?;
    Some(TemplateInfo {
        id: id.to_string(),
        name: p["name"].as_str().unwrap_or(id).to_string(),
        info: p["info"].as_str().unwrap_or("").to_string(),
        pucks: p["pucks"].as_array().map_or(0, |a| a.len()),
        scenes: p.get("scenes").and_then(|s| s.as_array()).map_or(0, |a| a.len()),
        level: p.get("level").and_then(|l| l.as_str()).filter(|l| matches!(*l, "beginner" | "advanced" | "expert")).unwrap_or("beginner").to_string(),
    })
}
/// All templates of the gallery (without the empty table)
pub fn gallery() -> Vec<TemplateInfo> { ids().into_iter().filter_map(info).collect() }

// ------------------------------------------------------------------------------------------------ presetOpt
fn int_of(v: &Value) -> Option<i64> { v.as_f64().filter(|f| f.fract() == 0.0).map(|f| f as i64) }

/// Pattern as text ('x' = on, otherwise off; spaces and | only structure it) or as a list of active steps → "0101…"
fn bits(s: &Value, n: usize) -> String {
    match s {
        Value::Array(a) => {
            let mut v = vec!['0'; n];
            for i in a { if let Some(i) = int_of(i) { if i >= 0 && (i as usize) < n { v[i as usize] = '1'; } } }
            v.into_iter().collect()
        }
        other => {
            let t = other.as_str().map(|s| s.to_string()).unwrap_or_else(|| other.to_string());
            t.chars().filter(|c| !c.is_whitespace() && *c != '|').map(|c| if c == 'x' || c == 'X' || c == '1' { '1' } else { '0' }).collect()
        }
    }
}
/// List, single value (everywhere) or object { step: value } → list of length `n`
fn fill(dflt: Value, v: &Value, n: usize) -> Vec<Value> {
    match v {
        Value::Array(a) => a.clone(),
        Value::Number(_) => vec![v.clone(); n],
        Value::Object(o) => {
            let mut a = vec![dflt; n];
            for (k, x) in o { if let Ok(i) = k.parse::<usize>() { if i < n { a[i] = x.clone(); } } }
            a
        }
        _ => vec![dflt; n],
    }
}

/// Rewrite the extra data of a starter puck (8th entry of the puck list) into the storage format
pub fn preset_opt(o: &Value) -> Map<String, Value> {
    let n = o.get("len").and_then(int_of).filter(|l| (2..=64).contains(l)).map_or(16, |l| l as usize);
    let mut out = Map::new();
    if n != 16 { out.insert("len".into(), json!(n)); }
    let notes_obj = o.get("notes").filter(|v| v.is_object());
    let steps: Option<Value> = o.get("steps").cloned().or_else(|| notes_obj.map(|m| Value::Array(m.as_object().unwrap().keys().filter_map(|k| k.parse::<i64>().ok()).map(|i| json!(i)).collect())));
    if let Some(s) = &steps { out.insert("steps".into(), json!(bits(s, n))); }
    if let Some(v) = o.get("notes") { out.insert("notes".into(), Value::Array(fill(Value::Null, v, n))); }
    if let Some(v) = o.get("hold") { out.insert("hold".into(), Value::Array(fill(json!(1), v, n))); }
    if let Some(v) = o.get("slide") { out.insert("slide".into(), json!(bits(v, n))); }
    if let Some(v) = o.get("acc") { out.insert("acc".into(), json!(bits(v, n))); }
    if let Some(v) = o.get("prob") { out.insert("prob".into(), Value::Array(fill(json!(100), v, n))); }
    if let Some(v) = o.get("rat") {
        let s = match v {
            Value::String(s) => s.chars().filter(|c| !c.is_whitespace()).collect::<String>(),
            other => fill(json!(1), other, n).iter().map(|x| x.to_string()).collect::<String>(),
        };
        out.insert("rat".into(), json!(s));
    }
    if let Some(v) = o.get("shf") { out.insert("shf".into(), Value::Array(fill(json!(0), v, n))); }
    if let Some(v) = o.get("env").filter(|v| v.is_array()) { out.insert("env".into(), v.clone()); }
    if let Some(v) = o.get("swing").filter(|v| !v.is_null()) { out.insert("swing".into(), v.clone()); }
    if o.get("noprog").is_some_and(|v| v.as_bool() == Some(true)) { out.insert("noprog".into(), json!(true)); }
    let mut ex = Map::new();
    let mut exr = Map::new();
    for k in ["name", "col", "grp", "ch", "tp", "un"] { if let Some(v) = o.get(k).filter(|v| !v.is_null()) { ex.insert(k.into(), v.clone()); } }
    for k in ["sc", "dk"] { if let Some(v) = o.get(k).filter(|v| !v.is_null()) { ex.insert(k.into(), json!(0)); exr.insert(k.into(), v.clone()); } }
    if o.get("dk").is_some_and(|v| !v.is_null()) { if let Some(d) = o.get("dd").filter(|v| !v.is_null()) { ex.insert("dd".into(), d.clone()); } }
    // Sound variants and extra controls (`ex.var`, `fkind`, `room`, …) are passed through unchanged; the keys above take precedence
    if let Some(Value::Object(e)) = o.get("ex") { for (k, v) in e { if !v.is_null() { ex.entry(k.clone()).or_insert_with(|| v.clone()); } } }
    if !ex.is_empty() { out.insert("ex".into(), Value::Object(ex)); if !exr.is_empty() { out.insert("exr".into(), Value::Object(exr)); } }
    out
}

// ------------------------------------------------------------------------------------------------ presetScenes / loadPreset
fn opt_of(q: &Value) -> Map<String, Value> { q.get(7).filter(|v| v.is_object()).map(preset_opt).unwrap_or_default() }

/// Scenes of a starter table in the storage format (pucks as a position in `pucks`): each scene describes all pucks, patterns included
fn preset_scenes(pr: &Value) -> Option<Value> {
    let scenes = pr.get("scenes")?.as_array()?;
    let pucks = pr["pucks"].as_array()?;
    let master = pr["master"].as_array()?;
    let num = |v: Option<&Value>, d: f64| v.and_then(|x| x.as_f64()).unwrap_or(d);
    let opts: Vec<Map<String, Value>> = pucks.iter().map(opt_of).collect();
    let def_c = |ty: &str| crate::catalog::info(ty).and_then(|i| i.def_c).unwrap_or(0.5) as f64;
    let def_a = |ty: &str| crate::catalog::info(ty).and_then(|i| i.def_a).unwrap_or(0.5) as f64;
    let def_b = |ty: &str| crate::catalog::info(ty).and_then(|i| i.def_b).unwrap_or(0.5) as f64;
    struct Base { a: f64, b: f64, c: f64, level: f64, steps: Value }
    let base: Vec<Base> = pucks.iter().enumerate().map(|(i, q)| {
        let ty = q[0].as_str().unwrap_or("");
        Base {
            a: num(q.get(3).filter(|v| !v.is_null()), def_a(ty)), b: num(q.get(4).filter(|v| !v.is_null()), def_b(ty)),
            c: num(q.get(6).filter(|v| !v.is_null()), def_c(ty)), level: num(q.get(5).filter(|v| !v.is_null()), 0.8),
            steps: opts[i].get("steps").cloned().unwrap_or(Value::Null),
        }
    }).collect();
    let mut out: Vec<Value> = Vec::new();
    for sc in scenes {
        let off: Vec<i64> = sc.get("off").and_then(|o| o.as_array()).map(|a| a.iter().filter_map(int_of).collect()).unwrap_or_default();
        let m = |k: &str, i: usize| sc.get("m").and_then(|m| m.get(k)).and_then(|v| v.as_f64()).unwrap_or_else(|| num(master.get(i), 0.0));
        let rows: Vec<Value> = base.iter().enumerate().map(|(i, b)| {
            let o = sc.get("set").and_then(|s| s.get(i.to_string())).cloned().unwrap_or(Value::Null);
            let steps = match o.get("steps") {
                Some(v) if !v.is_null() => {
                    let len = opts[i].get("len").and_then(|l| l.as_u64()).unwrap_or(16) as usize;
                    json!(bits(v, len))
                }
                _ => b.steps.clone(),
            };
            let g = |k: &str, d: f64| o.get(k).and_then(|v| v.as_f64()).unwrap_or(d);
            json!([i, g("a", b.a), g("b", b.b), g("c", b.c), g("level", b.level), off.contains(&(i as i64)) as u8, steps])
        }).collect();
        out.push(json!({"n": sc["n"], "m": [m("a", 0), m("b", 1), m("c", 2)], "p": rows}));
    }
    if let Some(song) = pr.get("song").and_then(|s| s.as_array()).filter(|s| !s.is_empty()) {
        while out.len() < 8 { out.push(Value::Null); }
        let looped = pr.get("loop").and_then(|l| l.as_bool()) != Some(false);
        out.push(json!({"song": song.iter().map(|e| json!([e[0], e[1]])).collect::<Vec<_>>(), "loop": looped as u8}));
    }
    Some(Value::Array(out))
}

/// The table in scene format v4 (as `World.loadPreset` passes it to `load`)
pub fn to_v4(id: &str) -> Option<Value> {
    let pr = preset(id)?;
    let wire = pr.get("wire").and_then(|w| w.as_object());
    let master = pr["master"].as_array()?;
    let pucks: Vec<Value> = pr["pucks"].as_array()?.iter().enumerate().map(|(i, q)| {
        let mut o = Map::new();
        o.insert("type".into(), q[0].clone());
        o.insert("x".into(), q[1].clone());
        o.insert("y".into(), q[2].clone());
        for (k, j) in [("a", 3), ("b", 4)] { if let Some(v) = q.get(j).filter(|v| !v.is_null()) { o.insert(k.into(), v.clone()); } }
        o.insert("level".into(), q.get(5).filter(|v| !v.is_null()).cloned().unwrap_or(json!(0.8)));
        if let Some(v) = q.get(6).filter(|v| !v.is_null()) { o.insert("c".into(), v.clone()); }
        if let Some(w) = wire.and_then(|w| w.get(&i.to_string())).and_then(|w| w.as_array()) {
            if let Some(first) = w.first() { o.insert("to".into(), first.clone()); }
            if w.len() > 1 { o.insert("also".into(), Value::Array(w[1..].to_vec())); }
        }
        for (k, v) in opt_of(q) { o.insert(k, v); }
        Value::Object(o)
    }).collect();
    let mut d = Map::new();
    d.insert("v".into(), json!(4));
    d.insert("key".into(), pr["key"].clone());
    d.insert("scale".into(), pr["scale"].clone());
    if let Some(p) = pr.get("prog") { d.insert("prog".into(), p.clone()); }
    d.insert("master".into(), json!({"a": master.first(), "b": master.get(1), "c": master.get(2)}));
    if wire.is_some() { d.insert("cables".into(), json!("manual")); }
    d.insert("pucks".into(), Value::Array(pucks));
    if let Some(s) = preset_scenes(pr) { d.insert("scenes".into(), s); }
    if let Some(a) = pr.get("auto").and_then(|a| a.as_array()) { d.insert("auto".into(), Value::Array(a.clone())); }
    Some(Value::Object(d))
}

/// Template as a new table (master ID 1, pucks 2, 3, … in list order, camera fitted, name = name of the template).
/// `None` for an unknown identifier.
pub fn build(id: &str) -> Option<Scene> {
    let v = to_v4(id)?;
    let (mut s, _rep) = legacy::import_value(&v).ok()?;
    s.name = info(id)?.name;
    s.cam = fit_camera(&s, View { w: 1280.0, h: 720.0 }, 64.0, 120.0);
    Some(s)
}
/// The empty table (master only)
pub fn empty() -> Scene { build(EMPTY).unwrap_or_default() }

#[cfg(test)]
mod tests;
