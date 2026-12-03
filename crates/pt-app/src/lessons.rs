//! Lessons: model, chapter list, goal check against the table (port of VR.Lesson.evaluate from js/lesson.js, vocabulary see
//! LEKTIONEN-ZIELE.md), progress (stored only locally on this computer) and badges.
use crate::lessons_data;
use pt_core::world::{Dest, Links};
use pt_core::{catalog, Puck, PuckId, Scene, Target};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

pub type L10n = BTreeMap<String, String>;
pub fn loc<'a>(m: &'a L10n, lang: &str) -> &'a str {
    m.get(lang).or_else(|| m.get("de")).or_else(|| m.values().next()).map(|s| s.as_str()).unwrap_or("")
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct LStep { #[serde(default)] pub text: L10n, #[serde(default)] pub hint: Option<L10n>, #[serde(default)] pub highlight: Option<String>, #[serde(default)] pub goals: Vec<usize> }
#[derive(Debug, Clone, Deserialize, Default)]
pub struct LGoal { #[serde(default)] pub text: L10n, #[serde(default)] pub check: Value }
#[derive(Debug, Clone, Deserialize, Default)]
pub struct QuizQ { #[serde(default)] pub q: L10n, #[serde(default)] pub options: Vec<L10n>, #[serde(default)] pub correct: usize }
#[derive(Debug, Clone, Deserialize, Default)]
pub struct Lesson {
    pub id: String,
    #[serde(default)] pub level: String,
    #[serde(default)] pub chapter: String,
    #[serde(default)] pub kind: String,
    #[serde(default)] pub title: L10n,
    #[serde(default)] pub minutes: u32,
    #[serde(default)] pub intro: L10n,
    #[serde(default)] pub steps: Vec<LStep>,
    #[serde(default)] pub start: Value,
    #[serde(default)] pub goals: Vec<LGoal>,
    #[serde(default)] pub badge: L10n,
    #[serde(default)] pub quiz: Vec<QuizQ>,
}
#[derive(Debug, Clone, Deserialize, Default)]
pub struct Chapter {
    pub id: String, #[serde(default)] pub title: L10n, #[serde(default)] pub description: L10n, #[serde(default)] pub lessons: Vec<String>,
    /// optional chapter (e.g. sampler, VST, MIDI: needs files, plugins or devices not everyone has): does not count for "Continue with", progress number and level badges
    #[serde(default)] pub optional: bool,
}
#[derive(Debug, Clone, Deserialize, Default)]
pub struct LevelDef { pub id: String, #[serde(default)] pub title: L10n, #[serde(default)] pub description: L10n, #[serde(default)] pub chapters: Vec<Chapter> }
#[derive(Debug, Clone, Deserialize, Default)]
pub struct Curriculum { #[serde(default)] pub levels: Vec<LevelDef> }

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Progress {
    #[serde(default)] pub done: BTreeMap<String, String>,
    #[serde(default)] pub quiz: BTreeMap<String, u32>,
}
impl Progress {
    pub fn file() -> PathBuf { crate::settings::Settings::data_dir().join("lessons-progress.json") }
    pub fn load() -> Progress { std::fs::read(Self::file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default() }
    pub fn save(&self) {
        let p = Self::file();
        if let Some(d) = p.parent() { let _ = std::fs::create_dir_all(d); }
        if let Ok(b) = serde_json::to_vec_pretty(self) { let _ = std::fs::write(p, b); }
    }
    pub fn mark(&mut self, id: &str, at: &str) { self.done.entry(id.to_string()).or_insert_with(|| at.to_string()); }
    pub fn is_done(&self, id: &str) -> bool { self.done.contains_key(id) }
}

pub struct Library { pub lessons: BTreeMap<String, Lesson>, pub curriculum: Curriculum }
impl Library {
    pub fn builtin() -> Library {
        let mut lessons = BTreeMap::new();
        for (id, txt) in lessons_data::LESSONS {
            match serde_json::from_str::<Lesson>(txt) { Ok(l) => { lessons.insert(id.to_string(), l); } Err(e) => log::warn!("Lektion {id}: {e}") }
        }
        let curriculum = serde_json::from_str(lessons_data::CURRICULUM).unwrap_or_default();
        Library { lessons, curriculum }
    }
    /// load additional lessons from a folder (JSON files, same form)
    pub fn add_dir(&mut self, dir: &std::path::Path) -> usize {
        let mut n = 0;
        if let Ok(rd) = std::fs::read_dir(dir) {
            for e in rd.flatten() {
                let p = e.path();
                if p.extension().map(|x| x == "json").unwrap_or(false) {
                    if let Ok(txt) = std::fs::read_to_string(&p) {
                        if p.file_stem().map(|s| s == "curriculum").unwrap_or(false) { if let Ok(c) = serde_json::from_str::<Curriculum>(&txt) { self.curriculum = c; } continue; }
                        if let Ok(l) = serde_json::from_str::<Lesson>(&txt) { self.lessons.insert(l.id.clone(), l); n += 1; }
                    }
                }
            }
        }
        n
    }
    /// next lesson not yet done in curriculum order
    pub fn next_open(&self, prog: &Progress) -> Option<&Lesson> {
        self.curriculum.levels.iter().flat_map(|l| l.chapters.iter()).filter(|c| !c.optional).flat_map(|c| c.lessons.iter()).find(|id| !prog.is_done(id)).and_then(|id| self.lessons.get(id))
    }
    /// ids of all lessons from optional chapters
    pub fn optional_ids(&self) -> std::collections::BTreeSet<&str> {
        self.curriculum.levels.iter().flat_map(|l| l.chapters.iter()).filter(|c| c.optional).flat_map(|c| c.lessons.iter().map(|s| s.as_str())).collect()
    }
    /// (done, total) for the required lessons, then (done, total) for the optional ones
    pub fn counts(&self, prog: &Progress) -> ((usize, usize), (usize, usize)) {
        let opt = self.optional_ids();
        let (mut req, mut req_done, mut op, mut op_done) = (0, 0, 0, 0);
        for id in self.lessons.keys() {
            if opt.contains(id.as_str()) { op += 1; if prog.is_done(id) { op_done += 1; } } else { req += 1; if prog.is_done(id) { req_done += 1; } }
        }
        ((req_done, req), (op_done, op))
    }
}

// =============================================================================================== state for the goal check
#[derive(Debug, Clone, Default)]
pub struct Rec {
    pub id: PuckId, pub ty: String, pub kind: String, pub a: f32, pub b: f32, pub c: f32, pub level: f32, pub mute: bool, pub bypass: bool, pub solo: bool,
    pub len: usize, pub steps: Option<Vec<bool>>, pub notes: Option<Vec<Option<i32>>>, pub swing: Option<f32>,
    pub prob: Vec<f32>, pub rat: Vec<f32>, pub shf: Vec<f32>, pub hold: Vec<f32>, pub slide: Vec<bool>, pub acc: Vec<bool>,
    pub env: Option<[f32; 4]>, pub to: Option<Target>, pub also: Vec<Target>,
    pub name: bool, pub col: bool, pub grp: Option<i64>, pub tp: Option<String>, pub sc: Option<u32>, pub dk: Option<u32>,
    /// sound variant (index in the name list of the type, `None` without variants) and all extra values (`ex`) for the goals `variant` and `ex`
    pub var: Option<usize>, pub ex: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, Default)]
pub struct Snap {
    pub pucks: Vec<Rec>, pub master: Rec,
    pub audio: BTreeMap<PuckId, Dest>, pub extra: BTreeMap<PuckId, Vec<Dest>>, pub modulation: BTreeMap<PuckId, Option<PuckId>>,
    pub manual: bool, pub bpm: f32, pub playing: bool, pub key: i32, pub scale: String, pub prog: String, pub groove: String,
    pub selected: Vec<String>, pub scenes: Vec<usize>, pub song: usize, pub lanes: usize, pub bank: usize,
    pub heard_db: f32, pub events: BTreeMap<String, u32>,
}

fn rec_of(p: &Puck, solo: Option<PuckId>) -> Rec {
    let has_pat = p.ty != "master" && catalog::has_pattern(&p.ty);
    let len = if has_pat { catalog::pat_len(p) } else { 0 };
    let flat_f = |v: f32, n: usize, d: f32| vec![d; n].into_iter().enumerate().map(|(i, _)| { let _ = i; v }).collect::<Vec<f32>>();
    let _ = flat_f;
    Rec {
        id: p.id, ty: p.ty.clone(), kind: match catalog::kind(&p.ty) { Some(catalog::Kind::Source) => "source", Some(catalog::Kind::Fx) => "fx", Some(catalog::Kind::Mod) => "mod", Some(catalog::Kind::Bus) => "bus", Some(catalog::Kind::Master) => "master", None => "" }.into(),
        a: p.a, b: p.b, c: p.c, level: p.level, mute: p.mute, bypass: p.bypass, solo: solo == Some(p.id) && p.ty != "master", len,
        steps: if has_pat { catalog::active_pattern(p) } else { None },
        notes: if has_pat && catalog::has_notes(&p.ty) { catalog::note_table(p) } else { None },
        swing: p.swing,
        prob: (0..len).map(|i| catalog::prob_at(p, i) as f32).collect(), rat: (0..len).map(|i| catalog::rat_at(p, i) as f32).collect(),
        shf: (0..len).map(|i| catalog::shf_at(p, i) as f32).collect(), hold: (0..len).map(|i| catalog::hold_at(p, i) as f32).collect(),
        slide: (0..len).map(|i| catalog::slide_at(p, i)).collect(), acc: (0..len).map(|i| catalog::acc_at(p, i)).collect(),
        env: if catalog::env_has(&p.ty) { catalog::env_defaults(&p.ty).map(|d| { let e = p.env.clone().unwrap_or(d); [e.a, e.d, e.s, e.r] }) } else { None },
        to: Some(p.to), also: p.also.clone(),
        name: catalog::ex_name(p).is_some(), col: p.ex.contains_key("col"), grp: p.ex.get("grp").and_then(|v| v.as_i64()), tp: p.ex.get("tp").and_then(|v| v.as_str()).map(|s| s.to_string()),
        sc: catalog::ex_ref(p, "sc"), dk: catalog::ex_ref(p, "dk"),
        var: crate::variants::index(p, &p.ty, p.c), ex: p.ex.clone(),
    }
}

pub struct SnapIn<'a> {
    pub scene: &'a Scene, pub links: &'a Links, pub solo: Option<PuckId>, pub selected: Vec<String>, pub playing: bool, pub bank: usize,
    pub heard_db: f32, pub events: &'a BTreeMap<String, u32>,
}
pub fn snapshot(i: &SnapIn) -> Snap {
    let s = i.scene;
    Snap {
        pucks: s.pucks.iter().filter(|p| p.ty != "master").map(|p| rec_of(p, i.solo)).collect(),
        master: s.master_puck().map(|p| { let mut r = rec_of(p, None); r.a = s.master.a; r.b = s.master.b; r.c = s.master.c; r }).unwrap_or_default(),
        audio: i.links.audio.clone(), extra: i.links.extra.clone(), modulation: i.links.modulation.clone(),
        manual: s.manual_cables, bpm: s.bpm(), playing: i.playing, key: s.key, scale: s.scale.clone(), prog: s.prog.clone(),
        groove: s.groove.as_ref().map(|g| g.0.clone()).unwrap_or_else(|| "off".into()), selected: i.selected.clone(),
        scenes: s.scenes.slots.iter().enumerate().filter(|(_, x)| x.is_some()).map(|(i, _)| i).collect(), song: s.scenes.song.steps.len(),
        lanes: s.auto.len(), bank: i.bank, heard_db: i.heard_db, events: i.events.clone(),
    }
}

// =============================================================================================== Ziele
#[derive(Debug, Clone, PartialEq)]
pub enum GState { Done, Open, Unknown }
#[derive(Debug, Clone, PartialEq)]
pub struct GoalRes { pub state: GState, pub have: Option<f64>, pub need: Option<f64>, pub error: Option<String> }
impl GoalRes {
    pub fn done(&self) -> bool { self.state == GState::Done }
    fn res(done: bool) -> Self { GoalRes { state: if done { GState::Done } else { GState::Open }, have: None, need: None, error: None } }
    fn cnt(done: bool, have: f64, need: f64) -> Self { GoalRes { state: if done { GState::Done } else { GState::Open }, have: Some(have), need: Some(need), error: None } }
    fn err(e: impl Into<String>) -> Self { GoalRes { state: GState::Unknown, have: None, need: None, error: Some(e.into()) } }
}

type R<T> = Result<T, String>;
const KINDS: [&str; 3] = ["source", "fx", "mod"];

fn typespec(v: Option<&Value>, name: &str, no_master: bool) -> R<Vec<String>> {
    let v = v.ok_or_else(|| format!("'{name}' fehlt"))?;
    let list: Vec<&Value> = match v { Value::Array(a) => a.iter().collect(), x => vec![x] };
    if list.is_empty() { return Err(format!("'{name}' ist leer")); }
    let mut out = vec![];
    for s in list {
        let s = s.as_str().ok_or_else(|| format!("'{name}' muss ein Puck-Typ sein"))?;
        let s = if s == "*" { "any" } else { s };
        if !(s == "any" || s == "slave" || KINDS.contains(&s)) {
            if s == "master" && no_master { return Err(format!("'{name}': der Master ist hier nicht erlaubt")); }
            if !catalog::is_known(s) { return Err(format!("Unbekannter Puck-Typ '{s}' in '{name}'")); }
        }
        out.push(s.to_string());
    }
    Ok(out)
}
fn matches(spec: &[String], ty: &str, kind: &str) -> bool {
    spec.iter().any(|s| match s.as_str() { "any" => ty != "master", "slave" => ty == "bus", k if KINDS.contains(&k) => kind == k, t => ty == t })
}
fn pool<'a>(s: &'a Snap, spec: &[String]) -> Vec<&'a Rec> {
    let mut out: Vec<&Rec> = s.pucks.iter().filter(|p| matches(spec, &p.ty, &p.kind)).collect();
    if spec.iter().any(|x| x == "master") { out.insert(0, &s.master); }
    out
}
fn num(g: &Value, k: &str) -> R<Option<f64>> {
    match g.get(k) { None => Ok(None), Some(v) => v.as_f64().filter(|x| x.is_finite()).map(Some).ok_or_else(|| format!("'{k}' muss eine Zahl sein")) }
}
fn int(g: &Value, k: &str, lo: Option<i64>) -> R<Option<i64>> {
    match num(g, k)? {
        None => Ok(None),
        Some(v) => { if v.fract() != 0.0 || lo.is_some_and(|l| (v as i64) < l) { return Err(format!("'{k}' muss eine ganze Zahl{} sein", lo.map(|l| format!(" ≥ {l}")).unwrap_or_default())); } Ok(Some(v as i64)) }
    }
}
fn boolean(g: &Value, k: &str, d: bool) -> R<bool> { match g.get(k) { None => Ok(d), Some(v) => v.as_bool().ok_or_else(|| format!("'{k}' muss true oder false sein")) } }
fn range(g: &Value, dmin: Option<f64>) -> R<(Option<f64>, Option<f64>)> {
    let lo = num(g, "min")?.or(dmin);
    let hi = num(g, "max")?;
    if lo.is_none() && hi.is_none() { return Err("'min' oder 'max' fehlt".into()); }
    Ok((lo, hi))
}
fn in_range(v: f64, lo: Option<f64>, hi: Option<f64>) -> bool { lo.is_none_or(|l| v >= l) && hi.is_none_or(|h| v <= h) }
fn step_idx(g: &Value) -> R<usize> { int(g, "index", Some(1))?.map(|i| i as usize).ok_or_else(|| "'index' fehlt (Schritt, ab 1)".to_string()) }
fn root_of(v: &Value) -> R<i32> {
    if let Some(n) = v.as_i64() { if (0..=11).contains(&n) { return Ok(n as i32); } }
    if let Some(s) = v.as_str() {
        let r = match s.to_lowercase().as_str() { "c" => 0, "c#" | "db" => 1, "d" => 2, "d#" | "eb" => 3, "e" => 4, "f" => 5, "f#" | "gb" => 6, "g" => 7, "g#" | "ab" => 8, "a" => 9, "a#" | "bb" => 10, "b" | "h" => 11, _ => -1 };
        if r >= 0 { return Ok(r); }
    }
    Err(format!("Unbekannter Grundton '{v}'"))
}
enum Pat { List(Vec<usize>), Pos(Vec<bool>) }
fn parse_pattern(v: Option<&Value>) -> R<Pat> {
    match v {
        Some(Value::String(s)) => {
            let pos: R<Vec<bool>> = s.chars().filter(|c| !c.is_whitespace() && *c != '|').map(|c| match c { 'x' | 'X' | '1' => Ok(true), '.' | '-' | '_' | '0' => Ok(false), c => Err(format!("Ungültiges Zeichen '{c}' im Muster (x = an, . = aus)")) }).collect();
            let pos = pos?; if pos.is_empty() { return Err("Das Muster ist leer".into()); } Ok(Pat::Pos(pos))
        }
        Some(Value::Array(a)) if !a.is_empty() => {
            if a.iter().all(|x| x.is_boolean()) { return Ok(Pat::Pos(a.iter().map(|x| x.as_bool().unwrap()).collect())); }
            if a.iter().all(|x| x.as_u64().is_some_and(|n| n >= 1)) { return Ok(Pat::List(a.iter().map(|x| x.as_u64().unwrap() as usize).collect())); }
            Err("'steps': Text wie \"x...x...\", Liste von true/false oder Schrittnummern ab 1".into())
        }
        _ => Err("'steps' fehlt (Text, Liste von true/false oder Schrittnummern)".into()),
    }
}
fn targets(s: &Snap, p: &Rec, manual: bool) -> Vec<Dest> {
    let mut out = vec![];
    let own = |t: &Target| match t { Target::Master => Some(Dest::Master), Target::Puck(i) => Some(Dest::Puck(*i)), _ => None };
    if manual {
        if let Some(t) = p.to.as_ref().and_then(own) { if s.audio.get(&p.id) == Some(&t) || s.modulation.get(&p.id) == Some(&t.puck()) { out.push(t); } }
        if s.manual { for t in &p.also { if let Some(d) = own(t) { if s.extra.get(&p.id).is_some_and(|e| e.contains(&d)) { out.push(d); } } } }
    } else {
        if let Some(d) = s.audio.get(&p.id) { out.push(*d); }
        if let Some(Some(m)) = s.modulation.get(&p.id) { out.push(Dest::Puck(*m)); }
        if let Some(e) = s.extra.get(&p.id) { out.extend(e.iter().copied()); }
    }
    out
}
fn chain_exists(s: &Snap, specs: &[Vec<String>], manual: bool) -> bool {
    fn step(s: &Snap, p: &Rec, i: usize, specs: &[Vec<String>], manual: bool, seen: &mut BTreeSet<PuckId>) -> bool {
        if i == specs.len() { return true; }
        for t in targets(s, p, manual) {
            match t {
                Dest::Master => { if specs[i].iter().any(|x| x == "master") && i == specs.len() - 1 { return true; } }
                Dest::Puck(id) => {
                    let Some(q) = s.pucks.iter().find(|q| q.id == id) else { continue };
                    if seen.contains(&q.id) || !matches(&specs[i], &q.ty, &q.kind) { continue; }
                    seen.insert(q.id);
                    let r = step(s, q, i + 1, specs, manual, seen);
                    seen.remove(&q.id);
                    if r { return true; }
                }
            }
        }
        false
    }
    s.pucks.iter().any(|p| matches(&specs[0], &p.ty, &p.kind) && { let mut seen = BTreeSet::new(); seen.insert(p.id); step(s, p, 1, specs, manual, &mut seen) })
}

pub fn evaluate(goal: &Value, s: &Snap) -> GoalRes { eval(goal, s, 0) }
fn eval(goal: &Value, s: &Snap, depth: u32) -> GoalRes {
    let Some(name) = goal.get("goal").and_then(|n| n.as_str()) else { return GoalRes::err("Der Schlüssel \"goal\" fehlt") };
    match run(name, goal, s, depth) { Ok(r) => r, Err(e) => GoalRes::err(e) }
}
fn combine(kind: &str, g: &Value, s: &Snap, depth: u32) -> R<GoalRes> {
    if depth > 6 { return Err("Zu tief verschachtelt".into()); }
    let list: Vec<Value> = match g.get("of") { Some(Value::Array(a)) => a.clone(), Some(x) if kind == "not" => vec![x.clone()], _ => vec![] };
    if list.is_empty() { return Err("'of' fehlt".into()); }
    if kind == "not" {
        let inner = if list.len() == 1 { list[0].clone() } else { serde_json::json!({"goal": "all", "of": list}) };
        let r = eval(&inner, s, depth + 1);
        if r.state == GState::Unknown { return Ok(r); }
        return Ok(GoalRes::res(!r.done()));
    }
    let rs: Vec<GoalRes> = list.iter().map(|x| eval(x, s, depth + 1)).collect();
    if let Some(u) = rs.iter().find(|r| r.state == GState::Unknown) { return Ok(u.clone()); }
    let n = rs.iter().filter(|r| r.done()).count();
    Ok(GoalRes::cnt(if kind == "all" { n == rs.len() } else { n > 0 }, n as f64, if kind == "all" { rs.len() as f64 } else { 1.0 }))
}
fn run(name: &str, g: &Value, s: &Snap, depth: u32) -> R<GoalRes> {
    let need_pat = |spec: &[String]| -> R<()> {
        let ok = spec.iter().any(|x| match x.as_str() { "any" | "source" => true, "fx" | "mod" | "slave" => false, t => catalog::has_pattern(t) });
        if ok { Ok(()) } else { Err("Dieser Puck-Typ hat keinen Step-Ring ('puck')".into()) }
    };
    Ok(match name {
        "all" | "any" | "not" => return combine(name, g, s, depth),
        "puck" => {
            let spec = typespec(g.get("type"), "type", false)?;
            let max = int(g, "max", Some(0))?;
            let min = int(g, "min", Some(0))?.unwrap_or(if max.is_none() { 1 } else { 0 });
            let n = pool(s, &spec).len() as i64;
            GoalRes::cnt(n >= min && max.is_none_or(|m| n <= m), n as f64, min as f64)
        }
        "count_pucks" => {
            let max = int(g, "max", Some(0))?;
            let min = int(g, "min", Some(0))?.unwrap_or(if max.is_none() { 1 } else { 0 });
            let n = s.pucks.len() as i64;
            GoalRes::cnt(n >= min && max.is_none_or(|m| n <= m), n as f64, min as f64)
        }
        "slave" => { let min = int(g, "min", Some(0))?.unwrap_or(1); let n = s.pucks.iter().filter(|p| p.ty == "bus").count() as i64; GoalRes::cnt(n >= min, n as f64, min as f64) }
        "cable" => {
            let mut specs = vec![typespec(g.get("from"), "from", true)?];
            if let Some(v) = g.get("via") { let l: Vec<&Value> = match v { Value::Array(a) => a.iter().collect(), x => vec![x] }; for x in l { specs.push(typespec(Some(x), "via", true)?); } }
            specs.push(typespec(g.get("to"), "to", false)?);
            if specs.iter().enumerate().any(|(i, sp)| i < specs.len() - 1 && sp.iter().any(|x| x == "master")) { return Err("Der Master kann nur am Ende einer Kette stehen".into()); }
            GoalRes::res(chain_exists(s, &specs, boolean(g, "manual", false)?))
        }
        "chain" => {
            let ts = g.get("types").and_then(|t| t.as_array()).filter(|t| t.len() >= 2).ok_or_else(|| "'types' fehlt (Liste von mindestens zwei Puck-Typen)".to_string())?;
            let specs: R<Vec<Vec<String>>> = ts.iter().map(|t| typespec(Some(t), "types", false)).collect();
            let specs = specs?;
            if specs.iter().enumerate().any(|(i, sp)| i < specs.len() - 1 && sp.iter().any(|x| x == "master")) { return Err("Der Master kann nur am Ende einer Kette stehen".into()); }
            GoalRes::res(chain_exists(s, &specs, boolean(g, "manual", false)?))
        }
        "mod" => {
            let from = typespec(g.get("from"), "from", true)?;
            let to = typespec(g.get("to"), "to", true)?;
            let tp = g.get("param").map(|v| v.as_str().map(|x| x.to_string()).unwrap_or_else(|| v.to_string()));
            let ok = s.pucks.iter().any(|p| {
                if p.kind != "mod" || !matches(&from, &p.ty, &p.kind) { return false; }
                let mut ts: Vec<PuckId> = vec![];
                if let Some(Some(m)) = s.modulation.get(&p.id) { ts.push(*m); }
                if let Some(e) = s.extra.get(&p.id) { ts.extend(e.iter().filter_map(|d| d.puck())); }
                if !ts.iter().any(|t| s.pucks.iter().find(|q| q.id == *t).is_some_and(|q| matches(&to, &q.ty, &q.kind))) { return false; }
                match &tp { None => true, Some(t) => p.tp.as_deref().unwrap_or("main") == t || (t == "main" && p.tp.is_none()) }
            });
            GoalRes::res(ok)
        }
        "step" => {
            let spec = typespec(g.get("puck"), "puck", true)?; need_pat(&spec)?;
            let i = step_idx(g)?; let on = boolean(g, "on", true)?;
            GoalRes::res(pool(s, &spec).iter().any(|p| p.steps.as_ref().is_some_and(|st| i <= st.len() && st[i - 1] == on)))
        }
        "pattern" => {
            let spec = typespec(g.get("puck"), "puck", true)?; need_pat(&spec)?;
            let pt = parse_pattern(g.get("steps"))?; let exact = boolean(g, "exact", false)?;
            GoalRes::res(pool(s, &spec).iter().any(|p| {
                let Some(st) = &p.steps else { return false };
                let mut want = vec![false; st.len()];
                match &pt {
                    Pat::List(l) => { for i in l { if *i > st.len() { return false; } want[i - 1] = true; } }
                    Pat::Pos(ps) => { for (i, on) in ps.iter().enumerate() { if *on { if i >= st.len() { return false; } want[i] = true; } } }
                }
                want.iter().enumerate().all(|(i, w)| if *w { st[i] } else { !exact || !st[i] })
            }))
        }
        "steps_count" => {
            let spec = typespec(g.get("puck"), "puck", true)?; need_pat(&spec)?;
            let (lo, hi) = range(g, if g.get("max").is_none() { Some(1.0) } else { None })?;
            let mut best = 0usize;
            let ok = pool(s, &spec).iter().any(|p| p.steps.as_ref().is_some_and(|st| { let n = st.iter().filter(|x| **x).count(); best = best.max(n); in_range(n as f64, lo, hi) }));
            GoalRes::cnt(ok, best as f64, lo.unwrap_or(0.0))
        }
        "length" => {
            let spec = typespec(g.get("puck"), "puck", true)?; need_pat(&spec)?;
            let (lo, hi) = if g.get("steps").is_some() { let v = int(g, "steps", Some(2))?.map(|x| x as f64); (v, v) } else { range(g, None)? };
            GoalRes::res(pool(s, &spec).iter().any(|p| p.len > 0 && in_range(p.len as f64, lo, hi)))
        }
        "swing" => {
            let spec = typespec(g.get("puck"), "puck", false)?; let (lo, hi) = range(g, None)?;
            GoalRes::res(pool(s, &spec).iter().any(|p| if p.ty == "master" { in_range(p.c as f64, lo, hi) } else { p.swing.is_some_and(|x| in_range(x as f64, lo, hi)) }))
        }
        "note" => {
            let spec = typespec(g.get("puck"), "puck", true)?; let i = step_idx(g)?;
            let (lo, hi) = if g.get("degree").is_some() { let v = int(g, "degree", None)?.map(|x| x as f64); (v, v) } else { range(g, None)? };
            GoalRes::res(pool(s, &spec).iter().any(|p| p.notes.as_ref().is_some_and(|n| i <= n.len() && n[i - 1].is_some_and(|v| in_range(v as f64, lo, hi)))))
        }
        "stepattr" => {
            let spec = typespec(g.get("puck"), "puck", true)?; need_pat(&spec)?;
            let attr = g.get("attr").and_then(|a| a.as_str()).unwrap_or("");
            if !["prob", "rat", "shf", "hold", "slide", "acc"].contains(&attr) { return Err("'attr' muss prob, rat, shf, hold, slide oder acc sein".into()); }
            let i = step_idx(g)?;
            let flag = attr == "slide" || attr == "acc";
            let (lo, hi) = if flag { let v = if boolean(g, "on", true)? { 1.0 } else { 0.0 }; (Some(v), Some(v)) } else if g.get("value").is_some() { let v = num(g, "value")?; (v, v) } else { range(g, None)? };
            GoalRes::res(pool(s, &spec).iter().any(|p| {
                let v: Option<f64> = match attr {
                    "prob" => p.prob.get(i - 1).map(|x| *x as f64), "rat" => p.rat.get(i - 1).map(|x| *x as f64), "shf" => p.shf.get(i - 1).map(|x| *x as f64), "hold" => p.hold.get(i - 1).map(|x| *x as f64),
                    "slide" => p.slide.get(i - 1).map(|x| if *x { 1.0 } else { 0.0 }), _ => p.acc.get(i - 1).map(|x| if *x { 1.0 } else { 0.0 }),
                };
                v.is_some_and(|v| in_range(v, lo, hi))
            }))
        }
        "param" => {
            let spec = typespec(g.get("puck"), "puck", false)?;
            let w = g.get("which").and_then(|x| x.as_str()).unwrap_or("");
            if !["a", "b", "c", "level"].contains(&w) { return Err("'which' muss a, b, c oder level sein".into()); }
            let (lo, hi) = range(g, None)?;
            GoalRes::res(pool(s, &spec).iter().any(|p| in_range(match w { "a" => p.a, "b" => p.b, "c" => p.c, _ => p.level } as f64, lo, hi)))
        }
        "env" => {
            let spec = typespec(g.get("puck"), "puck", true)?;
            let w = g.get("which").and_then(|x| x.as_str()).unwrap_or("");
            let idx = match w { "a" => 0, "d" => 1, "s" => 2, "r" => 3, _ => return Err("'which' muss a, d, s oder r sein".into()) };
            let (lo, hi) = range(g, None)?;
            GoalRes::res(pool(s, &spec).iter().any(|p| p.env.is_some_and(|e| in_range(e[idx] as f64, lo, hi))))
        }
        "bpm" => { let (lo, hi) = range(g, None)?; GoalRes::cnt(in_range(s.bpm as f64, lo, hi), s.bpm.round() as f64, lo.unwrap_or(0.0)) }
        "playing" => GoalRes::res(s.playing == boolean(g, "on", true)?),
        "key" => {
            if g.get("root").is_none() && g.get("scale").is_none() { return Err("'root' oder 'scale' fehlt".into()); }
            let mut ok = true;
            if let Some(r) = g.get("root") { ok &= s.key == root_of(r)?; }
            if let Some(sc) = g.get("scale").and_then(|x| x.as_str()) { if !pt_core::music::SCALES.iter().any(|d| d.id == sc) { return Err(format!("Unbekannte Tonleiter '{sc}'")); } ok &= s.scale == sc; }
            GoalRes::res(ok)
        }
        "prog" => match g.get("id").and_then(|x| x.as_str()) { Some(id) => { if !pt_core::music::PROGRESSIONS.iter().any(|p| p.id == id) { return Err(format!("Unbekannte Akkordfolge '{id}'")); } GoalRes::res(s.prog == id) } None => GoalRes::res(s.prog != "off") },
        "groove" => match g.get("id").and_then(|x| x.as_str()) { Some(id) => { if !pt_core::music::GROOVES.iter().any(|p| p.id == id) { return Err(format!("Unbekannte Groove-Vorlage '{id}'")); } GoalRes::res(s.groove == id) } None => GoalRes::res(s.groove != "off") },
        "mute" => { let on = boolean(g, "on", true)?; let spec = typespec(g.get("puck"), "puck", false)?; GoalRes::res(pool(s, &spec).iter().any(|p| p.mute == on)) }
        "bypass" => { let on = boolean(g, "on", true)?; let spec = typespec(g.get("puck"), "puck", false)?; GoalRes::res(pool(s, &spec).iter().any(|p| p.kind == "fx" && p.bypass == on)) }
        "solo" => match g.get("puck") { None => GoalRes::res(s.pucks.iter().any(|p| p.solo)), Some(_) => { let spec = typespec(g.get("puck"), "puck", false)?; GoalRes::res(pool(s, &spec).iter().any(|p| p.solo)) } },
        "selected" => { let spec = typespec(g.get("type"), "type", false)?; GoalRes::res(s.selected.iter().any(|t| { let kind = if t == "master" { "master".to_string() } else { match catalog::kind(t) { Some(catalog::Kind::Source) => "source", Some(catalog::Kind::Fx) => "fx", Some(catalog::Kind::Mod) => "mod", _ => "" }.into() }; matches(&spec, t, &kind) })) }
        "scene_saved" => {
            if g.get("slot").is_some() { let sl = int(g, "slot", Some(1))?.unwrap_or(1); if sl > 8 { return Err("'slot' liegt zwischen 1 und 8".into()); } GoalRes::res(s.scenes.contains(&((sl - 1) as usize))) }
            else { let min = int(g, "min", Some(1))?.unwrap_or(1); GoalRes::cnt(s.scenes.len() as i64 >= min, s.scenes.len() as f64, min as f64) }
        }
        "song" => { let min = int(g, "min", Some(1))?.unwrap_or(2); GoalRes::cnt(s.song as i64 >= min, s.song as f64, min as f64) }
        "motion" => { let min = int(g, "min", Some(1))?.unwrap_or(1); GoalRes::cnt(s.lanes as i64 >= min, s.lanes as f64, min as f64) }
        "bank" => { let min = int(g, "min", Some(1))?.unwrap_or(1); GoalRes::cnt(s.bank as i64 >= min, s.bank as f64, min as f64) }
        "cables" => { let m = g.get("mode").and_then(|x| x.as_str()).unwrap_or(""); if m != "manual" && m != "auto" { return Err("'mode' muss manual oder auto sein".into()); } GoalRes::res((m == "manual") == s.manual) }
        "prop" => {
            let spec = typespec(g.get("puck"), "puck", true)?;
            if g.get("name").is_none() && g.get("group").is_none() && g.get("color").is_none() { return Err("'name', 'group' oder 'color' fehlt".into()); }
            GoalRes::res(pool(s, &spec).iter().any(|p| {
                (g.get("name").is_none_or(|n| n.as_bool() == Some(true) && p.name || n.as_bool().is_none() && p.name))
                    && g.get("group").is_none_or(|x| if x.as_bool() == Some(true) { p.grp.is_some() } else { p.grp == x.as_i64() })
                    && g.get("color").is_none_or(|x| x.as_bool() != Some(true) || p.col)
            }))
        }
        "duck" => { let l: Vec<&Rec> = if g.get("puck").is_none() { s.pucks.iter().collect() } else { pool(s, &typespec(g.get("puck"), "puck", false)?) }; GoalRes::res(l.iter().any(|p| p.dk.is_some_and(|d| s.pucks.iter().any(|q| q.id == d)))) }
        "sidechain" => { let l: Vec<&Rec> = if g.get("puck").is_none() { s.pucks.iter().collect() } else { pool(s, &typespec(g.get("puck"), "puck", false)?) }; GoalRes::res(l.iter().any(|p| p.sc.is_some_and(|d| s.pucks.iter().any(|q| q.id == d)))) }
        "heard" => { let db = num(g, "min_db")?.unwrap_or(-30.0); GoalRes::cnt(s.heard_db as f64 >= db, s.heard_db.round() as f64, db) }
        "event" => {
            let n = g.get("name").and_then(|x| x.as_str()).ok_or_else(|| "Ereignis fehlt".to_string())?;
            if !EVENTS.contains(&n) { return Err(format!("Unbekanntes Ereignis '{n}'")); }
            let min = int(g, "min", Some(1))?.unwrap_or(1); let have = s.events.get(n).copied().unwrap_or(0) as i64;
            GoalRes::cnt(have >= min, have as f64, min as f64)
        }
        "variant" => {
            // sound variant (selection field "Sound variant" in the inspector): `index` exactly or `min`/`max` (number in the name list, from 0)
            let spec = typespec(g.get("puck"), "puck", true)?;
            if spec.iter().any(|t| catalog::is_known(t) && crate::variants::names(t).is_empty()) { return Err("Dieser Puck-Typ hat keine Klangvarianten ('puck')".into()); }
            let (lo, hi) = if g.get("index").is_some() { let v = int(g, "index", Some(0))?.map(|x| x as f64); (v, v) } else { range(g, None)? };
            GoalRes::res(pool(s, &spec).iter().any(|p| p.var.is_some_and(|v| in_range(v as f64, lo, hi))))
        }
        "ex" => {
            // extra value from "Properties"/"More" (`ex`): number (`min`/`max`/`value`), yes/no (`on`) or text (`is`, e.g. reverb room);
            // if the key is missing (= default), `default` applies, otherwise the goal is open
            let spec = typespec(g.get("puck"), "puck", true)?;
            let key = g.get("key").and_then(|k| k.as_str()).ok_or_else(|| "'key' fehlt (Name des Zusatzwerts)".to_string())?;
            let known = ["un", "room", "quant", "dd", "ch"].contains(&key)
                || catalog::EX_INT_KEYS.iter().any(|(k, _, _)| *k == key)
                || catalog::EX_FLOAT_KEYS.iter().any(|(k, _, _)| *k == key)
                || catalog::EX_BOOL_KEYS.iter().any(|k| *k == key);
            if !known { return Err(format!("Unbekannter Zusatzwert '{key}'")); }
            if let Some(want) = g.get("is").and_then(|v| v.as_str()) {
                return Ok(GoalRes::res(pool(s, &spec).iter().any(|p| p.ex.get(key).and_then(|v| v.as_str()) == Some(want))));
            }
            let dflt = num(g, "default")?;
            let (lo, hi) = if g.get("on").is_some() { let v = if boolean(g, "on", true)? { 1.0 } else { 0.0 }; (Some(v), Some(v)) } else if g.get("value").is_some() { let v = num(g, "value")?; (v, v) } else { range(g, None)? };
            GoalRes::res(pool(s, &spec).iter().any(|p| {
                let v = match p.ex.get(key) { Some(Value::Bool(b)) => Some(if *b { 1.0 } else { 0.0 }), Some(x) => x.as_f64(), None => dflt };
                v.is_some_and(|v| in_range(v, lo, hi))
            }))
        }
        other => return Err(format!("Unbekanntes Ziel '{other}'")),
    })
}

pub const EVENTS: &[&str] = &[
    "play", "stop", "rewind", "undo", "redo", "cut", "copy", "paste", "duplicate", "delete", "select", "open_inspector", "zoom", "fit", "tap_tempo", "bank_add",
    "scene_store", "scene_switch", "song_play", "record_motion", "rec_wav", "midi_learn", "export", "export_midi", "stage", "commands", "cable_mode", "tab",
    "tab_source", "tab_tone", "tab_space", "tab_mod", "tab_mixer", "tab_scenes", "tab_auto", "tab_midi",
];

/// Laufende Lektion
#[derive(Default)]
pub struct Runner {
    pub active: Option<String>,
    pub step: usize,
    pub results: Vec<GoalRes>,
    pub quiz_answers: Vec<Option<usize>>,
    pub show_hint: bool,
    pub finished: bool,
    pub heard_db: f32,
    pub events: BTreeMap<String, u32>,
    pub last_rev: u64,
}
impl Runner {
    pub fn start(&mut self, id: &str) { *self = Runner { active: Some(id.to_string()), heard_db: -120.0, last_rev: u64::MAX, ..Default::default() }; }
    pub fn stop(&mut self) { self.active = None; self.results.clear(); self.finished = false; }
    pub fn event(&mut self, name: &str) { *self.events.entry(name.to_string()).or_insert(0) += 1; }
    pub fn check(&mut self, lesson: &Lesson, snap: &Snap) {
        self.results = lesson.goals.iter().map(|g| evaluate(&g.check, snap)).collect();
    }
    pub fn step_done(&self, lesson: &Lesson) -> bool {
        lesson.steps.get(self.step).is_none_or(|st| st.goals.iter().all(|i| self.results.get(*i).is_some_and(|r| r.done())))
    }
    pub fn all_done(&self) -> bool { !self.results.is_empty() && self.results.iter().all(|r| r.done()) }
    pub fn quiz_ok(&self, lesson: &Lesson) -> bool { lesson.quiz.is_empty() || lesson.quiz.iter().enumerate().all(|(i, q)| self.quiz_answers.get(i).copied().flatten() == Some(q.correct)) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pt_core::world::compute_links;
    use serde_json::json;

    fn snap_of(s: &Scene) -> Snap {
        let l = compute_links(s);
        let ev = BTreeMap::new();
        snapshot(&SnapIn { scene: s, links: &l, solo: None, selected: vec![], playing: false, bank: 0, heard_db: -120.0, events: &ev })
    }
    fn table() -> Scene {
        let mut s = Scene::default();
        s.spawn_puck("kick", 200.0, 0.0);
        s.spawn_puck("hat", -200.0, 0.0);
        s
    }

    #[test] fn all_builtin_lessons_parse_and_have_valid_goals() {
        let lib = Library::builtin();
        assert_eq!(lib.lessons.len(), 95);
        assert!(!lib.curriculum.levels.is_empty());
        let s = snap_of(&Scene::default());
        for (id, l) in &lib.lessons {
            assert!(!l.goals.is_empty(), "{id}");
            for (i, g) in l.goals.iter().enumerate() {
                let r = evaluate(&g.check, &s);
                assert!(r.state != GState::Unknown, "{id} Ziel {i}: {:?}", r.error);
            }
            for st in &l.steps { for gi in &st.goals { assert!(*gi < l.goals.len(), "{id}"); } }
            for c in l.start.as_object().map(|_| ()).iter() { let _ = c; }
        }
    }
    #[test] fn every_lesson_start_scene_imports() {
        let lib = Library::builtin();
        for (id, l) in &lib.lessons {
            if l.start.is_object() { assert!(crate::adapters::import_legacy_value(&l.start).is_ok(), "{id}"); }
        }
    }
    /// QA A8: "Start the clock and listen to how it plays" needs an audible starting pattern – but the goals (≥ 4 steps, step 1) must not already be met
    #[test] fn first_table_3_starts_audible_but_goals_open() {
        let lib = Library::builtin();
        let l = &lib.lessons["first-table-3"];
        let loaded = crate::adapters::import_legacy_value(&l.start).unwrap();
        let sc = &loaded.scene;
        let k = sc.pucks.iter().find(|p| p.ty == "kick").unwrap();
        let on = pt_core::catalog::active_pattern(k).unwrap().iter().filter(|x| **x).count();
        assert!((1..4).contains(&on), "Kick-Startmuster hat {on} Schritte");
        let s = snap_of(sc);
        assert!(!evaluate(&l.goals[1].check, &s).done() && !evaluate(&l.goals[2].check, &s).done());
    }
    #[test] fn optional_chapters_do_not_block_progress() {
        let lib = Library::builtin();
        let opt = lib.optional_ids();
        for id in ["asm-sample", "asm-vst", "midi-1", "midi-finale", "xmidi-1"] { assert!(opt.contains(id), "{id} muss optional sein"); }
        assert!(!opt.contains("first-table-1") && !opt.contains("pf-delay-reverb"));
        let mut prog = Progress::default();
        for id in lib.lessons.keys() { if !opt.contains(id.as_str()) { prog.mark(id, "2026-12-01"); } }
        assert!(lib.next_open(&prog).is_none(), "optionale Lektionen dürfen „Weiter mit“ nicht anbieten");
        let ((d, t), (od, ot)) = lib.counts(&prog);
        assert_eq!(d, t); assert_eq!(od, 0); assert_eq!(ot, opt.len());
        assert_eq!(t + ot, lib.lessons.len());
    }
    #[test] fn curriculum_references_existing_lessons() {
        let lib = Library::builtin();
        for lv in &lib.curriculum.levels { for ch in &lv.chapters { for id in &ch.lessons { assert!(lib.lessons.contains_key(id), "{id}"); } } }
    }
    #[test] fn puck_goal_counts() {
        let s = snap_of(&table());
        assert!(evaluate(&json!({"goal":"puck","type":"kick","min":1}), &s).done());
        assert!(!evaluate(&json!({"goal":"puck","type":"kick","min":2}), &s).done());
        assert!(evaluate(&json!({"goal":"count_pucks","min":2}), &s).done());
        assert!(evaluate(&json!({"goal":"puck","type":"source","min":2}), &s).done());
        assert!(evaluate(&json!({"goal":"puck","type":"delay","max":0}), &s).done());
    }
    #[test] fn pattern_and_steps_goals() {
        let mut sc = table();
        let k = sc.pucks.iter().find(|p| p.ty == "kick").unwrap().id;
        sc.clear_steps(k);
        for i in [0usize, 4, 8, 12] { sc.toggle_step(k, i, Some(true)); }
        let s = snap_of(&sc);
        assert!(evaluate(&json!({"goal":"pattern","puck":"kick","steps":[1,5,9,13],"exact":true}), &s).done());
        assert!(evaluate(&json!({"goal":"pattern","puck":"kick","steps":"x...x...x...x..."}), &s).done());
        assert!(evaluate(&json!({"goal":"steps_count","puck":"kick","min":4}), &s).done());
        assert!(!evaluate(&json!({"goal":"steps_count","puck":"kick","min":5}), &s).done());
        assert!(evaluate(&json!({"goal":"step","puck":"kick","index":5,"on":true}), &s).done());
        assert!(evaluate(&json!({"goal":"length","puck":"kick","steps":16}), &s).done());
    }
    #[test] fn param_bpm_key_goals() {
        let mut sc = table();
        let m = sc.master_id().unwrap();
        sc.set_param(m, pt_core::automation::Param::A, 0.5);
        sc.key = 9; sc.scale = "minor".into();
        let s = snap_of(&sc);
        assert!(evaluate(&json!({"goal":"bpm","min":120,"max":130}), &s).done());
        assert!(evaluate(&json!({"goal":"key","root":"A","scale":"minor"}), &s).done());
        assert!(!evaluate(&json!({"goal":"key","root":"C"}), &s).done());
        assert!(evaluate(&json!({"goal":"param","puck":"kick","which":"a","min":0.1,"max":0.3}), &s).done());
    }
    #[test] fn combinators() {
        let s = snap_of(&table());
        assert!(evaluate(&json!({"goal":"any","of":[{"goal":"puck","type":"delay"},{"goal":"puck","type":"kick"}]}), &s).done());
        assert!(!evaluate(&json!({"goal":"all","of":[{"goal":"puck","type":"delay"},{"goal":"puck","type":"kick"}]}), &s).done());
        assert!(evaluate(&json!({"goal":"not","of":{"goal":"puck","type":"delay"}}), &s).done());
    }
    #[test] fn unknown_goal_reports_error() {
        let s = snap_of(&table());
        let r = evaluate(&json!({"goal":"quatsch"}), &s);
        assert_eq!(r.state, GState::Unknown);
        assert!(r.error.unwrap().contains("quatsch"));
        assert_eq!(evaluate(&json!({"goal":"puck","type":"nix"}), &s).state, GState::Unknown);
    }
    #[test] fn events_and_heard() {
        let mut sc = snap_of(&table());
        sc.events.insert("scene_switch".into(), 2);
        sc.heard_db = -10.0;
        assert!(evaluate(&json!({"goal":"event","name":"scene_switch","min":2}), &sc).done());
        assert!(!evaluate(&json!({"goal":"event","name":"scene_switch","min":3}), &sc).done());
        assert!(evaluate(&json!({"goal":"heard","min_db":-25}), &sc).done());
    }
    #[test] fn cable_chain_via_proximity() {
        let mut s = Scene::default();
        let b = s.spawn_puck("bass", 150.0, 0.0).unwrap();
        let d = s.spawn_puck("delay", 280.0, 0.0).unwrap();
        let _ = (b, d);
        let sn = snap_of(&s);
        // chain source → effect → master depends on proximity; the goal checker must never crash
        let r = evaluate(&json!({"goal":"chain","types":["bass","delay","master"]}), &sn);
        assert!(r.state != GState::Unknown);
        assert!(!evaluate(&json!({"goal":"cable","from":"bass","to":"delay","manual":true}), &sn).done());
    }
    #[test] fn variant_and_ex_goals() {
        let mut sc = table();
        let s0 = snap_of(&sc);
        // Default: kick c = 0 → variant 0; missing extra value → `default` decides
        assert!(evaluate(&json!({"goal":"variant","puck":"kick","index":0}), &s0).done());
        assert!(!evaluate(&json!({"goal":"variant","puck":"kick","min":1}), &s0).done());
        assert!(!evaluate(&json!({"goal":"ex","puck":"kick","key":"sat","min":0.5}), &s0).done());
        assert!(evaluate(&json!({"goal":"ex","puck":"kick","key":"sat","max":0.1,"default":0}), &s0).done());
        for p in sc.pucks.iter_mut().filter(|p| p.ty == "kick") {
            p.ex.insert("var".into(), json!(9));
            p.ex.insert("sat".into(), json!(0.6));
            p.ex.insert("room".into(), json!("plate"));
        }
        let s1 = snap_of(&sc);
        assert!(evaluate(&json!({"goal":"variant","puck":"kick","index":9}), &s1).done());
        assert!(evaluate(&json!({"goal":"variant","puck":"kick","min":8,"max":10}), &s1).done());
        assert!(evaluate(&json!({"goal":"ex","puck":"kick","key":"sat","min":0.5}), &s1).done());
        assert!(evaluate(&json!({"goal":"ex","puck":"kick","key":"room","is":"plate"}), &s1).done());
        assert!(!evaluate(&json!({"goal":"ex","puck":"kick","key":"room","is":"hall"}), &s1).done());
        // errors are reported, not swallowed
        assert_eq!(evaluate(&json!({"goal":"ex","puck":"kick","key":"quatsch","min":1}), &s1).state, GState::Unknown);
        assert_eq!(evaluate(&json!({"goal":"variant","puck":"delay","index":1}), &s1).state, GState::Unknown);
    }
    #[test] fn runner_step_logic() {
        let lib = Library::builtin();
        let l = lib.lessons.get("first-table-1").unwrap();
        let mut r = Runner::default();
        r.start(&l.id);
        let s = snap_of(&Scene::default());
        r.check(l, &s);
        assert_eq!(r.results.len(), l.goals.len());
        assert!(!r.all_done());
    }
}
