//! Data model of the table. Corresponds to scene format v4 of the HTML version (see PLAN.md there, "Scene format"),
//! but typed. All controls a/b/c/level lie in 0..1 (level up to 1.2).
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub type PuckId = u32;

/// Type identifier as in the catalog: "kick", "snare", "bass", … (see catalog.rs). The master has type "master".
pub type PuckType = String;

/// Cable target of a puck
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(tag = "t", content = "id")]
pub enum Target {
    /// automatic (neighborhood decides; computed in auto mode)
    #[default]
    Auto,
    Master,
    /// explicitly no target (LFO without target)
    None,
    Puck(PuckId),
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Env { pub a: f32, pub d: f32, pub s: f32, pub r: f32 }

/// A puck on the table
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Puck {
    pub id: PuckId,
    pub ty: PuckType,
    pub x: f32,
    pub y: f32,
    pub a: f32,
    pub b: f32,
    #[serde(default = "half")]
    pub c: f32,
    #[serde(default = "def_level")]
    pub level: f32,
    #[serde(default)]
    pub mute: bool,
    #[serde(default)]
    pub bypass: bool,
    /// Slave key 2..=9 (type "bus" only)
    #[serde(default)]
    pub slot: Option<u8>,
    /// Pattern length 2..=64 (default 16)
    #[serde(default = "def_len")]
    pub len: u8,
    pub steps: Option<Vec<bool>>,
    /// Note degrees per step (None = default)
    pub notes: Option<Vec<Option<i32>>>,
    pub swing: Option<f32>,
    #[serde(default)]
    pub noprog: bool,
    pub hold: Option<Vec<u8>>,
    pub slide: Option<Vec<bool>>,
    pub acc: Option<Vec<bool>>,
    pub prob: Option<Vec<u8>>,
    pub rat: Option<Vec<u8>>,
    /// Micro-timing per step as a percentage of a step
    pub shf: Option<Vec<i8>>,
    pub env: Option<Env>,
    #[serde(default)]
    pub to: Target,
    /// additional cables (manual mode only)
    #[serde(default)]
    pub also: Vec<Target>,
    /// free extra values (keys like `ex` in the JS format, e.g. "tp", "sc", "dk", mod matrix …)
    #[serde(default)]
    pub ex: BTreeMap<String, serde_json::Value>,
    /// Sample reference for sample/granular/slice pucks: key in `Scene::samples` (own sample)
    /// or `"builtin:<id>"` (built-in engine sound, e.g. `builtin:clap`, `builtin:kit`).
    pub sample: Option<String>,
    /// Granular: (pitch in semitones, spread)
    pub gr: Option<(f32, f32)>,
    /// VST3: plugin state (type "vst" only)
    pub vst: Option<VstState>,
    /// Name of the sample whose data was missing on load (sample pucks only). Until a file is chosen, the puck plays
    /// a built-in sample; see [`crate::missing`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub missing: Option<String>,
}

fn half() -> f32 { 0.5 }
fn def_level() -> f32 { 0.8 }
fn def_len() -> u8 { 16 }

impl Puck {
    pub fn new(id: PuckId, ty: &str, x: f32, y: f32) -> Self {
        let i = crate::catalog::info(ty);
        Puck {
            id, ty: ty.to_string(), x, y,
            a: i.and_then(|i| i.def_a).unwrap_or(0.5),
            b: i.and_then(|i| i.def_b).unwrap_or(0.5),
            c: i.and_then(|i| i.def_c).unwrap_or(0.5),
            level: 0.8, mute: false, bypass: false, slot: None, len: 16,
            steps: None, notes: None, swing: None, noprog: false, hold: None, slide: None, acc: None,
            prob: None, rat: None, shf: None, env: None, to: Target::Auto, also: vec![], ex: BTreeMap::new(),
            sample: crate::catalog::default_sample(ty).map(|s| s.to_string()), gr: None, vst: None, missing: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct VstState {
    /// Path to the .vst3 file or bundle
    pub path: String,
    /// Class ID (hex) of the selected plugin
    pub class_id: String,
    pub name: String,
    /// Plugin state (component state), base64
    pub state_b64: String,
    /// Parameter values (ID → normalized), if there is no state
    pub params: BTreeMap<u32, f64>,
}

impl VstState {
    /// Maximum length of the stored plugin state (base64 text)
    pub const MAX_STATE_B64: usize = 48 << 20;
    /// Maximum number of stored parameter values
    pub const MAX_PARAMS: usize = 4096;
    /// Limit foreign data (files, imported scenes): text lengths, state size, parameter count; values finite and 0…1.
    pub fn sanitize(&mut self) {
        fn cut(s: &mut String, max: usize) { if s.chars().count() > max { *s = s.chars().take(max).collect(); } }
        cut(&mut self.path, 1024);
        cut(&mut self.class_id, 64);
        cut(&mut self.name, 200);
        self.path.retain(|c| c != '\0');
        if self.state_b64.len() > Self::MAX_STATE_B64 { self.state_b64.clear(); }
        if self.params.len() > Self::MAX_PARAMS || self.params.values().any(|v| !v.is_finite() || !(0.0..=1.0).contains(v)) {
            self.params = std::mem::take(&mut self.params).into_iter().take(Self::MAX_PARAMS)
                .filter(|(_, v)| v.is_finite()).map(|(k, v)| (k, v.clamp(0.0, 1.0))).collect();
        }
    }
}

/// Embedded sample (file format only; in memory as a float buffer)
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SampleData {
    pub name: String,
    pub sample_rate: u32,
    pub channels: u8,
    /// nested float samples (−1..1)
    pub data: Vec<f32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Camera { pub x: f32, pub y: f32, pub z: f32 }
impl Default for Camera { fn default() -> Self { Camera { x: 0.0, y: 0.0, z: 1.0 } } }

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct Master { pub a: f32, pub b: f32, pub c: f32 }

/// A table (scene). `Scene` is what is saved, loaded, exported and handed to the audio engine.
///
/// The master is a regular puck of type `"master"` in `pucks` (carries position and mute); the values
/// tempo/volume/swing are authoritative in `master` – `sync_master()` reconciles both.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Scene {
    /// Model format version (from 100 = Rust format; HTML scenes had 4)
    pub version: u32,
    pub name: String,
    #[serde(default)]
    pub notes: Option<String>,
    pub key: i32,           // Root note 0..11
    pub scale: String,      // Scale name as in the JS ("minor", "major", …)
    pub prog: String,       // Chord progression ("custom" possible)
    #[serde(default)]
    pub prog_deg: Option<Vec<u8>>,
    #[serde(default)]
    pub groove: Option<(String, f32)>,
    #[serde(default)]
    pub manual_cables: bool,
    pub master: Master,
    #[serde(default)]
    pub cam: Camera,
    pub pucks: Vec<Puck>,
    /// Scene slots (8) and song, see `scenes.rs`
    #[serde(default)]
    pub scenes: crate::scenes::SceneBank,
    /// Movements (automation tracks), see `automation.rs`
    #[serde(default)]
    pub auto: crate::automation::AutoLanes,
    /// MIDI mapping, see `midimap.rs`
    #[serde(default)]
    pub midi: crate::midimap::MidiMap,
    #[serde(default)]
    pub credit: Option<serde_json::Value>,
    /// Embedded samples (in the `.ptbl` as separate chunks, not in the JSON model)
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub samples: BTreeMap<String, SampleData>,
    #[serde(default = "one")]
    pub next_id: PuckId,
}

fn one() -> PuckId { 1 }

impl Default for Scene {
    fn default() -> Self {
        let mut s = Scene {
            version: 100, name: "Neuer Tisch".into(), notes: None, key: 0, scale: "minPent".into(), prog: "off".into(),
            prog_deg: None, groove: None, manual_cables: false, master: Master { a: 0.4, b: 0.8, c: 0.0 },
            cam: Camera::default(), pucks: vec![], scenes: Default::default(), auto: Default::default(),
            midi: Default::default(), credit: None, samples: BTreeMap::new(), next_id: 1,
        };
        s.add_puck("master", 0.0, 0.0);
        s
    }
}

impl Scene {
    pub fn add_puck(&mut self, ty: &str, x: f32, y: f32) -> PuckId {
        let id = self.next_id; self.next_id += 1;
        self.pucks.push(Puck::new(id, ty, x, y));
        id
    }
    pub fn puck(&self, id: PuckId) -> Option<&Puck> { self.pucks.iter().find(|p| p.id == id) }
    pub fn puck_mut(&mut self, id: PuckId) -> Option<&mut Puck> { self.pucks.iter_mut().find(|p| p.id == id) }

    // ---- additive extensions (pt-core, 21.11.2026) ----
    /// The master puck (type "master"), if present
    pub fn master_puck(&self) -> Option<&Puck> { self.pucks.iter().find(|p| p.ty == "master") }
    pub fn master_puck_mut(&mut self) -> Option<&mut Puck> { self.pucks.iter_mut().find(|p| p.ty == "master") }
    /// ID of the master puck
    pub fn master_id(&self) -> Option<PuckId> { self.master_puck().map(|p| p.id) }
    /// Ensures exactly one master puck exists (creates it at (0,0), removes extras)
    /// and reconciles `Scene::master` (tempo/volume/swing) with its controls a/b/c; `Scene::master` wins.
    pub fn sync_master(&mut self) {
        let mut seen = false;
        self.pucks.retain(|p| { if p.ty == "master" { if seen { return false; } seen = true; } true });
        if !seen { let id = self.add_puck("master", 0.0, 0.0); if let Some(m) = self.puck_mut(id) { m.level = 1.0; } }
        let (a, b, c) = (self.master.a, self.master.b, self.master.c);
        if let Some(m) = self.master_puck_mut() { m.a = a; m.b = b; m.c = c; }
    }
    /// Keep `next_id` at least above the largest assigned ID
    pub fn fix_next_id(&mut self) {
        let max = self.pucks.iter().map(|p| p.id).max().unwrap_or(0);
        if self.next_id <= max { self.next_id = max + 1; }
        if self.next_id == 0 { self.next_id = 1; }
    }
}
