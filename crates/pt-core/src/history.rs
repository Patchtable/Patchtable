//! Undo / redo. Port of `history.js`: the table is a single, manageable state. Instead of making every action
//! individually reversible, the history compares the state (`observe`); after a short rest (and never in the middle of a
//! drag gesture) the previous one moves onto the undo stack. Restoring writes the state back in place:
//! existing pucks keep their ID, only what is missing is created anew.
//!
//! The state includes: key, scale, chord progression, groove, cable mode, master controls, attribution and all pucks (except
//! the master puck itself: position and mute of the master are never "restored"). Not included are camera, selection, solo,
//! name and notes, scenes, motions, MIDI assignments and embedded samples.
//!
//! Time always comes from the caller (`now_ms`, any clock in milliseconds): the history is therefore deterministically testable.
//! The states are kept zlib-packed in memory (typically a few KB per step, at most [`MAX_STEPS`] steps).
//!
//! Typical flow of the UI: on every screen update `observe(&scene, now)`; on pointer press `pointer_down(now)`
//! / `pointer_up(now)`, on the mouse wheel over the table `wheel(now)`; Ctrl+Z → `undo(&mut scene, now)`. Changes that should not go into
//! the history (scene changes, motions) run in [`History::quietly`]; several changes as one step between
//! [`History::begin_group`] and [`History::end_group`].
use crate::automation::{AutoLanes, Driven};
use crate::catalog;
use crate::model::*;
use crate::music;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Write};

/// the history remembers this many steps
pub const MAX_STEPS: usize = 100;
/// rest in ms until a change counts as one step
pub const IDLE_MS: u64 = 350;
/// ms without mouse wheel until a wheel sequence counts as one step
pub const WHEEL_GAP_MS: u64 = 700;
/// a stuck pointer press locks the history for this long at most
pub const GESTURE_TIMEOUT_MS: u64 = 6000;
/// minimum distance between two state comparisons in `observe` (limits the compute load on every frame)
pub const MIN_CHECK_MS: u64 = 30;

/// The recorded state
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct State {
    pub key: i32,
    pub scale: String,
    pub prog: String,
    #[serde(default)]
    pub prog_deg: Option<Vec<u8>>,
    #[serde(default)]
    pub groove: Option<(String, f32)>,
    pub manual_cables: bool,
    pub master: Master,
    #[serde(default)]
    pub credit: Option<Value>,
    pub pucks: Vec<Puck>,
    pub next_id: PuckId,
}

impl State {
    pub fn capture(s: &Scene) -> State {
        State {
            key: s.key, scale: s.scale.clone(), prog: s.prog.clone(), prog_deg: s.prog_deg.clone(), groove: s.groove.clone(),
            manual_cables: s.manual_cables, master: s.master.clone(), credit: s.credit.clone(),
            pucks: s.pucks.iter().filter(|p| p.ty != "master").cloned().collect(), next_id: s.next_id,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Why { Edit, Replace }

#[derive(Debug, Clone)]
struct Entry {
    /// zlib-compressed state
    blob: Vec<u8>,
    /// counter of foreign changes already contained in it
    n: u64,
    at: u64,
    why: Why,
}

fn pack(json: &str) -> Vec<u8> {
    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::new(3));
    let _ = z.write_all(json.as_bytes());
    z.finish().unwrap_or_default()
}
fn unpack(blob: &[u8]) -> Option<State> {
    let mut s = String::new();
    flate2::read::ZlibDecoder::new(blob).take(64 << 20).read_to_string(&mut s).ok()?;
    serde_json::from_str(&s).ok()
}

/// result of `undo`/`redo`/`jump`
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Applied {
    /// number of steps taken
    pub steps: usize,
    /// pucks that changed (and are still there), for selecting; empty if there are more than 12
    pub select: Vec<PuckId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemKind { Start, Done, Now, Redo }
/// entry of the history list
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    /// distance to the present state in steps (negative = back, positive = forward)
    pub pos: i32,
    pub text: String,
    /// Time of the step (ms, 0 = unknown)
    pub at: u64,
    pub kind: ItemKind,
}

#[derive(Debug, Clone)]
pub struct History {
    undo: Vec<Entry>,
    redo: Vec<Entry>,
    /// last recorded state (uncompressed, for the quick comparison)
    base: Option<String>,
    max: usize,
    idle: u64,
    seq: u64,
    // Beobachtung
    last_check: Option<u64>,
    last_hash: u64,
    /// Comparison hash of the recorded initial state
    base_hash: u64,
    dirty_since: Option<u64>,
    // Gesten
    down: u32,
    down_at: u64,
    wheel_at: Option<u64>,
    quiet: u32,
    group_base: Option<String>,
}

fn hash(s: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    s.hash(&mut h);
    h.finish()
}

fn state_json(scene: &Scene) -> String { serde_json::to_string(&State::capture(scene)).unwrap_or_default() }

/// state text without the steered controls (a running motion changes them by itself) and without attribution – only for
/// comparing: neither is a history step
fn plain(json: &str, auto: &AutoLanes, master: Option<PuckId>) -> String {
    let Ok(mut v) = serde_json::from_str::<Value>(json) else { return json.to_string() };
    if let Some(o) = v.as_object_mut() { o.remove("credit"); }
    if auto.iter().any(|l| l.on) {
        let zero = |obj: &mut Value, d: Driven, keys: [(&str, bool); 6]| { for (k, hit) in keys { if hit { obj[k] = Value::from(0); } } let _ = d; };
        if let Some(m) = master {
            let d = auto.driven(m);
            if let Some(mm) = v.get_mut("master") { for (k, hit) in [("a", d.a), ("b", d.b), ("c", d.c)] { if hit { mm[k] = Value::from(0); } } }
        }
        if let Some(ps) = v.get_mut("pucks").and_then(|p| p.as_array_mut()) {
            for q in ps.iter_mut() {
                let Some(id) = q.get("id").and_then(|i| i.as_u64()) else { continue };
                let d = auto.driven(id as PuckId);
                zero(q, d, [("a", d.a), ("b", d.b), ("c", d.c), ("level", d.level), ("x", d.x), ("y", d.y)]);
            }
        }
    }
    v.to_string()
}

impl Default for History { fn default() -> Self { History::with_limits(MAX_STEPS, IDLE_MS) } }

impl History {
    /// new history with today's state as the starting point
    pub fn new(scene: &Scene) -> Self {
        let mut h = History::with_limits(MAX_STEPS, IDLE_MS);
        h.reset(scene);
        h
    }
    pub fn with_limits(max: usize, idle_ms: u64) -> Self {
        History { undo: vec![], redo: vec![], base: None, max: max.max(1), idle: idle_ms, seq: 0,
            last_check: None, last_hash: 0, base_hash: 0, dirty_since: None, down: 0, down_at: 0, wheel_at: None, quiet: 0, group_base: None }
    }
    /// new starting point, history empty (new table, file opened)
    pub fn reset(&mut self, scene: &Scene) {
        self.undo.clear(); self.redo.clear();
        let j = state_json(scene);
        self.last_hash = hash(&plain(&j, &scene.auto, scene.master_id()));
        self.base = Some(j);
        self.base_hash = self.last_hash;
        self.dirty_since = None; self.last_check = None; self.group_base = None; self.quiet = 0; self.down = 0;
    }
    pub fn can_undo(&self) -> bool { !self.undo.is_empty() }
    pub fn can_redo(&self) -> bool { !self.redo.is_empty() }
    /// (undo steps, redo steps)
    pub fn sizes(&self) -> (usize, usize) { (self.undo.len(), self.redo.len()) }
    pub fn max_steps(&self) -> usize { self.max }
    /// approximate memory needed for the remembered steps in bytes
    pub fn memory_bytes(&self) -> usize { self.undo.iter().chain(self.redo.iter()).map(|e| e.blob.len()).sum::<usize>() + self.base.as_ref().map_or(0, |b| b.len()) }
    /// Is a change running that has not yet been recorded as a step?
    pub fn pending(&self) -> bool { self.dirty_since.is_some() }

    // ---------------------------------------------------------------------------------------- Gesten
    /// pointer (mouse, finger, pen) pressed: nothing is recorded in the middle of a gesture
    pub fn pointer_down(&mut self, now_ms: u64) { if self.down == 0 { self.down_at = now_ms; } self.down += 1; }
    pub fn pointer_up(&mut self) { self.down = self.down.saturating_sub(1); }
    /// window loses focus: forget pressed pointers
    pub fn pointer_reset(&mut self) { self.down = 0; }
    /// mouse wheel over the table: a wheel sequence is one step
    pub fn wheel(&mut self, now_ms: u64) { self.wheel_at = Some(now_ms); }
    fn gesture(&self, now: u64) -> bool {
        (self.down > 0 && now.saturating_sub(self.down_at) < GESTURE_TIMEOUT_MS) || self.wheel_at.is_some_and(|w| now.saturating_sub(w) < WHEEL_GAP_MS)
    }

    // ---------------------------------------------------------------------------------------- Beobachten
    /// compare the state and, if it has changed and has rested for `IDLE_MS` (and no gesture is running), record it as a step.
    /// Cheap enough to be called on every frame (compared at most every `MIN_CHECK_MS`).
    /// Returns `true` if a new step was created.
    pub fn observe(&mut self, scene: &Scene, now_ms: u64) -> bool {
        if self.quiet > 0 || self.group_base.is_some() { return false; }
        if self.base.is_none() { self.reset(scene); return false; }
        if let Some(l) = self.last_check { if now_ms.saturating_sub(l) < MIN_CHECK_MS && self.dirty_since.is_none() { return false; } }
        self.last_check = Some(now_ms);
        let j = state_json(scene);
        let h = hash(&plain(&j, &scene.auto, scene.master_id()));
        if h != self.last_hash {
            self.last_hash = h;
            self.dirty_since = Some(now_ms); // every further change extends the rest time
            return false;
        }
        let Some(since) = self.dirty_since else {
            // only parts that are not compared (attribution) have changed: update the starting point
            if self.base.as_deref() != Some(j.as_str()) { self.base = Some(j); }
            return false;
        };
        if now_ms.saturating_sub(since) < self.idle || self.gesture(now_ms) { return false; }
        self.push_base(j, now_ms, Why::Edit);
        true
    }
    /// record immediately what is still pending (before saving, before undo); gestures are ignored in the process
    pub fn flush(&mut self, scene: &Scene, now_ms: u64) -> bool {
        if self.quiet > 0 || self.group_base.is_some() { return false; }
        if self.base.is_none() { self.reset(scene); return false; }
        let j = state_json(scene);
        let h = hash(&plain(&j, &scene.auto, scene.master_id()));
        if h == self.last_hash && self.dirty_since.is_none() { self.base = Some(j); return false; }
        if h == self.base_hash { self.last_hash = h; self.dirty_since = None; self.base = Some(j); return false; }
        self.last_hash = h;
        self.push_base(j, now_ms, Why::Edit);
        true
    }
    fn push_base(&mut self, now_json: String, now_ms: u64, why: Why) {
        self.dirty_since = None;
        let old = self.base.take();
        if let Some(old) = old {
            if self.base_hash != self.last_hash || why == Why::Replace {
                self.undo.push(Entry { blob: pack(&old), n: self.seq, at: now_ms, why });
                if self.undo.len() > self.max { let extra = self.undo.len() - self.max; self.undo.drain(0..extra); }
                self.redo.clear();
            }
        }
        self.base = Some(now_json);
        self.base_hash = self.last_hash;
    }

    // ---------------------------------------------------------------------------------------- Stumm, Gruppen
    /// changes in `f` do not belong in the history (the state afterwards is the new starting point)
    pub fn quietly<R>(&mut self, scene: &mut Scene, now_ms: u64, f: impl FnOnce(&mut Scene) -> R) -> R {
        self.flush(scene, now_ms);
        self.quiet += 1;
        let r = f(scene);
        self.quiet -= 1;
        self.rebase(scene);
        r
    }
    /// longer-running changes (scene crossfade) pause the history; on release the new state is the starting point
    pub fn hold(&mut self, scene: &Scene, on: bool, now_ms: u64) {
        if on { self.flush(scene, now_ms); self.quiet += 1; } else { self.quiet = self.quiet.saturating_sub(1); if self.quiet == 0 { self.rebase(scene); } }
    }
    fn rebase(&mut self, scene: &Scene) {
        let j = state_json(scene);
        self.last_hash = hash(&plain(&j, &scene.auto, scene.master_id()));
        self.base_hash = self.last_hash;
        self.base = Some(j);
        self.dirty_since = None;
    }
    /// several changes as one single step (e.g. a MIDI recording): until `end_group` nothing is recorded individually
    pub fn begin_group(&mut self, scene: &Scene, now_ms: u64) {
        if self.group_base.is_some() { return; }
        self.flush(scene, now_ms);
        self.group_base = Some(self.base.clone().unwrap_or_else(|| state_json(scene)));
    }
    /// end of the group; `true` if something changed in the process (a step was created)
    pub fn end_group(&mut self, scene: &Scene, now_ms: u64) -> bool {
        let Some(gb) = self.group_base.take() else { return false };
        let now = state_json(scene);
        let changed = plain(&now, &scene.auto, scene.master_id()) != plain(&gb, &scene.auto, scene.master_id());
        if changed {
            self.undo.push(Entry { blob: pack(&gb), n: self.seq, at: now_ms, why: Why::Edit });
            if self.undo.len() > self.max { let extra = self.undo.len() - self.max; self.undo.drain(0..extra); }
            self.redo.clear();
        }
        self.last_hash = hash(&plain(&now, &scene.auto, scene.master_id()));
        self.base_hash = self.last_hash;
        self.base = Some(now);
        self.dirty_since = None;
        changed
    }
    pub fn grouping(&self) -> bool { self.group_base.is_some() }

    /// replace the whole table (for example loading a template): one single step that undo restores
    pub fn replace_all(&mut self, scene: &mut Scene, now_ms: u64, f: impl FnOnce(&mut Scene)) {
        self.flush(scene, now_ms);
        let old = self.base.clone().unwrap_or_else(|| state_json(scene));
        self.quiet += 1;
        f(scene);
        self.quiet -= 1;
        self.undo.push(Entry { blob: pack(&old), n: self.seq, at: now_ms, why: Why::Replace });
        if self.undo.len() > self.max { let extra = self.undo.len() - self.max; self.undo.drain(0..extra); }
        self.redo.clear();
        self.rebase(scene);
    }

    // ---------------------------------------------------------------------------------------- back and forward
    pub fn undo(&mut self, scene: &mut Scene, now_ms: u64) -> Option<Applied> { self.go(scene, now_ms, true, 1) }
    pub fn redo(&mut self, scene: &mut Scene, now_ms: u64) -> Option<Applied> { self.go(scene, now_ms, false, 1) }
    /// jump to the entry at distance `pos` (negative = back), several steps in one go
    pub fn jump(&mut self, scene: &mut Scene, now_ms: u64, pos: i32) -> Option<Applied> {
        match pos { 0 => None, p if p < 0 => self.go(scene, now_ms, true, (-p) as usize), p => self.go(scene, now_ms, false, p as usize) }
    }

    /// `count` steps back (`back`) or forward – only the target state is applied; every skipped state moves along with
    /// counter and time to the other stack
    fn go(&mut self, scene: &mut Scene, now_ms: u64, back: bool, count: usize) -> Option<Applied> {
        if self.group_base.is_some() { return None; }
        self.flush(scene, now_ms);
        let from_len = if back { self.undo.len() } else { self.redo.len() };
        if from_len == 0 { return None; }
        let count = count.max(1).min(from_len);
        let base = self.base.clone().unwrap_or_else(|| state_json(scene));
        let mut cur = Entry { blob: pack(&base), n: self.seq, at: 0, why: Why::Edit };
        for _ in 0..count {
            let from = if back { &mut self.undo } else { &mut self.redo };
            let e = from.pop()?;
            let to = if back { &mut self.redo } else { &mut self.undo };
            to.push(Entry { blob: cur.blob, n: cur.n, at: e.at, why: e.why });
            cur = e;
        }
        let state = unpack(&cur.blob)?;
        self.quiet += 1;
        let touched = apply(&state, scene);
        self.quiet -= 1;
        self.rebase(scene);
        let select = if !touched.is_empty() && touched.len() <= 12 { touched } else { vec![] };
        Some(Applied { steps: count, select })
    }

    // ---------------------------------------------------------------------------------------- List
    /// the history as a list, oldest entries first (initial state, completed steps, "now", undone ones)
    pub fn list(&self, scene: &Scene) -> Vec<Item> {
        let cur_json = self.base.clone().unwrap_or_else(|| state_json(scene));
        let cur: Option<State> = serde_json::from_str(&cur_json).ok();
        let (u, r) = (self.undo.len(), self.redo.len());
        let mut out = Vec::new();
        if u > 0 { out.push(Item { pos: -(u as i32), text: if u >= self.max { "Ältester gemerkter Stand".into() } else { "Ausgangszustand".into() }, at: 0, kind: ItemKind::Start }); }
        for k in 0..u {
            let e = &self.undo[k];
            let after = if k + 1 < u { unpack(&self.undo[k + 1].blob) } else { cur.clone() };
            let text = match (unpack(&e.blob), after) { (Some(a), Some(b)) => describe(&a, &b, e.why == Why::Replace), _ => "Änderung".into() };
            out.push(Item { pos: k as i32 + 1 - u as i32, text, at: e.at, kind: if k == u - 1 { ItemKind::Now } else { ItemKind::Done } });
        }
        if u == 0 { out.push(Item { pos: 0, text: "Jetzt (noch keine Schritte)".into(), at: 0, kind: ItemKind::Now }); }
        let mut prev = cur;
        for j in 1..=r {
            let e = &self.redo[r - j];
            let next = unpack(&e.blob);
            let text = match (&prev, &next) { (Some(a), Some(b)) => describe(a, b, e.why == Why::Replace), _ => "Änderung".into() };
            out.push(Item { pos: j as i32, text, at: e.at, kind: ItemKind::Redo });
            prev = next;
        }
        out
    }
}

// ================================================================================================ Anwenden
fn keep_driven(new: &mut Puck, old: &Puck, d: Driven) {
    if d.a { new.a = old.a; }
    if d.b { new.b = old.b; }
    if d.c { new.c = old.c; }
    if d.level { new.level = old.level; }
    if d.x { new.x = old.x; }
    if d.y { new.y = old.y; }
}

/// bring the table to a state. Returns the IDs of the pucks that changed in the process (and are still there).
/// controls that a motion is currently turning stay untouched.
pub fn apply(state: &State, scene: &mut Scene) -> Vec<PuckId> {
    scene.key = state.key.clamp(0, 11);
    scene.scale = if music::SCALES.iter().any(|s| s.id == state.scale) { state.scale.clone() } else { "minPent".into() };
    scene.prog_deg = state.prog_deg.clone();
    scene.prog = if music::PROGRESSIONS.iter().any(|p| p.id == state.prog) { state.prog.clone() } else { "off".into() };
    scene.groove = state.groove.clone();
    scene.manual_cables = state.manual_cables;
    let dm = scene.master_id().map(|id| scene.auto.driven(id)).unwrap_or_default();
    if !dm.a { scene.master.a = state.master.a; }
    if !dm.b { scene.master.b = state.master.b; }
    if !dm.c { scene.master.c = state.master.c; }
    scene.credit = state.credit.clone();

    let before: BTreeMap<PuckId, Puck> = scene.pucks.iter().filter(|p| p.ty != "master").map(|p| (p.id, p.clone())).collect();
    let master_index = scene.pucks.iter().position(|p| p.ty == "master");
    let masters: Vec<Puck> = scene.pucks.iter().filter(|p| p.ty == "master").cloned().collect();
    let existing: BTreeMap<PuckId, Puck> = scene.pucks.iter().filter(|p| p.ty != "master").map(|p| (p.id, p.clone())).collect();
    let mut touched = Vec::new();
    let mut list: Vec<Puck> = Vec::with_capacity(state.pucks.len());
    for s in &state.pucks {
        match existing.get(&s.id).filter(|o| o.ty == s.ty) {
            Some(old) => {
                let mut n = s.clone();
                keep_driven(&mut n, old, scene.auto.driven(s.id));
                if before.get(&s.id) != Some(&n) { touched.push(s.id); }
                list.push(n);
            }
            None => { touched.push(s.id); list.push(s.clone()); }
        }
    }
    // slave keys: each only once (a swap of two slaves is already unambiguous in the state; foreign ones are balanced out)
    let mut used = BTreeSet::new();
    for p in list.iter_mut().filter(|p| p.ty == "bus") {
        let k = p.slot.filter(|k| catalog::BUS_KEYS.contains(k) && !used.contains(k)).or_else(|| catalog::BUS_KEYS.iter().copied().find(|k| !used.contains(k)));
        p.slot = k;
        if let Some(k) = k { used.insert(k); }
    }
    list.retain(|p| p.ty != "bus" || p.slot.is_some());
    // replace custom samples that no longer exist with the built-in ones
    for p in list.iter_mut() {
        if let Some(s) = p.sample.clone() {
            if !catalog::is_builtin_sample(&s) && !scene.samples.contains_key(&s) { p.sample = catalog::default_sample(&p.ty).map(String::from); }
        }
    }
    let at = master_index.unwrap_or(0).min(list.len());
    for (i, m) in masters.into_iter().enumerate() { list.insert((at + i).min(list.len()), m); }
    scene.pucks = list;
    let top = scene.pucks.iter().map(|p| p.id + 1).max().unwrap_or(1);
    scene.next_id = scene.next_id.max(state.next_id).max(top);
    scene.sync_master();
    touched.retain(|id| scene.puck(*id).is_some());
    touched
}

// ================================================================================================ Beschreibungen
fn name_of(q: &Puck) -> String { catalog::display_name(q) }
fn pct(v: f32) -> String { format!("{} %", (v * 100.0).round() as i32) }
fn param_name(q: &Puck, k: char) -> String {
    catalog::info(&q.ty).and_then(|i| match k { 'a' => i.a.clone(), 'b' => i.b.clone(), _ => i.c.clone() }).unwrap_or_else(|| k.to_string())
}
fn n_pucks(n: usize, one: &str, many: &str) -> String { if n == 1 { format!("1 Puck {one}") } else { format!("{n} Pucks {many}") } }

/// what a puck change means, in words (`o` = before, `q` = after, `after` = pucks afterwards for cable targets)
fn puck_words(o: &Puck, q: &Puck, after: &BTreeMap<PuckId, &Puck>) -> Vec<String> {
    let n = name_of(q);
    let mut out = Vec::new();
    if o.x != q.x || o.y != q.y { out.push(format!("{n} verschoben")); }
    for (k, a, b) in [('a', o.a, q.a), ('b', o.b, q.b), ('c', o.c, q.c)] {
        if (a - b).abs() >= 1e-6 { out.push(format!("{n}: {} {} → {}", param_name(q, k), pct(a), pct(b))); }
    }
    if (o.level - q.level).abs() > 1e-6 { out.push(format!("{n}: Level {} → {}", pct(o.level), pct(q.level))); }
    if o.mute != q.mute { out.push(if q.mute { format!("{n} stumm") } else { format!("{n} wieder hörbar") }); }
    if o.bypass != q.bypass { out.push(if q.bypass { format!("{n}: Bypass an") } else { format!("{n}: Bypass aus") }); }
    if o.to != q.to {
        out.push(match q.to {
            Target::None => format!("{n}: kein Ziel"),
            Target::Master => format!("Kabel {n} → MASTER"),
            Target::Auto => format!("Kabel {n} → Nähe"),
            Target::Puck(t) => format!("Kabel {n} → {}", after.get(&t).map_or("?".to_string(), |p| name_of(p))),
        });
    }
    if o.also != q.also { out.push(format!("{n}: weitere Kabel")); }
    if o.steps != q.steps { out.push(format!("{n}: Muster")); }
    if o.len != q.len { out.push(format!("{n}: Länge")); }
    if o.notes != q.notes { out.push(format!("{n}: Noten")); }
    if o.hold != q.hold || o.slide != q.slide || o.acc != q.acc { out.push(format!("{n}: Halten, Slide, Akzent")); }
    if o.prob != q.prob || o.rat != q.rat { out.push(format!("{n}: Wahrscheinlichkeit, Ratchets")); }
    if o.shf != q.shf { out.push(format!("{n}: Verschiebung der Schritte")); }
    if o.env != q.env { out.push(format!("{n}: Hüllkurve")); }
    if o.swing != q.swing { out.push(format!("{n}: Swing")); }
    if o.sample != q.sample || o.gr != q.gr { out.push(format!("{n}: Sample")); }
    if o.vst != q.vst { out.push(format!("{n}: Plugin")); }
    if o.ex != q.ex { out.push(format!("{n}: Eigenschaften")); }
    if o.noprog != q.noprog { out.push(format!("{n}: Akkordfolge")); }
    if o.slot != q.slot && q.ty == "bus" { out.push(format!("{n}: Taste")); }
    if out.is_empty() { out.push(format!("{n} geändert")); }
    out
}

/// description of a step: what changed between two states (German, for the history list)
pub fn describe(a: &State, b: &State, replaced: bool) -> String {
    let am: BTreeMap<PuckId, &Puck> = a.pucks.iter().map(|q| (q.id, q)).collect();
    let bm: BTreeMap<PuckId, &Puck> = b.pucks.iter().map(|q| (q.id, q)).collect();
    let added: Vec<&Puck> = b.pucks.iter().filter(|q| am.get(&q.id).is_none_or(|o| o.ty != q.ty)).collect();
    let removed: Vec<&Puck> = a.pucks.iter().filter(|q| bm.get(&q.id).is_none_or(|o| o.ty != q.ty)).collect();
    if replaced || (!added.is_empty() && !removed.is_empty() && added.len() + removed.len() >= 4) { return format!("Tisch ersetzt ({} Pucks)", b.pucks.len()); }
    let mut parts: Vec<String> = Vec::new();
    let note = |k: i32| music::NOTE_NAMES_DE.get(k.rem_euclid(12) as usize).copied().unwrap_or("?");
    if a.key != b.key { parts.push(format!("Tonart {} → {}", note(a.key), note(b.key))); }
    if a.scale != b.scale { parts.push(format!("Tonleiter: {}", music::SCALES.iter().find(|s| s.id == b.scale).map_or(b.scale.as_str(), |s| s.name))); }
    if a.prog != b.prog || a.prog_deg != b.prog_deg { parts.push("Akkordfolge geändert".into()); }
    if a.groove != b.groove { parts.push("Groove geändert".into()); }
    if a.manual_cables != b.manual_cables { parts.push(if b.manual_cables { "Kabel-Modus an".into() } else { "Kabel-Modus aus".into() }); }
    if (a.master.a - b.master.a).abs() > 1e-6 { parts.push(format!("Tempo {} → {} BPM", music::lerp(70.0, 180.0, a.master.a).round() as i32, music::lerp(70.0, 180.0, b.master.a).round() as i32)); }
    if (a.master.b - b.master.b).abs() > 1e-6 { parts.push(format!("Master-Lautstärke {} → {}", pct(a.master.b), pct(b.master.b))); }
    if (a.master.c - b.master.c).abs() > 1e-6 { parts.push(format!("Swing {} % → {} %", (50.0 + a.master.c * 25.0).round() as i32, (50.0 + b.master.c * 25.0).round() as i32)); }
    if !added.is_empty() { parts.push(if added.len() == 1 { format!("{} angelegt", name_of(added[0])) } else { n_pucks(added.len(), "angelegt", "angelegt") }); }
    if !removed.is_empty() { parts.push(if removed.len() == 1 { format!("{} gelöscht", name_of(removed[0])) } else { n_pucks(removed.len(), "gelöscht", "gelöscht") }); }
    let changed: Vec<&Puck> = b.pucks.iter().filter(|q| am.get(&q.id).is_some_and(|o| o.ty == q.ty && *o != *q)).collect();
    if changed.len() == 1 {
        let w = puck_words(am[&changed[0].id], changed[0], &bm);
        parts.push(format!("{}{}", w.iter().take(2).cloned().collect::<Vec<_>>().join(", "), if w.len() > 2 { " …" } else { "" }));
    } else if changed.len() > 1 {
        let moved = changed.iter().all(|q| { let mut o = am[&q.id].clone(); o.x = q.x; o.y = q.y; o == **q });
        parts.push(if moved { n_pucks(changed.len(), "verschoben", "verschoben") } else { n_pucks(changed.len(), "geändert", "geändert") });
    }
    if parts.is_empty() { "Änderung".into() } else { parts.join(" · ") }
}

#[cfg(test)]
mod tests;
