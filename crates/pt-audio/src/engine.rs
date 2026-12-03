//! Synth core (scene → graph, clock/sequencer, mixer, master). Device-independent: `Synth::process` renders blocks
//! both for real-time output and offline (export, tests).
//!
//! Aufbau
//! - `Shared`: shared state (command channel, level atomics, events, UI side of the compiler). No method
//!   blocks (except briefly on the UI lock, which the audio thread never touches).
//! - `Synth`: the audio part. Owns nodes, plan, sequencer and master. `process` fills buffers of any length; internally it computes in
//!   blocks of at most `BLOCK` frames, which are additionally split at step boundaries – the result does not depend
//!   on the buffer size of the device (bit-identical offline).
//! - Scene change: `Compiler` (UI side) compares, builds new nodes only for new/type-changed pucks and sends
//!   a `SceneUpdate`; the audio thread only swaps pointers. Old things go back through a trash channel (no freeing in the audio thread).
pub mod compile;
pub mod graph;
pub mod master;
pub mod seq;
pub(crate) mod types;

pub use compile::{Compiler, Factories};
pub use types::{BLOCK, MAX_SLOTS};

use crate::api::{Ctx, ModKind, NoteEvent, Params};
use crate::device::{Meters, Position};
use crate::dsp::{self, add_scaled, pan_gains, peak_of, rms_of};
use crate::export::Loudness;
use crate::sampler::SampleBank;
use crossbeam_channel::{bounded, Receiver, Sender, TrySendError};
use master::MasterChain;
use parking_lot::Mutex;
use pt_core::automation::AutoValue;
use pt_core::catalog::{self, Kind};
use pt_core::scenes::Curve;
use pt_core::{PuckId, Scene};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::Arc;
use types::*;

pub const SEED: u32 = 0x5EED_1234;
const PENDING_CAP: usize = 4096;
/// control position (default) at which an effect passes its signal on unchanged
const FX_LEVEL_UNITY: f32 = 0.8;
const LIVE_CAP: usize = 256;

/// recording chunk (audio thread → writer thread), fixed size so that nothing is allocated
#[derive(Clone, Copy)]
pub struct RecChunk { pub n: u16, pub data: [f32; BLOCK * 2] }

/// messages of the engine to the UI
#[derive(Debug, Clone)]
pub enum EngineEvent {
    /// a new bar (0-based) starts to sound (scheduled)
    Bar(i64),
    /// scene recalled from the slot (crossfade begins)
    Recalled(u8),
    /// Song step (index) begins
    SongStep(usize),
    /// a song without a loop has finished playing: playback stands still (the UI ends recordings and resets)
    SongEnded,
    /// an error that is no longer audible (device gone, format …)
    Error(String),
    DeviceLost(String),
    /// recording to file finished (path) or failed
    RecordingFinished(Result<PathBuf, String>),
    /// a sound source, effect or modulator crashed in the audio thread (panic, caught): the puck is muted or
    /// bypassed until it is changed; the engine keeps running
    Fault(PuckId),
}

/// runs `f` and catches a panic (`None`). Only for calls into foreign voices/effects in the audio thread:
/// normally this costs nothing, in the error case the engine stays alive.
#[inline]
pub(crate) fn guard<R>(f: impl FnOnce() -> R) -> Option<R> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).ok()
}

pub(crate) enum Cmd {
    Update(Box<SceneUpdate>),
    Playing(bool),
    Rewind,
    Param { slot: u16, k: u8, v: f32 },
    NoteOn { slot: u16, note: f32, vel: f32 },
    NoteOff { slot: u16, note: f32 },
    /// play expression (pitch bend/pressure/slide) to the source; `key` = note of the voice, None = all
    Modulate { slot: u16, key: Option<f32>, kind: ModKind, value: f32 },
    Solo { slot: u16, on: bool },
    ClearSolo,
    Recall { slot: u8, fade_bars: u32, curve: Curve, at_bar: bool },
    Song(bool),
    Limiter(bool),
    Comp(bool),
    Touch { press: f32, slide: f32 },
    Record(Option<Sender<RecChunk>>),
    SilenceAll,
}

#[inline] fn fb(a: &AtomicU32) -> f32 { f32::from_bits(a.load(Relaxed)) }
#[inline] fn fs(a: &AtomicU32, v: f32) { a.store(v.to_bits(), Relaxed) }

struct Ui { compiler: Compiler, mirror: Scene, fade_bars: u32, curve: Curve }

/// shared state between the UI and the audio thread
pub struct Shared {
    pub(crate) tx: Sender<Cmd>,
    garbage_rx: Receiver<Box<SceneUpdate>>,
    ev_rx: Receiver<EngineEvent>,
    pub(crate) ev_tx: Sender<EngineEvent>,
    ui: Mutex<Ui>,
    pub(crate) sr: f32,
    peak_l: AtomicU32, peak_r: AtomicU32, rms_l: AtomicU32, rms_r: AtomicU32, lufs: AtomicU32, cpu: AtomicU32,
    pub(crate) xruns: AtomicU32,
    playing: AtomicBool, bar: AtomicI64, step: AtomicI64, bpm: AtomicU32, frames: AtomicU64,
    levels: Vec<AtomicU32>,
    live: Vec<AtomicU32>,
    pub(crate) recording: Mutex<Option<std::thread::JoinHandle<()>>>,
    pub(crate) rec_result: Arc<Mutex<Option<Result<PathBuf, String>>>>,
    pub(crate) rec_stop: Arc<AtomicBool>,
    dropped: AtomicU32,
    last_slot: AtomicI64,
}

impl Shared {
    fn new(sr: f32, factories: Factories) -> (Arc<Shared>, Receiver<Cmd>, Sender<Box<SceneUpdate>>) {
        let (tx, rx) = bounded(8192);
        let (gtx, grx) = bounded(256);
        let (etx, erx) = bounded(1024);
        let bank = SampleBank::new(sr as u32);
        let sh = Shared {
            tx, garbage_rx: grx, ev_rx: erx, ev_tx: etx,
            ui: Mutex::new(Ui { compiler: Compiler::new(sr, factories, bank), mirror: Scene::default(), fade_bars: 0, curve: Curve::Smooth }),
            sr, peak_l: AtomicU32::new(0), peak_r: AtomicU32::new(0), rms_l: AtomicU32::new(0), rms_r: AtomicU32::new(0),
            lufs: AtomicU32::new((-120.0f32).to_bits()), cpu: AtomicU32::new(0), xruns: AtomicU32::new(0),
            playing: AtomicBool::new(false), bar: AtomicI64::new(0), step: AtomicI64::new(0), bpm: AtomicU32::new(120.0f32.to_bits()), frames: AtomicU64::new(0),
            levels: (0..MAX_SLOTS).map(|_| AtomicU32::new(0)).collect(), live: (0..MAX_SLOTS * 4).map(|_| AtomicU32::new(0)).collect(),
            recording: Mutex::new(None), rec_result: Arc::new(Mutex::new(None)), rec_stop: Arc::new(AtomicBool::new(false)), dropped: AtomicU32::new(0), last_slot: AtomicI64::new(-1),
        };
        (Arc::new(sh), rx, gtx)
    }
    fn purge(&self) { while self.garbage_rx.try_recv().is_ok() {} }
    fn send(&self, c: Cmd) {
        self.purge();
        if let Err(e) = self.tx.send_timeout(c, std::time::Duration::from_millis(100)) {
            let _ = e;
            self.dropped.fetch_add(1, Relaxed);
        }
    }
    /// sample database (for the sample import of the UI)
    pub fn bank(&self) -> Arc<SampleBank> { self.ui.lock().compiler.bank.clone() }
    pub fn sample_rate(&self) -> f32 { self.sr }

    /// take over the whole scene: compares with what is known, builds only what is new, the audio thread swaps pointers
    pub fn set_scene(&self, scene: Scene) {
        let mut ui = self.ui.lock();
        let upd = ui.compiler.compile(&scene);
        ui.mirror = scene;
        drop(ui);
        self.send(Cmd::Update(upd));
    }
    /// copy of the scene as the engine knows it (including `set_param` changes)
    pub fn mirror(&self) -> Scene { self.ui.lock().mirror.clone() }
    pub fn set_param(&self, puck: PuckId, key: &str, v: f32) {
        let mut ui = self.ui.lock();
        let hi = if key == "level" { 1.2 } else { 1.0 };
        let v = if v.is_finite() { v.clamp(0.0, hi) } else { return };
        let Some(slot) = ui.compiler.slot_of(puck) else { return };
        let Some(p) = ui.mirror.puck_mut(puck) else { return };
        let k: u8 = match key { "a" => 0, "b" => 1, "c" => 2, "level" => 3, _ => return };
        match k { 0 => p.a = v, 1 => p.b = v, 2 => p.c = v, _ => p.level = v }
        let ty = p.ty.clone();
        let pattern_dep = (catalog::pattern_param(&ty) == Some(key)) || ty == "perc" && key == "c";
        if p.ty == "master" { let (a, b, c) = (p.a, p.b, p.c); ui.mirror.master.a = a; ui.mirror.master.b = b; ui.mirror.master.c = c; }
        if pattern_dep {
            let p = ui.mirror.puck(puck).unwrap().clone();
            let upd = ui.compiler.update_one(&p);
            drop(ui);
            if let Some(u) = upd { self.send(Cmd::Update(u)); }
        } else {
            if let Some(p) = ui.mirror.puck(puck).cloned() { ui.compiler.mark_sent(&p); }
            drop(ui);
            self.send(Cmd::Param { slot, k, v });
        }
    }
    pub fn set_playing(&self, on: bool) { self.send(Cmd::Playing(on)); }
    pub fn rewind(&self) { self.send(Cmd::Rewind); }
    pub fn set_tempo_bpm(&self, bpm: f32) {
        let ui = self.ui.lock();
        let id = ui.mirror.master_id();
        drop(ui);
        if let Some(id) = id { self.set_param(id, "a", ((bpm - 70.0) / 110.0).clamp(0.0, 1.0)); }
    }
    pub fn set_master_volume(&self, v: f32) {
        let id = self.ui.lock().mirror.master_id();
        if let Some(id) = id { self.set_param(id, "b", v); }
    }
    pub fn note_on(&self, puck: PuckId, note: u8, vel: f32) {
        let slot = self.ui.lock().compiler.slot_of(puck);
        if let Some(slot) = slot { self.send(Cmd::NoteOn { slot, note: note as f32, vel: vel.clamp(0.0, 1.0) }); }
    }
    pub fn note_off(&self, puck: PuckId, note: u8) {
        let slot = self.ui.lock().compiler.slot_of(puck);
        if let Some(slot) = slot { self.send(Cmd::NoteOff { slot, note: note as f32 }); }
    }
    /// play expression to the source of a puck: `note` = the key (as with `note_on`), `None` = all voices.
    /// `Bend`: semitones (range already applied), `Pressure`/`Slide`: 0..1. Acts until the next value (bend 0 = neutral).
    pub fn modulate(&self, puck: PuckId, note: Option<u8>, kind: ModKind, value: f32) {
        let slot = self.ui.lock().compiler.slot_of(puck);
        if let Some(slot) = slot { self.send(Cmd::Modulate { slot, key: note.map(|n| n as f32), kind, value }); }
    }
    /// pitch bend in semitones (short form of `modulate` with `ModKind::Bend`)
    pub fn bend(&self, puck: PuckId, note: Option<u8>, semitones: f32) { self.modulate(puck, note, ModKind::Bend, semitones) }
    pub fn set_solo(&self, puck: PuckId, on: bool) {
        let slot = self.ui.lock().compiler.slot_of(puck);
        if let Some(slot) = slot { self.send(Cmd::Solo { slot, on }); }
    }
    pub fn clear_solo(&self) { self.send(Cmd::ClearSolo); }
    /// crossfade duration for scene recalls and song (0, 1, 2, 4, 8 bars) and curve
    pub fn set_fade(&self, bars: u32, curve: Curve) { let mut ui = self.ui.lock(); ui.fade_bars = bars; ui.curve = curve; }
    /// recall scene slot 0–7; `at_bar`: only at the start of the next bar
    pub fn recall_scene(&self, slot: u8, at_bar: bool) -> bool {
        let mut ui = self.ui.lock();
        let (fade, curve) = (ui.fade_bars, ui.curve);
        let mut m = ui.mirror.clone();
        let bank = m.scenes.clone();
        let driven = m.auto.clone();
        if !bank.recall(slot as usize, &mut m, &driven) { return false; }
        ui.mirror = m;
        ui.compiler.invalidate();
        drop(ui);
        self.last_slot.store(slot as i64, Relaxed);
        self.send(Cmd::Recall { slot, fade_bars: fade, curve, at_bar });
        true
    }
    /// most recently recalled scene slot (−1 = none yet)
    pub fn last_recalled(&self) -> i64 { self.last_slot.load(Relaxed) }
    pub fn set_song(&self, on: bool) { self.send(Cmd::Song(on)); }
    pub fn set_limiter(&self, on: bool) { self.send(Cmd::Limiter(on)); }
    pub fn set_master_comp(&self, on: bool) { self.send(Cmd::Comp(on)); }
    /// aftertouch/pressure and slide (0..1) of the keyboard for TOUCH modulators
    pub fn set_touch(&self, press: f32, slide: f32) { self.send(Cmd::Touch { press, slide }); }
    pub fn silence_all(&self) { self.send(Cmd::SilenceAll); }
    pub fn meters(&self) -> Meters {
        Meters { peak_l: fb(&self.peak_l), peak_r: fb(&self.peak_r), rms_l: fb(&self.rms_l), rms_r: fb(&self.rms_r), lufs_short: fb(&self.lufs), cpu: fb(&self.cpu), xruns: self.xruns.load(Relaxed) }
    }
    pub fn position(&self) -> Position {
        Position { playing: self.playing.load(Relaxed), bar: self.bar.load(Relaxed), step: self.step.load(Relaxed), bpm: f32::from_bits(self.bpm.load(Relaxed)) }
    }
    /// frames the engine has computed since start
    pub fn frames_rendered(&self) -> u64 { self.frames.load(Relaxed) }
    /// peak level of the puck in the last block (0..)
    pub fn puck_level(&self, puck: PuckId) -> f32 {
        let slot = self.ui.lock().compiler.slot_of(puck);
        slot.map_or(0.0, |s| fb(&self.levels[s as usize]))
    }
    /// effective control value (after modulation and motion): "a" | "b" | "c" | "level"
    pub fn live_value(&self, puck: PuckId, key: &str) -> Option<f32> {
        let slot = self.ui.lock().compiler.slot_of(puck)?;
        let k = match key { "a" => 0, "b" => 1, "c" => 2, "level" => 3, _ => return None };
        Some(fb(&self.live[slot as usize * 4 + k]))
    }
    pub fn poll_events(&self) -> Vec<EngineEvent> { let mut v = Vec::new(); while let Ok(e) = self.ev_rx.try_recv() { v.push(e); } v }
    pub(crate) fn push_event(&self, e: EngineEvent) { let _ = self.ev_tx.try_send(e); }
    /// commands that were discarded because the channel was full
    pub fn dropped_commands(&self) -> u32 { self.dropped.load(Relaxed) }
    pub(crate) fn rec_slot(&self) -> Arc<Mutex<Option<Result<PathBuf, String>>>> { self.rec_result.clone() }
    pub(crate) fn set_record_sender(&self, tx: Option<Sender<RecChunk>>) { self.send(Cmd::Record(tx)); }
}

struct Pending { frame: i64, slot: u16, ev: NoteEvent }

/// the audio part of the engine
pub struct Synth {
    shared: Arc<Shared>,
    rx: Receiver<Cmd>,
    garbage_tx: Sender<Box<SceneUpdate>>,
    sr: f32,
    nodes: Vec<Option<Box<Node>>>,
    plan: Box<Plan>,
    music: Box<Music>,
    ctx: Ctx,
    // Uhr
    playing: bool,
    frame: i64,
    grid: VecDeque<(i64, i64)>,
    next_t: f64,
    plan_gs: i64,
    play_gs: i64,
    pending: VecDeque<Pending>,
    live: Vec<(u16, NoteEvent)>,
    bpm: f32,
    swing: f32,
    pending_recall: Option<(u8, u32, Curve)>,
    song_on: bool,
    /// frame from which a song that is not repeated has ended (set as soon as the first step after the last bar is scheduled)
    song_end: Option<i64>,
    // Mixer
    solo: Vec<bool>,
    any_solo: bool,
    mbuf_l: Vec<f32>,
    mbuf_r: Vec<f32>,
    master: MasterChain,
    master_g: f32,
    loud: Loudness,
    peak_l: f32,
    peak_r: f32,
    touch: [f32; 2],
    ring_l: Vec<f32>,
    ring_r: Vec<f32>,
    ring_n: usize,
    ring_pos: usize,
    rec: Option<Sender<RecChunk>>,
    realtime: bool,
    /// Mehrkernbetrieb (Pool) erlaubt
    par: bool,
    ptr_buf: Vec<usize>,
    seq_buf: Vec<usize>,
    cpu: f32,
    /// Idle detection of the master (see `mix_chunk`)
    idle_frames: usize,
    mix_idle: bool,
    master_parked: bool,
    seed: u32,
    counter: u64,
    primed: bool,
    bank: Arc<SampleBank>,
}

impl Synth {
    /// Offline/test: own channel set, default factories
    pub fn standalone(sr: f32) -> (Synth, Arc<Shared>) { Self::standalone_with(sr, Factories::default()) }
    pub fn standalone_with(sr: f32, f: Factories) -> (Synth, Arc<Shared>) {
        let (sh, rx, gtx) = Shared::new(sr, f);
        (Synth::new(sr, sh.clone(), rx, gtx), sh)
    }
    pub(crate) fn new(sr: f32, shared: Arc<Shared>, rx: Receiver<Cmd>, garbage_tx: Sender<Box<SceneUpdate>>) -> Synth {
        let bank = shared.bank();
        let mut nodes = Vec::with_capacity(MAX_SLOTS);
        for _ in 0..MAX_SLOTS { nodes.push(None); }
        Synth {
            shared, rx, garbage_tx, sr, nodes, plan: Box::new(Plan::empty()),
            music: Box::new(Music { key: 0, scale: "minPent".into(), shifts: vec![], groove: [0; 16], groove_amt: 1.0, lanes: vec![], song: Default::default(), recalls: vec![None; 8].into_iter().map(|_: Option<RecallPlan>| None).collect() }),
            ctx: Ctx { sr, bpm: 120.0, step_secs: 0.125, key: 0, scale: "minPent".into(), prog_shift: 0, bar: 0, step_global: 0, playing: true, rng: SEED },
            playing: false, frame: 0, grid: VecDeque::with_capacity(64), next_t: 0.0, plan_gs: 0, play_gs: 0,
            pending: VecDeque::with_capacity(PENDING_CAP), live: Vec::with_capacity(LIVE_CAP), bpm: 120.0, swing: 0.0, pending_recall: None, song_on: false, song_end: None,
            solo: vec![false; MAX_SLOTS], any_solo: false, mbuf_l: vec![0.0; BLOCK], mbuf_r: vec![0.0; BLOCK], master: MasterChain::new(sr), master_g: 1.0,
            loud: Loudness::new(sr), peak_l: 0.0, peak_r: 0.0, touch: [0.0; 2], ring_l: vec![0.0; BLOCK], ring_r: vec![0.0; BLOCK], ring_n: 0, ring_pos: 0,
            rec: None, realtime: false, par: false, ptr_buf: Vec::with_capacity(MAX_SLOTS), seq_buf: Vec::with_capacity(MAX_SLOTS), cpu: 0.0, idle_frames: 0, mix_idle: false, master_parked: false, seed: SEED, counter: 0, primed: false, bank,
        }
    }
    pub fn shared(&self) -> Arc<Shared> { self.shared.clone() }
    /// real time: measures the CPU load and sets FTZ (call once in the audio thread)
    pub fn set_realtime(&mut self, on: bool) { self.realtime = on; if on { dsp::enable_ftz(); self.par = true; crate::pool::prepare(); } }
    /// multi-core operation (pool, see `pool`) on/off. Real time switches it on; offline render (export) may use it as well.
    /// The result is bit-identical in both cases.
    pub fn set_parallel(&mut self, on: bool) { self.par = on; if on { crate::pool::prepare(); } }
    pub fn sample_rate(&self) -> f32 { self.sr }
    /// at the next restart of the randomness (offline: the same value → the same result)
    pub fn set_seed(&mut self, seed: u32) { self.seed = seed.max(1); }
    pub fn frame(&self) -> i64 { self.frame }
    pub fn latency_frames(&self) -> usize { self.master.latency() }

    // ------------------------------------------------------------------------------- bequeme Offline-Aufrufe
    /// take over the scene and apply it immediately (offline/tests; in real time `Shared::set_scene`)
    pub fn set_scene(&mut self, scene: &Scene) { self.shared.set_scene(scene.clone()); self.drain_cmds(); }
    pub fn set_playing(&mut self, on: bool) { self.shared.set_playing(on); self.drain_cmds(); }
    pub fn rewind(&mut self) { self.shared.rewind(); self.drain_cmds(); }
    /// offline only: source `id` does not render but keeps triggering ducking/sidechain/modulators (stems)
    pub fn set_ghost(&mut self, id: PuckId, on: bool) {
        if let Some(n) = self.nodes.iter_mut().flatten().find(|n| n.id == id) { n.ghost = on; if on { n.mute_g = 0.0; n.audible = false; } }
    }
    /// start frame of the global step `gs`, if already scheduled
    pub fn step_frame(&self, gs: i64) -> Option<i64> { self.grid.iter().find(|g| g.0 == gs).map(|g| g.1) }
    /// stop the sequencer without cutting off voices (tail in the offline render)
    pub fn hold_sequencer(&mut self) { self.playing = false; self.pending.clear(); self.grid.clear(); }
    pub fn ids(&self) -> Vec<PuckId> { self.nodes.iter().flatten().map(|n| n.id).collect() }
    /// measured compute time per node in nanoseconds per block (moving value; measured only with `set_parallel(true)`). For performance measurements.
    pub fn node_costs(&self) -> Vec<(PuckId, String, f32)> { self.nodes.iter().flatten().map(|n| (n.id, n.puck.ty.clone(), n.cost_ns)).collect() }
    pub fn position(&self) -> Position { self.shared.position() }
    pub fn meters(&self) -> Meters { self.shared.meters() }

    // ------------------------------------------------------------------------------- Befehle
    pub(crate) fn drain_cmds(&mut self) {
        while let Ok(c) = self.rx.try_recv() { self.apply_cmd(c); }
    }

    fn apply_cmd(&mut self, c: Cmd) {
        match c {
            Cmd::Update(u) => self.apply_update(u),
            Cmd::Playing(on) => {
                if on && !self.playing {
                    self.playing = true; self.song_end = None; self.grid.clear(); self.pending.clear(); self.next_t = self.frame as f64;
                } else if !on && self.playing {
                    self.playing = false; self.pending.clear(); self.grid.clear();
                    for n in self.nodes.iter_mut().flatten() { if let Body::Source(s) = &mut n.body { let _ = guard(|| s.silence()); } n.events.clear(); }
                }
            }
            Cmd::Rewind => { self.plan_gs = 0; self.play_gs = 0; self.song_end = None; self.grid.clear(); self.pending.clear(); self.next_t = self.frame as f64; }
            Cmd::Param { slot, k, v } => {
                if let Some(n) = self.nodes[slot as usize].as_deref_mut() {
                    match k { 0 => n.puck.a = v, 1 => n.puck.b = v, 2 => n.puck.c = v, _ => n.puck.level = v }
                }
            }
            Cmd::NoteOn { slot, note, vel } => self.push_live(slot, NoteEvent { offset: 0, step: None, note, velocity: vel, accent: vel > 0.95, slide: false, hold_frames: 0, ratchet: (0, 0), off: false }),
            Cmd::NoteOff { slot, note } => self.push_live(slot, NoteEvent { offset: 0, step: None, note, velocity: 0.0, accent: false, slide: false, hold_frames: 0, ratchet: (0, 0), off: true }),
            Cmd::Modulate { slot, key, kind, value } => {
                if let Some(nd) = self.nodes[slot as usize].as_deref_mut() { if let Body::Source(s) = &mut nd.body { if !nd.fault && guard(|| s.modulate(key, kind, value)).is_none() { nd.fault = true; self.shared.push_event(EngineEvent::Fault(nd.id)); } } }
            }
            Cmd::Solo { slot, on } => { self.solo[slot as usize] = on; self.any_solo = self.solo.iter().any(|s| *s); }
            Cmd::ClearSolo => { for s in self.solo.iter_mut() { *s = false; } self.any_solo = false; }
            Cmd::Recall { slot, fade_bars, curve, at_bar } => {
                if at_bar && self.playing { self.pending_recall = Some((slot, fade_bars, curve)); }
                else { let t = self.frame as f64; self.start_recall(slot, fade_bars, curve, t); }
            }
            Cmd::Song(on) => { self.song_on = on; self.song_end = None; }
            Cmd::Limiter(on) => self.master.limiter_on = on,
            Cmd::Comp(on) => self.master.comp_on = on,
            Cmd::Touch { press, slide } => self.touch = [press, slide],
            Cmd::Record(tx) => { self.rec = tx; }
            Cmd::SilenceAll => { for n in self.nodes.iter_mut().flatten() { if let Body::Source(s) = &mut n.body { let _ = guard(|| s.silence()); } n.events.clear(); } self.pending.clear(); }
        }
    }
    fn push_live(&mut self, slot: u16, ev: NoteEvent) { if self.live.len() < LIVE_CAP { self.live.push((slot, ev)); } }

    fn apply_update(&mut self, mut u: Box<SceneUpdate>) {
        for slot in u.removes.iter() {
            if let Some(n) = self.nodes[*slot as usize].take() { u.trash_nodes.push(n); }
        }
        for (slot, node) in u.adds.drain(..) {
            if let Some(old) = self.nodes[slot as usize].replace(node) { u.trash_nodes.push(old); }
        }
        for pu in u.puck_updates.iter_mut() {
            if let Some(n) = self.nodes[pu.slot as usize].as_deref_mut() {
                std::mem::swap(&mut n.puck, &mut pu.puck);
                if pu.seq.is_some() || n.seq.is_some() { std::mem::swap(&mut n.seq, &mut pu.seq); }
                n.ramp = None; n.flip = None; n.fault = false; // a changed puck gets a new chance
            }
        }
        if let Some(p) = u.plan.take() { u.old_plan = Some(std::mem::replace(&mut self.plan, p)); }
        if let Some(mut m) = u.music.take() {
            std::mem::swap(&mut self.ctx.scale, &mut m.scale);
            self.ctx.key = m.key;
            u.old_music = Some(std::mem::replace(&mut self.music, m));
        }
        match self.garbage_tx.try_send(u) {
            Ok(()) => {}
            Err(TrySendError::Full(u)) | Err(TrySendError::Disconnected(u)) => std::mem::forget(u), // better to lose memory than to free in the audio thread
        }
    }

    fn start_recall(&mut self, slot: u8, fade_bars: u32, curve: Curve, t0: f64) {
        let Some(Some(rp)) = self.music.recalls.get(slot as usize) else { return };
        let dur = fade_bars as f64 * 16.0 * self.step_frames();
        for row in rp.rows.iter() {
            let Some(n) = self.nodes[row.slot as usize].as_deref_mut() else { continue };
            let from = n.base;
            let mut to = from;
            for i in 0..4 { if !row.to[i].is_nan() { to[i] = row.to[i]; } }
            n.ramp = Some(Ramp { from, to, t0, dur, curve });
            n.flip = Some(Flip { mute: row.mute, bypass: row.bypass, seq: row.seq.clone() });
        }
        self.shared.push_event(EngineEvent::Recalled(slot));
    }
    fn step_frames(&self) -> f64 { self.sr as f64 * 60.0 / self.bpm.max(1.0) as f64 / 4.0 }

    // ------------------------------------------------------------------------------- Output
    /// fills `l`/`r` (same length, any length) with the output. No allocation.
    pub fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        let t0 = if self.realtime { Some(std::time::Instant::now()) } else { None };
        let len = l.len().min(r.len());
        let mut done = 0;
        while done < len {
            if self.ring_pos >= self.ring_n { self.generate(); }
            let k = (self.ring_n - self.ring_pos).min(len - done);
            l[done..done + k].copy_from_slice(&self.ring_l[self.ring_pos..self.ring_pos + k]);
            r[done..done + k].copy_from_slice(&self.ring_r[self.ring_pos..self.ring_pos + k]);
            self.ring_pos += k; done += k;
        }
        if let Some(t0) = t0 {
            let used = t0.elapsed().as_secs_f32();
            let avail = len as f32 / self.sr;
            if avail > 0.0 {
                let c = (used / avail).min(4.0);
                self.cpu += (c - self.cpu) * 0.2;
                fs(&self.shared.cpu, self.cpu);
            }
        }
    }

    // ------------------------------------------------------------------------------- Basiswerte (Ramp, Bewegung)
    fn compute_bases(&mut self, cs: i64) {
        let csf = cs as f64;
        for n in self.nodes.iter_mut().flatten() {
            let mut b = [n.puck.a, n.puck.b, n.puck.c, n.puck.level];
            if let Some(r) = n.ramp {
                if csf >= r.t0 {
                    let k = if r.dur <= 0.0 { 1.0 } else { ((csf - r.t0) / r.dur).clamp(0.0, 1.0) } as f32;
                    let e = r.curve.eval(k);
                    for i in 0..4 { b[i] = r.from[i] + (r.to[i] - r.from[i]) * e; }
                    let flip_now = if r.curve == Curve::Jump { k >= 1.0 } else { k >= 0.5 };
                    if flip_now {
                        if let Some(f) = n.flip.take() {
                            n.puck.mute = f.mute;
                            if let Some(by) = f.bypass { n.puck.bypass = by; }
                            if let Some(s) = f.seq { n.seq = Some(s); }
                        }
                    }
                    if k >= 1.0 {
                        n.puck.a = r.to[0]; n.puck.b = r.to[1]; n.puck.c = r.to[2]; n.puck.level = r.to[3];
                        b = r.to; n.ramp = None; n.flip = None;
                    }
                } else { b = r.from; }
            }
            n.base = b;
        }
        if self.playing {
            let sf = self.step_frames();
            let frac = self.grid.front().map_or(0.0, |g| ((csf - g.1 as f64) / sf).clamp(0.0, 1.0));
            let pos = self.play_gs as f64 + frac;
            for lane in self.music.lanes.iter() {
                if let Some(AutoValue::One(v)) = lane.lane.value_at(pos) {
                    if let Some(n) = self.nodes[lane.slot as usize].as_deref_mut() {
                        let i = match lane.k { pt_core::automation::Param::A => 0, pt_core::automation::Param::B => 1, pt_core::automation::Param::C => 2, _ => 3 };
                        n.base[i] = v;
                    }
                }
            }
        }
    }

    // ------------------------------------------------------------------------------- Sequencer
    fn plan_ahead(&mut self, cs: i64) {
        let dur = self.step_frames();
        while self.next_t < (cs + BLOCK as i64) as f64 + 1.5 * dur {
            let (gs, t) = (self.plan_gs, self.next_t);
            self.plan_step(gs, t, dur);
            self.grid.push_back((gs, t.round() as i64));
            self.plan_gs += 1;
            self.next_t += dur;
        }
    }

    fn plan_step(&mut self, gs: i64, t: f64, dur: f64) {
        if self.song_end.is_some() { return; }   // nothing is scheduled beyond the end of a song that is not repeated
        let s = gs.rem_euclid(16);
        let bar = gs.div_euclid(16);
        if s == 0 && self.song_on && !self.music.song.looped && bar >= 0 && self.music.song.total_bars() > 0 && bar as u64 >= self.music.song.total_bars() as u64 {
            self.song_end = Some(t.round() as i64);
            return;
        }
        if s == 0 {
            if let Some((slot, fade, curve)) = self.pending_recall.take() { self.start_recall(slot, fade, curve, t); }
            else if self.song_on {
                if let Some((idx, slot, pos)) = self.music.song.at_bar(bar.max(0) as u32) {
                    if pos == 0 {
                        self.start_recall(slot, self.shared_fade().0, self.shared_fade().1, t);
                        self.shared.push_event(EngineEvent::SongStep(idx));
                    }
                }
            }
            self.shared.push_event(EngineEvent::Bar(bar));
        }
        let shift_bar = if self.music.shifts.is_empty() { 0 } else { self.music.shifts[bar.rem_euclid(self.music.shifts.len() as i64) as usize] };
        let sr = self.sr as f64;
        for si in 0..self.plan.seq_nodes.len() {
            let slot = self.plan.seq_nodes[si];
            let gslot = self.plan.gate_of[slot as usize];
            let gate_ok = gslot == NONE || self.gate_ok(gslot, gs);
            let Some(node) = self.nodes[slot as usize].as_deref() else { continue };
            let id = node.id;
            let Some(sd) = node.seq.as_deref() else { continue };
            let i = gs.rem_euclid(sd.len as i64) as usize;
            if !sd.pat[i] { continue; }
            if !gate_ok { continue; }
            if seq::prob_blocks(&node.puck, gs, sd.len) { continue; }
            let off = seq::step_shift(&node.puck, s, gs, self.swing, &self.music.groove, self.music.groove_amt);
            let t0 = t + off * dur;
            let rat = catalog::rat_at(&node.puck, i).max(1) as usize;
            let shift = if node.puck.noprog { 0 } else { shift_bar } + node.pitch_off;
            let note = seq::step_note(sd, &node.puck.ty, i, self.music.key, &self.music.scale, shift);
            let acc = sd.has_acc && catalog::acc_at(&node.puck, i);
            let slide = sd.has_slide && catalog::slide_at(&node.puck, i);
            let hold = if sd.has_hold { let (h, tie) = sd.span[i]; (h as f64 * dur * 0.95 + if tie { 0.03 * sr } else { 0.0 }) as usize } else { 0 };
            for k in 0..rat {
                let tk = t0 + k as f64 * dur / rat as f64;
                let hold_k = if rat > 1 { (dur / rat as f64 * 0.9) as usize } else { hold };
                let ev = NoteEvent { offset: 0, step: Some(i), note, velocity: if acc { 1.0 } else { 0.8 }, accent: acc, slide, hold_frames: hold_k, ratchet: (k as u8, rat as u8), off: false };
                Self::push_pending(&mut self.pending, Pending { frame: tk.round() as i64, slot, ev });
            }
            let _ = id;
        }
    }
    /// Does the gate puck `gslot` (GATE) let this step through?
    fn gate_ok(&mut self, gslot: u16, gs: i64) -> bool {
        let Some(mut g) = self.nodes[gslot as usize].take() else { return true };
        let p = Params { a: g.base[0], b: g.base[1], c: g.base[2], level: g.base[3] };
        let ok = if g.puck.mute { true } else {
            match &mut g.body { Body::Mod(m) => m.allow_step(&g.puck, &p, gs), Body::Gate => seq::gate_allows(g.id, p.a, p.b, p.c, gs), _ => true }
        };
        self.nodes[gslot as usize] = Some(g);
        ok
    }
    fn shared_fade(&self) -> (u32, Curve) { let ui = self.shared.ui.lock(); (ui.fade_bars, ui.curve) }

    fn push_pending(q: &mut VecDeque<Pending>, p: Pending) {
        if q.len() >= PENDING_CAP { return; }
        let idx = q.partition_point(|x| x.frame <= p.frame);
        q.insert(idx, p);
    }
}

#[inline]
fn slew_coef(sr: f32, n: usize, secs: f32) -> f32 { 1.0 - (-(n as f32) / (sr * secs)).exp() }

impl Synth {
    /// compute one internal block (at most `BLOCK` frames) and write it into the ring
    fn generate(&mut self) {
        if !self.primed { self.bank.prime(); self.primed = true; }
        self.drain_cmds();
        let cs = self.frame;
        self.compute_bases(cs);
        // tempo and swing of the master
        if self.plan.master != NONE {
            if let Some(m) = self.nodes[self.plan.master as usize].as_deref() {
                self.bpm = 70.0 + 110.0 * m.base[0].clamp(0.0, 1.0);
                self.swing = m.base[2].clamp(0.0, 1.0);
            }
        }
        let mut n = BLOCK;
        if self.playing {
            self.plan_ahead(cs);
            if let Some(te) = self.song_end {
                if cs >= te {
                    // song finished: stop as with "Pause" and go back to the start; the UI learns about it through the event
                    self.song_end = None; self.playing = false; self.pending.clear(); self.grid.clear();
                    self.plan_gs = 0; self.play_gs = 0; self.next_t = cs as f64;
                    for nd in self.nodes.iter_mut().flatten() { if let Body::Source(s) = &mut nd.body { let _ = guard(|| s.silence()); } nd.events.clear(); }
                    self.shared.push_event(EngineEvent::SongEnded);
                } else { n = n.min((te - cs).max(1) as usize); }
            }
        }
        if self.playing {
            while self.grid.len() >= 2 && self.grid[1].1 <= cs { self.grid.pop_front(); }
            if let Some(g) = self.grid.front() { if g.1 <= cs { self.play_gs = g.0; } }
            if let Some(g) = self.grid.get(1) { n = n.min((g.1 - cs).max(1) as usize); }
        }
        // Kontext
        let bar = self.play_gs.div_euclid(16);
        self.counter += 1;
        let mut h = (cs as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ self.seed as u64;
        h ^= h >> 29; h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9); h ^= h >> 32;
        self.ctx.bpm = self.bpm;
        self.ctx.step_secs = 60.0 / self.bpm / 4.0;
        self.ctx.bar = bar;
        self.ctx.step_global = self.play_gs;
        self.ctx.playing = self.playing;
        self.ctx.rng = (h as u32).max(1);
        self.ctx.prog_shift = if self.music.shifts.is_empty() { 0 } else { self.music.shifts[bar.rem_euclid(self.music.shifts.len() as i64) as usize] };
        self.deliver_events(cs, n);
        self.mix_chunk(n);
        self.frame += n as i64;
        self.ring_n = n;
        self.ring_pos = 0;
        self.publish(n);
    }

    fn deliver_events(&mut self, cs: i64, n: usize) {
        let ce = cs + n as i64;
        // ducking/sidechain envelopes decay
        let dec = (-(n as f32) / (self.sr * 0.03)).exp();
        for nd in self.nodes.iter_mut().flatten() { nd.events.clear(); nd.hit = false; nd.hit_env *= dec; }
        while let Some(p) = self.pending.front() {
            if p.frame >= ce { break; }
            let p = self.pending.pop_front().unwrap();
            if let Some(nd) = self.nodes[p.slot as usize].as_deref_mut() {
                let mut ev = p.ev;
                ev.offset = (p.frame - cs).clamp(0, n as i64 - 1) as usize;
                if nd.events.len() < EVENT_CAP { nd.events.push(ev); }
                if !nd.audible && !nd.ghost { continue; }
                nd.hit = true; nd.hit_env = 1.0;
            }
        }
        for (slot, ev) in self.live.drain(..) {
            if let Some(nd) = self.nodes[slot as usize].as_deref_mut() {
                if nd.events.len() < EVENT_CAP { nd.events.push(ev.clone()); }
                if !ev.off { nd.hit = true; nd.hit_env = 1.0; }
            }
        }
    }

    fn compute_audible(&mut self) {
        let master_muted = self.plan.master != NONE && self.nodes[self.plan.master as usize].as_deref().is_some_and(|m| m.puck.mute);
        for oi in (0..self.plan.order.len()).rev() {
            let slot = self.plan.order[oi] as usize;
            let (mut aud, mut sol) = (false, false);
            for &d in self.plan.outs[slot].iter() {
                if d == TO_MASTER { aud |= !master_muted; }
                else if let Some(dn) = self.nodes[d as usize].as_deref() { aud |= dn.audible; sol |= dn.solo_ok; }
            }
            let solo_self = self.solo[slot];
            if let Some(nd) = self.nodes[slot].as_deref_mut() {
                nd.solo_ok = solo_self || sol;
                let mut a = aud && !nd.puck.mute;
                if nd.kind == Kind::Source && ((self.any_solo && !nd.solo_ok) || nd.ghost) { a = false; }
                nd.audible = a;
            }
        }
    }

    /// modulators, control smoothing, sources/effects in order, master
    fn mix_chunk(&mut self, n: usize) {
        let sr = self.sr;
        self.compute_audible();
        let slew = slew_coef(sr, n, 0.02);
        // Modulation: Akkumulatoren leeren, Modulatoren auswerten
        for nd in self.nodes.iter_mut().flatten() { nd.modacc = [0.0; 4]; nd.pitch_off = 0; }
        for mi in 0..self.plan.mods.len() {
            let ms = self.plan.mods[mi].slot as usize;
            let Some(mut m) = self.nodes[ms].take() else { continue };
            let mut fire = false;
            let mut level = 0.0f32;
            for &s in self.plan.trig_of[ms].iter() {
                if let Some(src) = self.nodes[s as usize].as_deref() { fire |= src.hit; level = level.max(src.peak); }
            }
            let p = Params { a: m.base[0], b: m.base[1], c: m.base[2], level: m.base[3] };
            let mut val = 0.0;
            if !m.puck.mute {
                let ty_touch = m.puck.ty == "touch";
                if let (Body::Mod(md), false) = (&mut m.body, m.fault) {
                    let gate_change = fire != m.gate_on;
                    let ctx = &self.ctx;
                    let puck = &m.puck;
                    let fed = if ty_touch { self.touch[if p.c >= 0.5 { 1 } else { 0 }] } else { level };
                    match guard(|| { if gate_change { md.gate(fire); } md.feed(fed); md.next(ctx, puck, &p, n) }) {
                        Some(v) => { val = v; m.gate_on = fire; }
                        None => { m.fault = true; self.shared.push_event(EngineEvent::Fault(m.id)); }
                    }
                }
            }
            if val != 0.0 && val.is_finite() {
                for &(t, k) in self.plan.mods[mi].targets.iter() {
                    if let Some(tn) = self.nodes[t as usize].as_deref_mut() {
                        if k < 4 { tn.modacc[k as usize] += val; } else { tn.pitch_off += (val * 7.0).round() as i32; }
                    }
                }
            }
            self.nodes[ms] = Some(m);
        }
        // smoothing and effective values
        for nd in self.nodes.iter_mut().flatten() {
            for i in 0..4 {
                let hi = if i == 3 { 1.2 } else { 1.0 };
                let t = (nd.base[i] + nd.modacc[i] * 0.5).clamp(0.0, hi);
                if nd.init { nd.cur[i] = t; } else { nd.cur[i] += (t - nd.cur[i]) * slew; }
                fs(&self.shared.live[nd.meter * 4 + i], nd.cur[i]);
            }
            nd.init = false;
        }
        // Puffer leeren
        for &s in self.plan.order.iter() { if let Some(nd) = self.nodes[s as usize].as_deref_mut() { nd.l[..n].fill(0.0); nd.r[..n].fill(0.0); } }
        self.mbuf_l[..n].fill(0.0); self.mbuf_r[..n].fill(0.0);
        let mute_c = slew_coef(sr, n, 0.004);
        let duck_in = slew_coef(sr, n, 0.003);
        let duck_out = slew_coef(sr, n, 0.07);
        let dt = n as f32 / sr;
        // read inputs from other nodes beforehand (ducking trigger, sidechain envelope): while computing every node needs only
        // its own state – a prerequisite for parallel computing
        for oi in 0..self.plan.order.len() {
            let slot = self.plan.order[oi] as usize;
            let (tr, depth) = self.plan.duck[slot];
            let duck_hit = tr != NONE && self.nodes[tr as usize].as_deref().is_some_and(|t| t.hit);
            let sc = &self.plan.sc_trig[slot];
            let sc_env = if sc.is_empty() { None } else {
                let mut e = 0.0f32;
                for &t in sc.iter() { if let Some(tn) = self.nodes[t as usize].as_deref() { e = e.max(tn.hit_env); } }
                Some(e)
            };
            if let Some(nd) = self.nodes[slot].as_deref_mut() { nd.pre = Pre { duck: tr != NONE, duck_hit, depth, sc_env }; }
        }
        let env = NodeEnv { ctx: &self.ctx, shared: &self.shared, n, sr, dt, mute_c, duck_in, duck_out, measure: self.par };
        let mut ptrs = std::mem::take(&mut self.ptr_buf);
        let mut seq_first = std::mem::take(&mut self.seq_buf);
        for li in 0..self.plan.levels.len() {
            // --- part 1: generate sound or compute effects; independent per node (own state only)
            let level = &self.plan.levels[li];
            ptrs.clear(); seq_first.clear();
            let mut cost = 0.0f32;
            for &s in level.iter() {
                let Some(nd) = self.nodes[s as usize].as_deref_mut() else { continue };
                let par_ok = match &nd.body { Body::Source(src) => src.parallel_ok(), _ => true };
                if par_ok { ptrs.push(nd as *mut Node as usize); cost += nd.cost_ns; } else { seq_first.push(nd as *mut Node as usize); }
            }
            // SAFETY: the pointers point to different nodes (one own Box<Node> per slot); during part 1 nothing
            // else accesses `self.nodes`. Every node is processed by exactly one thread.
            for &p in seq_first.iter() { unsafe { process_node(&mut *(p as *mut Node), &env); } }
            if self.par && ptrs.len() >= 2 && cost > PAR_MIN_NS {
                let (ps, e) = (&ptrs, &env);
                crate::pool::global().run(ps.len(), &|i| unsafe { process_node(&mut *(ps[i] as *mut Node), e) });
            } else {
                for &p in ptrs.iter() { unsafe { process_node(&mut *(p as *mut Node), &env); } }
            }
            // --- part 2: gain, level, distribution (in order, so that the sums always come out the same)
            for &s in level.iter() {
                let slot = s as usize;
                let Some(mut nd) = self.nodes[slot].take() else { continue };
                let (gl, gr) = nd.out_g;
                let (g0l, g0r) = if nd.gain_prev.is_nan() { (gl, gr) } else { (nd.gain_prev, nd.gain_prev_r) };
                let inv = 1.0 / n as f32;
                let mut pk = 0.0f32;
                if !nd.sil {
                    for i in 0..n {
                        let f = (i as f32 + 1.0) * inv;
                        nd.l[i] *= g0l + (gl - g0l) * f;
                        nd.r[i] *= g0r + (gr - g0r) * f;
                        pk = pk.max(nd.l[i].abs()).max(nd.r[i].abs());
                    }
                }
                nd.gain_prev_r = gr;
                nd.gain_prev = gl;
                nd.peak = pk;
                fs(&self.shared.levels[nd.meter], pk.max(fb(&self.shared.levels[nd.meter]) * 0.98));
                for &d in self.plan.outs[slot].iter() {
                    if nd.sil { break; }
                    if d == TO_MASTER { add_scaled(&mut self.mbuf_l[..n], &nd.l[..n], 1.0); add_scaled(&mut self.mbuf_r[..n], &nd.r[..n], 1.0); }
                    else if let Some(dn) = self.nodes[d as usize].as_deref_mut() { add_scaled(&mut dn.l[..n], &nd.l[..n], 1.0); add_scaled(&mut dn.r[..n], &nd.r[..n], 1.0); }
                }
                self.nodes[slot] = Some(nd);
            }
        }
        self.ptr_buf = ptrs;
        self.seq_buf = seq_first;
        // Master
        let mut mvol = 0.8f32;
        let mut mute = false;
        if self.plan.master != NONE {
            if let Some(m) = self.nodes[self.plan.master as usize].as_deref() { mvol = m.cur[1]; mute = m.puck.mute; }
        }
        self.master.vol = mvol * mvol * 1.1;
        let mt = if mute { 0.0 } else { 1.0 };
        let g0 = self.master_g;
        self.master_g += (mt - self.master_g) * mute_c;
        if (self.master_g - mt).abs() < 1e-4 { self.master_g = mt; }
        let g1 = self.master_g;
        for i in 0..n {
            let g = g0 + (g1 - g0) * (i as f32 + 1.0) / n as f32;
            self.mbuf_l[i] *= g; self.mbuf_r[i] *= g;
        }
        // idle: if the master input has been exactly silent for over a second, the chain has decayed – it is
        // reset and skipped (output exactly 0) until a signal comes again. Real-time operation only; the offline export always computes.
        let mp = peak_of(&self.mbuf_l[..n]).max(peak_of(&self.mbuf_r[..n]));
        self.idle_frames = if mp == 0.0 { self.idle_frames.saturating_add(n) } else { 0 };
        self.mix_idle = self.realtime && self.idle_frames as f32 > self.sr;
        if self.mix_idle {
            if !self.master_parked { self.master.reset(); self.master_parked = true; }
        } else {
            if self.master_parked { self.master.reset(); self.master_parked = false; }
            self.master.process(&mut self.mbuf_l[..n], &mut self.mbuf_r[..n]);
        }
        for i in 0..n {
            // computation errors must never end up at the output
            if !self.mbuf_l[i].is_finite() { self.mbuf_l[i] = 0.0; }
            if !self.mbuf_r[i].is_finite() { self.mbuf_r[i] = 0.0; }
        }
        self.ring_l[..n].copy_from_slice(&self.mbuf_l[..n]);
        self.ring_r[..n].copy_from_slice(&self.mbuf_r[..n]);
    }

    fn publish(&mut self, n: usize) {
        let (l, r) = (&self.ring_l[..n], &self.ring_r[..n]);
        let (pl, pr) = (peak_of(l), peak_of(r));
        let dec = (-(n as f32) / (self.sr * 0.3)).exp();
        self.peak_l = pl.max(self.peak_l * dec); self.peak_r = pr.max(self.peak_r * dec);
        if self.mix_idle { self.loud.push_silence(n); } else { self.loud.push(l, r); }
        let sh = &self.shared;
        fs(&sh.peak_l, self.peak_l); fs(&sh.peak_r, self.peak_r);
        fs(&sh.rms_l, rms_of(l)); fs(&sh.rms_r, rms_of(r));
        let st = self.loud.short_term();
        fs(&sh.lufs, if st.is_finite() { st } else { -120.0 });
        sh.playing.store(self.playing, Relaxed);
        sh.bar.store(self.play_gs.div_euclid(16), Relaxed);
        sh.step.store(self.play_gs.rem_euclid(16), Relaxed);
        fs(&sh.bpm, self.bpm);
        sh.frames.store(self.frame as u64, Relaxed);
        if let Some(tx) = &self.rec {
            let mut c = RecChunk { n: n as u16, data: [0.0; BLOCK * 2] };
            for i in 0..n { c.data[i * 2] = l[i]; c.data[i * 2 + 1] = r[i]; }
            if tx.try_send(c).is_err() { sh.dropped.fetch_add(1, Relaxed); }
        }
    }
}

/// per block, shared read-only quantities for `process_node` (usable in several threads at once)
struct NodeEnv<'a> {
    ctx: &'a Ctx,
    shared: &'a Shared,
    n: usize,
    sr: f32,
    dt: f32,
    mute_c: f32,
    duck_in: f32,
    duck_out: f32,
    /// measure compute time per node (needed only in multi-core operation)
    measure: bool,
}

/// multi-core operation pays off only when a level costs at least this much compute time (nanoseconds per block)
const PAR_MIN_NS: f32 = 60_000.0;

/// compute one node for one block (render a source, apply an effect, determine the bus gain). Reads and writes only its
/// own node and `env`; the result (gain) is in `nd.out_g`, the signal in `nd.l`/`nd.r`.
fn process_node(nd: &mut Node, env: &NodeEnv) {
    let t0 = if env.measure { Some(std::time::Instant::now()) } else { None };
    let (n, sr) = (env.n, env.sr);
    let params = Params { a: nd.cur[0], b: nd.cur[1], c: nd.cur[2], level: nd.cur[3] };
    let target = if nd.audible { 1.0 } else { 0.0 };
    nd.mute_g += (target - nd.mute_g) * env.mute_c;
    if (nd.mute_g - target).abs() < 1e-4 { nd.mute_g = target; }
    let silent = nd.mute_g == 0.0;
    let mut gl = 1.0f32; let mut gr = 1.0f32;
    match &mut nd.body {
        Body::Source(src) => {
            nd.sil = true;
            if silent || nd.fault {
                if nd.was_on { let _ = guard(|| src.silence()); nd.was_on = false; }
                nd.events.clear();
            } else {
                let ctx = env.ctx;
                let (puck, events, bl, br) = (&nd.puck, &nd.events, &mut nd.l, &mut nd.r);
                let mut ran = false;
                let ok = guard(|| {
                    for ev in events.iter() { src.trigger(ctx, puck, &params, ev); }
                    if !events.is_empty() || src.active() { ran = true; src.render(ctx, puck, &params, &mut bl[..n], &mut br[..n]); }
                });
                nd.sil = !ran;
                if ok.is_none() {
                    // panic of the source: mute it, report an event – the engine keeps running
                    nd.fault = true;
                    nd.l[..n].fill(0.0); nd.r[..n].fill(0.0);
                    env.shared.push_event(EngineEvent::Fault(nd.id));
                }
                nd.was_on = true;
            }
            // Ducking
            if nd.pre.duck {
                let floor = (1.0 - nd.pre.depth * 0.95).max(0.0001);
                if nd.pre.duck_hit { nd.duck_hold = 0.02; }
                if nd.duck_hold > 0.0 { nd.duck_g += (floor - nd.duck_g) * env.duck_in; nd.duck_hold -= env.dt; }
                else { nd.duck_g += (1.0 - nd.duck_g) * env.duck_out; }
            } else { nd.duck_g = 1.0; }
            gl = params.level * nd.mute_g * nd.duck_g; gr = gl;
        }
        Body::Fx(fx) => {
            let ip = peak_of(&nd.l[..n]).max(peak_of(&nd.r[..n]));
            if ip > 1e-6 { nd.quiet_frames = 0; } else { nd.quiet_frames = nd.quiet_frames.saturating_add(n); }
            nd.sil = ip == 0.0; // input exactly silent and the effect does not compute → output exactly silent (revoked below when computing)
            if silent {
                nd.sil = true;
                if nd.was_on { let _ = guard(|| fx.reset()); nd.was_on = false; }
                nd.l[..n].fill(0.0); nd.r[..n].fill(0.0);
            } else if nd.puck.bypass || nd.fault {
                nd.was_on = true;
            } else {
                let tail = (fx.tail_secs().max(0.1) * sr) as usize;
                if nd.quiet_frames <= tail {
                    nd.sil = false;
                    let sc_env = nd.pre.sc_env;
                    let ctx = env.ctx;
                    let (puck, bl, br) = (&nd.puck, &mut nd.l, &mut nd.r);
                    let ok = guard(|| {
                        if let Some(e) = sc_env { fx.set_sidechain(e); }
                        fx.process(ctx, puck, &params, &mut bl[..n], &mut br[..n]);
                    });
                    if ok.is_none() {
                        // panic of the effect: this block silent, afterwards the effect is bypassed
                        nd.fault = true;
                        nd.l[..n].fill(0.0); nd.r[..n].fill(0.0);
                        env.shared.push_event(EngineEvent::Fault(nd.id));
                    }
                    nd.was_on = true;
                }
            }
            // level of the effect (control "Level", also via modulation "vol" of tremolo/sidechain): 0.8 = pass-through without change
            let fxl = if nd.puck.bypass || nd.fault { 1.0 } else { (params.level * (1.0 / FX_LEVEL_UNITY)).clamp(0.0, 1.5) };
            gl = nd.mute_g * fxl; gr = gl;
        }
        Body::Bus => {
            let (pl, pr) = pan_gains(params.b * 2.0 - 1.0);
            gl = params.a * nd.mute_g * pl * std::f32::consts::SQRT_2;
            gr = params.a * nd.mute_g * pr * std::f32::consts::SQRT_2;
        }
        _ => {}
    }
    nd.out_g = (gl, gr);
    if let Some(t0) = t0 {
        let ns = t0.elapsed().as_nanos() as f32;
        nd.cost_ns += (ns - nd.cost_ns) * 0.1;
    }
}

#[cfg(test)]
mod tests;
