//! Editing the table (port of the puck functions from js/world.js): creating and deleting pucks (slave keys 2–9, ID assignment),
//! duplicating and groups, library packs (`pack_pucks`/`spawn_packed` with ID reassignment), cables (auto/manual, extra cables),
//! pattern, notes, hold length, probability, envelope, validation of foreign data (`sanitize_puck`, `Scene::sanitize`).
//!
//! Everything here is a method of `Scene` and only changes the table; sound, history and display learn of it through the UI
//! (which then calls `compute_links` again and hands the new scene to the engine).
use crate::automation::Param;
use crate::catalog::{self, Kind};
use crate::model::*;
use crate::music;
use crate::world::*;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// Small, deterministic random number generator (SplitMix64) for random patterns and melodies
#[derive(Debug, Clone)]
pub struct Rng(pub u64);
impl Rng {
    pub fn new(seed: u64) -> Self { Rng(seed) }
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    /// gleichverteilt in 0..1
    pub fn f32(&mut self) -> f32 { (self.next_u64() >> 40) as f32 / (1u64 << 24) as f32 }
}

/// Initial values when creating a puck (missing ones = type default)
#[derive(Debug, Clone, Copy, Default)]
pub struct PuckInit {
    pub a: Option<f32>,
    pub b: Option<f32>,
    pub c: Option<f32>,
    pub level: Option<f32>,
    /// Slave key (type `bus` only); taken or missing → smallest free one
    pub slot: Option<u8>,
    /// use exactly this ID (restored pucks), if it is free
    pub id: Option<PuckId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepFlag { Slide, Acc }
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Toggled { Added, Removed, Failed }
/// Target in the cable selection box
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CableTarget { pub dest: Dest, pub label: String }

fn clamp01(v: f32) -> f32 { if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 } }

impl Scene {
    // ------------------------------------------------------------------------------------------ Slaves
    /// All slaves in key order
    pub fn buses(&self) -> Vec<&Puck> {
        let mut v: Vec<&Puck> = self.pucks.iter().filter(|p| p.ty == "bus").collect();
        v.sort_by_key(|p| p.slot.unwrap_or(99));
        v
    }
    pub fn slot_free(&self, slot: u8) -> bool { catalog::BUS_KEYS.contains(&slot) && !self.pucks.iter().any(|p| p.ty == "bus" && p.slot == Some(slot)) }
    /// Smallest free slave key (2–9) or `None` if all eight are taken
    pub fn free_slot(&self) -> Option<u8> { catalog::BUS_KEYS.iter().copied().find(|&k| self.slot_free(k)) }
    /// Slave puck for the key (2–9)
    pub fn bus_by_key(&self, key: u8) -> Option<&Puck> { self.pucks.iter().find(|p| p.ty == "bus" && p.slot == Some(key)) }

    // ------------------------------------------------------------------------------------------ Creating and deleting
    /// Next ID
    pub fn alloc_id(&mut self) -> PuckId {
        let id = self.next_id;
        self.next_id = id + 1;
        id
    }
    /// Create a puck; `None` for an unknown type, for the master, and when all eight slave keys are taken
    pub fn spawn_puck(&mut self, ty: &str, x: f32, y: f32) -> Option<PuckId> { self.spawn_puck_with(ty, x, y, PuckInit::default()) }
    pub fn spawn_puck_with(&mut self, ty: &str, x: f32, y: f32, init: PuckInit) -> Option<PuckId> {
        if ty == "master" || !catalog::is_known(ty) { return None; }
        let mut slot = None;
        if ty == "bus" {
            slot = match init.slot { Some(k) if self.slot_free(k) => Some(k), _ => self.free_slot() };
            slot?;
        }
        let id = match init.id {
            Some(i) if i != 0 && self.puck(i).is_none() => { if i >= self.next_id { self.next_id = i + 1; } i }
            _ => self.alloc_id(),
        };
        let mut p = Puck::new(id, ty, x.clamp(-100000.0, 100000.0), y.clamp(-100000.0, 100000.0));
        if let Some(a) = init.a { p.a = clamp01(a); }
        if let Some(b) = init.b { p.b = clamp01(b); }
        if let Some(c) = init.c { p.c = clamp01(c); }
        if let Some(l) = init.level { p.level = l.clamp(0.0, 1.2); }
        p.slot = slot;
        self.pucks.push(p);
        Some(id)
    }
    /// Delete a puck (the master stays). Cables leading to it are dropped (→ automatic), sidechain/ducking references
    /// too. Scenes, movements and MIDI mappings are left untouched (undo restores the puck along with its ID);
    /// [`Scene::prune_refs`] cleans up before saving. `false` if the puck does not exist or is the master.
    pub fn remove_puck(&mut self, id: PuckId) -> bool {
        let Some(i) = self.pucks.iter().position(|p| p.id == id) else { return false };
        if self.pucks[i].ty == "master" { return false; }
        self.pucks.remove(i);
        for q in self.pucks.iter_mut() {
            if q.to == Target::Puck(id) { q.to = Target::Auto; }
            q.also.retain(|t| *t != Target::Puck(id));
            if catalog::EX_REFS.iter().any(|k| catalog::ex_ref(q, k) == Some(id)) {
                let mut ex = q.ex.clone();
                for k in catalog::EX_REFS { if catalog::ex_ref(q, k) == Some(id) { ex.remove(k); } }
                q.ex = catalog::clean_ex(&ex);
            }
        }
        true
    }
    /// Remove all pucks except the master (scenes, movements, MIDI and name display are cleared as well)
    pub fn clear_pucks(&mut self) {
        self.pucks.retain(|p| p.ty == "master");
        self.scenes = Default::default();
        self.auto = Default::default();
        self.midi = Default::default();
        self.credit = None;
    }
    /// Delete the selection (the master stays); returns the number of deleted pucks
    pub fn remove_group(&mut self, ids: &[PuckId]) -> usize { ids.iter().filter(|&&i| self.remove_puck(i)).count() }
    /// Remove references from scenes, movements and MIDI to pucks that no longer exist
    pub fn prune_refs(&mut self) {
        let snapshot = self.clone_light();
        self.scenes.prune(&snapshot);
        self.auto.prune(&snapshot);
        self.midi.prune(&snapshot);
    }
    /// Copy without sample data (for checks that only need pucks)
    pub(crate) fn clone_light(&self) -> Scene {
        Scene { samples: BTreeMap::new(), scenes: Default::default(), auto: Default::default(), midi: Default::default(), credit: None, ..self.clone() }
    }

    // ------------------------------------------------------------------------------------------ Stumm, Bypass, Solo
    /// Mute (sources, effects, slaves, master). Returns `false` if the type does not support it.
    pub fn toggle_mute(&mut self, id: PuckId) -> bool {
        let Some(p) = self.puck_mut(id) else { return false };
        if !matches!(catalog::kind(&p.ty), Some(Kind::Source | Kind::Fx | Kind::Bus | Kind::Master)) { return false; }
        p.mute = !p.mute;
        true
    }
    /// Bypass (effects only)
    pub fn toggle_bypass(&mut self, id: PuckId) -> bool {
        let Some(p) = self.puck_mut(id) else { return false };
        if !catalog::is_fx(&p.ty) { return false; }
        p.bypass = !p.bypass;
        true
    }

    // ------------------------------------------------------------------------------------------ Cable
    /// May `from` send its signal to `to`? (sources/effects → effects and slaves, slaves → effects only, no feedback;
    /// modulators: any non-modulator, GATE only sources with a step ring)
    pub fn can_cable(&self, from: PuckId, to: Dest) -> bool {
        let Some(p) = self.puck(from) else { return false };
        match catalog::kind(&p.ty) {
            Some(Kind::Mod) => match to {
                Dest::Puck(t) => self.puck(t).is_some_and(|q| q.id != p.id && catalog::mod_target_ok(&p.ty, &q.ty)),
                Dest::Master => false,
            },
            Some(Kind::Source | Kind::Fx | Kind::Bus) => match to {
                Dest::Master => true,
                Dest::Puck(t) => {
                    let Some(q) = self.puck(t) else { return false };
                    if q.id == p.id || !catalog::audio_target_ok(&p.ty, &q.ty) { return false; }
                    // No cycle: q must not already reach p via its fixed cables (proximity yields to fixed cables)
                    let (mut seen, mut stack) = (BTreeSet::new(), vec![q.id]);
                    while let Some(cur) = stack.pop() {
                        if cur == p.id { return false; }
                        if !seen.insert(cur) { continue; }
                        if let Some(c) = self.puck(cur) {
                            if let Target::Puck(n) = c.to { stack.push(n); }
                            if self.manual_cables { for t in &c.also { if let Target::Puck(n) = t { stack.push(*n); } } }
                        }
                    }
                    true
                }
            },
            _ => false,
        }
    }
    /// Possible targets for the inspector selection box (master first, then pucks in ID order, "Reverb 1/2" numbered)
    pub fn cable_targets(&self, from: PuckId) -> Vec<CableTarget> {
        let mut out = Vec::new();
        let Some(p) = self.puck(from) else { return out };
        if catalog::kind(&p.ty) != Some(Kind::Mod) && p.ty != "master" { out.push(CableTarget { dest: Dest::Master, label: "Master".into() }); }
        let mut count: BTreeMap<&str, usize> = BTreeMap::new();
        for q in &self.pucks { *count.entry(q.ty.as_str()).or_default() += 1; }
        let mut by_id: Vec<&Puck> = self.pucks.iter().collect();
        by_id.sort_by_key(|q| q.id);
        let mut seen: BTreeMap<&str, usize> = BTreeMap::new();
        for q in by_id {
            let n = seen.entry(q.ty.as_str()).or_default();
            *n += 1;
            if !self.can_cable(from, Dest::Puck(q.id)) { continue; }
            let label = if q.ty == "bus" || catalog::ex_name(q).is_some() { catalog::display_name(q) } else {
                let l = catalog::info(&q.ty).map_or(q.ty.to_uppercase(), |i| i.label.clone());
                if count[q.ty.as_str()] > 1 { format!("{l} {n}") } else { l }
            };
            out.push(CableTarget { dest: Dest::Puck(q.id), label });
        }
        out
    }
    /// Set the cable: `Master`, `Puck(id)`, `None` (modulators only: no target) or `Auto` (back to the automatic connection)
    pub fn set_cable(&mut self, from: PuckId, to: Target) -> bool {
        let Some(p) = self.puck(from) else { return false };
        let is_mod = catalog::is_mod(&p.ty);
        match to {
            Target::Auto => {}
            Target::None => { if !is_mod { return false; } }
            Target::Master => { if !self.can_cable(from, Dest::Master) { return false; } }
            Target::Puck(t) => { if !self.can_cable(from, Dest::Puck(t)) { return false; } }
        }
        let p = self.puck_mut(from).unwrap();
        p.to = to;
        p.also.retain(|t| *t != to);
        true
    }
    /// Extra cables of a puck (only targets that exist)
    pub fn extra_cables(&self, id: PuckId) -> Vec<Dest> {
        let Some(p) = self.puck(id) else { return vec![] };
        p.also.iter().filter_map(|t| match t { Target::Master => Some(Dest::Master), Target::Puck(i) if self.puck(*i).is_some() => Some(Dest::Puck(*i)), _ => None }).collect()
    }
    /// Plug in an extra cable (manual mode only; sources, effects, slaves, modulators): `false` if the target already exists
    /// or is not allowed
    pub fn add_cable(&mut self, from: PuckId, to: Dest) -> bool {
        if !self.manual_cables { return false; }
        let Some(p) = self.puck(from) else { return false };
        if !catalog::has_socket(&p.ty) { return false; }
        let prim = if p.to == Target::Auto && !catalog::is_mod(&p.ty) { Target::Master } else { p.to };
        let t = to.to_target();
        if t == prim || p.also.contains(&t) || p.also.len() >= catalog::MAX_EXTRA_CABLES || !self.can_cable(from, to) { return false; }
        self.puck_mut(from).unwrap().also.push(t);
        true
    }
    /// Pull an extra cable. `true` if there was one.
    pub fn remove_cable(&mut self, from: PuckId, to: Dest) -> bool {
        let t = to.to_target();
        let Some(p) = self.puck_mut(from) else { return false };
        let n = p.also.len();
        p.also.retain(|x| *x != t);
        p.also.len() != n
    }
    /// Toggle for the mouse (Shift + drag cable)
    pub fn toggle_cable(&mut self, from: PuckId, to: Dest) -> Toggled {
        if self.puck(from).is_some_and(|p| p.also.contains(&to.to_target())) {
            if self.remove_cable(from, to) { Toggled::Removed } else { Toggled::Failed }
        } else if self.add_cable(from, to) { Toggled::Added } else { Toggled::Failed }
    }
    /// Remove all cables of this puck (main cable back to automatic or master, extra cables removed)
    pub fn unplug(&mut self, id: PuckId) { if let Some(p) = self.puck_mut(id) { p.to = Target::Auto; p.also.clear(); } }
    /// The current connections become fixed cables so that nothing changes when switching to manual mode
    pub fn freeze_links(&mut self) {
        let l = compute_links(self);
        for p in self.pucks.iter_mut() {
            if p.to != Target::Auto { continue; }
            match catalog::kind(&p.ty) {
                Some(Kind::Source | Kind::Fx | Kind::Bus) => p.to = l.audio.get(&p.id).map_or(Target::Master, |d| d.to_target()),
                Some(Kind::Mod) => p.to = match l.modulation.get(&p.id).copied().flatten() { Some(t) => Target::Puck(t), None => Target::None },
                _ => continue,
            }
            let to = p.to;
            p.also.retain(|t| *t != to);
        }
    }
    /// Toggle cable mode (connections are frozen when switching to manual mode)
    pub fn set_cable_mode(&mut self, manual: bool) {
        if manual == self.manual_cables { return; }
        if manual { self.freeze_links(); }
        self.manual_cables = manual;
    }
    /// Remove all own cables (back to proximity wiring, as far as the mode allows)
    pub fn clear_cables(&mut self) { for p in self.pucks.iter_mut() { p.to = Target::Auto; p.also.clear(); } }

    // ------------------------------------------------------------------------------------------ Controls
    /// Set a control; if this changes the auto pattern, custom steps are discarded (turning the pattern control).
    /// On the master, `Scene::master` is kept in sync.
    pub fn set_param(&mut self, id: PuckId, which: Param, v: f32) -> bool {
        let Some(p) = self.puck_mut(id) else { return false };
        let key = match which { Param::A => "a", Param::B => "b", Param::C => "c", Param::Level => "level", Param::Xy => return false };
        let before = if p.steps.is_some() && catalog::pattern_param(&p.ty) == Some(key) { catalog::auto_pattern(p) } else { None };
        let v = if which == Param::Level { if v.is_finite() { v.clamp(0.0, 1.2) } else { 0.8 } } else { clamp01(v) };
        match which { Param::A => p.a = v, Param::B => p.b = v, Param::C => p.c = v, _ => p.level = v }
        if let Some(b) = before { if catalog::auto_pattern(p).as_ref() != Some(&b) { p.steps = None; } }
        if p.ty == "master" { let (a, b, c) = (p.a, p.b, p.c); self.master = Master { a, b, c }; }
        true
    }

    // ------------------------------------------------------------------------------------------ Step-Muster
    fn pat(&mut self, id: PuckId) -> Option<&mut Puck> { self.puck_mut(id).filter(|p| catalog::has_pattern(&p.ty)) }
    /// Toggle step `i` (or set it to `value`). Creates a custom pattern the first time. Returns the new value.
    pub fn toggle_step(&mut self, id: PuckId, i: usize, value: Option<bool>) -> Option<bool> {
        let p = self.pat(id)?;
        if i >= catalog::pat_len(p) { return None; }
        let mut s = match &p.steps { Some(s) if s.len() == catalog::pat_len(p) => s.clone(), _ => catalog::auto_pattern(p)? };
        s[i] = value.unwrap_or(!s[i]);
        let v = s[i];
        p.steps = Some(s);
        Some(v)
    }
    /// Rotate the pattern (and custom notes, hold lengths …) by `n` steps; positive = to the right (clockwise)
    pub fn rotate_steps(&mut self, id: PuckId, n: i32) -> bool {
        let Some(p) = self.pat(id) else { return false };
        let len = catalog::pat_len(p) as i32;
        fn rot<T: Clone>(a: &[T], n: i32, len: i32) -> Vec<T> { (0..a.len() as i32).map(|i| a[(((i - n) % len + len) % len) as usize % a.len()].clone()).collect() }
        let act = catalog::active_pattern(p).unwrap();
        p.steps = Some(rot(&act, n, len));
        macro_rules! r { ($f:ident) => { if let Some(v) = p.$f.as_ref().filter(|v| v.len() == len as usize) { p.$f = Some(rot(v, n, len)); } }; }
        r!(notes); r!(hold); r!(slide); r!(acc); r!(prob); r!(rat); r!(shf);
        true
    }
    /// Random rhythm, distributed appropriately for the type (kick on the beats, snare on 2 and 4 …)
    pub fn randomize_steps(&mut self, id: PuckId, rng: &mut Rng) -> bool {
        let Some(p) = self.pat(id) else { return false };
        let dens = match p.ty.as_str() { "kick" => 0.2, "snare" => 0.15, "hat" => 0.55, _ => 0.4 };
        let n = catalog::pat_len(p);
        let (q1, q3) = ((n as f32 / 4.0).round() as usize, (n as f32 * 3.0 / 4.0).round() as usize);
        let mut s = Vec::with_capacity(n);
        for i in 0..n {
            let mut on = rng.f32() < dens;
            if p.ty == "kick" && i % 4 == 0 { on = rng.f32() < 0.8; }
            if p.ty == "snare" { on = if i == q1 || i == q3 { rng.f32() < 0.85 } else { i % 2 == 1 && rng.f32() < 0.15 }; }
            s.push(on);
        }
        if !s.iter().any(|x| *x) { let k = if p.ty == "snare" { q1.min(n - 1) } else { 0 }; s[k] = true; }
        p.steps = Some(s);
        true
    }
    /// Switch off all steps (the pattern stays a custom pattern)
    pub fn clear_steps(&mut self, id: PuckId) -> bool {
        let Some(p) = self.pat(id) else { return false };
        p.steps = Some(vec![false; catalog::pat_len(p)]);
        true
    }
    /// Re-enable the auto pattern (discard custom steps)
    pub fn reset_steps(&mut self, id: PuckId) -> bool { match self.pat(id) { Some(p) => { p.steps = None; true } None => false } }
    /// Set the pattern length (2–64). Custom steps and notes are truncated or padded with empty steps.
    pub fn set_length(&mut self, id: PuckId, n: usize) -> bool {
        let Some(p) = self.pat(id) else { return false };
        let n = n.clamp(catalog::PAT_LEN_MIN, catalog::PAT_LEN_MAX);
        if n == catalog::pat_len(p) { return false; }
        fn fit<T: Clone>(a: &Option<Vec<T>>, n: usize, fill: T) -> Option<Vec<T>> { a.as_ref().map(|a| (0..n).map(|i| a.get(i).cloned().unwrap_or_else(|| fill.clone())).collect()) }
        p.steps = fit(&p.steps, n, false);
        p.notes = fit(&p.notes, n, None);
        p.hold = fit(&p.hold, n, 1);
        p.slide = fit(&p.slide, n, false);
        p.acc = fit(&p.acc, n, false);
        p.prob = fit(&p.prob, n, 100);
        p.rat = fit(&p.rat, n, 1);
        p.shf = fit(&p.shf, n, 0);
        p.len = n as u8;
        true
    }
    // ------------------------------------------------------------------------------------------ Notes per step
    /// Set the pitch of step `i` (scale degrees or semitones, see `catalog::note_cfg`) and activate the step.
    /// The first custom note fixes the previous auto melody so that other steps do not shift.
    pub fn set_note(&mut self, id: PuckId, i: usize, value: f32, activate: bool) -> bool {
        let Some(p) = self.puck_mut(id) else { return false };
        let Some(cfg) = catalog::note_cfg(&p.ty) else { return false };
        let n = catalog::pat_len(p);
        if i >= n { return false; }
        if p.notes.as_ref().is_none_or(|v| v.len() != n) { p.notes = Some(catalog::note_table(p).unwrap_or_else(|| vec![None; n])); }
        p.notes.as_mut().unwrap()[i] = Some((catalog::js_round(value as f64).clamp(cfg.min as i64, cfg.max as i64)) as i32);
        if activate {
            let mut s = match &p.steps { Some(s) if s.len() == n => s.clone(), _ => catalog::auto_pattern(p).unwrap_or_else(|| vec![false; n]) };
            s[i] = true;
            p.steps = Some(s);
        }
        true
    }
    /// Discard custom notes → back to the automatic melody
    pub fn reset_notes(&mut self, id: PuckId) -> bool { match self.puck_mut(id) { Some(p) => { p.notes = None; true } None => false } }
    /// Random melody on the active steps (small steps around the root note, sounds coherent)
    pub fn randomize_notes(&mut self, id: PuckId, rng: &mut Rng) -> bool {
        let Some(p) = self.puck_mut(id) else { return false };
        let Some(cfg) = catalog::note_cfg(&p.ty) else { return false };
        let pat = catalog::active_pattern(p).unwrap_or_default();
        let n = catalog::pat_len(p);
        let mut notes = vec![None; n];
        let (lo, hi) = (cfg.min.max(-3), cfg.max.min(if p.ty == "bass" { 4 } else { 9 }));
        let mut cur = 0i32;
        for i in 0..n {
            if !pat.get(i).copied().unwrap_or(false) { continue; }
            cur = (cur + ((rng.f32() * 2.0 - 1.0) * 3.0).round() as i32).clamp(lo, hi);
            if rng.f32() < 0.25 { cur = 0; }
            notes[i] = Some(cur);
        }
        p.notes = Some(notes);
        true
    }
    // ------------------------------------------------------------------------------------------ Haltedauer, Slide, Akzent
    /// Hold length of step `i` in steps (1…8); all 1 = field is dropped
    pub fn set_hold(&mut self, id: PuckId, i: usize, n: u8) -> bool {
        let Some(p) = self.puck_mut(id) else { return false };
        if !catalog::step_fx(&p.ty).is_some_and(|f| f.hold) { return false; }
        let len = catalog::pat_len(p);
        if i >= len { return false; }
        let mut h = p.hold.clone().filter(|h| h.len() == len).unwrap_or_else(|| vec![1; len]);
        h[i] = n.clamp(1, catalog::HOLD_MAX);
        p.hold = if h.iter().all(|x| *x == 1) { None } else { Some(h) };
        true
    }
    /// Set slide or accent of step `i`, or (without `on`) toggle it; all off = field is dropped
    pub fn set_step_flag(&mut self, id: PuckId, flag: StepFlag, i: usize, on: Option<bool>) -> bool {
        let Some(p) = self.puck_mut(id) else { return false };
        let Some(fx) = catalog::step_fx(&p.ty) else { return false };
        if !(if flag == StepFlag::Slide { fx.slide } else { fx.acc }) { return false; }
        let len = catalog::pat_len(p);
        if i >= len { return false; }
        let slot = if flag == StepFlag::Slide { &mut p.slide } else { &mut p.acc };
        let mut v = slot.clone().filter(|v| v.len() == len).unwrap_or_else(|| vec![false; len]);
        v[i] = on.unwrap_or(!v[i]);
        *slot = if v.iter().any(|x| *x) { Some(v) } else { None };
        true
    }
    /// Discard hold lengths, slides and accents
    pub fn clear_step_fx(&mut self, id: PuckId) -> bool { match self.puck_mut(id) { Some(p) => { p.hold = None; p.slide = None; p.acc = None; true } None => false } }
    /// Probability of step `i` in percent (0…100); all 100 = field is dropped
    pub fn set_prob(&mut self, id: PuckId, i: usize, v: u8) -> bool {
        let Some(p) = self.pat(id) else { return false };
        let len = catalog::pat_len(p);
        if i >= len { return false; }
        let mut a = p.prob.clone().filter(|a| a.len() == len).unwrap_or_else(|| vec![100; len]);
        a[i] = v.min(100);
        p.prob = if a.iter().all(|x| *x >= 100) { None } else { Some(a) };
        true
    }
    /// Ratchets of step `i`: how often the step is struck within its duration (1…4)
    pub fn set_rat(&mut self, id: PuckId, i: usize, n: u8) -> bool {
        let Some(p) = self.pat(id) else { return false };
        let len = catalog::pat_len(p);
        if i >= len { return false; }
        let mut a = p.rat.clone().filter(|a| a.len() == len).unwrap_or_else(|| vec![1; len]);
        a[i] = n.clamp(1, catalog::RAT_MAX);
        p.rat = if a.iter().all(|x| *x == 1) { None } else { Some(a) };
        true
    }
    /// Shift of step `i` in percent of a step (−50…+50, micro-timing); all 0 = field is dropped
    pub fn set_shift(&mut self, id: PuckId, i: usize, v: i8) -> bool {
        let Some(p) = self.pat(id) else { return false };
        let len = catalog::pat_len(p);
        if i >= len { return false; }
        let mut a = p.shf.clone().filter(|a| a.len() == len).unwrap_or_else(|| vec![0; len]);
        a[i] = v.clamp(-catalog::SHIFT_MAX, catalog::SHIFT_MAX);
        p.shf = if a.iter().all(|x| *x == 0) { None } else { Some(a) };
        true
    }
    /// Discard probabilities (`"prob"`), ratchets (`"rat"`), shift (`"shf"`) or (without argument) probability and ratchets
    pub fn clear_step_chance(&mut self, id: PuckId, which: Option<&str>) -> bool {
        let Some(p) = self.puck_mut(id) else { return false };
        match which {
            Some("prob") => p.prob = None,
            Some("rat") => p.rat = None,
            Some("shf") => p.shf = None,
            None => { p.prob = None; p.rat = None; }
            _ => return false,
        }
        true
    }
    /// Own swing (0…1, as on the master) or `None` = swing of the master
    pub fn set_swing(&mut self, id: PuckId, v: Option<f32>) -> bool {
        let Some(p) = self.pat(id) else { return false };
        p.swing = v.filter(|x| x.is_finite()).map(|x| x.clamp(0.0, 1.0));
        true
    }
    /// Set an extra property (name, colour, group, MIDI channel, modulator target, sidechain source, unison width …); `None`,
    /// empty text, `false` and (except `un`, `dd`, `dk`) `0` delete them
    pub fn set_ex(&mut self, id: PuckId, key: &str, value: Option<Value>) -> bool {
        let Some(p) = self.puck_mut(id) else { return false };
        let mut ex = p.ex.clone();
        let remove = match &value {
            None | Some(Value::Null) => true,
            Some(Value::Bool(false)) => !catalog::EX_BOOL_DEFAULT_ON.contains(&key),
            Some(Value::String(s)) => s.is_empty(),
            Some(v) => v.as_f64() == Some(0.0) && !matches!(key, "un" | "dd" | "dk" | "mode" | "type" | "shape" | "room" | "var" | "kit" | "voice" | "band" | "damp" | "mix" | "decay" | "mod" | "env" | "hiss" | "fb" | "stereo" | "depth" | "sm_mode" | "sm_bmode" | "sm_dir" | "sm_key" | "gr_win" | "gr_dir" | "gr_key" | "gr_mode" | "sl_mode") && !catalog::EX_BOOL_DEFAULT_ON.contains(&key),
        };
        if remove { ex.remove(key); } else { ex.insert(key.to_string(), value.unwrap()); }
        p.ex = catalog::clean_ex(&ex);
        true
    }
    /// All pucks of a group (1–8)
    pub fn group_members(&self, g: u8) -> Vec<PuckId> {
        self.pucks.iter().filter(|q| q.ex.get("grp").and_then(|v| v.as_u64()) == Some(g as u64)).map(|q| q.id).collect()
    }
    /// Does this puck follow the chord progression?
    pub fn set_follow_prog(&mut self, id: PuckId, on: bool) -> bool {
        let Some(p) = self.puck_mut(id) else { return false };
        if !catalog::follows_prog(&p.ty) { return false; }
        p.noprog = !on;
        true
    }
    // ------------------------------------------------------------------------------------------ Envelope, granular, sample
    /// Set one value of the envelope (`a`, `d`, `s`, `r`); the first change starts from the type's default curve
    pub fn set_env(&mut self, id: PuckId, key: char, value: f32) -> bool {
        let Some(p) = self.puck_mut(id) else { return false };
        let Some(def) = catalog::env_defaults(&p.ty) else { return false };
        if !matches!(key, 'a' | 'd' | 's' | 'r') { return false; }
        let e = p.env.get_or_insert(def);
        let v = clamp01(value);
        match key { 'a' => e.a = v, 'd' => e.d = v, 's' => e.s = v, _ => e.r = v }
        true
    }
    /// Back to the puck's fixed envelope
    pub fn reset_env(&mut self, id: PuckId) -> bool { match self.puck_mut(id) { Some(p) => { p.env = None; true } None => false } }
    /// Granular: change pitch (semitones) and/or spread
    pub fn set_granular(&mut self, id: PuckId, pitch: Option<f32>, spread: Option<f32>) -> bool {
        let Some(p) = self.puck_mut(id) else { return false };
        if p.ty != "granular" { return false; }
        let (cp, cs) = catalog::gran_of(p);
        let mut tmp = p.clone();
        tmp.gr = Some((pitch.unwrap_or(cp), spread.unwrap_or(cs)));
        p.gr = Some(catalog::gran_of(&tmp));
        true
    }
    /// Switch the sample of a sample puck (sample, slicer, granular): `builtin:<id>` (built in) or a key from `Scene::samples`
    pub fn set_sample(&mut self, id: PuckId, r: &str) -> bool {
        let ok = match r.strip_prefix("builtin:") { Some(b) => catalog::BUILTIN_SAMPLES.contains(&b), None => self.samples.contains_key(r) };
        if !ok { return false; }
        let Some(p) = self.puck_mut(id) else { return false };
        if !catalog::uses_sample(&p.ty) { return false; }
        p.sample = Some(r.to_string());
        p.missing = None;
        true
    }
    /// Remove samples that no puck uses any more; number removed
    pub fn drop_unused_samples(&mut self) -> usize {
        let used: BTreeSet<String> = self.pucks.iter().filter_map(|p| p.sample.clone()).collect();
        let before = self.samples.len();
        self.samples.retain(|k, _| used.contains(k));
        before - self.samples.len()
    }
    /// Polyrhythm: patterns of different lengths only repeat together after the least common multiple
    /// of their lengths. Counts all audible pucks with a step ring (`solo` = the source currently soloed).
    pub fn poly_cycle(&self, solo: Option<PuckId>) -> PolyCycle {
        let l = compute_links(self);
        let mut lens: Vec<usize> = self.pucks.iter().filter(|p| catalog::has_pattern(&p.ty) && !l.silenced(self, solo, p.id)).map(catalog::pat_len).collect();
        lens.sort_unstable();
        lens.dedup();
        fn gcd(a: u64, b: u64) -> u64 { if b == 0 { a } else { gcd(b, a % b) } }
        let steps = lens.iter().fold(1u64, |acc, &n| (acc / gcd(acc, n as u64)) * n as u64);
        PolyCycle { lens, steps, bars: steps as f32 / 16.0, seconds: steps as f32 * self.step_dur() }
    }
    /// Channels for stage and controller templates: sound sources and slaves, groups first, then left to right
    pub fn channels(&self) -> Vec<PuckId> {
        let mut v: Vec<&Puck> = self.pucks.iter().filter(|p| matches!(catalog::kind(&p.ty), Some(Kind::Source | Kind::Bus))).collect();
        let grp = |p: &Puck| p.ex.get("grp").and_then(|g| g.as_u64()).unwrap_or(9);
        v.sort_by(|a, b| grp(a).cmp(&grp(b)).then(a.x.partial_cmp(&b.x).unwrap_or(std::cmp::Ordering::Equal)).then(a.id.cmp(&b.id)));
        v.into_iter().map(|p| p.id).collect()
    }
}

/// Result of [`Scene::poly_cycle`]
#[derive(Debug, Clone, PartialEq)]
pub struct PolyCycle { pub lens: Vec<usize>, pub steps: u64, pub bars: f32, pub seconds: f32 }

// ================================================================================================ Validation of foreign data
/// Validate and bound a puck from foreign data (file, library) – like `fillData`: controls 0…1 (level up to 1.2), pattern length
/// 2–64, all step fields at pattern length (otherwise dropped), values clamped, only what the type knows. ID, type and position are kept.
pub fn sanitize_puck(p: &mut Puck) {
    p.a = clamp01(p.a); p.b = clamp01(p.b); p.c = clamp01(p.c);
    p.level = if p.level.is_finite() { p.level.clamp(0.0, 1.2) } else { 0.8 };
    p.x = if p.x.is_finite() { p.x.clamp(-100000.0, 100000.0) } else { 0.0 };
    p.y = if p.y.is_finite() { p.y.clamp(-100000.0, 100000.0) } else { 0.0 };
    let ty = p.ty.clone();
    let has_pat = catalog::has_pattern(&ty);
    if !has_pat || !(catalog::PAT_LEN_MIN..=catalog::PAT_LEN_MAX).contains(&(p.len as usize)) { p.len = 16; }
    let n = catalog::pat_len(p);
    fn keep<T>(v: &mut Option<Vec<T>>, n: usize, ok: bool) { if !ok || v.as_ref().is_some_and(|a| a.len() != n) { *v = None; } }
    keep(&mut p.steps, n, has_pat);
    keep(&mut p.prob, n, has_pat);
    keep(&mut p.rat, n, has_pat);
    keep(&mut p.shf, n, has_pat);
    let fx = catalog::step_fx(&ty).unwrap_or_default();
    keep(&mut p.hold, n, fx.hold);
    keep(&mut p.slide, n, fx.slide);
    keep(&mut p.acc, n, fx.acc);
    let cfg = catalog::note_cfg(&ty);
    keep(&mut p.notes, n, cfg.is_some());
    if let (Some(notes), Some(c)) = (p.notes.as_mut(), cfg) { for x in notes.iter_mut().flatten() { *x = (*x).clamp(c.min, c.max); } }
    if let Some(h) = p.hold.as_mut() { for x in h.iter_mut() { *x = (*x).clamp(1, catalog::HOLD_MAX); } if h.iter().all(|x| *x == 1) { p.hold = None; } }
    if let Some(h) = p.prob.as_mut() { for x in h.iter_mut() { *x = (*x).min(100); } if h.iter().all(|x| *x >= 100) { p.prob = None; } }
    if let Some(h) = p.rat.as_mut() { for x in h.iter_mut() { *x = (*x).clamp(1, catalog::RAT_MAX); } if h.iter().all(|x| *x == 1) { p.rat = None; } }
    if let Some(h) = p.shf.as_mut() { for x in h.iter_mut() { *x = (*x).clamp(-catalog::SHIFT_MAX, catalog::SHIFT_MAX); } if h.iter().all(|x| *x == 0) { p.shf = None; } }
    if p.slide.as_ref().is_some_and(|s| !s.iter().any(|x| *x)) { p.slide = None; }
    if p.acc.as_ref().is_some_and(|s| !s.iter().any(|x| *x)) { p.acc = None; }
    p.swing = if has_pat { p.swing.filter(|s| s.is_finite()).map(|s| s.clamp(0.0, 1.0)) } else { None };
    if !catalog::follows_prog(&ty) { p.noprog = false; }
    p.env = if catalog::env_has(&ty) { p.env.take().filter(|e| [e.a, e.d, e.s, e.r].iter().all(|v| v.is_finite())).map(|e| Env { a: clamp01(e.a), d: clamp01(e.d), s: clamp01(e.s), r: clamp01(e.r) }) } else { None };
    if ty != "granular" { p.gr = None; } else { p.gr = p.gr.map(|_| catalog::gran_of(p)); }
    if ty != "bus" { p.slot = None; }
    if ty != "vst" { p.vst = None; }
    if let Some(v) = p.vst.as_mut() { v.sanitize(); }
    if !catalog::uses_sample(&ty) { p.sample = None; } else if p.sample.is_none() { p.sample = catalog::default_sample(&ty).map(String::from); }
    // Name of a missing sample: only for sample pucks, no control characters, bounded
    p.missing = p.missing.take().filter(|_| catalog::uses_sample(&ty)).map(|m| m.chars().filter(|c| !c.is_control()).take(80).collect::<String>()).filter(|m| !m.trim().is_empty());
    p.ex = catalog::clean_ex(&p.ex);
    if !catalog::is_fx(&ty) { p.bypass = false; }
    p.also.truncate(catalog::MAX_EXTRA_CABLES);
}

impl Scene {
    /// For tables from a foreign source (file, link): remove all VST references (path, state). Returns the number of
    /// affected pucks; the pucks themselves remain as muted `vst` pucks. A plugin is only ever loaded
    /// from local plugin folders (`pt_vst::trust`) – this is the second line of defense.
    pub fn drop_foreign_vst(&mut self) -> usize {
        let mut n = 0;
        for p in self.pucks.iter_mut() { if p.vst.take().is_some() { n += 1; } }
        n
    }

    /// Validate and repair the whole table from foreign data (file): unknown types and surplus masters/slaves are dropped,
    /// IDs become unique, cable targets and references point to existing pucks, key/scale/progression/groove/master/camera are
    /// bounded, scenes/movements/MIDI validated, missing custom samples replaced by built-in ones. Returns notices (German).
    pub fn sanitize(&mut self) -> Vec<String> {
        let mut w = Vec::new();
        let before = self.pucks.len();
        self.pucks.retain(|p| catalog::is_known(&p.ty));
        if self.pucks.len() != before { w.push(format!("{} Pucks mit unbekanntem Typ entfernt", before - self.pucks.len())); }
        // Upper limit as when importing the HTML version (memory and compute time); masters are always kept
        if self.pucks.len() > crate::legacy::MAX_PUCKS {
            let mut kept = 0usize;
            let n0 = self.pucks.len();
            self.pucks.retain(|p| p.ty == "master" || { kept += 1; kept < crate::legacy::MAX_PUCKS });
            w.push(format!("Mehr als {} Pucks: {} entfernt", crate::legacy::MAX_PUCKS, n0 - self.pucks.len()));
        }
        // Unique IDs (master ID stays, duplicates get new ones)
        let mut seen = BTreeSet::new();
        let mut dup = Vec::new();
        for (i, p) in self.pucks.iter().enumerate() { if p.id == 0 || !seen.insert(p.id) { dup.push(i); } }
        if !dup.is_empty() {
            let mut next = self.pucks.iter().map(|p| p.id).max().unwrap_or(0).max(self.next_id.saturating_sub(1)) + 1;
            for i in dup { self.pucks[i].id = next; next += 1; }
            self.next_id = next;
            w.push("Doppelte Puck-Nummern neu vergeben (Kabel und Szenen können dadurch auf andere Pucks zeigen)".into());
        }
        self.sync_master();
        // Slaves: at most eight, each with its own key
        let mut used = BTreeSet::new();
        let mut drop_ids = Vec::new();
        let ids: Vec<PuckId> = self.pucks.iter().filter(|p| p.ty == "bus").map(|p| p.id).collect();
        for id in ids {
            let want = self.puck(id).and_then(|p| p.slot).filter(|k| catalog::BUS_KEYS.contains(k) && !used.contains(k));
            let slot = want.or_else(|| catalog::BUS_KEYS.iter().copied().find(|k| !used.contains(k)));
            match slot { Some(k) => { used.insert(k); self.puck_mut(id).unwrap().slot = Some(k); } None => drop_ids.push(id) }
        }
        if !drop_ids.is_empty() { w.push(format!("{} Slaves über acht hinaus entfernt", drop_ids.len())); }
        for id in drop_ids { self.pucks.retain(|p| p.id != id); }
        for p in self.pucks.iter_mut() { sanitize_puck(p); }
        // Cables and references
        let ids: BTreeSet<PuckId> = self.pucks.iter().map(|p| p.id).collect();
        let masters: BTreeSet<PuckId> = self.pucks.iter().filter(|p| p.ty == "master").map(|p| p.id).collect();
        for p in self.pucks.iter_mut() {
            if p.ty == "master" { p.to = Target::Auto; p.also.clear(); continue; }
            let valid = |t: &Target| match t { Target::Puck(i) => ids.contains(i) && !masters.contains(i) && *i != p.id, _ => true };
            if !valid(&p.to) { p.to = Target::Auto; }
            let own = p.to;
            let mut seen_t = Vec::new();
            p.also.retain(|t| matches!(t, Target::Master | Target::Puck(_)) && valid(t) && *t != own && { let d = seen_t.contains(t); seen_t.push(*t); !d });
            let mut ex = p.ex.clone();
            for k in catalog::EX_REFS { if let Some(r) = catalog::ex_ref(p, k) { if !ids.contains(&r) || r == p.id { ex.remove(k); } } }
            p.ex = catalog::clean_ex(&ex);
        }
        // Musik
        self.key = self.key.clamp(0, 11);
        if !music::SCALES.iter().any(|s| s.id == self.scale) { self.scale = "minPent".into(); }
        if !music::PROGRESSIONS.iter().any(|s| s.id == self.prog) { self.prog = "off".into(); }
        if let Some(d) = self.prog_deg.as_mut() { d.truncate(8); for x in d.iter_mut() { *x = (*x).min(6); } if d.is_empty() { self.prog_deg = None; } }
        if let Some((id, amt)) = self.groove.clone() {
            self.groove = if id != "off" && music::GROOVES.iter().any(|g| g.id == id) { Some((id, if amt.is_finite() { amt.clamp(0.0, 1.0) } else { 1.0 })) } else { None };
        }
        self.master = Master { a: clamp01(self.master.a), b: clamp01(self.master.b), c: clamp01(self.master.c) };
        self.sync_master();
        self.cam = Camera {
            x: if self.cam.x.is_finite() { self.cam.x.clamp(-200000.0, 200000.0) } else { 0.0 },
            y: if self.cam.y.is_finite() { self.cam.y.clamp(-200000.0, 200000.0) } else { 0.0 },
            z: if self.cam.z.is_finite() && self.cam.z > 0.0 { self.cam.z.clamp(ZOOM_MIN, ZOOM_MAX) } else { 0.9 },
        };
        if let Some(n) = self.notes.as_mut() { if n.chars().count() > 4000 { *n = n.chars().take(4000).collect(); } }
        // Samples
        let mut fixed = 0;
        let keys: BTreeSet<String> = self.samples.keys().cloned().collect();
        for p in self.pucks.iter_mut() {
            if let Some(s) = p.sample.clone() {
                let ok = match s.strip_prefix("builtin:") { Some(b) => catalog::BUILTIN_SAMPLES.contains(&b), None => keys.contains(&s) };
                if !ok {
                    // Only custom samples count as a "missing file" (the name is kept so a replacement file can be chosen)
                    if !s.starts_with("builtin:") && p.missing.is_none() { p.missing = Some(s.chars().filter(|c| !c.is_control()).take(80).collect()); }
                    p.sample = catalog::default_sample(&p.ty).map(String::from);
                    fixed += 1;
                } else if !s.starts_with("builtin:") { p.missing = None; }
            }
        }
        if fixed > 0 { w.push(format!("{fixed} Sample-Verweise ohne Inhalt durch eingebaute Samples ersetzt")); }
        // Szenen, Bewegungen, MIDI
        self.scenes.normalize();
        self.auto.0.truncate(crate::automation::MAX_LANES);
        for l in self.auto.0.iter_mut() { l.pts.truncate(crate::automation::MAX_PTS); }
        self.auto.0.retain(|l| crate::automation::BARS.contains(&l.bars) && l.pts.len() >= 2);
        self.midi.knobs.truncate(crate::midimap::MAX_MAPS);
        self.midi.acts.truncate(crate::midimap::MAX_ACTS);
        self.prune_refs();
        self.fix_next_id();
        w
    }
}

// ================================================================================================ Gruppen: Duplizieren
/// Snapshot of a selection (clipboard and duplicating): own copies of all values, valid even if the
/// original pucks have since been deleted
#[derive(Debug, Clone, PartialEq)]
pub struct Snapshot {
    pub items: Vec<SnapItem>,
    /// was the master included? It becomes a slave when placed
    pub master: Option<SnapMaster>,
    pub cx: f32,
    pub cy: f32,
    pub w: f32,
}
#[derive(Debug, Clone, PartialEq)]
pub struct SnapItem {
    pub puck: Puck,
    /// Did the puck run directly to the master by itself? Then its copy hangs on the new slave
    pub via_master: bool,
}
#[derive(Debug, Clone, PartialEq)]
pub struct SnapMaster { pub x: f32, pub y: f32, pub vol: f32, pub mute: bool }
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SpawnResult {
    pub made: Vec<PuckId>,
    pub slave: Option<PuckId>,
    /// not created because of missing slave keys
    pub skipped: usize,
    pub master_skipped: bool,
}

impl Scene {
    /// Snapshot of a selection. `None` if there was nothing to select.
    pub fn snapshot(&self, ids: &[PuckId]) -> Option<Snapshot> {
        let links = compute_links(self);
        let items: Vec<SnapItem> = ids.iter().filter_map(|&i| self.puck(i)).filter(|p| p.ty != "master").map(|p| {
            let mut q = p.clone();
            if q.to == Target::Puck(q.id) { q.to = Target::Auto; }
            let kind = catalog::kind(&p.ty);
            let via_master = matches!(kind, Some(Kind::Source | Kind::Fx)) && p.to == Target::Auto && links.audio.get(&p.id) == Some(&Dest::Master);
            SnapItem { puck: q, via_master }
        }).collect();
        let master = ids.iter().filter_map(|&i| self.puck(i)).find(|p| p.ty == "master").map(|m| SnapMaster { x: m.x, y: m.y, vol: self.master.b, mute: m.mute });
        let mut pts: Vec<(f32, f32)> = items.iter().map(|i| (i.puck.x, i.puck.y)).collect();
        if let Some(m) = &master { pts.push((m.x, m.y)); }
        if pts.is_empty() { return None; }
        let xs = pts.iter().map(|p| p.0); let ys = pts.iter().map(|p| p.1);
        let (x0, x1) = (xs.clone().fold(f32::INFINITY, f32::min), xs.fold(f32::NEG_INFINITY, f32::max));
        let (y0, y1) = (ys.clone().fold(f32::INFINITY, f32::min), ys.fold(f32::NEG_INFINITY, f32::max));
        Some(Snapshot { items, master, cx: (x0 + x1) / 2.0, cy: (y0 + y1) / 2.0, w: x1 - x0 })
    }
    /// Re-creates the pucks of a snapshot, shifted by (dx, dy) (new IDs). Cables between the copies are kept,
    /// cables to pucks outside still point there. The master becomes a slave; whatever hung directly on the master then hangs on it.
    pub fn spawn(&mut self, snap: &Snapshot, dx: f32, dy: f32) -> SpawnResult {
        let mut res = SpawnResult::default();
        let mut map: BTreeMap<PuckId, PuckId> = BTreeMap::new();
        let mut created: Vec<(usize, PuckId)> = Vec::new();
        for (k, it) in snap.items.iter().enumerate() {
            let s = &it.puck;
            let Some(id) = self.spawn_puck_with(&s.ty, s.x + dx, s.y + dy, PuckInit { a: Some(s.a), b: Some(s.b), c: Some(s.c), level: Some(s.level), ..Default::default() }) else {
                res.skipped += 1; continue;
            };
            let q = self.puck_mut(id).unwrap();
            let (nid, nslot) = (q.id, q.slot);
            *q = Puck { id: nid, slot: nslot, x: q.x, y: q.y, to: Target::Auto, also: vec![], ..s.clone() };
            sanitize_puck(q);
            map.insert(s.id, id);
            created.push((k, id));
            res.made.push(id);
        }
        if let Some(m) = &snap.master {
            match self.spawn_puck_with("bus", m.x + dx, m.y + dy, PuckInit { a: Some(m.vol), b: Some(0.5), ..Default::default() }) {
                Some(id) => { self.puck_mut(id).unwrap().mute = m.mute; res.made.push(id); res.slave = Some(id); }
                None => res.master_skipped = true,
            }
        }
        let slave = res.slave;
        for (k, id) in created {
            let s = &snap.items[k];
            let is_bus = s.puck.ty == "bus";
            let remap = |t: &Target, me: &Scene| -> Option<Target> {
                match t {
                    Target::Master => Some(match slave { Some(sl) if !is_bus => Target::Puck(sl), _ => Target::Master }),
                    Target::Puck(o) => Some(map.get(o).map(|n| Target::Puck(*n)).or_else(|| me.puck(*o).map(|_| Target::Puck(*o))).unwrap_or(Target::Auto)),
                    other => Some(*other),
                }
            };
            let mut to = remap(&s.puck.to, self).unwrap_or(Target::Auto);
            if to == Target::Auto && s.via_master { if let Some(sl) = slave { to = Target::Puck(sl); } }
            if to == Target::Puck(id) { to = Target::Auto; }
            let mut also: Vec<Target> = Vec::new();
            for t in &s.puck.also {
                let r = match t { Target::Master | Target::Puck(_) => remap(t, self), _ => None };
                if let Some(r) = r { if matches!(r, Target::Master | Target::Puck(_)) && r != Target::Puck(id) && r != to && !also.contains(&r) { also.push(r); } }
            }
            let mut ex = s.puck.ex.clone();
            for k in catalog::EX_REFS {
                if let Some(r) = catalog::ex_ref(&s.puck, k) {
                    if let Some(n) = map.get(&r) { ex.insert(k.to_string(), serde_json::json!(*n)); }
                    else if self.puck(r).is_none() || r == s.puck.id { ex.remove(k); }
                }
            }
            let q = self.puck_mut(id).unwrap();
            q.to = to; q.also = also; q.ex = catalog::clean_ex(&ex);
        }
        res
    }
    /// Duplicate the selection next to it (to the right of the whole)
    pub fn duplicate_group(&mut self, ids: &[PuckId]) -> Option<SpawnResult> {
        let snap = self.snapshot(ids)?;
        let mut dx = snap.w + R * 2.5 + if snap.master.is_some() { R_MASTER - R } else { 0.0 };
        if let Some(m) = &snap.master {
            // A slave automatically pulls in pucks within its reach. The new one must not collect any of the existing ones: further to the right.
            let near = |x: f32, s: &Scene| s.pucks.iter().any(|q| matches!(catalog::kind(&q.ty), Some(Kind::Source | Kind::Fx)) && ((q.x - (m.x + x)).hypot(q.y - m.y)) <= LINK_RANGE + 10.0);
            let mut guard = 0;
            while guard < 80 && near(dx, self) { dx += R; guard += 1; }
        }
        Some(self.spawn(&snap, dx, 0.0))
    }
    /// Copy of a puck (parameters, pattern, notes, sample) next to the original
    pub fn duplicate(&mut self, id: PuckId) -> Option<PuckId> {
        if self.puck(id).is_none_or(|p| p.ty == "master") { return None; }
        self.duplicate_group(&[id]).and_then(|r| r.made.first().copied())
    }
}

// ================================================================================================ Bank-Pakete
/// Cable target within a pack: position in `PuckPack::pucks`
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PackTarget { Auto, Master, None, Index(usize) }
/// A puck in the pack: values (without ID, position relative to the center of the pack, without slave key), cables as positions
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PackedPuck {
    pub puck: Puck,
    pub to: PackTarget,
    #[serde(default)]
    pub also: Vec<PackTarget>,
    /// References from `ex.sc`/`ex.dk` as position in the pack (−1 = lies outside)
    #[serde(default)]
    pub exr: BTreeMap<String, i64>,
}
/// Pucks to place (library): centered on the middle of the group; cables only between the pucks of the pack (and to the master)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PuckPack { pub v: u32, pub pucks: Vec<PackedPuck> }

impl Scene {
    /// Pack pucks for placing (the master is not part of it). `None` without pucks.
    pub fn pack_pucks(&self, ids: &[PuckId]) -> Option<PuckPack> {
        let mut list: Vec<&Puck> = Vec::new();
        for &i in ids { if let Some(p) = self.puck(i) { if p.ty != "master" && !list.iter().any(|q| q.id == p.id) { list.push(p); } } }
        if list.is_empty() { return None; }
        let (xs, ys): (Vec<f32>, Vec<f32>) = list.iter().map(|p| (p.x, p.y)).unzip();
        let mid = |v: &[f32]| (v.iter().cloned().fold(f32::INFINITY, f32::min) + v.iter().cloned().fold(f32::NEG_INFINITY, f32::max)) / 2.0;
        let (cx, cy) = (mid(&xs), mid(&ys));
        let index: BTreeMap<PuckId, usize> = list.iter().enumerate().map(|(i, p)| (p.id, i)).collect();
        let tg = |t: &Target| match t { Target::Auto => PackTarget::Auto, Target::Master => PackTarget::Master, Target::None => PackTarget::None, Target::Puck(i) => index.get(i).map_or(PackTarget::Auto, |k| PackTarget::Index(*k)) };
        let pucks = list.iter().map(|p| {
            let mut q = (*p).clone();
            q.x -= cx; q.y -= cy; q.slot = None; q.id = 0;
            let to = tg(&p.to);
            let also: Vec<PackTarget> = p.also.iter().map(&tg).filter(|t| matches!(t, PackTarget::Master | PackTarget::Index(_))).collect();
            q.to = Target::Auto; q.also.clear();
            let mut exr = BTreeMap::new();
            for k in catalog::EX_REFS { if let Some(r) = catalog::ex_ref(p, k) { exr.insert(k.to_string(), index.get(&r).map_or(-1, |i| *i as i64)); q.ex.remove(k); } }
            PackedPuck { puck: q, to, also, exr }
        }).collect();
        Some(PuckPack { v: 100, pucks })
    }
    /// Re-create pucks from a pack, with their center at (cx, cy); all get new IDs. Returns the new IDs
    /// and the number of skipped ones (no free slave key).
    pub fn spawn_packed(&mut self, pack: &PuckPack, cx: f32, cy: f32) -> SpawnResult {
        let mut res = SpawnResult::default();
        let mut created: Vec<Option<PuckId>> = Vec::with_capacity(pack.pucks.len());
        for pp in &pack.pucks {
            let s = &pp.puck;
            if s.ty == "master" || !catalog::is_known(&s.ty) { created.push(None); continue; }
            match self.spawn_puck_with(&s.ty, s.x + cx, s.y + cy, PuckInit::default()) {
                Some(id) => {
                    let q = self.puck_mut(id).unwrap();
                    let (nid, nslot, nx, ny) = (q.id, q.slot, q.x, q.y);
                    *q = Puck { id: nid, slot: nslot, x: nx, y: ny, to: Target::Auto, also: vec![], ..s.clone() };
                    sanitize_puck(q);
                    res.made.push(id);
                    created.push(Some(id));
                }
                None => { if catalog::is_bus(&s.ty) { res.skipped += 1; } created.push(None); }
            }
        }
        for (qi, pp) in pack.pucks.iter().enumerate() {
            let Some(id) = created[qi] else { continue };
            let at = |t: &PackTarget| -> Option<Target> { match t { PackTarget::Master => Some(Target::Master), PackTarget::None => Some(Target::None), PackTarget::Auto => None,
                PackTarget::Index(i) => created.get(*i).copied().flatten().filter(|n| *n != id).map(Target::Puck) } };
            let to = at(&pp.to).unwrap_or(Target::Auto);
            let mut also: Vec<Target> = Vec::new();
            for t in pp.also.iter().take(catalog::MAX_EXTRA_CABLES) { if let Some(r) = at(t) { if matches!(r, Target::Master | Target::Puck(_)) && r != to && !also.contains(&r) { also.push(r); } } }
            let mut ex = self.puck(id).unwrap().ex.clone();
            for (k, i) in &pp.exr {
                if !catalog::EX_REFS.contains(&k.as_str()) { continue; }
                match usize::try_from(*i).ok().and_then(|i| created.get(i).copied().flatten()).filter(|n| *n != id) {
                    Some(n) => { ex.insert(k.clone(), serde_json::json!(n)); }
                    None => { ex.remove(k); }
                }
            }
            let q = self.puck_mut(id).unwrap();
            q.to = to; q.also = also; q.ex = catalog::clean_ex(&ex);
        }
        res
    }
}

#[cfg(test)]
mod tests;
