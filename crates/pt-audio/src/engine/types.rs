//! Inner types of the engine: node, plan, scene update. Everything that needs memory is built on the UI side
//! (see `compile.rs`) and only handed to the audio thread (swap instead of allocation).
use super::seq::SeqData;
use crate::api::{Effect, Modulator, NoteEvent, Source};
use pt_core::automation::AutoLane;
use pt_core::automation::Param;
use pt_core::catalog::Kind;
use pt_core::scenes::{Curve, Song};
use pt_core::{Puck, PuckId};
use std::sync::Arc;

/// internal block size in frames (the output is independent of it; blocks are additionally split at step boundaries)
pub const BLOCK: usize = 64;
pub const MAX_SLOTS: usize = 256;
pub const NONE: u16 = u16::MAX;
pub const TO_MASTER: u16 = u16::MAX - 1;
pub const EVENT_CAP: usize = 64;

pub enum Body {
    Source(Box<dyn Source>),
    Fx(Box<dyn Effect>),
    Mod(Box<dyn Modulator>),
    /// GATE: no signal, only step gate (implemented in the engine itself)
    Gate,
    Bus,
    Master,
}

#[derive(Clone, Copy)]
pub struct Ramp { pub from: [f32; 4], pub to: [f32; 4], pub t0: f64, pub dur: f64, pub curve: Curve }

#[derive(Clone)]
pub struct Flip { pub mute: bool, pub bypass: Option<bool>, pub seq: Option<Arc<SeqData>> }

pub struct Node {
    pub id: PuckId,
    pub kind: Kind,
    pub body: Body,
    pub puck: Puck,
    pub seq: Option<Arc<SeqData>>,
    pub meter: usize,
    /// smoothed controls a, b, c, level
    pub cur: [f32; 4],
    pub init: bool,
    pub mute_g: f32,
    pub duck_g: f32,
    pub duck_hold: f32,
    pub gain_prev: f32,
    pub gain_prev_r: f32,
    pub l: Vec<f32>,
    pub r: Vec<f32>,
    pub events: Vec<NoteEvent>,
    pub modacc: [f32; 4],
    pub pitch_off: i32,
    pub base: [f32; 4],
    pub ramp: Option<Ramp>,
    pub flip: Option<Flip>,
    pub hit: bool,
    pub hit_env: f32,
    pub peak: f32,
    pub audible: bool,
    pub solo_ok: bool,
    pub ghost: bool,
    pub was_on: bool,
    pub quiet_frames: usize,
    pub gate_on: bool,
    /// The voice/effect/modulator panicked in the audio thread: muted (source, modulator) or bypassed (effect) until the puck is changed
    pub fault: bool,
    /// precomputed inputs from other nodes (set before computing, so that a node needs only its own state)
    pub pre: Pre,
    /// result of computing: gain left/right for the distribution
    pub out_g: (f32, f32),
    /// compute time of the last blocks in nanoseconds (smoothed) – decides whether multi-core operation pays off
    pub cost_ns: f32,
    /// the node produced nothing in this block (buffer exactly 0): gain and distribution are skipped
    pub sil: bool,
}

/// inputs of a node that come from other nodes (ducking trigger, sidechain envelope)
#[derive(Clone, Copy, Default)]
pub struct Pre {
    pub duck: bool,
    pub duck_hit: bool,
    pub depth: f32,
    pub sc_env: Option<f32>,
}

impl Node {
    pub fn new(id: PuckId, kind: Kind, body: Body, puck: Puck, seq: Option<Arc<SeqData>>, meter: usize) -> Self {
        let cur = [puck.a, puck.b, puck.c, puck.level];
        Node {
            id, kind, body, seq, meter, cur, init: true, mute_g: if puck.mute { 0.0 } else { 1.0 }, duck_g: 1.0, duck_hold: 0.0, gain_prev: f32::NAN, gain_prev_r: 0.0,
            l: vec![0.0; BLOCK], r: vec![0.0; BLOCK], events: Vec::with_capacity(EVENT_CAP), modacc: [0.0; 4], pitch_off: 0, base: cur,
            ramp: None, flip: None, hit: false, hit_env: 0.0, peak: 0.0, audible: true, solo_ok: true, ghost: false, was_on: false,
            quiet_frames: 0, gate_on: false, fault: false, pre: Pre::default(), out_g: (1.0, 1.0), cost_ns: 0.0, sil: false, puck,
        }
    }
}

pub struct ModRoute {
    pub slot: u16,
    /// (target, input 0..3 = a b c level, 4 = pitch)
    pub targets: Vec<(u16, u8)>,
}

pub struct Plan {
    pub order: Vec<u16>,
    pub outs: Vec<Vec<u16>>,
    pub mods: Vec<ModRoute>,
    pub seq_nodes: Vec<u16>,
    pub gate_of: Vec<u16>,
    pub trig_of: Vec<Vec<u16>>,
    pub sc_trig: Vec<Vec<u16>>,
    /// ducking: (trigger, depth) per source
    pub duck: Vec<(u16, f32)>,
    pub master: u16,
    pub members: Vec<u16>,
    /// levels of the graph: nodes of one level do not depend on each other (order as in `order`); level 0 = sources without input
    pub levels: Vec<Vec<u16>>,
}
impl Plan {
    pub fn empty() -> Plan {
        Plan { order: vec![], outs: vec![vec![]; MAX_SLOTS], mods: vec![], seq_nodes: vec![], gate_of: vec![NONE; MAX_SLOTS], trig_of: vec![vec![]; MAX_SLOTS],
            sc_trig: vec![vec![]; MAX_SLOTS], duck: vec![(NONE, 0.0); MAX_SLOTS], master: NONE, members: vec![], levels: vec![] }
    }
}

pub struct LaneRt { pub slot: u16, pub k: Param, pub lane: AutoLane }

#[derive(Clone)]
pub struct RecallRow { pub slot: u16, pub to: [f32; 4], pub mute: bool, pub bypass: Option<bool>, pub seq: Option<Arc<SeqData>> }
#[derive(Clone, Default)]
pub struct RecallPlan { pub rows: Vec<RecallRow> }

pub struct Music {
    pub key: i32,
    pub scale: String,
    /// transposition in degrees per bar of the chord progression (empty = none)
    pub shifts: Vec<i32>,
    pub groove: [i8; 16],
    pub groove_amt: f32,
    pub lanes: Vec<LaneRt>,
    pub song: Song,
    pub recalls: Vec<Option<RecallPlan>>,
}

pub struct PuckUpd { pub slot: u16, pub puck: Puck, pub seq: Option<Arc<SeqData>> }

/// A package of changes for the audio thread. The audio thread picks up the `trash_*`/`old_*` fields during the swap and sends
/// the whole package back, so that all freeing happens on the UI side.
#[derive(Default)]
pub struct SceneUpdate {
    pub adds: Vec<(u16, Box<Node>)>,
    pub removes: Vec<u16>,
    pub puck_updates: Vec<PuckUpd>,
    pub plan: Option<Box<Plan>>,
    pub music: Option<Box<Music>>,
    pub trash_nodes: Vec<Box<Node>>,
    pub old_plan: Option<Box<Plan>>,
    pub old_music: Option<Box<Music>>,
}
