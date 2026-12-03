//! Cabling: port of `World.computeLinks` (js/world.js). Computes from the pucks where each signal goes
//! (proximity, fixed cables, additional cables in manual mode), which modulators move which puck, who triggers ENV/FOLLOW
//! and who has a step gate (GATE). A pure function without audio state.
use pt_core::catalog::{self, Kind};
use pt_core::{Puck, PuckId, Target};
use std::collections::{BTreeMap, BTreeSet};

/// range for automatic connections (table units)
pub const LINK_RANGE: f32 = 260.0;
pub const MAX_EXTRA_CABLES: usize = 24;

/// Target of a signal
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Dest { Master, Puck(PuckId) }

/// which control of a target does a modulator move?
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ModTp { Default, A, B, C, Level, Pitch }

#[derive(Debug, Clone, Default)]
pub struct Links {
    /// main target per source/effect/slave
    pub audio: BTreeMap<PuckId, Dest>,
    /// additional cables (manual mode only)
    pub extra: BTreeMap<PuckId, Vec<Dest>>,
    /// modulator → main target (None = without a target)
    pub modulate: BTreeMap<PuckId, Option<PuckId>>,
    /// Modulator → weitere Ziele
    pub mod_extra: BTreeMap<PuckId, Vec<PuckId>>,
    /// ENV/FOLLOW → sources that they trigger
    pub trig: BTreeMap<PuckId, Vec<PuckId>>,
    /// source → gate puck (smallest ID wins)
    pub gate: BTreeMap<PuckId, PuckId>,
    /// Modulator → input of the target (free mod matrix)
    pub tp: BTreeMap<PuckId, ModTp>,
    pub pinned: BTreeSet<PuckId>,
    pub bypass: BTreeSet<PuckId>,
}

fn dist(p: &Puck, q: &Puck) -> f32 { ((p.x - q.x).powi(2) + (p.y - q.y).powi(2)).sqrt() }
fn kind_of(ty: &str) -> Option<Kind> {
    catalog::kind(ty)
}

/// all targets of a puck (main cable + additional)
pub fn outs_of(l: &Links, id: PuckId) -> Vec<Dest> {
    let mut o = Vec::new();
    if let Some(d) = l.audio.get(&id) { o.push(*d); }
    if let Some(e) = l.extra.get(&id) { for d in e { if !o.contains(d) { o.push(*d); } } }
    o
}
/// Does the signal from `from` arrive at `id` by any path? (`from == id` counts)
pub fn reaches_audio(l: &Links, from: PuckId, id: PuckId) -> bool {
    let mut seen = BTreeSet::new();
    let mut stack = vec![from];
    while let Some(cur) = stack.pop() {
        if cur == id { return true; }
        if !seen.insert(cur) { continue; }
        for d in outs_of(l, cur) { if let Dest::Puck(t) = d { stack.push(t); } }
    }
    false
}

/// compute the cabling. `manual` = cable mode: only own cables count (without cables a signal goes to the master).
pub fn compute_links(pucks: &[Puck], manual: bool) -> Links {
    let by_id: BTreeMap<PuckId, &Puck> = pucks.iter().map(|p| (p.id, p)).collect();
    let get = |id: PuckId| by_id.get(&id).copied();
    let is_fx = |q: &Puck| kind_of(&q.ty) == Some(Kind::Fx);
    let is_bus = |q: &Puck| kind_of(&q.ty) == Some(Kind::Bus);
    let master = pucks.iter().find(|p| p.ty == "master");

    let fxs: Vec<&Puck> = pucks.iter().filter(|p| is_fx(p) || is_bus(p)).collect();
    let mut raw: BTreeMap<PuckId, Dest> = BTreeMap::new();
    let mut pinned: BTreeSet<PuckId> = BTreeSet::new();
    let mut cands_of: BTreeMap<PuckId, Vec<PuckId>> = BTreeMap::new();
    for p in pucks {
        let kind = kind_of(&p.ty);
        if !matches!(kind, Some(Kind::Source | Kind::Fx | Kind::Bus)) { continue; }
        let ok = |q: &Puck| if kind == Some(Kind::Bus) { is_fx(q) } else { is_fx(q) || is_bus(q) };
        let own = match p.to {
            Target::Master => Some(Dest::Master),
            Target::Puck(t) if t != p.id && get(t).is_some_and(ok) => Some(Dest::Puck(t)),
            _ => None,
        };
        if let Some(o) = own {
            raw.insert(p.id, o);
            pinned.insert(p.id);
        } else if manual {
            raw.insert(p.id, Dest::Master);
        } else {
            let mut c: Vec<&Puck> = fxs.iter().copied()
                .filter(|q| q.id != p.id && (kind != Some(Kind::Bus) || is_fx(q)) && dist(p, q) <= LINK_RANGE).collect();
            c.sort_by(|x, y| dist(p, x).partial_cmp(&dist(p, y)).unwrap_or(std::cmp::Ordering::Equal).then(x.id.cmp(&y.id)));
            raw.insert(p.id, c.first().map_or(Dest::Master, |q| Dest::Puck(q.id)));
            cands_of.insert(p.id, c.iter().map(|q| q.id).collect());
        }
    }
    // order of resolution: fixed cables first, then from the outside in (distance to the master), on a tie: smaller ID
    let mut order: Vec<PuckId> = raw.keys().copied().collect();
    order.sort_by(|a, b| {
        let (pa, pb) = (pinned.contains(a), pinned.contains(b));
        if pa != pb { return if pa { std::cmp::Ordering::Less } else { std::cmp::Ordering::Greater }; }
        if !pa {
            if let (Some(m), Some(x), Some(y)) = (master, get(*a), get(*b)) {
                let dd = dist(y, m) - dist(x, m);
                if dd != 0.0 { return dd.partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal); }
            }
        }
        a.cmp(b)
    });
    let mut target: BTreeMap<PuckId, Dest> = BTreeMap::new();
    let reaches = |target: &BTreeMap<PuckId, Dest>, from: PuckId, id: PuckId| {
        let mut cur = Some(from);
        let mut guard = 0;
        while let Some(c) = cur {
            if c == id { return true; }
            guard += 1;
            if guard > 64 { break; }
            cur = match target.get(&c) { Some(Dest::Puck(t)) => Some(*t), _ => None };
        }
        false
    };
    for id in order {
        let mut best = raw[&id];
        if let Dest::Puck(b) = best {
            if reaches(&target, b, id) {
                best = Dest::Master;
                if !pinned.contains(&id) {
                    if let Some(c) = cands_of.get(&id) {
                        for q in c { if !reaches(&target, *q, id) { best = Dest::Puck(*q); break; } }
                    }
                }
            }
        }
        target.insert(id, best);
    }
    let mut links = Links { audio: target, pinned, ..Default::default() };

    // modulators: target = fixed cable or the next puck in range
    let mod_ok = |p: &Puck, r: &Puck| r.id != p.id && catalog::mod_target_ok(&p.ty, &r.ty);
    for p in pucks.iter().filter(|p| kind_of(&p.ty) == Some(Kind::Mod)) {
        let fixed = match p.to { Target::Puck(t) => get(t).filter(|q| mod_ok(p, q)), _ => None };
        let t = if let Some(q) = fixed { Some(q.id) }
        else if p.to == Target::None || manual { None }
        else {
            let mut c: Vec<&Puck> = pucks.iter().filter(|r| mod_ok(p, r) && dist(p, r) <= LINK_RANGE).collect();
            c.sort_by(|x, y| dist(p, x).partial_cmp(&dist(p, y)).unwrap_or(std::cmp::Ordering::Equal).then(x.id.cmp(&y.id)));
            c.first().map(|q| q.id)
        };
        links.modulate.insert(p.id, t);
    }
    // additional cables (manual)
    if manual {
        let mut sorted: Vec<&Puck> = pucks.iter().collect();
        sorted.sort_by_key(|p| p.id);
        for p in sorted {
            if p.also.is_empty() { continue; }
            let kind = kind_of(&p.ty);
            if kind == Some(Kind::Mod) {
                let mut list = Vec::new();
                for t in p.also.iter().take(MAX_EXTRA_CABLES) {
                    if let Target::Puck(t) = t {
                        if links.modulate.get(&p.id).copied().flatten() != Some(*t) && !list.contains(t) && get(*t).is_some_and(|q| mod_ok(p, q)) { list.push(*t); }
                    }
                }
                if !list.is_empty() { links.mod_extra.insert(p.id, list); }
            } else if matches!(kind, Some(Kind::Source | Kind::Fx | Kind::Bus)) {
                let ok = |q: &Puck| if kind == Some(Kind::Bus) { is_fx(q) } else { is_fx(q) || is_bus(q) };
                links.extra.insert(p.id, Vec::new());
                let mut list: Vec<Dest> = Vec::new();
                for t in p.also.iter().take(MAX_EXTRA_CABLES) {
                    match t {
                        Target::Master => { if links.audio.get(&p.id) != Some(&Dest::Master) && !list.contains(&Dest::Master) { list.push(Dest::Master); links.extra.insert(p.id, list.clone()); } }
                        Target::Puck(t) => {
                            let d = Dest::Puck(*t);
                            if list.contains(&d) || links.audio.get(&p.id) == Some(&d) { continue; }
                            if let Some(q) = get(*t) {
                                if q.id != p.id && ok(q) && !reaches_audio(&links, *t, p.id) { list.push(d); links.extra.insert(p.id, list.clone()); }
                            }
                        }
                        _ => {}
                    }
                }
                if list.is_empty() { links.extra.remove(&p.id); }
            }
        }
    }
    // all targets of a modulator
    let mod_targets = |l: &Links, id: PuckId| -> Vec<PuckId> {
        let mut v: Vec<PuckId> = l.modulate.get(&id).copied().flatten().into_iter().collect();
        if let Some(e) = l.mod_extra.get(&id) { v.extend(e.iter().copied()); }
        v
    };
    // K1: wer feuert ENV/FOLLOW?
    for p in pucks.iter().filter(|p| p.ty == "env" || p.ty == "follow") {
        let mut set = BTreeSet::new();
        for t in mod_targets(&links, p.id) {
            for s in pucks.iter().filter(|s| kind_of(&s.ty) == Some(Kind::Source)) {
                if reaches_audio(&links, s.id, t) { set.insert(s.id); }
            }
        }
        links.trig.insert(p.id, set.into_iter().collect());
    }
    // K2: step gate
    for p in pucks.iter().filter(|p| p.ty == "gate") {
        for t in mod_targets(&links, p.id) { let e = links.gate.entry(t).or_insert(p.id); if p.id < *e { *e = p.id; } }
    }
    // Mod-Matrix
    for p in pucks.iter().filter(|p| kind_of(&p.ty) == Some(Kind::Mod)) {
        let tp = match p.ex.get("tp").and_then(|v| v.as_str()) {
            Some("a") => ModTp::A, Some("b") => ModTp::B, Some("c") => ModTp::C, Some("level") => ModTp::Level, Some("pitch") => ModTp::Pitch,
            _ => ModTp::Default,
        };
        links.tp.insert(p.id, tp);
    }
    links.bypass = pucks.iter().filter(|p| is_fx(p) && p.bypass).map(|p| p.id).collect();
    links
}

/// topological order of the audio nodes (suppliers before receivers). Nodes without a target (master) do not appear.
pub fn topo_order(links: &Links, nodes: &[PuckId]) -> Vec<PuckId> {
    let set: BTreeSet<PuckId> = nodes.iter().copied().collect();
    let mut indeg: BTreeMap<PuckId, usize> = nodes.iter().map(|&n| (n, 0)).collect();
    for &n in nodes {
        for d in outs_of(links, n) { if let Dest::Puck(t) = d { if set.contains(&t) { *indeg.entry(t).or_insert(0) += 1; } } }
    }
    let mut ready: Vec<PuckId> = indeg.iter().filter(|(_, &c)| c == 0).map(|(&n, _)| n).collect();
    ready.sort_unstable_by(|a, b| b.cmp(a)); // smallest ID last → pop returns the smallest
    let mut out = Vec::with_capacity(nodes.len());
    while let Some(n) = ready.pop() {
        out.push(n);
        for d in outs_of(links, n) {
            if let Dest::Puck(t) = d {
                if let Some(c) = indeg.get_mut(&t) { *c -= 1; if *c == 0 { ready.push(t); ready.sort_unstable_by(|a, b| b.cmp(a)); } }
            }
        }
    }
    // cycles cannot arise from compute_links; if one should occur anyway, we append the rest (no crash)
    if out.len() < nodes.len() { for &n in nodes { if !out.contains(&n) { out.push(n); } } }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use pt_core::Scene;

    fn base() -> (Scene, PuckId, PuckId, PuckId) {
        let mut s = Scene::default();
        let k = s.add_puck("kick", -200.0, 0.0);
        let r = s.add_puck("reverb", -100.0, 0.0);
        let d = s.add_puck("delay", 120.0, 0.0);
        (s, k, r, d)
    }
    #[test]
    fn nachbarschaft() {
        let (s, k, r, d) = base();
        let l = compute_links(&s.pucks, false);
        assert_eq!(l.audio[&k], Dest::Puck(r)); // reverb is close enough
        assert_eq!(l.audio[&r], Dest::Master); // delay is further away than 260? 220 → close: reverb→delay possible, but delay→reverb must not form a circle
        let _ = d;
    }
    #[test]
    fn kein_kreis() {
        let mut s = Scene::default();
        let a = s.add_puck("reverb", 0.0, 100.0);
        let b = s.add_puck("delay", 50.0, 100.0);
        let l = compute_links(&s.pucks, false);
        // exactly one of the two sends to the other, the other to the master
        let (ta, tb) = (l.audio[&a], l.audio[&b]);
        assert!(!(ta == Dest::Puck(b) && tb == Dest::Puck(a)));
        assert!(ta == Dest::Master || tb == Dest::Master);
        let order = topo_order(&l, &[a, b]);
        assert_eq!(order.len(), 2);
    }
    #[test]
    fn manueller_modus_und_kabel() {
        let (mut s, k, r, d) = base();
        let l = compute_links(&s.pucks, true);
        assert_eq!(l.audio[&k], Dest::Master);
        s.puck_mut(k).unwrap().to = Target::Puck(d);
        s.puck_mut(k).unwrap().also = vec![Target::Puck(r), Target::Master];
        let l = compute_links(&s.pucks, true);
        assert_eq!(l.audio[&k], Dest::Puck(d));
        assert_eq!(l.extra[&k], vec![Dest::Puck(r), Dest::Master]);
        assert!(l.pinned.contains(&k));
        // in auto mode additional cables do not count
        let l = compute_links(&s.pucks, false);
        assert!(!l.extra.contains_key(&k));
    }
    #[test]
    fn modulatoren_ziel_trigger_gate() {
        let mut s = Scene::default();
        let k = s.add_puck("kick", 0.0, 100.0);
        let e = s.add_puck("env", 30.0, 100.0);
        let g = s.add_puck("gate", 40.0, 120.0);
        let l = compute_links(&s.pucks, false);
        assert_eq!(l.modulate[&e], Some(k));
        assert_eq!(l.trig[&e], vec![k]);
        assert_eq!(l.gate[&k], g);
        // LFO without a target
        s.puck_mut(e).unwrap().to = Target::None;
        let l = compute_links(&s.pucks, false);
        assert_eq!(l.modulate[&e], None);
        assert!(l.trig[&e].is_empty());
        // Mod-Eingang
        s.puck_mut(e).unwrap().ex.insert("tp".into(), serde_json::json!("level"));
        assert_eq!(compute_links(&s.pucks, false).tp[&e], ModTp::Level);
    }
    #[test]
    fn bypass_liste() {
        let (mut s, _k, r, _d) = base();
        s.puck_mut(r).unwrap().bypass = true;
        assert!(compute_links(&s.pucks, false).bypass.contains(&r));
    }
}
