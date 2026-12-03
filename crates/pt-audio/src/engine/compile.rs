//! Interface side of the engine: builds a `SceneUpdate` from a `Scene` (nodes, wiring plan, music data, scene recalls).
//! Allocation is allowed here; the audio thread only receives the result for swapping.
use super::graph::{self, Dest, ModTp};
use super::seq::{self, SeqData};
use super::types::*;
use crate::api::{Ctx, Effect, Modulator, NoteEvent, Params, Source};
use crate::sampler::SampleBank;
use pt_core::automation::Param;
use pt_core::catalog::{self, Kind};
use pt_core::{music, Puck, PuckId, Scene};
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

/// factories for sound sources, effects and modulators (replaceable for tests)
#[derive(Clone, Copy)]
pub struct Factories {
    pub voice: fn(&str, f32, &Arc<SampleBank>) -> Option<Box<dyn Source>>,
    pub fx: fn(&str, f32) -> Option<Box<dyn Effect>>,
    pub modulator: fn(&str, f32) -> Option<Box<dyn Modulator>>,
}
fn default_voice(ty: &str, sr: f32, bank: &Arc<SampleBank>) -> Option<Box<dyn Source>> {
    if crate::voices::sampler_voices::is_sampler_type(ty) { return crate::voices::sampler_voices::create(ty, sr, bank.clone()); }
    crate::voices::create(ty, sr)
}
impl Default for Factories {
    fn default() -> Self { Factories { voice: default_voice, fx: crate::fx::create, modulator: crate::modulators::create } }
}

/// placeholder source for types without a factory: short sine ping (pitch from the note)
pub struct PingSource { sr: f32, ph: f32, hz: f32, env: f32, amp: f32 }
impl PingSource { pub fn new(sr: f32) -> Self { PingSource { sr, ph: 0.0, hz: 110.0, env: 0.0, amp: 0.5 } } }
impl Source for PingSource {
    fn trigger(&mut self, _c: &Ctx, _p: &Puck, _pa: &Params, ev: &NoteEvent) {
        if ev.off { return; }
        self.hz = crate::dsp::midi_to_hz(ev.note.clamp(0.0, 127.0)); self.env = 1.0; self.amp = 0.4 * ev.velocity;
    }
    fn render(&mut self, _c: &Ctx, _p: &Puck, _pa: &Params, l: &mut [f32], r: &mut [f32]) {
        if self.env < 1e-5 { return; }
        let dec = (-1.0 / (self.sr * 0.15)).exp();
        for i in 0..l.len() {
            let y = (self.ph * std::f32::consts::TAU).sin() * self.env * self.amp;
            l[i] += y; r[i] += y;
            self.ph += self.hz / self.sr; if self.ph >= 1.0 { self.ph -= 1.0; }
            self.env *= dec;
        }
    }
    fn silence(&mut self) { self.env = 0.0; }
    fn active(&self) -> bool { self.env > 1e-5 }
}
pub struct PassFx;
impl Effect for PassFx { fn process(&mut self, _c: &Ctx, _p: &Puck, _pa: &Params, _l: &mut [f32], _r: &mut [f32]) {} }
pub struct ZeroMod;
impl Modulator for ZeroMod { fn next(&mut self, _c: &Ctx, _p: &Puck, _pa: &Params, _n: usize) -> f32 { 0.0 } }

pub struct Compiler {
    sr: f32,
    pub factories: Factories,
    pub bank: Arc<SampleBank>,
    known: HashMap<PuckId, (u16, String)>,
    free: Vec<u16>,
    last: HashMap<PuckId, Puck>,
    next_meter: usize,
}

fn kinds_ok(k: Option<Kind>) -> bool { matches!(k, Some(Kind::Source | Kind::Fx | Kind::Bus | Kind::Mod | Kind::Master)) }

impl Compiler {
    pub fn new(sr: f32, factories: Factories, bank: Arc<SampleBank>) -> Self {
        Compiler { sr, factories, bank, known: HashMap::new(), free: (0..MAX_SLOTS as u16).rev().collect(), last: HashMap::new(), next_meter: 0 }
    }
    pub fn slot_of(&self, id: PuckId) -> Option<u16> { self.known.get(&id).map(|k| k.0) }
    pub fn id_of(&self, slot: u16) -> Option<PuckId> { self.known.iter().find(|(_, v)| v.0 == slot).map(|(k, _)| *k) }
    /// resend all puck values at the next `compile` (after a scene recall)
    pub fn invalidate(&mut self) { self.last.clear(); }
    /// mark the puck state as sent (fast control path)
    pub fn mark_sent(&mut self, p: &Puck) { self.last.insert(p.id, p.clone()); }
    pub fn known_slots(&self) -> Vec<(PuckId, u16)> { let mut v: Vec<_> = self.known.iter().map(|(k, v)| (*k, v.0)).collect(); v.sort(); v }

    fn make_body(&self, ty: &str, kind: Kind) -> Body {
        match kind {
            Kind::Source => Body::Source((self.factories.voice)(ty, self.sr, &self.bank).unwrap_or_else(|| Box::new(PingSource::new(self.sr)))),
            Kind::Fx => Body::Fx((self.factories.fx)(ty, self.sr).unwrap_or_else(|| Box::new(PassFx))),
            Kind::Mod => match (self.factories.modulator)(ty, self.sr) { Some(m) => Body::Mod(m), None if ty == "gate" => Body::Gate, None => Body::Mod(Box::new(ZeroMod)) },
            Kind::Bus => Body::Bus,
            Kind::Master => Body::Master,
        }
    }

    /// pattern data of a puck (overwritten with own steps from `steps`)
    fn seq_of(p: &Puck) -> Option<Arc<SeqData>> { seq::build_seq(p).map(Arc::new) }

    /// a single puck changed (control): small update without a new plan
    pub fn update_one(&mut self, p: &Puck) -> Option<Box<SceneUpdate>> {
        let slot = self.slot_of(p.id)?;
        let mut u = Box::new(SceneUpdate::default());
        u.puck_updates.push(PuckUpd { slot, puck: p.clone(), seq: Self::seq_of(p) });
        u.trash_nodes.reserve(1);
        self.last.insert(p.id, p.clone());
        Some(u)
    }

    /// convert a whole scene into an update
    pub fn compile(&mut self, scene: &Scene) -> Box<SceneUpdate> {
        self.bank.sync_scene(scene);
        crate::voices::vst::sync_scene(scene, self.sr, BLOCK);
        let mut u = Box::new(SceneUpdate::default());
        // deleted pucks or pucks whose type changed
        let ids: HashMap<PuckId, &Puck> = scene.pucks.iter().map(|p| (p.id, p)).collect();
        let mut gone: Vec<PuckId> = self.known.iter().filter(|(id, (_, ty))| ids.get(id).is_none_or(|p| &p.ty != ty)).map(|(id, _)| *id).collect();
        gone.sort();
        for id in gone {
            if let Some((slot, _)) = self.known.remove(&id) { u.removes.push(slot); self.free.push(slot); self.last.remove(&id); }
        }
        for p in &scene.pucks {
            let kind = catalog::kind(&p.ty);
            if !kinds_ok(kind) { continue; }
            let kind = kind.unwrap();
            if let Some((slot, _)) = self.known.get(&p.id) {
                if self.last.get(&p.id) != Some(p) {
                    u.puck_updates.push(PuckUpd { slot: *slot, puck: p.clone(), seq: Self::seq_of(p) });
                    self.last.insert(p.id, p.clone());
                }
            } else {
                let Some(slot) = self.free.pop() else { continue };
                let meter = slot as usize;
                self.next_meter = self.next_meter.max(meter + 1);
                let node = Node::new(p.id, kind, self.make_body(&p.ty, kind), p.clone(), Self::seq_of(p), meter);
                u.adds.push((slot, Box::new(node)));
                self.known.insert(p.id, (slot, p.ty.clone()));
                self.last.insert(p.id, p.clone());
            }
        }
        u.trash_nodes.reserve(u.removes.len() + u.adds.len() + 1);
        u.plan = Some(Box::new(self.build_plan(scene)));
        u.music = Some(Box::new(self.build_music(scene)));
        u
    }

    fn build_plan(&self, scene: &Scene) -> Plan {
        let mut plan = Plan::empty();
        let sl = |id: PuckId| self.known.get(&id).map(|k| k.0);
        let links = graph::compute_links(&scene.pucks, scene.manual_cables);
        let audio_ids: Vec<PuckId> = scene.pucks.iter().filter(|p| matches!(catalog::kind(&p.ty), Some(Kind::Source | Kind::Fx | Kind::Bus)) && sl(p.id).is_some()).map(|p| p.id).collect();
        let order = graph::topo_order(&links, &audio_ids);
        plan.order = order.iter().filter_map(|id| sl(*id)).collect();
        for id in &audio_ids {
            let s = sl(*id).unwrap() as usize;
            for d in graph::outs_of(&links, *id) {
                match d { Dest::Master => plan.outs[s].push(TO_MASTER), Dest::Puck(t) => { if let Some(ts) = sl(t) { plan.outs[s].push(ts); } } }
            }
            if plan.outs[s].is_empty() { plan.outs[s].push(TO_MASTER); }
        }
        plan.master = scene.pucks.iter().find(|p| p.ty == "master").and_then(|p| sl(p.id)).unwrap_or(NONE);
        plan.members = scene.pucks.iter().filter_map(|p| sl(p.id)).collect();
        // levels: length of the longest path to the node (sources = 0). Nodes of one level are independent of each other.
        {
            let mut lv = vec![0usize; MAX_SLOTS];
            for &s in plan.order.iter() {
                let l = lv[s as usize];
                for &d in plan.outs[s as usize].iter() { if d != TO_MASTER && (d as usize) < MAX_SLOTS { lv[d as usize] = lv[d as usize].max(l + 1); } }
            }
            let depth = plan.order.iter().map(|&s| lv[s as usize]).max().map_or(0, |m| m + 1);
            plan.levels = vec![Vec::new(); depth];
            for &s in plan.order.iter() { plan.levels[lv[s as usize]].push(s); }
        }
        // Modulatoren
        let by: BTreeMap<PuckId, &Puck> = scene.pucks.iter().map(|p| (p.id, p)).collect();
        for m in scene.pucks.iter().filter(|p| catalog::kind(&p.ty) == Some(Kind::Mod)) {
            let Some(ms) = sl(m.id) else { continue };
            if m.ty == "gate" {
                continue;
            }
            let mut tg: Vec<PuckId> = links.modulate.get(&m.id).copied().flatten().into_iter().collect();
            if let Some(e) = links.mod_extra.get(&m.id) { tg.extend(e.iter().copied()); }
            let tp = links.tp.get(&m.id).copied().unwrap_or(ModTp::Default);
            let mut targets = Vec::new();
            for t in tg {
                let (Some(tp_puck), Some(ts)) = (by.get(&t), sl(t)) else { continue };
                let k = match tp {
                    ModTp::A => 0, ModTp::B => 1, ModTp::C => 2, ModTp::Level => 3, ModTp::Pitch => 4,
                    ModTp::Default => match catalog::mod_in(&tp_puck.ty).map(|m| m.d) {
                        Some("a") | Some("filter") => 0, Some("b") => 1, Some("c") => 2, Some("vol") => 3, _ => continue,
                    },
                };
                targets.push((ts, k));
            }
            plan.mods.push(ModRoute { slot: ms, targets });
            if let Some(list) = links.trig.get(&m.id) { plan.trig_of[ms as usize] = list.iter().filter_map(|i| sl(*i)).collect(); }
        }
        // GATE: gate puck per source
        for (src, gate) in &links.gate { if let (Some(a), Some(b)) = (sl(*src), sl(*gate)) { plan.gate_of[a as usize] = b; } }
        // sequencer nodes (sources with a step ring, pad per bar)
        for p in scene.pucks.iter().filter(|p| catalog::kind(&p.ty) == Some(Kind::Source)) {
            if let Some(s) = sl(p.id) { if catalog::has_pattern(&p.ty) { plan.seq_nodes.push(s); } }
        }
        plan.seq_nodes.sort();
        // sidechain trigger, ducking
        let ex_id = |p: &Puck, k: &str| p.ex.get(k).and_then(|v| v.as_u64().or_else(|| v.as_f64().map(|f| f as u64))).map(|v| v as PuckId);
        for p in scene.pucks.iter().filter(|p| p.ty == "sidechain" || p.ty == "comp") {
            let Some(s) = sl(p.id) else { continue };
            let own = ex_id(p, "sc").and_then(|i| by.get(&i).map(|_| i));
            if let Some(i) = own { if let Some(x) = sl(i) { plan.sc_trig[s as usize] = vec![x]; } }
            else if p.ty == "sidechain" || (p.ty == "comp" && p.ex.get("ext").and_then(|v| v.as_f64().or_else(|| v.as_bool().map(|b| b as u8 as f64))).unwrap_or(0.0) >= 0.5) {
                plan.sc_trig[s as usize] = scene.pucks.iter().filter(|q| q.ty == "kick").filter_map(|q| sl(q.id)).collect();
            }
        }
        for p in scene.pucks.iter().filter(|p| catalog::kind(&p.ty) == Some(Kind::Source)) {
            let (Some(s), Some(dk)) = (sl(p.id), ex_id(p, "dk")) else { continue };
            if dk == p.id { continue; }
            if let Some(t) = sl(dk) {
                let depth = p.ex.get("dd").and_then(|v| v.as_f64()).unwrap_or(0.6) as f32;
                plan.duck[s as usize] = (t, depth.clamp(0.0, 1.0));
            }
        }
        plan
    }

    fn build_music(&self, scene: &Scene) -> Music {
        let sl = |id: PuckId| self.known.get(&id).map(|k| k.0);
        let degs = music::prog_degrees(&scene.prog, scene.prog_deg.as_deref());
        let n = music::scale(&scene.scale).steps.len() as f32;
        let shifts: Vec<i32> = if scene.prog == "off" { vec![] } else { degs.iter().map(|d| ((*d as f32 * n) / 7.0).round() as i32).collect() };
        let (gid, gamt) = scene.groove.clone().unwrap_or(("off".into(), 1.0));
        let mut lanes = Vec::new();
        for l in scene.auto.iter().filter(|l| l.on && l.k != Param::Xy) {
            if let Some(s) = sl(l.puck) { lanes.push(LaneRt { slot: s, k: l.k, lane: l.clone() }); }
        }
        let mut recalls = Vec::new();
        for i in 0..pt_core::scenes::SLOTS {
            recalls.push(match scene.scenes.slots.get(i) { Some(Some(slot)) => Some(self.recall_plan(scene, slot)), _ => None });
        }
        Music { key: scene.key, scale: scene.scale.clone(), shifts, groove: seq::groove_table(&gid), groove_amt: gamt.clamp(0.0, 1.0), lanes, song: scene.scenes.song.clone(), recalls }
    }

    fn recall_plan(&self, scene: &Scene, slot: &pt_core::scenes::SceneSlot) -> RecallPlan {
        let mut rows = Vec::new();
        for r in &slot.rows {
            let (Some(p), Some((s, _))) = (scene.puck(r.puck), self.known.get(&r.puck)) else { continue };
            let d = scene.auto.driven(r.puck);
            let nan = f32::NAN;
            let to = [if d.a { nan } else { r.a }, if d.b { nan } else { r.b }, if d.c { nan } else { r.c }, if d.level { nan } else { r.level }];
            let seq = if catalog::has_pattern(&p.ty) {
                let mut q = p.clone();
                q.steps = r.steps.clone().filter(|st| st.len() == catalog::pat_len(p));
                Self::seq_of(&q)
            } else { None };
            rows.push(RecallRow { slot: *s, to, mute: r.mute, bypass: if catalog::is_fx(&p.ty) { r.bypass } else { None }, seq });
        }
        if let Some(m) = scene.master_puck() {
            if let Some((s, _)) = self.known.get(&m.id) {
                let d = scene.auto.driven(m.id);
                let nan = f32::NAN;
                rows.push(RecallRow { slot: *s, to: [if d.a { nan } else { slot.master[0] }, nan /* b = overall volume: applies to all scenes */, if d.c { nan } else { slot.master[2] }, nan], mute: m.mute, bypass: None, seq: None });
            }
        }
        RecallPlan { rows }
    }
}
