//! Scene slots (eight slots) and song (port of js/scenes.js).
//! A scene stores per puck the controls a/b/c, level, mute/bypass and the pattern (on/off per step) as well as the tempo,
//! volume and swing of the master – never positions, types or cables. Pucks are referred to by their ID.
//! Crossfade: `Curve::eval` returns the fraction of the way; `SceneBank::blend` writes an intermediate state into the table.
use crate::automation::AutoLanes;
use crate::catalog;
use crate::model::{PuckId, Scene};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const SLOTS: usize = 8;
pub const NAME_MAX: usize = 24;
pub const SONG_MAX: usize = 64;
pub const MAX_ROWS: usize = 200;
/// Possible lengths of a song step in bars
pub const SONG_BARS: [u32; 6] = [1, 2, 4, 8, 16, 32];
/// Crossfade times in bars (0 = immediate)
pub const FADES: [u32; 5] = [0, 1, 2, 4, 8];

/// Shape of a crossfade
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Curve { Linear, #[default] Smooth, Fast, Slow, Jump }

impl Curve {
    /// `k` = elapsed fraction of the duration (0…1) → fraction of the way to the target (0…1).
    /// Smooth = S-curve, Fast = almost at the target early, Slow = late, Jump = switches only after the full duration.
    pub fn eval(self, k: f32) -> f32 {
        let k = k.clamp(0.0, 1.0);
        match self {
            Curve::Linear => k,
            Curve::Fast => (1.0 - (-5.0 * k).exp()) / (1.0 - (-5.0f32).exp()),
            Curve::Slow => ((5.0 * k).exp() - 1.0) / (5.0f32.exp() - 1.0),
            Curve::Jump => if k >= 1.0 { 1.0 } else { 0.0 },
            Curve::Smooth => k * k * (3.0 - 2.0 * k),
        }
    }
    pub fn from_name(s: &str) -> Option<Curve> {
        Some(match s { "linear" => Curve::Linear, "smooth" => Curve::Smooth, "fast" => Curve::Fast, "slow" => Curve::Slow, "jump" => Curve::Jump, _ => return None })
    }
}

/// Control state of a puck in a scene
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SceneRow {
    pub puck: PuckId,
    pub a: f32,
    pub b: f32,
    pub c: f32,
    pub level: f32,
    pub mute: bool,
    /// Pattern (only if the puck had its own steps), otherwise auto pattern
    #[serde(default)]
    pub steps: Option<Vec<bool>>,
    /// Bypass (effects only)
    #[serde(default)]
    pub bypass: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SceneSlot {
    pub name: String,
    /// Master: tempo, volume, swing
    pub master: [f32; 3],
    pub rows: Vec<SceneRow>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SongStep {
    /// Scene slot 0–7
    pub slot: u8,
    /// Length in bars (1, 2, 4, 8, 16, 32)
    pub bars: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Song {
    #[serde(default)]
    pub steps: Vec<SongStep>,
    #[serde(default = "yes")]
    pub looped: bool,
}
fn yes() -> bool { true }
impl Default for Song { fn default() -> Self { Song { steps: vec![], looped: true } } }

impl Song {
    pub fn total_bars(&self) -> u32 { self.steps.iter().map(|s| s.bars).sum() }
    /// Song step for bar `bar` (from 0): `(index, scene slot, bar within step)`. `None` if the song is empty
    /// or (without loop) over.
    pub fn at_bar(&self, bar: u32) -> Option<(usize, u8, u32)> {
        let total = self.total_bars();
        if total == 0 { return None; }
        let mut b = if self.looped { bar % total } else if bar >= total { return None } else { bar };
        for (i, s) in self.steps.iter().enumerate() {
            if b < s.bars { return Some((i, s.slot, b)); }
            b -= s.bars;
        }
        None
    }
    /// Validates foreign data: slots 0–7, lengths from `SONG_BARS` (otherwise 4), at most 64 steps
    pub fn clean(steps: &[(i64, i64)], looped: bool) -> Song {
        let steps = steps.iter().take(SONG_MAX)
            .filter(|(s, _)| (0..SLOTS as i64).contains(s))
            .map(|&(s, b)| SongStep { slot: s as u8, bars: if SONG_BARS.contains(&(b as u32)) && b > 0 { b as u32 } else { 4 } })
            .collect();
        Song { steps, looped }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SceneBank {
    /// Always exactly 8 entries (`None` = empty); `normalize()` ensures this
    pub slots: Vec<Option<SceneSlot>>,
    #[serde(default)]
    pub song: Song,
}
impl Default for SceneBank { fn default() -> Self { SceneBank { slots: vec![None; SLOTS], song: Song::default() } } }

fn r4(v: f32) -> f32 { (v * 10000.0).round() / 10000.0 }

impl SceneBank {
    /// Establish length 8, shorten names, limit rows, validate song
    pub fn normalize(&mut self) {
        self.slots.resize(SLOTS, None);
        for s in self.slots.iter_mut().flatten() {
            s.name = s.name.chars().take(NAME_MAX).collect();
            s.rows.truncate(MAX_ROWS);
            for v in s.master.iter_mut() { *v = v.clamp(0.0, 1.0); }
            for r in s.rows.iter_mut() {
                r.a = r.a.clamp(0.0, 1.0); r.b = r.b.clamp(0.0, 1.0); r.c = r.c.clamp(0.0, 1.0); r.level = r.level.clamp(0.0, 1.2);
            }
        }
        self.song.steps.truncate(SONG_MAX);
        self.song.steps.retain(|s| (s.slot as usize) < SLOTS);
        for s in self.song.steps.iter_mut() { if !SONG_BARS.contains(&s.bars) { s.bars = 4; } }
    }
    /// Is there anything to save at all?
    pub fn is_empty(&self) -> bool { self.slots.iter().all(|s| s.is_none()) && self.song.steps.is_empty() }
    pub fn used(&self) -> usize { self.slots.iter().filter(|s| s.is_some()).count() }

    /// Capture the current table as a scene
    pub fn capture(scene: &Scene, name: &str) -> SceneSlot {
        let mut rows = Vec::new();
        for q in scene.pucks.iter().filter(|q| q.ty != "master") {
            rows.push(SceneRow {
                puck: q.id, a: r4(q.a), b: r4(q.b), c: r4(q.c), level: r4(q.level), mute: q.mute,
                steps: q.steps.clone(),
                bypass: if catalog::is_fx(&q.ty) { Some(q.bypass) } else { None },
            });
        }
        SceneSlot { name: name.chars().take(NAME_MAX).collect(), master: [r4(scene.master.a), r4(scene.master.b), r4(scene.master.c)], rows }
    }
    /// Overwrite slot `i` with the current table (name stays if the slot was occupied)
    pub fn store(&mut self, i: usize, scene: &Scene) -> bool {
        if i >= SLOTS { return false; }
        self.slots.resize(SLOTS, None);
        let name = self.slots[i].as_ref().map(|s| s.name.clone()).unwrap_or_default();
        self.slots[i] = Some(Self::capture(scene, &name));
        true
    }
    pub fn clear(&mut self, i: usize) { if i < self.slots.len() { self.slots[i] = None; } }
    pub fn rename(&mut self, i: usize, name: &str) {
        if let Some(Some(s)) = self.slots.get_mut(i) { s.name = name.trim().chars().take(NAME_MAX).collect(); }
    }
    /// Display name: own name or "Scene n"
    pub fn label(&self, i: usize) -> String {
        match self.slots.get(i) { Some(Some(s)) if !s.name.is_empty() => s.name.clone(), _ => format!("Szene {}", i + 1) }
    }

    /// Recall a scene immediately. Controls currently being turned by a movement (`driven`) are left untouched.
    pub fn recall(&self, i: usize, scene: &mut Scene, driven: &AutoLanes) -> bool {
        match self.slots.get(i) {
            Some(Some(sl)) => { Self::blend_slot(sl, scene, scene.clone().pucks.iter().map(|p| (p.id, p.clone())).collect(), 1.0, driven); true }
            _ => false,
        }
    }
    /// Intermediate state of a crossfade: controls glide linearly from the values in `from` to the target (`k` = fraction 0…1, already passed through
    /// `Curve::eval`); mute, bypass and pattern flip at `k >= 0.5`; at `k >= 1` the exact final values are set.
    pub fn blend(&self, i: usize, from: &Scene, scene: &mut Scene, k: f32, driven: &AutoLanes) -> bool {
        match self.slots.get(i) {
            Some(Some(sl)) => { Self::blend_slot(sl, scene, from.pucks.iter().map(|p| (p.id, p.clone())).collect(), k, driven); true }
            _ => false,
        }
    }
    fn blend_slot(sl: &SceneSlot, scene: &mut Scene, from: BTreeMap<PuckId, crate::model::Puck>, k: f32, driven: &AutoLanes) {
        let k = k.clamp(0.0, 1.0);
        let lerp = |a: f32, b: f32| if k >= 1.0 { b } else { a + (b - a) * k };
        let flip = k >= 0.5;
        for row in &sl.rows {
            let Some(f) = from.get(&row.puck) else { continue };
            let d = driven.driven(row.puck);
            let Some(p) = scene.puck_mut(row.puck) else { continue };
            if !d.a { p.a = lerp(f.a, row.a); }
            if !d.b { p.b = lerp(f.b, row.b); }
            if !d.c { p.c = lerp(f.c, row.c); }
            if !d.level { p.level = lerp(f.level, row.level); }
            if flip {
                p.mute = row.mute;
                if let (Some(by), true) = (row.bypass, catalog::is_fx(&p.ty)) { p.bypass = by; }
                if catalog::has_pattern(&p.ty) {
                    let want = row.steps.as_ref().filter(|s| s.len() == catalog::pat_len(p)).cloned();
                    if want.is_some() || p.steps.is_some() { p.steps = want; }
                }
            }
        }
        // Master
        let md = scene.master_id().map(|id| driven.driven(id)).unwrap_or_default();
        let m0 = from.values().find(|p| p.ty == "master").map(|p| [p.a, p.b, p.c]).unwrap_or([scene.master.a, scene.master.b, scene.master.c]);
        if !md.a { scene.master.a = lerp(m0[0], sl.master[0]); }
        // b (overall volume) belongs to the program, not the scene
        if !md.c { scene.master.c = lerp(m0[2], sl.master[2]); }
        scene.sync_master();
    }
    /// Clean up rows and song references: pucks that no longer exist are dropped
    pub fn prune(&mut self, scene: &Scene) {
        for s in self.slots.iter_mut().flatten() { s.rows.retain(|r| scene.puck(r.puck).is_some_and(|p| p.ty != "master")); }
    }
    /// Rewrite puck IDs (after package insertion or ID reassignment)
    pub fn remap(&mut self, map: &BTreeMap<PuckId, PuckId>) {
        for s in self.slots.iter_mut().flatten() {
            s.rows.retain_mut(|r| match map.get(&r.puck) { Some(&n) => { r.puck = n; true } None => false });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tisch() -> (Scene, PuckId, PuckId, PuckId) {
        let mut s = Scene::default();
        let k = s.add_puck("kick", 0.0, 100.0);
        let r = s.add_puck("reverb", 100.0, 0.0);
        let h = s.add_puck("hat", -100.0, 0.0);
        (s, k, r, h)
    }
    #[test]
    fn kurven() {
        for c in [Curve::Linear, Curve::Smooth, Curve::Fast, Curve::Slow, Curve::Jump] {
            assert!(c.eval(0.0).abs() < 1e-6, "{c:?}");
            assert!((c.eval(1.0) - 1.0).abs() < 1e-6, "{c:?}");
            assert_eq!(c.eval(-1.0), c.eval(0.0));
        }
        assert_eq!(Curve::Linear.eval(0.25), 0.25);
        assert!((Curve::Smooth.eval(0.5) - 0.5).abs() < 1e-6);
        assert!(Curve::Fast.eval(0.3) > 0.3 && Curve::Slow.eval(0.3) < 0.3);
        assert_eq!(Curve::Jump.eval(0.99), 0.0);
        assert_eq!(Curve::from_name("slow"), Some(Curve::Slow));
        assert_eq!(Curve::from_name("x"), None);
    }
    #[test]
    fn speichern_und_abrufen() {
        let (mut s, k, r, _h) = tisch();
        let mut bank = SceneBank::default();
        assert!(bank.is_empty());
        s.puck_mut(k).unwrap().a = 0.7;
        s.puck_mut(k).unwrap().mute = true;
        s.puck_mut(r).unwrap().bypass = true;
        s.puck_mut(k).unwrap().steps = Some(vec![true; 16]);
        assert!(bank.store(0, &s));
        assert!(!bank.store(8, &s));
        bank.rename(0, "  Drop  ");
        assert_eq!(bank.label(0), "Drop");
        assert_eq!(bank.label(1), "Szene 2");
        // Change the table, then recall
        s.puck_mut(k).unwrap().a = 0.1; s.puck_mut(k).unwrap().mute = false; s.puck_mut(r).unwrap().bypass = false; s.puck_mut(k).unwrap().steps = None;
        assert!(bank.recall(0, &mut s, &AutoLanes::default()));
        assert!((s.puck(k).unwrap().a - 0.7).abs() < 1e-6);
        assert!(s.puck(k).unwrap().mute && s.puck(r).unwrap().bypass);
        assert_eq!(s.puck(k).unwrap().steps, Some(vec![true; 16]));
        assert!(!bank.recall(3, &mut s, &AutoLanes::default()));
        // bypass field only for effects
        assert_eq!(bank.slots[0].as_ref().unwrap().rows.iter().find(|x| x.puck == k).unwrap().bypass, None);
    }
    #[test]
    fn bewegung_hat_vorrang() {
        let (mut s, k, _r, _h) = tisch();
        let mut bank = SceneBank::default();
        s.puck_mut(k).unwrap().a = 0.9;
        bank.store(0, &s);
        s.puck_mut(k).unwrap().a = 0.2;
        let mut lanes = AutoLanes::default();
        lanes.add(crate::automation::AutoLane::clean(k, crate::automation::Param::A, 1, true, &[(0.0, 0.0, None), (8.0, 1.0, None)]).unwrap());
        bank.recall(0, &mut s, &lanes);
        assert!((s.puck(k).unwrap().a - 0.2).abs() < 1e-6, "a wird von der Bewegung gedreht, nicht von der Szene");
    }
    #[test]
    fn ueberblenden() {
        let (mut s, k, _r, _h) = tisch();
        let mut bank = SceneBank::default();
        s.puck_mut(k).unwrap().a = 1.0; s.puck_mut(k).unwrap().mute = true; s.master.a = 1.0;
        bank.store(2, &s);
        s.puck_mut(k).unwrap().a = 0.0; s.puck_mut(k).unwrap().mute = false; s.master.a = 0.0;
        s.sync_master();
        let from = s.clone();
        let d = AutoLanes::default();
        bank.blend(2, &from, &mut s, 0.25, &d);
        assert!((s.puck(k).unwrap().a - 0.25).abs() < 1e-6);
        assert!(!s.puck(k).unwrap().mute);
        assert!((s.master.a - 0.25).abs() < 1e-6);
        bank.blend(2, &from, &mut s, 0.5, &d);
        assert!(s.puck(k).unwrap().mute);
        bank.blend(2, &from, &mut s, 1.0, &d);
        assert_eq!(s.puck(k).unwrap().a, 1.0);
        assert_eq!(s.master_puck().unwrap().a, 1.0);
    }
    #[test]
    fn song_positionen() {
        let song = Song { steps: vec![SongStep { slot: 0, bars: 4 }, SongStep { slot: 1, bars: 8 }], looped: true };
        assert_eq!(song.total_bars(), 12);
        assert_eq!(song.at_bar(0), Some((0, 0, 0)));
        assert_eq!(song.at_bar(3), Some((0, 0, 3)));
        assert_eq!(song.at_bar(4), Some((1, 1, 0)));
        assert_eq!(song.at_bar(12), Some((0, 0, 0)));
        let once = Song { looped: false, ..song.clone() };
        assert_eq!(once.at_bar(12), None);
        assert_eq!(Song::default().at_bar(0), None);
        let c = Song::clean(&[(0, 4), (9, 4), (2, 3), (-1, 1), (1, 32)], false);
        assert_eq!(c.steps, vec![SongStep { slot: 0, bars: 4 }, SongStep { slot: 2, bars: 4 }, SongStep { slot: 1, bars: 32 }]);
        assert!(!c.looped);
    }
    #[test]
    fn normalisieren_und_aufraeumen() {
        let (mut s, k, _r, _h) = tisch();
        let mut bank = SceneBank { slots: vec![], song: Song { steps: vec![SongStep { slot: 9, bars: 4 }, SongStep { slot: 1, bars: 3 }], looped: true } };
        bank.normalize();
        assert_eq!(bank.slots.len(), 8);
        assert_eq!(bank.song.steps, vec![SongStep { slot: 1, bars: 4 }]);
        bank.store(0, &s);
        s.pucks.retain(|p| p.id != k);
        bank.prune(&s);
        assert!(bank.slots[0].as_ref().unwrap().rows.iter().all(|r| r.puck != k));
        let mut m = BTreeMap::new();
        for r in bank.slots[0].as_ref().unwrap().rows.clone() { m.insert(r.puck, r.puck + 100); }
        bank.remap(&m);
        assert!(bank.slots[0].as_ref().unwrap().rows.iter().all(|r| r.puck > 100));
        let j = serde_json::to_string(&bank).unwrap();
        let b: SceneBank = serde_json::from_str(&j).unwrap();
        assert_eq!(b, bank);
    }
}
