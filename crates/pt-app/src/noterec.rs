//! Note recording (port from js/midi.js): played notes land in the pattern of the target puck.
//! While the clock runs, on the sounding step (loop recording, optionally with an empty start), otherwise as step input
//! (→ rest and move on, ← back, Esc ends). A recording is a single history step.
use crate::play;
use pt_core::{catalog, PuckId, Scene};
use std::collections::HashSet;

/// velocity from which a recorded note counts as an accent
pub const ACCENT_VEL: f32 = 100.0 / 127.0;

#[derive(Debug, Clone, Default)]
pub struct NoteRec {
    /// target of the step input (shown on the puck)
    pub puck: Option<PuckId>,
    /// next step of the step input
    pub pos: usize,
    pub count: u32,
    cleared: HashSet<PuckId>,
}

impl NoteRec {
    pub fn start(puck: Option<PuckId>) -> NoteRec { NoteRec { puck, ..Default::default() } }
    /// step on which a note falls now
    pub fn step_for(&self, len: usize, engine_step: i64, playing: bool) -> usize {
        let n = len.max(1);
        if playing { engine_step.rem_euclid(n as i64) as usize } else { self.pos % n }
    }
    /// step input: only while the clock is stopped (→ rest and move on, ← back)
    pub fn advance(&mut self, scene: &mut Scene, forward: bool) -> bool {
        let Some(id) = self.puck else { return false };
        let Some(p) = scene.puck(id) else { return false };
        let n = catalog::pat_len(p);
        if forward {
            let i = self.pos % n;
            scene.toggle_step(id, i, Some(false));
            self.pos = (i + 1) % n;
        } else { self.pos = (self.pos + n - 1) % n; }
        true
    }
    pub fn clear_first(&mut self, scene: &mut Scene, id: PuckId, clear: bool) {
        if clear && self.cleared.insert(id) { scene.clear_steps(id); }
    }
    /// record a melodic note; returns the step written
    pub fn note(&mut self, scene: &mut Scene, id: PuckId, midi: u8, vel: f32, engine_step: i64, playing: bool, clear: bool) -> Option<usize> {
        let (key, sc) = (scene.key, scene.scale.clone());
        let p = scene.puck(id)?;
        let n = catalog::pat_len(p);
        let d = play::degree_for(p, midi as i32, key, &sc)?;
        let i = self.step_for(n, engine_step, playing);
        self.puck = Some(id);
        self.clear_first(scene, id, clear);
        if !scene.set_note(id, i, d as f32, true) { return None; }
        if catalog::step_fx(&scene.puck(id)?.ty).is_some_and(|f| f.acc) {
            scene.set_step_flag(id, pt_core::edit::StepFlag::Acc, i, Some(vel >= ACCENT_VEL));
        }
        if !playing { self.pos = (i + 1) % n; }
        self.count += 1;
        Some(i)
    }
    /// drum hit: switches on the step of the drum puck
    pub fn drum(&mut self, scene: &mut Scene, id: PuckId, engine_step: i64, playing: bool, clear: bool) -> Option<usize> {
        let n = catalog::pat_len(scene.puck(id)?);
        let i = self.step_for(n, engine_step, playing);
        self.puck.get_or_insert(id);
        self.clear_first(scene, id, clear);
        scene.toggle_step(id, i, Some(true));
        if !playing { self.pos = (i + 1) % n; }
        self.count += 1;
        Some(i)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn scene_with(ty: &str) -> (Scene, PuckId) {
        let mut s = Scene::default();
        let id = s.spawn_puck(ty, 0.0, 0.0).expect("puck");
        (s, id)
    }
    #[test]
    fn step_entry_advances_and_wraps() {
        let (mut s, id) = scene_with("bass");
        let mut r = NoteRec::start(Some(id));
        for k in 0..3 { let i = r.note(&mut s, id, 40 + k, 0.5, 0, false, false).unwrap(); assert_eq!(i, k as usize); }
        assert_eq!(r.pos, 3);
        assert_eq!(r.count, 3);
        assert!(r.advance(&mut s, true));
        assert_eq!(r.pos, 4);
        assert!(r.advance(&mut s, false));
        assert_eq!(r.pos, 3);
    }
    #[test]
    fn live_recording_uses_engine_step() {
        let (mut s, id) = scene_with("bass");
        let mut r = NoteRec::start(Some(id));
        assert_eq!(r.note(&mut s, id, 36, 0.9, 21, true, false), Some(5));
        assert!(s.puck(id).unwrap().steps.as_ref().unwrap()[5]);
        assert_eq!(r.pos, 0, "bei laufendem Takt bleibt die Schritt-Eingabe stehen");
    }
    #[test]
    fn accent_follows_velocity() {
        let (mut s, id) = scene_with("bass");
        let mut r = NoteRec::start(Some(id));
        r.note(&mut s, id, 36, 1.0, 0, true, false);
        r.note(&mut s, id, 36, 0.3, 1, true, false);
        let acc = s.puck(id).unwrap().acc.clone().unwrap();
        assert!(acc[0] && !acc[1]);
    }
    #[test]
    fn drums_switch_steps_on_and_clear_once() {
        let (mut s, id) = scene_with("kick");
        let mut r = NoteRec::start(None);
        r.drum(&mut s, id, 3, true, true);
        r.drum(&mut s, id, 7, true, true);
        let st = catalog::active_pattern(s.puck(id).unwrap()).unwrap();
        assert!(st[3] && st[7]);
        assert_eq!(st.iter().filter(|x| **x).count(), 2, "nur beim ersten Anschlag wird geleert");
    }
}
