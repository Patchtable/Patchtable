//! The open document: scene, file path, change state and history (undo/redo).
//! The history is a timeline of whole table states (without sample data), up to 100 steps. One gesture (dragging, a run of mouse-wheel ticks)
//! is one step. Once `pt_core::history` is ready, this module can build on it; the UI only knows `Doc`.
use pt_core::{PuckId, Scene};
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

pub const HISTORY_LIMIT: usize = 100;
const COALESCE: Duration = Duration::from_millis(700);

#[derive(Clone)]
pub struct Entry {
    pub label: String,
    pub scene: Scene,
    pub at: SystemTime,
}

pub struct History {
    /// states[0] = initial state, cursor = current state
    states: Vec<Entry>,
    cursor: usize,
    last_key: Option<(String, Instant)>,
}

fn stripped(s: &Scene) -> Scene {
    let mut c = s.clone();
    c.samples.clear();
    c
}

impl History {
    pub fn new(scene: &Scene) -> Self {
        History { states: vec![Entry { label: crate::i18n::tr("Start").into_owned(), scene: stripped(scene), at: SystemTime::now() }], cursor: 0, last_key: None }
    }
    pub fn reset(&mut self, scene: &Scene) { *self = History::new(scene); }
    pub fn can_undo(&self) -> bool { self.cursor > 0 }
    pub fn can_redo(&self) -> bool { self.cursor + 1 < self.states.len() }
    pub fn len(&self) -> usize { self.states.len() }
    pub fn cursor(&self) -> usize { self.cursor }
    pub fn entries(&self) -> &[Entry] { &self.states }

    /// Record a new state. `key` merges quick sequences of the same kind (mouse wheel, arrow keys) into one step.
    /// Returns false if nothing changed.
    pub fn commit(&mut self, label: &str, key: Option<&str>, scene: &Scene) -> bool {
        let snap = stripped(scene);
        if snap == self.states[self.cursor].scene { return false; }
        let now = Instant::now();
        let merge = match (&self.last_key, key) {
            (Some((k, t)), Some(nk)) => k == nk && now.duration_since(*t) < COALESCE && self.cursor == self.states.len() - 1 && self.cursor > 0,
            _ => false,
        };
        if merge {
            let e = &mut self.states[self.cursor];
            e.scene = snap;
            e.at = SystemTime::now();
        } else {
            self.states.truncate(self.cursor + 1);
            self.states.push(Entry { label: label.to_string(), scene: snap, at: SystemTime::now() });
            self.cursor += 1;
            if self.states.len() > HISTORY_LIMIT + 1 {
                self.states.remove(0);
                self.cursor -= 1;
            }
        }
        self.last_key = key.map(|k| (k.to_string(), now));
        true
    }
    /// Restore state `i` (jump in the list). Returns the scene without samples.
    pub fn jump(&mut self, i: usize) -> Option<Scene> {
        if i >= self.states.len() { return None; }
        self.cursor = i;
        self.last_key = None;
        Some(self.states[i].scene.clone())
    }
    pub fn undo(&mut self) -> Option<Scene> { if self.can_undo() { self.jump(self.cursor - 1) } else { None } }
    pub fn redo(&mut self) -> Option<Scene> { if self.can_redo() { self.jump(self.cursor + 1) } else { None } }
    pub fn break_coalescing(&mut self) { self.last_key = None; }
}

/// What the engine needs after a change
#[derive(Default, Debug, Clone)]
pub struct EngineSync {
    /// pass the whole scene again
    pub full: bool,
    /// only these controls (puck, key, value)
    pub params: Vec<(PuckId, &'static str, f32)>,
}

pub struct Doc {
    pub scene: Scene,
    pub path: Option<PathBuf>,
    pub dirty: bool,
    pub history: History,
    pub sync: EngineSync,
    /// counts every change (autosave, lesson check, drawing cache)
    pub rev: u64,
    pub saved_rev: u64,
}

impl Doc {
    pub fn new(scene: Scene) -> Self {
        let history = History::new(&scene);
        Doc { scene, path: None, dirty: false, history, sync: EngineSync { full: true, params: vec![] }, rev: 0, saved_rev: 0 }
    }
    /// Load another document: history starts anew
    pub fn replace(&mut self, scene: Scene, path: Option<PathBuf>) {
        self.history.reset(&scene);
        self.scene = scene;
        self.path = path;
        self.dirty = false;
        self.rev += 1;
        self.saved_rev = self.rev;
        self.sync.full = true;
    }
    pub fn title(&self) -> String {
        let name = self.path.as_ref().and_then(|p| p.file_stem()).map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| self.scene.name.clone());
        format!("{}{}", name, if self.dirty { " •" } else { "" })
    }
    /// Change made: history step, re-sync the engine
    pub fn commit(&mut self, label: &str) { self.commit_key(label, None); }
    pub fn commit_key(&mut self, label: &str, key: Option<&str>) {
        if self.history.commit(label, key, &self.scene) {
            self.dirty = true;
            self.rev += 1;
            self.sync.full = true;
        }
    }
    /// Change the engine already knows about (scene fetch, song): history step, but no full re-sync.
    /// Samples and camera remain those of the document.
    pub fn commit_external(&mut self, label: &str, mut s: Scene) {
        s.samples = std::mem::take(&mut self.scene.samples);
        s.cam = self.scene.cam.clone();
        self.scene = s;
        if self.history.commit(label, None, &self.scene) { self.dirty = true; self.rev += 1; }
    }
    /// Live change during a gesture (no history step yet): only controls to the engine
    pub fn live_param(&mut self, id: PuckId, key: &'static str, v: f32) {
        self.dirty = true;
        self.rev += 1;
        if !self.sync.full { self.sync.params.retain(|(i, k, _)| !(*i == id && *k == key)); self.sync.params.push((id, key, v)); }
    }
    pub fn live_structure(&mut self) { self.dirty = true; self.rev += 1; self.sync.full = true; }
    pub fn undo(&mut self) -> bool { self.apply(|h| h.undo()) }
    pub fn redo(&mut self) -> bool { self.apply(|h| h.redo()) }
    pub fn jump(&mut self, i: usize) -> bool { self.apply(|h| h.jump(i)) }
    fn apply(&mut self, f: impl FnOnce(&mut History) -> Option<Scene>) -> bool {
        match f(&mut self.history) {
            Some(mut s) => {
                s.samples = std::mem::take(&mut self.scene.samples);
                s.cam = self.scene.cam.clone();
                self.scene = s;
                self.dirty = true;
                self.rev += 1;
                self.sync.full = true;
                true
            }
            None => false,
        }
    }
    pub fn mark_saved(&mut self, path: Option<PathBuf>) {
        if path.is_some() { self.path = path; }
        self.dirty = false;
        self.saved_rev = self.rev;
    }
    pub fn take_sync(&mut self) -> EngineSync { std::mem::take(&mut self.sync) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene_ext::{add_puck, set_param};
    #[test] fn undo_redo() {
        let mut d = Doc::new(Scene::default());
        let id = add_puck(&mut d.scene, "kick", 100.0, 0.0).unwrap();
        d.commit("Kick gesetzt");
        set_param(&mut d.scene, id, "a", 0.9);
        d.commit("Regler");
        assert!(d.history.can_undo());
        assert!(d.undo());
        assert_eq!(d.scene.puck(id).unwrap().a, pt_core::catalog::info("kick").unwrap().def_a.unwrap());
        assert!(d.undo());
        assert!(d.scene.puck(id).is_none());
        assert!(!d.undo());
        assert!(d.redo() && d.redo());
        assert_eq!(d.scene.puck(id).unwrap().a, 0.9);
        assert!(!d.redo());
    }
    #[test] fn external_commit_keeps_view_and_skips_full_sync() {
        let mut d = Doc::new(Scene::default());
        let id = add_puck(&mut d.scene, "kick", 100.0, 0.0).unwrap();
        d.commit("Kick");
        let _ = d.take_sync();
        let mut other = d.scene.clone();
        set_param(&mut other, id, "a", 0.77);
        other.cam.z = 9.0;
        let zoom = d.scene.cam.z;
        let rev = d.rev;
        d.commit_external("Szene abgerufen", other);
        assert_eq!(d.scene.puck(id).unwrap().a, 0.77);
        assert_eq!(d.scene.cam.z, zoom, "die Kamera bleibt die des Dokuments");
        assert!(d.rev > rev && d.dirty);
        assert!(!d.take_sync().full, "die Engine kennt den Stand schon");
        assert!(d.undo());
    }
    #[test] fn new_edit_drops_redo() {
        let mut d = Doc::new(Scene::default());
        add_puck(&mut d.scene, "kick", 100.0, 0.0); d.commit("a");
        add_puck(&mut d.scene, "snare", 200.0, 0.0); d.commit("b");
        d.undo();
        add_puck(&mut d.scene, "hat", 300.0, 0.0); d.commit("c");
        assert!(!d.history.can_redo());
        assert_eq!(d.history.len(), 3);
    }
    #[test] fn coalescing_wheel() {
        let mut d = Doc::new(Scene::default());
        let id = add_puck(&mut d.scene, "kick", 100.0, 0.0).unwrap(); d.commit("neu");
        for i in 0..5 { set_param(&mut d.scene, id, "a", 0.1 * i as f32 + 0.05); d.commit_key("Regler", Some("wheel")); }
        assert_eq!(d.history.len(), 3, "Start, neu, eine Rad-Folge");
        d.undo();
        assert_eq!(d.scene.puck(id).unwrap().a, pt_core::catalog::info("kick").unwrap().def_a.unwrap());
    }
    #[test] fn no_change_no_step() {
        let mut d = Doc::new(Scene::default());
        d.commit("nichts");
        assert_eq!(d.history.len(), 1);
        assert!(!d.dirty);
    }
    #[test] fn limit() {
        let mut d = Doc::new(Scene::default());
        let id = add_puck(&mut d.scene, "kick", 0.0, 0.0).unwrap();
        for i in 0..150 { d.scene.puck_mut(id).unwrap().x = i as f32; d.commit("x"); }
        assert_eq!(d.history.len(), HISTORY_LIMIT + 1);
        assert_eq!(d.history.cursor(), HISTORY_LIMIT);
    }
    #[test] fn samples_survive_undo() {
        let mut d = Doc::new(Scene::default());
        d.scene.samples.insert("a".into(), pt_core::SampleData { name: "a".into(), sample_rate: 44100, channels: 1, data: vec![0.0; 10] });
        add_puck(&mut d.scene, "kick", 0.0, 0.0); d.commit("neu");
        d.undo();
        assert!(d.scene.samples.contains_key("a"));
    }
    #[test] fn jump_list() {
        let mut d = Doc::new(Scene::default());
        for i in 0..4 { add_puck(&mut d.scene, "kick", i as f32 * 100.0, 0.0); d.commit("k"); }
        assert!(d.jump(1));
        assert_eq!(d.scene.pucks.len(), 2);
        assert!(d.history.can_redo());
    }
}
