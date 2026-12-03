//! World logic of the table (port of js/world.js): radii, hit zones, selection, cabling (proximity/auto and manual
//! cable mode), signal path resolution (topological order, cycle protection), mute/solo/slave effect and camera computation.
//!
//! The logic works on `&Scene` – there is no hidden state: [`compute_links`] returns the cabling of a
//! table, the UI remembers it as long as the table does not change. Editing functions (create, delete,
//! duplicate, packages, patterns, set cables) are methods of `Scene` in `edit.rs`.
use crate::catalog::{self, Kind};
use crate::model::*;
use std::collections::{BTreeMap, BTreeSet};

pub const R: f32 = 46.0;
pub const R_MASTER: f32 = 66.0;
pub const R_BUS: f32 = 54.0;
/// range for connections by proximity
pub const LINK_RANGE: f32 = 260.0;
pub const ZOOM_MIN: f32 = 0.15;
pub const ZOOM_MAX: f32 = 6.0;
/// rotation range of the controls in degrees
pub const ARC_DEG: f32 = 270.0;
/// radius of the step ring (in puck radii)
pub const STEP_RING: f32 = 1.95;

/// puck radius (world units) by type
pub fn radius_of(ty: &str) -> f32 {
    match ty { "master" => R_MASTER, "bus" => R_BUS, _ => R }
}
pub fn radius(p: &Puck) -> f32 { radius_of(&p.ty) }

/// target of a signal: the master or a puck
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Dest { Master, Puck(PuckId) }
impl Dest {
    pub fn puck(self) -> Option<PuckId> { match self { Dest::Puck(id) => Some(id), Dest::Master => None } }
    pub fn to_target(self) -> Target { match self { Dest::Master => Target::Master, Dest::Puck(id) => Target::Puck(id) } }
}
impl From<PuckId> for Dest { fn from(id: PuckId) -> Dest { Dest::Puck(id) } }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EdgeKind { Audio, Mod }
/// a connection for display (cable list)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Edge {
    pub from: PuckId,
    pub to: Dest,
    pub kind: EdgeKind,
    /// goes straight to the master (not via a slave)
    pub direct: bool,
    /// own cable (not by proximity)
    pub pinned: bool,
    /// additional cable (manual mode)
    pub extra: bool,
}

/// cabling of a table (result of [`compute_links`])
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Links {
    /// main path of every source/effect/slave: next effect/slave or master (without bypassing bridged effects)
    pub audio: BTreeMap<PuckId, Dest>,
    /// Target of each modulator (`None` = none)
    pub modulation: BTreeMap<PuckId, Option<PuckId>>,
    /// additional cables (manual mode only); for modulators further targets
    pub extra: BTreeMap<PuckId, Vec<Dest>>,
    /// ENV/FOLLOW → sources whose hits they trigger
    pub trig: BTreeMap<PuckId, Vec<PuckId>>,
    /// source → GATE puck (with several, the smaller ID wins)
    pub gate: BTreeMap<PuckId, PuckId>,
    /// modulator → chosen input of the target (`ex.tp`)
    pub tp: BTreeMap<PuckId, String>,
    /// pucks with their own fixed cable
    pub pinned: BTreeSet<PuckId>,
    /// bridged effects (sorted)
    pub bypass: Vec<PuckId>,
    /// cable list for display
    pub edges: Vec<Edge>,
}

fn dist(a: &Puck, b: &Puck) -> f64 { (a.x as f64 - b.x as f64).hypot(a.y as f64 - b.y as f64) }
fn k_of(p: &Puck) -> Option<Kind> { catalog::kind(&p.ty) }

/// Cabling. Every source/effect sends its signal to the next effect/slave in range or to the master;
/// an own cable (`to`) takes precedence. In manual mode (`Scene::manual_cables`) only own cables count (without one the
/// signal arrives directly at the master). A modulator acts on the next puck in range or its cable target (`Target::None` = none).
/// Feedback loops are resolved: whoever comes first (fixed cables, then from the outside in, then smaller ID) keeps its
/// target, whoever would close a circle later gives way.
pub fn compute_links(scene: &Scene) -> Links {
    let manual = scene.manual_cables;
    let pk: Vec<&Puck> = scene.pucks.iter().filter(|p| p.ty != "master" && catalog::is_known(&p.ty)).collect();
    let by_id: BTreeMap<PuckId, &Puck> = pk.iter().map(|p| (p.id, *p)).collect();
    let is_fx = |id: PuckId| by_id.get(&id).is_some_and(|p| k_of(p) == Some(Kind::Fx));
    let is_dest = |id: PuckId| by_id.get(&id).is_some_and(|p| matches!(k_of(p), Some(Kind::Fx | Kind::Bus)));
    let dests: Vec<&Puck> = pk.iter().copied().filter(|p| matches!(k_of(p), Some(Kind::Fx | Kind::Bus))).collect();
    let master = scene.master_puck();

    let mut raw: BTreeMap<PuckId, Dest> = BTreeMap::new();
    let mut pinned: BTreeSet<PuckId> = BTreeSet::new();
    let mut cands_of: BTreeMap<PuckId, Vec<PuckId>> = BTreeMap::new();
    for p in &pk {
        let kind = k_of(p);
        if !matches!(kind, Some(Kind::Source | Kind::Fx | Kind::Bus)) { continue; }
        let ok = |id: PuckId| if kind == Some(Kind::Bus) { is_fx(id) } else { is_dest(id) };
        let own = match p.to {
            Target::Master => Some(Dest::Master),
            Target::Puck(t) if t != p.id && ok(t) => Some(Dest::Puck(t)),
            _ => None,
        };
        if let Some(o) = own {
            raw.insert(p.id, o);
            pinned.insert(p.id);
        } else if manual {
            raw.insert(p.id, Dest::Master);
        } else {
            let mut cands: Vec<&Puck> = dests.iter().copied()
                .filter(|q| q.id != p.id && (kind != Some(Kind::Bus) || k_of(q) == Some(Kind::Fx)) && dist(p, q) <= LINK_RANGE as f64).collect();
            cands.sort_by(|x, y| dist(p, x).partial_cmp(&dist(p, y)).unwrap_or(std::cmp::Ordering::Equal).then(x.id.cmp(&y.id)));
            raw.insert(p.id, cands.first().map_or(Dest::Master, |q| Dest::Puck(q.id)));
            cands_of.insert(p.id, cands.iter().map(|q| q.id).collect());
        }
    }
    // order of resolution: fixed cables first, then from the outside in (distance to the master), then smaller ID
    let mut order: Vec<&Puck> = pk.iter().copied().filter(|p| raw.contains_key(&p.id)).collect();
    let dm = |p: &Puck| master.map_or(0.0, |m| dist(p, m));
    order.sort_by(|a, b| {
        let (pa, pb) = (pinned.contains(&a.id), pinned.contains(&b.id));
        if pa != pb { return if pa { std::cmp::Ordering::Less } else { std::cmp::Ordering::Greater }; }
        if !pa {
            let c = dm(b).partial_cmp(&dm(a)).unwrap_or(std::cmp::Ordering::Equal);
            if c != std::cmp::Ordering::Equal { return c; }
        }
        a.id.cmp(&b.id)
    });
    let mut target: BTreeMap<PuckId, Dest> = BTreeMap::new();
    let reaches = |target: &BTreeMap<PuckId, Dest>, from: Dest, id: PuckId| -> bool {
        let mut cur = from;
        for _ in 0..64 {
            match cur {
                Dest::Master => return false,
                Dest::Puck(c) => { if c == id { return true; } match target.get(&c) { Some(n) => cur = *n, None => return false } }
            }
        }
        false
    };
    let mut audio: BTreeMap<PuckId, Dest> = BTreeMap::new();
    for p in &order {
        let mut best = raw[&p.id];
        if best != Dest::Master && reaches(&target, best, p.id) {
            // feedback: with proximity routing take the next candidate, otherwise straight to the master
            best = Dest::Master;
            if !pinned.contains(&p.id) {
                if let Some(c) = cands_of.get(&p.id) {
                    for &q in c { if !reaches(&target, Dest::Puck(q), p.id) { best = Dest::Puck(q); break; } }
                }
            }
        }
        target.insert(p.id, best);
        audio.insert(p.id, best);
    }
    // modulators: target = fixed cable or the next puck in range
    let mod_ok = |m: &Puck, r: &Puck| r.id != m.id && catalog::mod_target_ok(&m.ty, &r.ty);
    let mut modulation: BTreeMap<PuckId, Option<PuckId>> = BTreeMap::new();
    for p in &pk {
        if k_of(p) != Some(Kind::Mod) { continue; }
        let q = match p.to { Target::Puck(t) => by_id.get(&t).copied(), _ => None };
        if let Some(q) = q.filter(|q| mod_ok(p, q)) {
            modulation.insert(p.id, Some(q.id));
        } else if p.to == Target::None || manual {
            modulation.insert(p.id, None);
        } else {
            let mut cands: Vec<&Puck> = pk.iter().copied().filter(|r| mod_ok(p, r) && dist(p, r) <= LINK_RANGE as f64).collect();
            cands.sort_by(|x, y| dist(p, x).partial_cmp(&dist(p, y)).unwrap_or(std::cmp::Ordering::Equal).then(x.id.cmp(&y.id)));
            modulation.insert(p.id, cands.first().map(|q| q.id));
        }
    }
    // additional cables (manual mode only). They come last and give way if they would close a circle.
    let mut extra: BTreeMap<PuckId, Vec<Dest>> = BTreeMap::new();
    if manual {
        let mut sorted = pk.clone();
        sorted.sort_by_key(|p| p.id);
        for p in sorted {
            if p.also.is_empty() { continue; }
            let kind = k_of(p);
            if kind == Some(Kind::Mod) {
                let mut list: Vec<Dest> = Vec::new();
                for t in &p.also {
                    if let Target::Puck(t) = t {
                        if modulation.get(&p.id).copied().flatten() != Some(*t) && !list.contains(&Dest::Puck(*t))
                            && by_id.get(t).is_some_and(|q| mod_ok(p, q)) { list.push(Dest::Puck(*t)); }
                    }
                }
                if !list.is_empty() { extra.insert(p.id, list); }
            } else if matches!(kind, Some(Kind::Source | Kind::Fx | Kind::Bus)) {
                extra.insert(p.id, Vec::new());
                for t in &p.also {
                    let d = match t { Target::Master => Dest::Master, Target::Puck(i) => Dest::Puck(*i), _ => continue };
                    if extra[&p.id].contains(&d) || Some(&d) == audio.get(&p.id) { continue; }
                    match d {
                        Dest::Master => extra.get_mut(&p.id).unwrap().push(d),
                        Dest::Puck(i) => {
                            let ok = by_id.get(&i).is_some_and(|q| q.id != p.id && catalog::audio_target_ok(&p.ty, &q.ty))
                                && !reaches_audio_in(&audio, &extra, i, p.id);
                            if ok { extra.get_mut(&p.id).unwrap().push(d); }
                        }
                    }
                }
                if extra[&p.id].is_empty() { extra.remove(&p.id); }
            }
        }
    }
    let mod_targets = |id: PuckId| -> Vec<PuckId> {
        let mut v: Vec<PuckId> = modulation.get(&id).copied().flatten().into_iter().collect();
        v.extend(extra.get(&id).into_iter().flatten().filter_map(|d| d.puck()));
        v
    };
    // K1: who fires ENV/FOLLOW? The sources whose signal runs through one of the targets
    let mut trig = BTreeMap::new();
    for p in &pk {
        if p.ty != "env" && p.ty != "follow" { continue; }
        let mut set = BTreeSet::new();
        for t in mod_targets(p.id) {
            for s in &pk { if k_of(s) == Some(Kind::Source) && reaches_audio_in(&audio, &extra, s.id, t) { set.insert(s.id); } }
        }
        trig.insert(p.id, set.into_iter().collect::<Vec<_>>());
    }
    // K2: step gate
    let mut gate: BTreeMap<PuckId, PuckId> = BTreeMap::new();
    for p in &pk {
        if p.ty != "gate" { continue; }
        for t in mod_targets(p.id) { let e = gate.entry(t).or_insert(p.id); if p.id < *e { *e = p.id; } }
    }
    // mod matrix: which control of the target a modulator moves
    let mut tp = BTreeMap::new();
    for p in &pk { if k_of(p) == Some(Kind::Mod) { if let Some(s) = p.ex.get("tp").and_then(|v| v.as_str()) { tp.insert(p.id, s.to_string()); } } }
    let mut bypass: Vec<PuckId> = pk.iter().filter(|p| k_of(p) == Some(Kind::Fx) && p.bypass).map(|p| p.id).collect();
    bypass.sort_unstable();
    // Kabelliste
    let mut edges = Vec::new();
    for (&id, &t) in &audio {
        let bus = by_id[&id].ty == "bus";
        edges.push(Edge { from: id, to: t, kind: EdgeKind::Audio, direct: t == Dest::Master && !bus, pinned: pinned.contains(&id), extra: false });
    }
    for (&id, &t) in &modulation {
        if let Some(t) = t { edges.push(Edge { from: id, to: Dest::Puck(t), kind: EdgeKind::Mod, direct: false, pinned: by_id[&id].to != Target::Auto, extra: false }); }
    }
    for (&id, list) in &extra {
        let m = k_of(by_id[&id]) == Some(Kind::Mod);
        let bus = by_id[&id].ty == "bus";
        for &t in list { edges.push(Edge { from: id, to: t, kind: if m { EdgeKind::Mod } else { EdgeKind::Audio }, direct: t == Dest::Master && !bus, pinned: true, extra: true }); }
    }
    Links { audio, modulation, extra, trig, gate, tp, pinned, bypass, edges }
}

/// Does the signal from `from` arrive at `id` by any path (also via additional cables)? (`from == id` counts.)
fn reaches_audio_in(audio: &BTreeMap<PuckId, Dest>, extra: &BTreeMap<PuckId, Vec<Dest>>, from: PuckId, id: PuckId) -> bool {
    let mut seen = BTreeSet::new();
    let mut stack = vec![from];
    while let Some(cur) = stack.pop() {
        if cur == id { return true; }
        if !seen.insert(cur) { continue; }
        if let Some(Dest::Puck(n)) = audio.get(&cur) { stack.push(*n); }
        if let Some(e) = extra.get(&cur) { for d in e { if let Dest::Puck(n) = d { stack.push(*n); } } }
    }
    false
}

impl Links {
    /// all targets of a puck: main path and additional cables
    pub fn outs_of(&self, id: PuckId) -> Vec<Dest> {
        let mut out = Vec::new();
        if let Some(a) = self.audio.get(&id) { out.push(*a); }
        if let Some(e) = self.extra.get(&id) { for d in e { if !out.contains(d) { out.push(*d); } } }
        out
    }
    /// Does the signal from `from` arrive at `id`?
    pub fn reaches_audio(&self, from: PuckId, id: PuckId) -> bool { reaches_audio_in(&self.audio, &self.extra, from, id) }
    /// IDs of all sources whose path ends at puck `id` (plus `id` itself if it is a source)
    pub fn feeders_of(&self, scene: &Scene, id: PuckId) -> Vec<PuckId> {
        let mut v: Vec<PuckId> = scene.pucks.iter().filter(|s| catalog::is_source(&s.ty) && self.reaches_audio(s.id, id)).map(|s| s.id).collect();
        v.sort_unstable();
        v
    }
    /// Does every path from the puck to the master pass a puck for which `pred` holds? Without a path or with a
    /// free path to the master: no.
    pub fn every_path(&self, scene: &Scene, id: PuckId, pred: &dyn Fn(&Puck) -> bool) -> bool {
        fn walk(l: &Links, scene: &Scene, id: PuckId, pred: &dyn Fn(&Puck) -> bool, seen: &mut BTreeSet<PuckId>) -> bool {
            let outs = l.outs_of(id);
            if outs.is_empty() { return false; }
            for t in outs {
                let Dest::Puck(t) = t else { return false };
                let Some(q) = scene.puck(t) else { return false };
                if pred(q) { continue; }
                if !seen.insert(t) { continue; }
                if !walk(l, scene, t, pred, seen) { return false; }
            }
            true
        }
        walk(self, scene, id, pred, &mut BTreeSet::new())
    }
    /// Does the signal run (through any number of effects) via a slave? Then the slave is its level.
    pub fn via_bus(&self, scene: &Scene, id: PuckId) -> bool { self.every_path(scene, id, &|q| q.ty == "bus") }
    /// Does the signal pass a muted effect or slave anywhere on its way? Mute wins even against bypass.
    pub fn behind_muted(&self, scene: &Scene, id: PuckId) -> bool {
        self.every_path(scene, id, &|q| (q.ty == "bus" || catalog::is_fx(&q.ty)) && q.mute)
    }
    /// master muted: the sources whose path does not run via a slave become quiet
    pub fn muted_by_master(&self, scene: &Scene, id: PuckId) -> bool {
        scene.master_puck().is_some_and(|m| m.mute) && scene.puck(id).is_some_and(|p| catalog::is_source(&p.ty)) && !self.via_bus(scene, id)
    }
    /// effectively silent: muted, displaced by another solo (`solo`), behind a muted effect/slave
    /// or (sources) held mute by the master
    pub fn silenced(&self, scene: &Scene, solo: Option<PuckId>, id: PuckId) -> bool {
        let Some(p) = scene.puck(id) else { return false };
        if p.mute { return true; }
        if let Some(s) = solo { if catalog::is_source(&p.ty) && p.id != s { return true; } }
        self.behind_muted(scene, id) || self.muted_by_master(scene, id)
    }
    /// everything attached to a slave: sources and effects whose path ends there, plus modulators that modulate one of them
    /// or the slave itself. Other slaves and the master are never part of it.
    pub fn attached_to(&self, scene: &Scene, bus: PuckId) -> Vec<PuckId> {
        let mut out: BTreeSet<PuckId> = BTreeSet::new();
        for q in &scene.pucks {
            if matches!(k_of(q), Some(Kind::Source | Kind::Fx)) && q.id != bus && self.reaches_audio(q.id, bus) { out.insert(q.id); }
        }
        for q in &scene.pucks {
            if k_of(q) != Some(Kind::Mod) { continue; }
            let mut targets: Vec<PuckId> = self.modulation.get(&q.id).copied().flatten().into_iter().collect();
            targets.extend(self.extra.get(&q.id).into_iter().flatten().filter_map(|d| d.puck()));
            if targets.iter().any(|t| *t == bus || out.contains(t)) { out.insert(q.id); }
        }
        out.into_iter().collect()
    }
    /// pucks that move along when the list is moved: everything attached to a slave contained in it (without the list itself)
    pub fn followers_of(&self, scene: &Scene, list: &[PuckId]) -> Vec<PuckId> {
        let mut have: BTreeSet<PuckId> = list.iter().copied().collect();
        let mut out = Vec::new();
        for &b in list {
            if scene.puck(b).is_none_or(|p| p.ty != "bus") { continue; }
            for q in self.attached_to(scene, b) { if have.insert(q) { out.push(q); } }
        }
        out
    }
    /// target after bypassing bridged effects: the signal runs through them unchanged to the next target
    pub fn through_bypass(&self, scene: &Scene, d: Dest) -> Dest {
        let mut cur = d;
        for _ in 0..64 {
            match cur {
                Dest::Puck(id) if scene.puck(id).is_some_and(|p| p.bypass && catalog::is_fx(&p.ty)) => match self.audio.get(&id) { Some(n) => cur = *n, None => return Dest::Master },
                _ => return cur,
            }
        }
        Dest::Master
    }
    /// signal path of a puck (main path) to the master: IDs of the pucks in between, without the puck itself.
    /// `skip_bypass`: leave out bridged effects. Aborts on a loop (does not occur after `compute_links`).
    pub fn path_to_master(&self, scene: &Scene, id: PuckId, skip_bypass: bool) -> Vec<PuckId> {
        let mut out = Vec::new();
        let mut cur = self.audio.get(&id).copied();
        while let Some(Dest::Puck(n)) = cur {
            if out.contains(&n) || out.len() > 64 { break; }
            let bypassed = scene.puck(n).is_some_and(|p| p.bypass && catalog::is_fx(&p.ty));
            if !(skip_bypass && bypassed) { out.push(n); }
            cur = self.audio.get(&n).copied();
        }
        out
    }
    /// processing order of all audio pucks (sources, effects, slaves): producers before consumers (Kahn algorithm over
    /// main paths and additional cables); on a tie the smaller ID first. Loops (should not occur) are appended at the
    /// end by ID, never lost.
    pub fn signal_order(&self, scene: &Scene) -> Vec<PuckId> {
        let nodes: BTreeSet<PuckId> = scene.pucks.iter().filter(|p| catalog::is_audio_node(&p.ty)).map(|p| p.id).collect();
        let mut indeg: BTreeMap<PuckId, usize> = nodes.iter().map(|&i| (i, 0)).collect();
        let mut succ: BTreeMap<PuckId, Vec<PuckId>> = BTreeMap::new();
        for &n in &nodes {
            for d in self.outs_of(n) {
                if let Dest::Puck(t) = d { if nodes.contains(&t) { succ.entry(n).or_default().push(t); *indeg.get_mut(&t).unwrap() += 1; } }
            }
        }
        let mut ready: BTreeSet<PuckId> = indeg.iter().filter(|(_, &d)| d == 0).map(|(&i, _)| i).collect();
        let mut out = Vec::new();
        while let Some(&n) = ready.iter().next() {
            ready.remove(&n);
            out.push(n);
            for &t in succ.get(&n).into_iter().flatten() {
                let d = indeg.get_mut(&t).unwrap();
                *d -= 1;
                if *d == 0 { ready.insert(t); }
            }
        }
        if out.len() < nodes.len() { for &n in &nodes { if !out.contains(&n) { out.push(n); } } }
        out
    }
}

// ================================================================================================ Selection
/// selected pucks (the master is included if it is marked). Exactly one = single selection with inspector.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Selection { pub ids: BTreeSet<PuckId> }
impl Selection {
    pub fn set(&mut self, ids: impl IntoIterator<Item = PuckId>) { self.ids = ids.into_iter().collect(); }
    pub fn clear(&mut self) { self.ids.clear(); }
    pub fn select_one(&mut self, id: PuckId) { self.ids.clear(); self.ids.insert(id); }
    pub fn toggle(&mut self, id: PuckId) { if !self.ids.remove(&id) { self.ids.insert(id); } }
    pub fn contains(&self, id: PuckId) -> bool { self.ids.contains(&id) }
    /// single selection: the ID of the only selected puck, otherwise `None`
    pub fn single(&self) -> Option<PuckId> { if self.ids.len() == 1 { self.ids.iter().next().copied() } else { None } }
    /// remove selected pucks that no longer exist
    pub fn prune(&mut self, scene: &Scene) { self.ids.retain(|id| scene.puck(*id).is_some()); }
}
impl Scene {
    /// pucks in the selection frame (world coordinates): every puck whose circle touches the frame. The large master counts only
    /// if the frame encloses its centre.
    pub fn in_rect(&self, x0: f32, y0: f32, x1: f32, y1: f32) -> Vec<PuckId> {
        let (lx, hx, ly, hy) = (x0.min(x1), x0.max(x1), y0.min(y1), y0.max(y1));
        self.pucks.iter().filter(|p| {
            if p.ty == "master" { return p.x >= lx && p.x <= hx && p.y >= ly && p.y <= hy; }
            let (cx, cy) = (p.x.clamp(lx, hx), p.y.clamp(ly, hy));
            ((p.x - cx).hypot(p.y - cy)) <= radius(p)
        }).map(|p| p.id).collect()
    }
}

// ================================================================================================ Trefferzonen
/// hit zones of a puck in puck radii (distance from the centre ÷ radius)
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Zones { pub body: f32, pub rim: f32, pub ring: f32, pub step_w: f32, pub step_r: f32, pub sock: f32 }

/// state of the view for hit tests
#[derive(Debug, Clone, Default)]
pub struct HitCtx {
    /// zoom of the camera (screen pixels per world unit); 0 = 1.0
    pub zoom: f32,
    /// input by finger/pen: larger hit zones
    pub coarse: bool,
    /// selected puck (only its step ring is visible without zooming in)
    pub selected: Option<PuckId>,
    /// current step (for the bar tab of long patterns that follows), `None` = stopped
    pub play_gs: Option<i64>,
    /// chosen bar per puck (runtime only)
    pub view_bars: BTreeMap<PuckId, usize>,
}
impl HitCtx {
    fn z(&self) -> f32 { if self.zoom > 0.0 { self.zoom } else { 1.0 } }
}

/// hit zones of a puck. With a finger (`coarse`) the zones are at least 22–30 px on the screen,
/// even when zoomed far out; with the mouse the fixed values apply.
pub fn zones(p: &Puck, ctx: &HitCtx) -> Zones {
    if !ctx.coarse { return Zones { body: 0.68, rim: 1.12, ring: 1.78, step_w: 0.45, step_r: 0.36, sock: 0.3 }; }
    let px = radius(p) * ctx.z();
    let body = 0.68f32.max(22.0 / px);
    let rim = body + 0.44f32.max(30.0 / px);
    Zones { body, rim, ring: rim + 0.66f32.max(30.0 / px), step_w: 0.45f32.max(16.0 / px), step_r: 0.36f32.max(20.0 / px), sock: 0.3f32.max(24.0 / px) }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zone {
    /// body (turn controls a/b, drag the puck)
    Body,
    /// edge (control a)
    Rim,
    /// outer ring (control b)
    Ring,
    /// output jack (only in manual cable mode)
    Socket,
    /// step dot in the step ring (absolute step)
    Step(usize),
    /// bar tab below the ring (bar k)
    Bar(usize),
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hit { pub puck: PuckId, pub zone: Zone }

/// Is the step ring visible and clickable: with a selected puck or when zoomed in far enough
pub fn steps_visible(p: &Puck, ctx: &HitCtx) -> bool {
    catalog::has_pattern(&p.ty) && ctx.z() >= 0.4 && (ctx.z() >= 1.6 || ctx.selected == Some(p.id))
}
/// what the step ring currently shows: up to 32 steps all at once; longer patterns bar by bar (16 places per bar)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StepView { pub off: usize, pub slots: usize, pub bars: usize, pub bar: usize, pub total: usize, pub follow: bool }
pub fn step_view(p: &Puck, ctx: &HitCtx) -> StepView {
    let total = catalog::pat_len(p);
    if total <= 32 { return StepView { off: 0, slots: total, bars: 1, bar: 0, total, follow: false }; }
    let bars = total.div_ceil(16);
    let chosen = ctx.view_bars.get(&p.id).copied();
    let follow = chosen.is_none();
    let bar = match chosen {
        Some(b) => b,
        None => ctx.play_gs.filter(|g| *g >= 0).map_or(0, |g| ((g as usize) % total) / 16),
    }.min(bars - 1);
    StepView { off: bar * 16, slots: 16, bars, bar, total, follow }
}
/// position of the bar tab `k` below the step ring: `(x, y, width, height)`
pub fn bar_tab(p: &Puck, k: usize, bars: usize) -> (f32, f32, f32, f32) {
    let r = radius(p);
    (p.x + (k as f32 - (bars as f32 - 1.0) / 2.0) * 22.0, p.y + STEP_RING * r + 17.0, 18.0, 11.0)
}
/// position of the output jack: below the puck, in the gap of the control arc
pub fn socket_pos(p: &Puck) -> (f32, f32) { (p.x, p.y + radius(p) * 1.5) }

/// Which zone lies under the point (world coordinates)? Order: body/edge > jack > step dots > outer ring
/// (with a finger the jack first); what comes later in `Scene::pucks` is on top, the master always on the very top.
pub fn hit_zone(scene: &Scene, wx: f32, wy: f32, ctx: &HitCtx) -> Option<Hit> {
    let mut all: Vec<&Puck> = scene.pucks.iter().filter(|p| p.ty != "master").collect();
    all.extend(scene.pucks.iter().filter(|p| p.ty == "master"));
    let passes: [u8; 4] = if ctx.coarse { [1, 0, 2, 3] } else { [0, 1, 2, 3] };
    for pass in passes {
        for p in all.iter().rev() {
            let r = radius(p);
            let zn = zones(p, ctx);
            let dd = (wx - p.x).hypot(wy - p.y) / r;
            match pass {
                0 => {
                    if dd < zn.body { return Some(Hit { puck: p.id, zone: Zone::Body }); }
                    if dd < zn.rim { return Some(Hit { puck: p.id, zone: Zone::Rim }); }
                }
                1 => {
                    if scene.manual_cables && catalog::has_socket(&p.ty) {
                        let (sx, sy) = socket_pos(p);
                        if (wx - sx).hypot(wy - sy) < r * zn.sock { return Some(Hit { puck: p.id, zone: Zone::Socket }); }
                    }
                }
                2 => {
                    if !steps_visible(p, ctx) { continue; }
                    let sv = step_view(p, ctx);
                    if sv.bars > 1 {
                        for k in 0..sv.bars {
                            let (tx, ty, tw, th) = bar_tab(p, k, sv.bars);
                            if (wx - tx).abs() < tw / 2.0 + 2.0 && (wy - ty).abs() < th / 2.0 + 2.0 { return Some(Hit { puck: p.id, zone: Zone::Bar(k) }); }
                        }
                    }
                    if (dd - STEP_RING).abs() < zn.step_w {
                        let th = ((wx - p.x) as f64).atan2(-((wy - p.y) as f64)); // 0 = top, clockwise
                        let n = sv.slots as i64;
                        let idx = ((catalog::js_round(th / (std::f64::consts::PI * 2.0) * n as f64) % n) + n) % n;
                        let ang = idx as f64 / n as f64 * std::f64::consts::PI * 2.0;
                        let sx = p.x as f64 + ang.sin() * STEP_RING as f64 * r as f64;
                        let sy = p.y as f64 - ang.cos() * STEP_RING as f64 * r as f64;
                        let lim = (r as f64 * zn.step_r as f64).min(std::f64::consts::PI * 2.0 * STEP_RING as f64 * r as f64 / n as f64 * 0.5);
                        if sv.off + (idx as usize) < sv.total && (wx as f64 - sx).hypot(wy as f64 - sy) < lim {
                            return Some(Hit { puck: p.id, zone: Zone::Step(sv.off + idx as usize) });
                        }
                    }
                }
                _ => { if dd < zn.ring { return Some(Hit { puck: p.id, zone: Zone::Ring }); } }
            }
        }
    }
    None
}

/// control angle (rad, clockwise from "top") for the control value `t`
pub fn knob_angle(t: f32) -> f32 { ((-ARC_DEG / 2.0 + t * ARC_DEG) * std::f32::consts::PI) / 180.0 }
/// pointer position relative to the puck → control value 0..1
pub fn param_from_pointer(p: &Puck, wx: f32, wy: f32) -> f32 {
    let mut th = ((wx - p.x) as f64).atan2(-((wy - p.y) as f64)).to_degrees() as f32; // −180…180, 0 = oben
    let half = ARC_DEG / 2.0;
    let gap = (360.0 - ARC_DEG) / 2.0;
    if th > half { th = if th > half + gap { -half } else { half }; }
    else if th < -half { th = if th < -half - gap { half } else { -half }; }
    ((th + half) / ARC_DEG).clamp(0.0, 1.0)
}

// ================================================================================================ Kamera
/// size of the drawing area in pixels
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View { pub w: f32, pub h: f32 }
impl Camera {
    pub fn screen_to_world(&self, v: View, sx: f32, sy: f32) -> (f32, f32) { ((sx - v.w / 2.0) / self.z + self.x, (sy - v.h / 2.0) / self.z + self.y) }
    pub fn world_to_screen(&self, v: View, wx: f32, wy: f32) -> (f32, f32) { ((wx - self.x) * self.z + v.w / 2.0, (wy - self.y) * self.z + v.h / 2.0) }
    pub fn pan_by(&mut self, dsx: f32, dsy: f32) { self.x -= dsx / self.z; self.y -= dsy / self.z; }
    /// zoom immediately around a screen point (the world point under the pointer stays put); the UI smooths by itself
    pub fn zoom_at(&mut self, v: View, sx: f32, sy: f32, factor: f32) {
        let w = self.screen_to_world(v, sx, sy);
        self.z = (self.z * factor).clamp(ZOOM_MIN, ZOOM_MAX);
        self.x = w.0 - (sx - v.w / 2.0) / self.z;
        self.y = w.1 - (sy - v.h / 2.0) / self.z;
    }
}
/// camera that shows the whole table (`fit`); `top_pad`/`bottom_pad` = space for bars in pixels (default 64/120)
pub fn fit_camera(scene: &Scene, v: View, top_pad: f32, bottom_pad: f32) -> Camera {
    let (mut x0, mut y0, mut x1, mut y1) = (f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY);
    for p in &scene.pucks {
        let r = radius(p) * 1.9;
        x0 = x0.min(p.x - r); x1 = x1.max(p.x + r); y0 = y0.min(p.y - r); y1 = y1.max(p.y + r);
    }
    if !x0.is_finite() { return Camera { x: 0.0, y: 0.0, z: 1.0 }; }
    let (w, h) = ((x1 - x0).max(200.0), (y1 - y0).max(200.0));
    let z = ((v.w - 40.0) / w).min((v.h - top_pad - bottom_pad) / h).clamp(ZOOM_MIN, 1.4);
    Camera { x: (x0 + x1) / 2.0, y: (y0 + y1) / 2.0 - (top_pad - bottom_pad) / 2.0 / z, z }
}

// ================================================================================================ Tempo
impl Scene {
    /// tempo in BPM (master control a: 70–180)
    pub fn bpm(&self) -> f32 { crate::music::lerp(70.0, 180.0, self.master.a) }
    /// Duration of a step (16th) in seconds
    pub fn step_dur(&self) -> f32 { 15.0 / self.bpm() }
    /// Duration of a bar (16 steps) in seconds
    pub fn bar_dur(&self) -> f32 { 16.0 * self.step_dur() }
}

#[cfg(test)]
mod tests;
