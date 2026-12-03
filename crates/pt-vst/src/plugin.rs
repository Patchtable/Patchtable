//! A loaded VST3 plugin: component + processor + controller, audio side (`PluginAudio`) and control side (`PluginControl`).
//!
//! Call order when loading (VST3 standard): load module -> create component -> `initialize` -> controller
//! (combined or separate) -> connect `IConnectionPoint` -> set handlers -> set up buses -> `setupProcessing` ->
//! set state -> `setActive(true)` -> `setProcessing(true)`. Reverse order when unloading.
use crate::hostobjs::*;
use crate::module::{Module, PluginKind};
use crate::util::*;
use parking_lot::{Mutex, ReentrantMutex};
use pt_audio::voices::vst::{VstAudio, VstControl, VstLoaded, VstNote, VstParamInfo};
use pt_core::VstState;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use vst3::Steinberg::Vst::*;
use vst3::Steinberg::*;
use vst3::{ComPtr, ComWrapper};

const MAX_CH: usize = 8;
const MAX_EVENTS: usize = 512;
const MAX_PARAMS_PER_BLOCK: usize = 256;
/// Upper limit for the stored plugin state (base64 text from the scene)
pub const MAX_STATE_B64: usize = VstState::MAX_STATE_B64;
/// Maximum number of stored parameter values passed to the plugin on load
const MAX_RESTORE_PARAMS: usize = VstState::MAX_PARAMS;
/// Upper limit for plugin output: anything above it (and NaN/Inf) is hard-limited (hearing protection)
const OUT_LIMIT: f32 = 4.0;

#[inline] fn norm(v: f64) -> f64 { if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 } }
#[inline] fn sane(x: f32) -> f32 { if x.is_finite() { x.clamp(-OUT_LIMIT, OUT_LIMIT) } else { 0.0 } }

fn ok(r: tresult, what: &str) -> Result<(), String> {
    if r == kResultOk || r == kResultTrue { Ok(()) } else { Err(format!("{what} fehlgeschlagen (Code {r})")) }
}

/// Bus description
#[derive(Debug, Clone, Copy)]
pub struct BusLite { pub channels: usize, pub main: bool }

/// Everything that belongs to a loaded plugin. Destroyed in `Drop` in the required order.
pub struct Plugin {
    pub(crate) component: ComPtr<IComponent>,
    pub(crate) processor: ComPtr<IAudioProcessor>,
    pub(crate) controller: Option<ComPtr<IEditController>>,
    separate_controller: bool,
    comp_cp: Option<ComPtr<IConnectionPoint>>,
    ctrl_cp: Option<ComPtr<IConnectionPoint>>,
    _host: ComWrapper<HostApp>,
    _handler: ComWrapper<Handler>,
    #[allow(dead_code)] // only used with feature `editor`
    pub(crate) frame: ComWrapper<PlugFrame>,
    pub(crate) view: Mutex<Option<ComPtr<IPlugView>>>,
    pub(crate) shared: Arc<Shared>,
    pub name: String,
    pub vendor: String,
    pub kind: PluginKind,
    pub in_buses: Vec<BusLite>,
    pub out_buses: Vec<BusLite>,
    has_editor: bool,
    active: AtomicBool,
    /// Control calls (state, parameters, editor) never run concurrently: VST3 does not allow it (E-08)
    ctl_lock: ReentrantMutex<()>,
    /// last, so the library is unloaded only after all COM pointers
    #[allow(dead_code)] // keeps the library alive
    module: Module,
}

// SAFETY: VST3 separates threads by task (UI: controller/editor/state, audio: processor). We stick to that: `PluginAudio`
// only uses the processor, `PluginControl` only controller/component state, and all `PluginControl` calls are serialized via
// `ctl_lock` (no concurrent access to the COM controller). Internal state: mutexes/channels.
unsafe impl Send for Plugin {}
unsafe impl Sync for Plugin {}

impl Drop for Plugin {
    fn drop(&mut self) {
        unsafe {
            #[cfg(feature = "editor")]
            crate::editor::detach(self);
            self.view.lock().take();
            if self.active.load(Ordering::Relaxed) {
                self.processor.setProcessing(0);
                self.component.setActive(0);
            }
            if let (Some(a), Some(b)) = (&self.comp_cp, &self.ctrl_cp) {
                a.disconnect(b.as_ptr());
                b.disconnect(a.as_ptr());
            }
            if let Some(c) = &self.controller {
                c.setComponentHandler(std::ptr::null_mut());
                if self.separate_controller { c.terminate(); }
            }
            self.component.terminate();
        }
    }
}

/// Cleans up a half-built plugin (E-18): if `initialize` was called but an error was reported afterwards, `terminate` is required
/// -- some plugins otherwise crash on a plain release. Disarmed with `disarm` as soon as `Plugin` (with its own `Drop`) is in place.
struct InitGuard { comp: ComPtr<IComponent>, ctrl: Option<ComPtr<IEditController>>, armed: bool }
impl InitGuard { fn disarm(&mut self) { self.armed = false; } }
impl Drop for InitGuard {
    fn drop(&mut self) {
        if !self.armed { return; }
        unsafe {
            if let Some(c) = &self.ctrl { c.setComponentHandler(std::ptr::null_mut()); c.terminate(); }
            self.comp.terminate();
        }
    }
}

fn bus_list(comp: &ComPtr<IComponent>, dir: i32) -> Vec<BusLite> {
    let n = unsafe { comp.getBusCount(MediaTypes_::kAudio as MediaType, dir as BusDirection) }.max(0);
    (0..n).map(|i| {
        let mut bi: BusInfo = unsafe { std::mem::zeroed() };
        let r = unsafe { comp.getBusInfo(MediaTypes_::kAudio as MediaType, dir as BusDirection, i, &mut bi) };
        if r == kResultOk { BusLite { channels: bi.channelCount.clamp(0, MAX_CH as i32) as usize, main: bi.busType == BusTypes_::kMain as BusType } }
        else { BusLite { channels: 2, main: i == 0 } }
    }).collect()
}

/// Load a plugin from the stored state of a VST puck (runs in the loader thread, may block)
pub fn load(st: &VstState, sr: f32, max_block: usize) -> Result<VstLoaded, String> {
    if st.path.is_empty() { return Err("Kein Plugin gewählt".into()); }
    if st.state_b64.len() > MAX_STATE_B64 { return Err("Der gespeicherte Plugin-Zustand ist zu groß".into()); }
    // Security (E-01): the path comes from the scene, i.e. from outside. Only what is locally known as a plugin gets loaded.
    let path = crate::trust::resolve_trusted(&st.path)?;
    let module = Module::load(&path)?;
    // choose class: by ID, otherwise the first audio class
    let classes = module.classes();
    let class = if st.class_id.is_empty() { classes.first() } else { classes.iter().find(|c| c.class_id.eq_ignore_ascii_case(&st.class_id)) }
        .ok_or_else(|| "Das Plugin enthält die gewählte Klasse nicht".to_string())?
        .clone();
    let cid = hex_to_tuid(&class.class_id).ok_or("Ungültige Klassen-ID")?;
    load_from_module(module, &cid, &class.name, &class.vendor, class.kind, st, sr, max_block)
}

/// Like `load`, but with an already opened module (also for tests with a built-in factory)
pub fn load_from_module(module: Module, cid: &TUID, name: &str, vendor: &str, kind: PluginKind, st: &VstState, sr: f32, max_block: usize) -> Result<VstLoaded, String> {
    let host = ComWrapper::new(HostApp);
    let host_unk = host.to_com_ptr::<FUnknown>().ok_or("Host-Objekt")?;
    let shared = Shared::new();
    let handler = ComWrapper::new(Handler { shared: shared.clone() });
    let frame = ComWrapper::new(PlugFrame { shared: shared.clone() });

    let component: ComPtr<IComponent> = module.create::<IComponent>(cid).ok_or("Komponente konnte nicht erzeugt werden")?;
    ok(unsafe { component.initialize(host_unk.as_ptr()) }, "Plugin initialisieren")?;
    let mut guard = InitGuard { comp: component.clone(), ctrl: None, armed: true };
    let processor = component.cast::<IAudioProcessor>().ok_or("Das Plugin hat keinen Audioprozessor")?;

    // controller: either the same class or a separate one
    let mut separate = false;
    let mut controller = component.cast::<IEditController>();
    if controller.is_none() {
        let mut ccid: TUID = [0; 16];
        if unsafe { component.getControllerClassId(&mut ccid) } == kResultOk {
            if let Some(c) = module.create::<IEditController>(&ccid) {
                if unsafe { c.initialize(host_unk.as_ptr()) } == kResultOk { guard.ctrl = Some(c.clone()); controller = Some(c); separate = true; }
            }
        }
    }
    let comp_cp = component.cast::<IConnectionPoint>();
    let ctrl_cp = controller.as_ref().filter(|_| separate).and_then(|c| c.cast::<IConnectionPoint>());
    if let (Some(a), Some(b)) = (&comp_cp, &ctrl_cp) {
        unsafe { a.connect(b.as_ptr()); b.connect(a.as_ptr()); }
    }
    if let Some(c) = &controller {
        let h = handler.to_com_ptr::<IComponentHandler>().ok_or("Handler")?;
        unsafe { c.setComponentHandler(h.as_ptr()); }
    }

    // buses: request stereo main input/output, activate main buses, deactivate auxiliary buses
    let ins = bus_list(&component, BusDirections_::kInput as i32);
    let outs = bus_list(&component, BusDirections_::kOutput as i32);
    if outs.is_empty() { return Err("Das Plugin hat keinen Audioausgang".into()); }
    {
        let mut ain: Vec<SpeakerArrangement> = (0..ins.len()).map(|i| {
            let mut a: SpeakerArrangement = 0;
            unsafe { processor.getBusArrangement(BusDirections_::kInput as BusDirection, i as i32, &mut a); }
            a
        }).collect();
        let mut aout: Vec<SpeakerArrangement> = (0..outs.len()).map(|i| {
            let mut a: SpeakerArrangement = 0;
            unsafe { processor.getBusArrangement(BusDirections_::kOutput as BusDirection, i as i32, &mut a); }
            a
        }).collect();
        if let Some(a) = ain.first_mut() { *a = SpeakerArr::kStereo; }
        if let Some(a) = aout.first_mut() { *a = SpeakerArr::kStereo; }
        // rejection is allowed (e.g. mono instrument): afterwards we read the actual arrangement
        unsafe { processor.setBusArrangements(ain.as_mut_ptr(), ain.len() as i32, aout.as_mut_ptr(), aout.len() as i32); }
    }
    let mut in_buses = ins.clone();
    let mut out_buses = outs.clone();
    for (i, b) in in_buses.iter_mut().enumerate() { b.channels = arrangement_channels(&processor, BusDirections_::kInput as i32, i as i32).unwrap_or(b.channels); }
    for (i, b) in out_buses.iter_mut().enumerate() { b.channels = arrangement_channels(&processor, BusDirections_::kOutput as i32, i as i32).unwrap_or(b.channels); }
    unsafe {
        for i in 0..in_buses.len() { component.activateBus(MediaTypes_::kAudio as MediaType, BusDirections_::kInput as BusDirection, i as i32, (i == 0) as TBool); }
        for i in 0..out_buses.len() { component.activateBus(MediaTypes_::kAudio as MediaType, BusDirections_::kOutput as BusDirection, i as i32, (i == 0) as TBool); }
        if component.getBusCount(MediaTypes_::kEvent as MediaType, BusDirections_::kInput as BusDirection) > 0 {
            component.activateBus(MediaTypes_::kEvent as MediaType, BusDirections_::kInput as BusDirection, 0, 1);
        }
    }
    if unsafe { processor.canProcessSampleSize(SymbolicSampleSizes_::kSample32 as i32) } != kResultOk {
        return Err("Das Plugin kann keine 32-Bit-Gleitkommazahlen verarbeiten".into());
    }
    let mut setup = ProcessSetup {
        processMode: ProcessModes_::kRealtime as i32,
        symbolicSampleSize: SymbolicSampleSizes_::kSample32 as i32,
        maxSamplesPerBlock: max_block as i32,
        sampleRate: sr as f64,
    };
    ok(unsafe { processor.setupProcessing(&mut setup) }, "setupProcessing")?;

    let mut has_editor = false;
    if let Some(c) = &controller {
        let p = unsafe { c.createView(b"editor\0".as_ptr() as *const _) };
        if !p.is_null() { has_editor = true; drop(unsafe { ComPtr::from_raw(p) }); }
    }

    let plugin = Arc::new(Plugin {
        component, processor, controller, separate_controller: separate, comp_cp, ctrl_cp,
        _host: host, _handler: handler, frame, view: Mutex::new(None), shared, name: name.to_string(), vendor: vendor.to_string(),
        kind, in_buses, out_buses, has_editor, active: AtomicBool::new(false), ctl_lock: ReentrantMutex::new(()), module,
    });
    guard.disarm(); // from here on `Plugin::drop` cleans up
    let ctl = PluginControl { plugin: plugin.clone() };
    // restore state before processing runs
    if !st.state_b64.is_empty() {
        match crate::state_from_b64(&st.state_b64) {
            Ok(bytes) => { if let Err(e) = ctl.load_state(&bytes) { log::warn!("VST-Zustand nicht geladen: {e}"); } }
            Err(e) => log::warn!("VST-Zustand unlesbar: {e}"),
        }
    } else if !st.params.is_empty() {
        // only parameters the plugin knows (E-09): foreign IDs and NaN never reach third-party code
        let known: std::collections::HashSet<u32> = ctl.params().iter().map(|p| p.id).collect();
        for (id, v) in st.params.iter().take(MAX_RESTORE_PARAMS) { if known.contains(id) && v.is_finite() { ctl.set_param(*id, *v); } }
    }
    ok(unsafe { plugin.component.setActive(1) }, "setActive")?;
    plugin.active.store(true, Ordering::Relaxed);
    unsafe { plugin.processor.setProcessing(1); }
    let audio = PluginAudio::new(plugin.clone(), sr, max_block)?;
    Ok(VstLoaded { audio: Box::new(audio), control: Arc::new(ctl) })
}

fn arrangement_channels(p: &ComPtr<IAudioProcessor>, dir: i32, idx: i32) -> Option<usize> {
    let mut a: SpeakerArrangement = 0;
    if unsafe { p.getBusArrangement(dir as BusDirection, idx, &mut a) } != kResultOk { return None; }
    let n = a.count_ones() as usize;
    (n > 0).then_some(n.min(MAX_CH))
}

// ====================================================================================================================
// Audio side
// ====================================================================================================================

pub struct PluginAudio {
    plugin: Arc<Plugin>,
    events: ComWrapper<EventList>,
    events_ptr: ComPtr<IEventList>,
    events_out: ComWrapper<EventList>,
    events_out_ptr: ComPtr<IEventList>,
    pin: ComWrapper<ParamChanges>,
    pin_ptr: ComPtr<IParameterChanges>,
    pout: ComWrapper<ParamChanges>,
    pout_ptr: ComPtr<IParameterChanges>,
    in_bufs: Vec<Vec<f32>>,
    out_bufs: Vec<Vec<f32>>,
    in_ptrs: Vec<*mut f32>,
    out_ptrs: Vec<*mut f32>,
    in_bus: Vec<AudioBusBuffers>,
    out_bus: Vec<AudioBusBuffers>,
    ctx: ProcessContext,
    pending: Vec<(u32, f64)>,
    max_block: usize,
    sr: f64,
    latency: u32,
    tail: u32,
    bpm: f64,
    pos: i64,
    /// Parameter ID of the pitch-bend controller (`IMidiMapping`, controller 129) and the value still to be sent
    bend_param: Option<u32>,
    bend_pending: Option<f64>,
}
// SAFETY: only used in the audio thread; the raw pointers point into own Vec buffers that are never moved
unsafe impl Send for PluginAudio {}

/// VST3 standard range of the pitch wheel: ±2 semitones over the normalized value 0...1 (center 0.5)
pub const BEND_RANGE_SEMITONES: f32 = 2.0;
/// Semitones -> normalized pitch-bend value (clamped to 0...1)
pub fn bend_normalized(semitones: f32) -> f64 {
    if !semitones.is_finite() { return 0.5; }
    (0.5 + semitones as f64 / (2.0 * BEND_RANGE_SEMITONES as f64)).clamp(0.0, 1.0)
}
/// Parameter the plugin maps the MIDI controller "Pitch Bend" (129) to (bus 0, channel 0), if it supports `IMidiMapping`
fn pitch_bend_param(plugin: &Plugin) -> Option<u32> {
    let c = plugin.controller.as_ref()?;
    let m = c.cast::<IMidiMapping>()?;
    let mut id: ParamID = 0;
    let r = unsafe { m.getMidiControllerAssignment(0, 0, ControllerNumbers_::kPitchBend as CtrlNumber, &mut id) };
    (r == kResultOk).then_some(id)
}

impl PluginAudio {
    fn new(plugin: Arc<Plugin>, sr: f32, max_block: usize) -> Result<PluginAudio, String> {
        let main_in = plugin.in_buses.first().map_or(0, |b| b.channels);
        let main_out = plugin.out_buses.first().map_or(2, |b| b.channels).max(1);
        let in_bufs: Vec<Vec<f32>> = (0..main_in).map(|_| vec![0.0; max_block]).collect();
        let out_bufs: Vec<Vec<f32>> = (0..main_out).map(|_| vec![0.0; max_block]).collect();
        let events = ComWrapper::new(EventList::new(MAX_EVENTS, false));
        let events_out = ComWrapper::new(EventList::new(64, true));
        let pin = ComWrapper::new(ParamChanges::new(MAX_PARAMS_PER_BLOCK));
        let pout = ComWrapper::new(ParamChanges::new(MAX_PARAMS_PER_BLOCK));
        let mut a = PluginAudio {
            events_ptr: events.to_com_ptr::<IEventList>().ok_or("IEventList")?,
            events_out_ptr: events_out.to_com_ptr::<IEventList>().ok_or("IEventList")?,
            pin_ptr: pin.to_com_ptr::<IParameterChanges>().ok_or("IParameterChanges")?,
            pout_ptr: pout.to_com_ptr::<IParameterChanges>().ok_or("IParameterChanges")?,
            events, events_out, pin, pout,
            in_ptrs: vec![std::ptr::null_mut(); main_in],
            out_ptrs: vec![std::ptr::null_mut(); main_out],
            in_bufs, out_bufs,
            in_bus: vec![], out_bus: vec![],
            ctx: unsafe { std::mem::zeroed() },
            pending: Vec::with_capacity(128),
            max_block, sr: sr as f64,
            latency: unsafe { plugin.processor.getLatencySamples() },
            tail: unsafe { plugin.processor.getTailSamples() },
            bpm: 120.0, pos: 0,
            bend_param: pitch_bend_param(&plugin), bend_pending: None,
            plugin,
        };
        for (i, b) in a.in_bufs.iter_mut().enumerate() { a.in_ptrs[i] = b.as_mut_ptr(); }
        for (i, b) in a.out_bufs.iter_mut().enumerate() { a.out_ptrs[i] = b.as_mut_ptr(); }
        // bus fields: main bus with channels, other buses empty (numChannels 0)
        let mk = |n: usize, ptrs: &mut Vec<*mut f32>, main: bool| -> AudioBusBuffers {
            let mut b: AudioBusBuffers = unsafe { std::mem::zeroed() };
            if main { b.numChannels = n as i32; b.__field0.channelBuffers32 = ptrs.as_mut_ptr(); }
            b
        };
        for i in 0..a.plugin.in_buses.len() { let b = mk(main_in, &mut a.in_ptrs, i == 0 && main_in > 0); a.in_bus.push(b); }
        for i in 0..a.plugin.out_buses.len() { let b = mk(main_out, &mut a.out_ptrs, i == 0); a.out_bus.push(b); }
        a.ctx.sampleRate = a.sr;
        Ok(a)
    }
}

impl VstAudio for PluginAudio {
    fn process(&mut self, notes: &[VstNote], l: &mut [f32], r: &mut [f32]) {
        let n = l.len().min(r.len()).min(self.max_block);
        if n == 0 { return; }
        // parameter changes (UI, plugin interface, knobs a/b/c)
        self.pin.clear();
        self.pout.clear();
        while let Ok((id, v)) = self.plugin.shared.rx.try_recv() { self.pin.set(id, norm(v)); }
        for (id, v) in self.pending.drain(..) { self.pin.set(id, norm(v)); }
        if let (Some(id), Some(v)) = (self.bend_param, self.bend_pending.take()) { self.pin.set(id, v); }
        // notes
        self.events.clear();
        self.events_out.clear();
        for nt in notes {
            let mut e: Event = unsafe { std::mem::zeroed() };
            e.busIndex = 0;
            e.sampleOffset = (nt.offset as usize).min(n - 1) as i32;
            e.flags = Event_::EventFlags_::kIsLive as u16;
            if nt.on {
                e.r#type = Event_::EventTypes_::kNoteOnEvent as u16;
                e.__field0.noteOn = NoteOnEvent { channel: 0, pitch: nt.pitch as i16, tuning: nt.tuning, velocity: nt.velocity, length: 0, noteId: nt.id };
            } else {
                e.r#type = Event_::EventTypes_::kNoteOffEvent as u16;
                e.__field0.noteOff = NoteOffEvent { channel: 0, pitch: nt.pitch as i16, velocity: 0.0, noteId: nt.id, tuning: nt.tuning };
            }
            self.events.push(e);
        }
        for ch in self.out_bufs.iter_mut() { ch[..n].fill(0.0); }
        // clock
        let sec = self.pos as f64 / self.sr;
        // The bindgen constants are i32 (MSVC) or u32 (Linux) depending on the platform -> cast explicitly.
        self.ctx.state = (ProcessContext_::StatesAndFlags_::kPlaying as u32)
            | (ProcessContext_::StatesAndFlags_::kTempoValid as u32)
            | (ProcessContext_::StatesAndFlags_::kProjectTimeMusicValid as u32)
            | (ProcessContext_::StatesAndFlags_::kTimeSigValid as u32);
        self.ctx.projectTimeSamples = self.pos;
        self.ctx.projectTimeMusic = sec * self.bpm / 60.0;
        self.ctx.tempo = self.bpm;
        self.ctx.timeSigNumerator = 4;
        self.ctx.timeSigDenominator = 4;

        let mut data: ProcessData = unsafe { std::mem::zeroed() };
        data.processMode = ProcessModes_::kRealtime as i32;
        data.symbolicSampleSize = SymbolicSampleSizes_::kSample32 as i32;
        data.numSamples = n as i32;
        data.numInputs = self.in_bus.len() as i32;
        data.numOutputs = self.out_bus.len() as i32;
        data.inputs = if self.in_bus.is_empty() { std::ptr::null_mut() } else { self.in_bus.as_mut_ptr() };
        data.outputs = self.out_bus.as_mut_ptr();
        data.inputParameterChanges = self.pin_ptr.as_ptr();
        data.outputParameterChanges = self.pout_ptr.as_ptr();
        data.inputEvents = self.events_ptr.as_ptr();
        data.outputEvents = self.events_out_ptr.as_ptr();
        data.processContext = &mut self.ctx;
        let _ = unsafe { self.plugin.processor.process(&mut data) };
        self.pos += n as i64;

        // plugin output is foreign code: never let NaN/Inf and absurd levels into the mix (E-09)
        for (d, s) in l[..n].iter_mut().zip(&self.out_bufs[0][..n]) { *d = sane(*s); }
        let second = if self.out_bufs.len() > 1 { &self.out_bufs[1] } else { &self.out_bufs[0] };
        for (d, s) in r[..n].iter_mut().zip(&second[..n]) { *d = sane(*s); }
    }
    fn set_param(&mut self, id: u32, normalized: f64) {
        if self.pending.len() < self.pending.capacity() { self.pending.push((id, normalized)); }
    }
    fn latency_frames(&self) -> u32 { self.latency }
    fn pitch_bend(&mut self, semitones: f32) { if self.bend_param.is_some() { self.bend_pending = Some(bend_normalized(semitones)); } }
    fn tail_frames(&self) -> u32 { self.tail }
    fn set_transport(&mut self, bpm: f64, _playing: bool, pos_samples: i64) { self.bpm = bpm.clamp(20.0, 400.0); self.pos = pos_samples; }
}

// ====================================================================================================================
// Control side
// ====================================================================================================================

pub struct PluginControl { pub(crate) plugin: Arc<Plugin> }

const STATE_MAGIC: &[u8; 4] = b"PTV3";

/// State container: magic, version, component state, controller state
pub fn encode_state(comp: &[u8], ctrl: &[u8]) -> Vec<u8> {
    let mut v = Vec::with_capacity(13 + comp.len() + ctrl.len());
    v.extend_from_slice(STATE_MAGIC);
    v.push(1);
    v.extend_from_slice(&(comp.len() as u32).to_le_bytes());
    v.extend_from_slice(comp);
    v.extend_from_slice(&(ctrl.len() as u32).to_le_bytes());
    v.extend_from_slice(ctrl);
    v
}
/// Counterpart to `encode_state`; data without magic is treated as plain component state
pub fn decode_state(b: &[u8]) -> (Vec<u8>, Vec<u8>) {
    if b.len() < 9 || &b[..4] != STATE_MAGIC { return (b.to_vec(), vec![]); }
    // checked_*: on 32-bit targets (armv7, i686) `9 + cl` would otherwise overflow with a made-up length (E-11)
    let rd = |o: usize| -> Option<usize> { let e = o.checked_add(4)?; b.get(o..e).map(|x| u32::from_le_bytes([x[0], x[1], x[2], x[3]]) as usize) };
    let Some(cl) = rd(5) else { return (vec![], vec![]) };
    let comp = 9usize.checked_add(cl).and_then(|e| b.get(9..e)).map(|x| x.to_vec()).unwrap_or_default();
    let ctrl = 9usize.checked_add(cl).and_then(|o| rd(o).and_then(|n| { let s = o.checked_add(4)?; let e = s.checked_add(n)?; b.get(s..e) })).map(|x| x.to_vec()).unwrap_or_default();
    (comp, ctrl)
}

impl VstControl for PluginControl {
    fn name(&self) -> String { self.plugin.name.clone() }
    fn vendor(&self) -> String { self.plugin.vendor.clone() }

    fn save_state(&self) -> Result<Vec<u8>, String> {
        let p = &self.plugin;
        let _g = p.ctl_lock.lock();
        let cs = ComWrapper::new(MemStream::empty());
        let cp = cs.to_com_ptr::<IBStream>().ok_or("Stream")?;
        let r = unsafe { p.component.getState(cp.as_ptr()) };
        if r != kResultOk { return Err(format!("Komponentenzustand nicht lesbar (Code {r})")); }
        let mut ctrl = vec![];
        if let (true, Some(c)) = (p.separate_controller, &p.controller) {
            let ks = ComWrapper::new(MemStream::empty());
            let kp = ks.to_com_ptr::<IBStream>().ok_or("Stream")?;
            if unsafe { c.getState(kp.as_ptr()) } == kResultOk { ctrl = ks.bytes(); }
        }
        Ok(encode_state(&cs.bytes(), &ctrl))
    }

    fn load_state(&self, bytes: &[u8]) -> Result<(), String> {
        let p = &self.plugin;
        let _g = p.ctl_lock.lock();
        if bytes.is_empty() { return Err("Leerer Zustand".into()); }
        // plugins without their own state return an empty container: valid, nothing to do
        let (comp, ctrl) = decode_state(bytes);
        if !comp.is_empty() {
            let s = ComWrapper::new(MemStream::from_bytes(&comp));
            let sp = s.to_com_ptr::<IBStream>().ok_or("Stream")?;
            let r = unsafe { p.component.setState(sp.as_ptr()) };
            if r != kResultOk && r != kNotImplemented { return Err(format!("Komponentenzustand abgelehnt (Code {r})")); }
            if let Some(c) = &p.controller {
                let s2 = ComWrapper::new(MemStream::from_bytes(&comp));
                let sp2 = s2.to_com_ptr::<IBStream>().ok_or("Stream")?;
                unsafe { c.setComponentState(sp2.as_ptr()); }
            }
        }
        if !ctrl.is_empty() {
            if let (true, Some(c)) = (p.separate_controller, &p.controller) {
                let s = ComWrapper::new(MemStream::from_bytes(&ctrl));
                let sp = s.to_com_ptr::<IBStream>().ok_or("Stream")?;
                unsafe { c.setState(sp.as_ptr()); }
            }
        }
        Ok(())
    }

    fn params(&self) -> Vec<VstParamInfo> {
        let Some(c) = &self.plugin.controller else { return vec![] };
        let _g = self.plugin.ctl_lock.lock();
        let n = unsafe { c.getParameterCount() }.max(0);
        let mut out = Vec::new();
        for i in 0..n {
            let mut pi: ParameterInfo = unsafe { std::mem::zeroed() };
            if unsafe { c.getParameterInfo(i, &mut pi) } != kResultOk { continue; }
            let hidden = pi.flags & (ParameterInfo_::ParameterFlags_::kIsHidden as i32) != 0;
            let ro = pi.flags & (ParameterInfo_::ParameterFlags_::kIsReadOnly as i32) != 0;
            let prog = pi.flags & (ParameterInfo_::ParameterFlags_::kIsProgramChange as i32) != 0;
            if hidden || prog { continue; }
            out.push(VstParamInfo { id: pi.id, title: wstr(&pi.title), units: wstr(&pi.units), default_normalized: pi.defaultNormalizedValue, step_count: pi.stepCount, read_only: ro });
        }
        out
    }
    fn param_value(&self, id: u32) -> f64 { let _g = self.plugin.ctl_lock.lock(); self.plugin.controller.as_ref().map_or(0.0, |c| unsafe { c.getParamNormalized(id) }) }
    fn set_param(&self, id: u32, normalized: f64) {
        if !normalized.is_finite() { return; }
        let _g = self.plugin.ctl_lock.lock();
        let v = normalized.clamp(0.0, 1.0);
        if let Some(c) = &self.plugin.controller { unsafe { c.setParamNormalized(id, v); } }
        let _ = self.plugin.shared.tx.try_send((id, v));
    }
    fn param_text(&self, id: u32, normalized: f64) -> String {
        let Some(c) = &self.plugin.controller else { return String::new() };
        let _g = self.plugin.ctl_lock.lock();
        let normalized = norm(normalized);
        let mut s: String128 = [0; 128];
        if unsafe { c.getParamStringByValue(id, normalized, &mut s) } == kResultOk { wstr(&s) } else { format!("{normalized:.2}") }
    }
    fn has_editor(&self) -> bool { self.plugin.has_editor }

    #[allow(unused_variables)]
    fn attach_editor(&self, parent: usize) -> Result<(u32, u32), String> {
        let _g = self.plugin.ctl_lock.lock();
        #[cfg(feature = "editor")]
        { return crate::editor::attach(&self.plugin, parent); }
        #[cfg(not(feature = "editor"))]
        { Err("Editor-Unterstützung ist nicht eingebaut (Feature `editor` von pt-vst)".into()) }
    }
    fn detach_editor(&self) {
        let _g = self.plugin.ctl_lock.lock();
        #[cfg(feature = "editor")]
        crate::editor::detach(&self.plugin);
    }
    fn take_editor_resize(&self) -> Option<(u32, u32)> { self.plugin.shared.resize.lock().take() }
    fn editor_size_applied(&self, w: u32, h: u32) {
        let _g = self.plugin.ctl_lock.lock();
        let view = self.plugin.view.lock().clone();
        if let Some(v) = view {
            let mut r = ViewRect { left: 0, top: 0, right: w as i32, bottom: h as i32 };
            unsafe { v.onSize(&mut r); }
        }
    }
}

#[allow(dead_code)]
fn _unused(_: *mut c_void) {}

#[cfg(test)]
mod bend_tests {
    use super::bend_normalized;
    #[test] fn bend_maps_to_normalized_range() {
        assert!((bend_normalized(0.0) - 0.5).abs() < 1e-9);
        assert!((bend_normalized(2.0) - 1.0).abs() < 1e-9);
        assert!((bend_normalized(-2.0)).abs() < 1e-9);
        assert!((bend_normalized(1.0) - 0.75).abs() < 1e-9);
        assert_eq!(bend_normalized(30.0), 1.0, "über dem Bereich begrenzt");
        assert_eq!(bend_normalized(f32::NAN), 0.5);
    }
}

#[cfg(test)]
mod security_tests {
    use super::*;
    #[test]
    fn nan_und_riesige_werte_erreichen_das_plugin_nie() {
        assert_eq!(norm(f64::NAN), 0.0);
        assert_eq!(norm(f64::INFINITY), 0.0);
        assert_eq!(norm(-5.0), 0.0);
        assert_eq!(norm(7.0), 1.0);
        assert_eq!(norm(0.25), 0.25);
        assert_eq!(sane(f32::NAN), 0.0);
        assert_eq!(sane(f32::NEG_INFINITY), 0.0);
        assert_eq!(sane(1e30), OUT_LIMIT);
        assert_eq!(sane(-1e30), -OUT_LIMIT);
        assert_eq!(sane(0.5), 0.5);
    }
    #[test]
    fn zustandscontainer_mit_erfundenen_laengen_ist_harmlos() {
        let mut b = STATE_MAGIC.to_vec();
        b.push(1);
        b.extend_from_slice(&u32::MAX.to_le_bytes());
        b.extend_from_slice(&[1, 2, 3]);
        assert_eq!(decode_state(&b), (vec![], vec![]));
        let ok = encode_state(&[1, 2], &[3]);
        assert_eq!(decode_state(&ok), (vec![1, 2], vec![3]));
        // component length is correct, controller length is not
        let mut c = encode_state(&[9, 9], &[]);
        let n = c.len();
        c[n - 4..].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(decode_state(&c), (vec![9, 9], vec![]));
    }
}
