//! VST3 puck (`vst`) – the pt-audio side. The actual hosting (finding, loading, processing plugins) lives in the crate
//! `pt-vst`, which depends on pt-audio, not the other way round. Here are:
//!
//! - the contracts [`VstAudio`] (audio thread), [`VstControl`] (UI thread: state, parameters, editor), [`VstLoaded`],
//! - the registration [`register_vst_factory`] (pt-vst calls it once at program start through `pt_vst::register()`),
//! - [`sync_scene`]: loads/unloads the plugins of the scene **not in the audio thread** (own loader thread, the result reaches
//!   the source through a lock-free channel),
//! - [`VstSource`] (`impl Source`): converts `NoteEvent`s into plugin notes (including note-off after `hold_frames`),
//!   passes controls `a/b/c` on to freely selectable plugin parameters and adds the plugin output.
//!
//! Flow for the engine: `vst::sync_scene(&scene, sr, max_block)` on every scene change (not in the audio thread), after that
//! everything runs by itself: `voices::sampler_voices::create("vst", sr, bank)` supplies the source, which finds its slot through the
//! puck ID. Without a registered factory, with a load error or with a plugin that is not ready yet the source stays silent
//! (`status(puck_id)` tells the UI why).
//!
//! `ex` keys: `vst_a`, `vst_b`, `vst_c` = parameter ID of the plugin that control a/b/c drives (−1/missing = none),
//! `vst_gain` dB (output level), `vst_vel` 0–1 (influence of velocity, 1), `vst_hold` 0–1 (share of the step length as note length, 0.9).
use crate::api::{Ctx, ModKind, NoteEvent, Params, Source};
use crate::sampler::{ex_f, ex_i};
use crossbeam_channel::{bounded, unbounded, Receiver, Sender};
use parking_lot::Mutex;
use pt_core::{Puck, PuckId, Scene, VstState};
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

/// note for the plugin; `offset` in frames from the start of the block (sorted ascending)
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VstNote {
    pub offset: u32,
    pub on: bool,
    /// MIDI-Note 0..127
    pub pitch: u8,
    /// 0..1
    pub velocity: f32,
    /// Feinstimmung in Cent (−50..50)
    pub tuning: f32,
    /// identifier, the same for on and off
    pub id: i32,
}

/// audio side of a loaded plugin (runs in the audio thread: no memory allocation, no locks)
pub trait VstAudio: Send {
    /// process a block: notes in, stereo output in `l`/`r` (overwrite, do not add). `l.len() == r.len() <= max_block`.
    fn process(&mut self, notes: &[VstNote], l: &mut [f32], r: &mut [f32]);
    /// set a normalised parameter value (passed on as a parameter change in the next `process`)
    fn set_param(&mut self, id: u32, normalized: f64);
    /// Latency of the plugin in frames
    fn latency_frames(&self) -> u32 { 0 }
    /// tail length in frames after the last note (0 = unknown)
    fn tail_frames(&self) -> u32 { 0 }
    /// transport information for the plugin (tempo, running, position in frames); called before every `process`
    fn set_transport(&mut self, _bpm: f64, _playing: bool, _pos_samples: i64) {}
    /// (additive) pitch wheel of the channel in **semitones** (positive = higher). The host converts it with the plugin's range (VST3 standard
    /// ±2 semitones) into the normalised pitch-bend value and passes it on as a parameter change of the `kPitchBend` controller (129,
    /// via `IMidiMapping`). Called only on change; default: ignore.
    fn pitch_bend(&mut self, _semitones: f32) {}
}

/// Description of a plugin parameter
#[derive(Debug, Clone, PartialEq)]
pub struct VstParamInfo {
    pub id: u32,
    pub title: String,
    pub units: String,
    pub default_normalized: f64,
    pub step_count: i32,
    /// read-only (e.g. level meter) or hidden
    pub read_only: bool,
}

/// UI side of a loaded plugin (callable from any thread except the audio thread)
pub trait VstControl: Send + Sync {
    fn name(&self) -> String;
    fn vendor(&self) -> String { String::new() }
    /// state (component + controller) as bytes; for `VstState::state_b64`
    fn save_state(&self) -> Result<Vec<u8>, String>;
    /// Set state (takes effect immediately)
    fn load_state(&self, bytes: &[u8]) -> Result<(), String>;
    fn params(&self) -> Vec<VstParamInfo>;
    fn param_value(&self, id: u32) -> f64;
    /// set a value from the UI (normalised 0..1)
    fn set_param(&self, id: u32, normalized: f64);
    /// text for a value ("-6.0 dB")
    fn param_text(&self, _id: u32, normalized: f64) -> String { format!("{normalized:.2}") }
    /// Does the plugin have its own UI?
    fn has_editor(&self) -> bool { false }
    /// Embed the editor in a native parent window (Windows: HWND, macOS: NSView*, Linux: X11 window ID as a number).
    /// Returns the size in pixels. Only with the `editor` feature of pt-vst; otherwise an error. The window creates the UI.
    fn attach_editor(&self, _parent: usize) -> Result<(u32, u32), String> { Err("Editor nicht verfügbar".into()) }
    /// detach the editor again (before destroying the window)
    fn detach_editor(&self) {}
    /// size request of the plugin (editor grows/shrinks); can be fetched once
    fn take_editor_resize(&self) -> Option<(u32, u32)> { None }
    /// The parent window has accepted the requested size: report `onSize` to the plugin (call after changing the window size)
    fn editor_size_applied(&self, _w: u32, _h: u32) {}
}

/// Result of loading
pub struct VstLoaded {
    pub audio: Box<dyn VstAudio>,
    pub control: Arc<dyn VstControl>,
}

/// factory that pt-vst registers: (the puck's saved state, sample rate, largest block size) → loaded plugin.
/// Runs in the loader thread (may block).
pub type VstFactory = Arc<dyn Fn(&VstState, f32, usize) -> Result<VstLoaded, String> + Send + Sync>;

static FACTORY: OnceLock<Mutex<Option<VstFactory>>> = OnceLock::new();
fn factory_cell() -> &'static Mutex<Option<VstFactory>> { FACTORY.get_or_init(|| Mutex::new(None)) }
/// set the factory (pt-vst at program start; allowed several times, the last one wins)
pub fn register_vst_factory(f: VstFactory) { *factory_cell().lock() = Some(f); }
pub fn vst_factory_registered() -> bool { factory_cell().lock().is_some() }

/// load state of a VST puck (for the UI)
#[derive(Debug, Clone, PartialEq)]
pub enum VstStatus {
    /// no plugin selected
    Empty,
    /// pt-vst not registered (VST support not built in)
    NoHost,
    Loading,
    Ready,
    Failed(String),
}

/// connection between the loader thread and the source of a puck
pub struct VstSlot {
    ready_tx: Sender<Box<dyn VstAudio>>,
    ready_rx: Receiver<Box<dyn VstAudio>>,
    trash_tx: Sender<Box<dyn VstAudio>>,
    max_block: usize,
}

struct SlotEntry {
    slot: Arc<VstSlot>,
    /// Path + class ID of the loaded/loading plugin
    key: String,
    status: VstStatus,
    control: Option<Arc<dyn VstControl>>,
    generation: u64,
}

struct Registry { slots: HashMap<PuckId, SlotEntry>, gen: u64 }
static REG: OnceLock<Mutex<Registry>> = OnceLock::new();
fn reg() -> &'static Mutex<Registry> { REG.get_or_init(|| Mutex::new(Registry { slots: HashMap::new(), gen: 0 })) }

struct LoadReq { puck: PuckId, state: VstState, sr: f32, max_block: usize, generation: u64, slot: Arc<VstSlot> }

static LOADER: OnceLock<Sender<LoadReq>> = OnceLock::new();

// Loading in the main thread. VST3 requires that component, controller and editor are created and used in the UI thread of the host
// (many plugins – JUCE, WebView UIs – otherwise hang when opening the editor because their message loop is missing).
// The UI switches this on with `use_main_thread_loading(true)` and then calls `pump_main_thread()` every frame; without a UI
// (offline render, tests) the loader thread keeps loading.
static MAIN_MODE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static MAIN_Q: OnceLock<(Sender<LoadReq>, Receiver<LoadReq>)> = OnceLock::new();
fn main_q() -> &'static (Sender<LoadReq>, Receiver<LoadReq>) { MAIN_Q.get_or_init(unbounded::<LoadReq>) }
/// have plugins loaded in the caller thread (the UI then calls `pump_main_thread` every frame in the UI thread)
pub fn use_main_thread_loading(on: bool) { MAIN_MODE.store(on, std::sync::atomic::Ordering::Relaxed); }
/// Run one waiting load job in the calling thread and empty the trash. `true` if jobs are still waiting.
pub fn pump_main_thread() -> bool {
    if let Some(v) = TRASH_RX.get() { for r in v.lock().iter() { while r.try_recv().is_ok() {} } }
    if let Ok(req) = main_q().1.try_recv() { run_load(req); }
    !main_q().1.is_empty()
}
fn dispatch(req: LoadReq) {
    if MAIN_MODE.load(std::sync::atomic::Ordering::Relaxed) { let _ = main_q().0.send(req); } else { let _ = loader().send(req); }
}
static TRASH_RX: OnceLock<Mutex<Vec<Receiver<Box<dyn VstAudio>>>>> = OnceLock::new();

fn loader() -> &'static Sender<LoadReq> {
    LOADER.get_or_init(|| {
        let (tx, rx) = unbounded::<LoadReq>();
        std::thread::Builder::new()
            .name("pt-vst-loader".into())
            .spawn(move || loop {
                // work off jobs, empty the trash in between (plugins are released here, never in the audio thread)
                match rx.recv_timeout(std::time::Duration::from_millis(200)) {
                    Ok(req) => run_load(req),
                    Err(crossbeam_channel::RecvTimeoutError::Timeout) => {}
                    Err(_) => break,
                }
                if let Some(v) = TRASH_RX.get() { for r in v.lock().iter() { while r.try_recv().is_ok() {} } }
            })
            .expect("Lade-Thread");
        tx
    })
}

fn run_load(req: LoadReq) {
    let f = factory_cell().lock().clone();
    let result = match f {
        None => Err("__nohost".to_string()),
        Some(f) => {
            // catch crashes in plugin code (panic); hard crashes are caught only by the scan in the subprocess
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(&req.state, req.sr, req.max_block)))
                .unwrap_or_else(|_| Err("Das Plugin hat beim Laden einen Fehler ausgelöst".to_string()))
        }
    };
    let mut r = reg().lock();
    let Some(e) = r.slots.get_mut(&req.puck) else { return };
    if e.generation != req.generation { return; } // replaced or removed in the meantime
    match result {
        Ok(l) => {
            e.control = Some(l.control);
            e.status = VstStatus::Ready;
            let _ = req.slot.ready_tx.try_send(l.audio);
        }
        Err(m) if m == "__nohost" => { e.status = VstStatus::NoHost; }
        Err(m) => { e.status = VstStatus::Failed(m); }
    }
}

fn plugin_key(v: &VstState) -> String { format!("{}|{}", v.path, v.class_id) }

/// Load or unload the plugins of the scene (do not call in the audio thread; cheap when there is nothing to do).
/// A different path/class on a puck reloads; the saved state is applied only on loading.
pub fn sync_scene(scene: &Scene, sr: f32, max_block: usize) {
    let mut r = reg().lock();
    let mut keep = Vec::new();
    for p in scene.pucks.iter().filter(|p| p.ty == "vst") {
        keep.push(p.id);
        let Some(v) = p.vst.as_ref().filter(|v| !v.path.is_empty()) else {
            if let Some(e) = r.slots.get_mut(&p.id) { e.status = VstStatus::Empty; e.key.clear(); e.control = None; e.generation += 1; }
            continue;
        };
        let key = plugin_key(v);
        if r.slots.get(&p.id).is_some_and(|e| e.key == key) { continue; }
        r.gen += 1;
        let gen = r.gen;
        let (slot, old) = match r.slots.remove(&p.id) {
            Some(e) => (e.slot, true),
            None => {
                let (ready_tx, ready_rx) = bounded(2);
                let (trash_tx, trash_rx) = bounded(4);
                TRASH_RX.get_or_init(|| Mutex::new(Vec::new())).lock().push(trash_rx);
                (Arc::new(VstSlot { ready_tx, ready_rx, trash_tx, max_block }), false)
            }
        };
        let _ = old;
        r.slots.insert(p.id, SlotEntry { slot: slot.clone(), key, status: VstStatus::Loading, control: None, generation: gen });
        dispatch(LoadReq { puck: p.id, state: v.clone(), sr, max_block, generation: gen, slot });
    }
    // removed pucks: give up the slot (the source releases its plugin through the trash as soon as it is destroyed)
    r.slots.retain(|id, _| keep.contains(id));
}

/// Load state of a puck
pub fn status(puck: PuckId) -> VstStatus {
    reg().lock().slots.get(&puck).map_or(VstStatus::Empty, |e| e.status.clone())
}
/// UI access to the loaded plugin of a puck (save state, parameters, editor)
pub fn control(puck: PuckId) -> Option<Arc<dyn VstControl>> {
    reg().lock().slots.get(&puck).and_then(|e| e.control.clone())
}
/// write the state of the running plugin back into the model (`VstState::state_b64` remains the caller's job: base64)
pub fn save_state_bytes(puck: PuckId) -> Result<Vec<u8>, String> {
    control(puck).ok_or_else(|| "Kein Plugin geladen".to_string())?.save_state()
}

// ====================================================================================================================
// Source
// ====================================================================================================================

const MAX_EVENTS: usize = 256;
const MAX_HELD: usize = 64;

pub struct VstSource {
    slot: Option<Arc<VstSlot>>,
    audio: Option<Box<dyn VstAudio>>,
    trash_pending: Option<Box<dyn VstAudio>>,
    events: Vec<VstNote>,
    held: Vec<Held>,
    scratch_l: Vec<f32>,
    scratch_r: Vec<f32>,
    next_id: i32,
    flush: bool,
    last_param: [f32; 3],
    /// channel pitch bend in semitones (target) and the value last sent to the plugin
    bend: f32,
    bend_sent: f32,
}

#[derive(Clone, Copy)]
struct Held { left: i64, pitch: u8, id: i32 }

const SCRATCH: usize = 16384;

impl VstSource {
    pub fn new(_sr: f32) -> Self {
        VstSource {
            slot: None, audio: None, trash_pending: None,
            events: Vec::with_capacity(MAX_EVENTS), held: Vec::with_capacity(MAX_HELD),
            scratch_l: vec![0.0; SCRATCH], scratch_r: vec![0.0; SCRATCH], next_id: 1, flush: false, last_param: [-1.0; 3], bend: 0.0, bend_sent: 0.0,
        }
    }
    pub fn loaded(&self) -> bool { self.audio.is_some() }

    /// look up the slot through the puck ID (without blocking) and take over newly loaded plugins
    fn poll(&mut self, puck: PuckId) {
        if self.slot.is_none() {
            if let Some(r) = reg().try_lock() { self.slot = r.slots.get(&puck).map(|e| e.slot.clone()); }
        }
        // get rid of the old plugin first (trash), never release it here
        if let (Some(t), Some(s)) = (self.trash_pending.take(), self.slot.as_ref()) {
            if let Err(e) = s.trash_tx.try_send(t) { self.trash_pending = Some(e.into_inner()); }
        }
        if let Some(s) = &self.slot {
            if self.trash_pending.is_none() {
                if let Ok(a) = s.ready_rx.try_recv() {
                    if let Some(old) = self.audio.replace(a) { self.trash_pending = Some(old); }
                    self.held.clear();
                    self.last_param = [-1.0; 3];
                    self.bend_sent = 0.0; // the new plugin sits at the centre position; the wheel is passed on with the next block
                }
            }
        }
    }
}

impl Drop for VstSource {
    fn drop(&mut self) {
        // do not destroy the plugin in this voice (can happen in the audio thread): hand it over to the loader thread
        if let Some(s) = &self.slot {
            if let Some(a) = self.audio.take() { let _ = s.trash_tx.try_send(a); }
            if let Some(a) = self.trash_pending.take() { let _ = s.trash_tx.try_send(a); }
        }
    }
}

impl Source for VstSource {
    // foreign plugin code: compute in the audio thread, not in pool threads
    fn parallel_ok(&self) -> bool { false }
    fn trigger(&mut self, ctx: &Ctx, puck: &Puck, _p: &Params, ev: &NoteEvent) {
        self.poll(puck.id);
        if self.audio.is_none() { return; }
        let pitch = ev.note.round().clamp(0.0, 127.0) as u8;
        let tuning = ((ev.note - ev.note.round()) * 100.0).clamp(-50.0, 50.0);
        let off = ev.offset.min(u32::MAX as usize) as u32;
        if ev.off {
            if self.events.len() < MAX_EVENTS {
                let id = self.held.iter().position(|h| h.pitch == pitch).map_or(0, |i| self.held[i].id);
                self.events.push(VstNote { offset: off, on: false, pitch, velocity: 0.0, tuning, id });
                self.held.retain(|h| h.pitch != pitch);
            }
            return;
        }
        let vs = ex_f(puck, "vst_vel", 1.0).clamp(0.0, 1.0);
        let mut v = ev.velocity.clamp(0.0, 1.0);
        if ev.accent { v = 1.0; }
        let vel = ((1.0 - vs) * 0.8 + vs * v).clamp(0.01, 1.0);
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1).max(1);
        if self.events.len() >= MAX_EVENTS { return; }
        self.events.push(VstNote { offset: off, on: true, pitch, velocity: vel, tuning, id });
        // length: hold time of the step, otherwise a share of the step length. For MIDI play (without a step) until note-off.
        let len: Option<i64> = if ev.hold_frames > 0 { Some(ev.hold_frames as i64) }
            else if ev.step.is_some() { Some((ctx.step_secs * ctx.sr * ex_f(puck, "vst_hold", 0.9).clamp(0.05, 4.0)) as i64) }
            else { None };
        if self.held.len() < MAX_HELD { self.held.push(Held { left: len.map_or(i64::MAX, |l| l + off as i64), pitch, id }); }
    }

    fn render(&mut self, ctx: &Ctx, puck: &Puck, p: &Params, l: &mut [f32], r: &mut [f32]) {
        self.poll(puck.id);
        let n = l.len().min(r.len());
        let max_block = self.slot.as_ref().map_or(1024, |s| s.max_block).clamp(32, SCRATCH);
        let Some(audio) = self.audio.as_mut() else { self.events.clear(); return };

        // Reglerzuordnung
        for (k, (key, val)) in [("vst_a", p.a), ("vst_b", p.b), ("vst_c", p.c)].into_iter().enumerate() {
            let id = ex_i(puck, key, -1);
            if id >= 0 && (self.last_param[k] - val).abs() > 1.0 / 2048.0 {
                audio.set_param(id as u32, val.clamp(0.0, 1.0) as f64);
                self.last_param[k] = val;
            }
        }
        // pitch wheel (channel value) to the plugin; per-note bend (MPE) exists in VST3 only as a note expression, which the host framework does not send
        if self.bend != self.bend_sent { audio.pitch_bend(self.bend); self.bend_sent = self.bend; }
        // enter due note-offs (hold time runs across block boundaries)
        let mut i = 0;
        while i < self.held.len() {
            let h = self.held[i];
            if h.left < n as i64 {
                if self.events.len() < MAX_EVENTS {
                    self.events.push(VstNote { offset: h.left.max(0) as u32, on: false, pitch: h.pitch, velocity: 0.0, tuning: 0.0, id: h.id });
                }
                self.held.swap_remove(i);
            } else { self.held[i].left -= n as i64; i += 1; }
        }
        if self.flush {
            self.flush = false;
            for h in self.held.drain(..) { if self.events.len() < MAX_EVENTS { self.events.push(VstNote { offset: 0, on: false, pitch: h.pitch, velocity: 0.0, tuning: 0.0, id: h.id }); } }
        }
        self.events.sort_by_key(|e| (e.offset, e.on)); // note-off before note-on at the same time
        let gain = 10f32.powf(ex_f(puck, "vst_gain", 0.0) / 20.0);
        audio.set_transport(ctx.bpm as f64, true, (ctx.step_global as f64 * ctx.step_secs as f64 * ctx.sr as f64) as i64);

        // process in blocks ≤ max_block, assign notes to the matching section
        let mut pos = 0usize;
        let mut ev_i = 0usize;
        let mut chunk_ev: [VstNote; MAX_EVENTS] = [VstNote { offset: 0, on: false, pitch: 0, velocity: 0.0, tuning: 0.0, id: 0 }; MAX_EVENTS];
        while pos < n {
            let m = (n - pos).min(max_block);
            let mut c = 0;
            while ev_i < self.events.len() && (self.events[ev_i].offset as usize) < pos + m {
                let mut e = self.events[ev_i];
                e.offset = (e.offset as usize).saturating_sub(pos) as u32;
                chunk_ev[c] = e;
                c += 1;
                ev_i += 1;
            }
            let (sl, sr_) = (&mut self.scratch_l[..m], &mut self.scratch_r[..m]);
            sl.fill(0.0);
            sr_.fill(0.0);
            audio.process(&chunk_ev[..c], sl, sr_);
            for k in 0..m {
                let (a, b) = (sl[k], sr_[k]);
                if a.is_finite() && b.is_finite() { l[pos + k] += a * gain; r[pos + k] += b * gain; }
            }
            pos += m;
        }
        // events beyond the block (offset ≥ n, the engine should not deliver them) stay for the next block
        self.events.drain(..ev_i);
        for e in self.events.iter_mut() { e.offset = e.offset.saturating_sub(n as u32); }
    }

    fn silence(&mut self) { self.flush = true; }
    fn active(&self) -> bool { self.audio.is_some() }
    fn modulate(&mut self, key: Option<f32>, kind: ModKind, value: f32) {
        if key.is_none() && kind == ModKind::Bend && value.is_finite() { self.bend = value.clamp(-96.0, 96.0); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::voices::sample::tests::ctx;

    /// test plugin: sine per held note, output = sum; remembers parameters
    struct Dummy { sr: f32, ph: Vec<(u8, f32)>, gain: f32 }
    impl VstAudio for Dummy {
        fn process(&mut self, notes: &[VstNote], l: &mut [f32], r: &mut [f32]) {
            let mut ni = 0;
            for i in 0..l.len() {
                while ni < notes.len() && notes[ni].offset as usize <= i {
                    let n = notes[ni];
                    if n.on { self.ph.push((n.pitch, 0.0)); } else { self.ph.retain(|p| p.0 != n.pitch); }
                    ni += 1;
                }
                let mut s = 0.0;
                for (p, ph) in self.ph.iter_mut() {
                    let f = 440.0 * 2f32.powf((*p as f32 - 69.0) / 12.0);
                    *ph += f / self.sr;
                    s += (*ph * std::f32::consts::TAU).sin() * 0.2;
                }
                l[i] = s * self.gain;
                r[i] = s * self.gain;
            }
        }
        fn set_param(&mut self, id: u32, v: f64) { if id == 7 { self.gain = v as f32; } }
    }
    struct DummyCtl;
    impl VstControl for DummyCtl {
        fn name(&self) -> String { "Dummy".into() }
        fn save_state(&self) -> Result<Vec<u8>, String> { Ok(vec![1, 2, 3]) }
        fn load_state(&self, _: &[u8]) -> Result<(), String> { Ok(()) }
        fn params(&self) -> Vec<VstParamInfo> { vec![] }
        fn param_value(&self, _: u32) -> f64 { 0.0 }
        fn set_param(&self, _: u32, _: f64) {}
    }

    #[test]
    fn source_without_plugin_is_silent_and_status_reports() {
        let pk = Puck::new(101, "vst", 0.0, 0.0);
        let c = ctx(48000.0);
        let p = Params { a: 0.3, b: 0.5, c: 0.5, level: 0.8 };
        let mut s = VstSource::new(48000.0);
        let e = NoteEvent { offset: 0, step: Some(0), note: 60.0, velocity: 1.0, accent: false, slide: false, hold_frames: 0, ratchet: (0, 1), off: false };
        s.trigger(&c, &pk, &p, &e);
        let (mut l, mut r) = (vec![0.0; 256], vec![0.0; 256]);
        s.render(&c, &pk, &p, &mut l, &mut r);
        assert!(l.iter().all(|x| *x == 0.0));
        assert!(!s.active());
        assert_eq!(status(101), VstStatus::Empty);
        assert!(control(101).is_none());
    }

    #[test]
    fn load_via_factory_and_play() {
        // register the factory (test plugin); an invalid path returns an error
        register_vst_factory(Arc::new(|st: &VstState, sr, _mb| {
            if st.path.contains("fehler") { return Err("kaputt".into()); }
            Ok(VstLoaded { audio: Box::new(Dummy { sr, ph: Vec::with_capacity(16), gain: 1.0 }), control: Arc::new(DummyCtl) })
        }));
        let mut scene = Scene::default();
        let id = scene.add_puck("vst", 0.0, 0.0);
        let bad = scene.add_puck("vst", 0.0, 0.0);
        scene.puck_mut(id).unwrap().vst = Some(VstState { path: "/x/ok.vst3".into(), class_id: "AB".into(), ..Default::default() });
        scene.puck_mut(bad).unwrap().vst = Some(VstState { path: "/x/fehler.vst3".into(), class_id: "CD".into(), ..Default::default() });
        sync_scene(&scene, 48000.0, 512);
        for _ in 0..200 {
            if status(id) == VstStatus::Ready && matches!(status(bad), VstStatus::Failed(_)) { break; }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(status(id), VstStatus::Ready);
        assert_eq!(status(bad), VstStatus::Failed("kaputt".into()));
        assert_eq!(control(id).unwrap().save_state().unwrap(), vec![1, 2, 3]);

        let pk = scene.puck(id).unwrap().clone();
        let c = ctx(48000.0);
        let p = Params { a: 0.3, b: 0.5, c: 0.5, level: 0.8 };
        let mut s = VstSource::new(48000.0);
        let mut e = NoteEvent { offset: 100, step: Some(0), note: 69.0, velocity: 1.0, accent: false, slide: false, hold_frames: 1000, ratchet: (0, 1), off: false };
        // the first render fetches slot and plugin (arrives through the channel)
        s.render(&c, &pk, &p, &mut vec![0.0; 16], &mut vec![0.0; 16]);
        assert!(s.loaded());
        e.offset = 100;
        s.trigger(&c, &pk, &p, &e);
        let mut out = vec![];
        for _ in 0..16 {
            let (mut l, mut r) = (vec![0.0; 256], vec![0.0; 256]); // blocks → hold time across block boundaries
            s.render(&c, &pk, &p, &mut l, &mut r);
            out.extend(l);
        }
        assert!(out[..100].iter().all(|x| *x == 0.0));
        assert!(out[200..1000].iter().any(|x| x.abs() > 0.1));
        assert!(out[1200..].iter().all(|x| *x == 0.0), "Note-Off nach 1000 Frames");
        let f = crate::sampler::tests::est_freq(&out[100..1100], 48000);
        assert!((f - 440.0).abs() < 25.0, "{f}");
        // removing the puck frees the slot
        let mut s2 = Scene::default();
        s2.pucks.clear();
        sync_scene(&s2, 48000.0, 512);
        assert_eq!(status(id), VstStatus::Empty);
        drop(s);
    }
}
