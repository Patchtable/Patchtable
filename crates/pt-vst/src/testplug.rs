//! Built-in test plugin (tests only): a small sine synthesizer as real VST3 classes (component + separate
//! controller + factory), written with the same `vst3` interfaces that real plugins offer. This lets the
//! whole host path (factory -> instances -> buses -> events -> parameters -> state -> process) run without installed plugins.
use crate::module::Module;
use crate::util::*;
use std::ffi::{c_char, c_void};
use std::slice;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::Mutex;
use vst3::Steinberg::Vst::*;
use vst3::Steinberg::*;
use vst3::{uid, Class, ComPtr, ComRef, ComWrapper};

pub const PROC_CID: TUID = uid(0x7A11_0001, 0x5E57_0002, 0x0000_0003, 0x0000_0004);
pub const CTRL_CID: TUID = uid(0x7A11_0001, 0x5E57_0002, 0x0000_0003, 0x0000_0005);
pub const NAME: &str = "PT Testsynth";
/// counts `terminate` calls of the components (checks orderly teardown)
pub static TERMINATED: AtomicI32 = AtomicI32::new(0);

struct Inner { voices: Vec<(i16, i32, f64, f32)>, gain: f64, sr: f64 }
pub struct TestProc { inner: Mutex<Inner> }
impl TestProc { fn new() -> Self { TestProc { inner: Mutex::new(Inner { voices: vec![], gain: 0.5, sr: 44100.0 }) } } }
impl Class for TestProc { type Interfaces = (IComponent, IAudioProcessor, IProcessContextRequirements); }

impl IPluginBaseTrait for TestProc {
    unsafe fn initialize(&self, ctx: *mut FUnknown) -> tresult { if ctx.is_null() { kInvalidArgument } else { kResultOk } }
    unsafe fn terminate(&self) -> tresult { TERMINATED.fetch_add(1, Ordering::SeqCst); kResultOk }
}
impl IComponentTrait for TestProc {
    unsafe fn getControllerClassId(&self, id: *mut TUID) -> tresult { *id = CTRL_CID; kResultOk }
    unsafe fn setIoMode(&self, _m: IoMode) -> tresult { kResultOk }
    unsafe fn getBusCount(&self, media: MediaType, dir: BusDirection) -> i32 {
        match (media as MediaTypes, dir as BusDirections) {
            (MediaTypes_::kAudio, BusDirections_::kOutput) => 1,
            (MediaTypes_::kEvent, BusDirections_::kInput) => 1,
            _ => 0,
        }
    }
    unsafe fn getBusInfo(&self, media: MediaType, dir: BusDirection, index: i32, bus: *mut BusInfo) -> tresult {
        if index != 0 { return kInvalidArgument; }
        let b = &mut *bus;
        b.mediaType = media;
        b.direction = dir;
        b.busType = BusTypes_::kMain as BusType;
        b.flags = BusInfo_::BusFlags_::kDefaultActive as u32;
        match (media as MediaTypes, dir as BusDirections) {
            (MediaTypes_::kAudio, BusDirections_::kOutput) => { b.channelCount = 2; copy_wstr("Out", &mut b.name); kResultOk }
            (MediaTypes_::kEvent, BusDirections_::kInput) => { b.channelCount = 1; copy_wstr("Noten", &mut b.name); kResultOk }
            _ => kInvalidArgument,
        }
    }
    unsafe fn getRoutingInfo(&self, _a: *mut RoutingInfo, _b: *mut RoutingInfo) -> tresult { kNotImplemented }
    unsafe fn activateBus(&self, _m: MediaType, _d: BusDirection, _i: i32, _s: TBool) -> tresult { kResultOk }
    unsafe fn setActive(&self, _s: TBool) -> tresult { kResultOk }
    unsafe fn setState(&self, state: *mut IBStream) -> tresult {
        let s = ComRef::from_raw(state).unwrap();
        let mut b = [0u8; 8];
        let mut n = 0;
        s.read(b.as_mut_ptr() as *mut c_void, 8, &mut n);
        if n == 8 { self.inner.lock().unwrap().gain = f64::from_le_bytes(b); }
        kResultOk
    }
    unsafe fn getState(&self, state: *mut IBStream) -> tresult {
        let s = ComRef::from_raw(state).unwrap();
        let mut b = self.inner.lock().unwrap().gain.to_le_bytes();
        let mut n = 0;
        s.write(b.as_mut_ptr() as *mut c_void, 8, &mut n);
        kResultOk
    }
}
impl IAudioProcessorTrait for TestProc {
    unsafe fn setBusArrangements(&self, _i: *mut SpeakerArrangement, ni: i32, o: *mut SpeakerArrangement, no: i32) -> tresult {
        if ni == 0 && no == 1 && *o == SpeakerArr::kStereo { kResultTrue } else { kResultFalse }
    }
    unsafe fn getBusArrangement(&self, dir: BusDirection, index: i32, arr: *mut SpeakerArrangement) -> tresult {
        if dir as BusDirections == BusDirections_::kOutput && index == 0 { *arr = SpeakerArr::kStereo; kResultOk } else { kInvalidArgument }
    }
    unsafe fn canProcessSampleSize(&self, s: i32) -> tresult { if s as SymbolicSampleSizes == SymbolicSampleSizes_::kSample32 { kResultOk } else { kNotImplemented } }
    unsafe fn getLatencySamples(&self) -> u32 { 0 }
    unsafe fn setupProcessing(&self, setup: *mut ProcessSetup) -> tresult { self.inner.lock().unwrap().sr = (*setup).sampleRate; kResultOk }
    unsafe fn setProcessing(&self, _s: TBool) -> tresult { kResultOk }
    unsafe fn process(&self, data: *mut ProcessData) -> tresult {
        let d = &*data;
        let n = d.numSamples as usize;
        let mut st = self.inner.lock().unwrap();
        if let Some(pc) = ComRef::from_raw(d.inputParameterChanges) {
            for i in 0..pc.getParameterCount() {
                if let Some(q) = ComRef::from_raw(pc.getParameterData(i)) {
                    let pts = q.getPointCount();
                    if pts > 0 && q.getParameterId() == 7 {
                        let (mut off, mut v) = (0, 0.0);
                        q.getPoint(pts - 1, &mut off, &mut v);
                        st.gain = v;
                    }
                }
            }
        }
        let mut evs: Vec<Event> = vec![];
        if let Some(el) = ComRef::from_raw(d.inputEvents) {
            for i in 0..el.getEventCount() {
                let mut e: Event = std::mem::zeroed();
                if el.getEvent(i, &mut e) == kResultOk { evs.push(e); }
            }
        }
        if d.numOutputs < 1 { return kResultFalse; }
        let out = &*d.outputs;
        if out.numChannels != 2 { return kResultFalse; }
        let chans = slice::from_raw_parts(out.__field0.channelBuffers32, 2);
        let (l, r) = (slice::from_raw_parts_mut(chans[0], n), slice::from_raw_parts_mut(chans[1], n));
        let sr = st.sr;
        for i in 0..n {
            for e in evs.iter().filter(|e| e.sampleOffset as usize == i) {
                if e.r#type == Event_::EventTypes_::kNoteOnEvent as u16 {
                    let no = e.__field0.noteOn;
                    st.voices.push((no.pitch, no.noteId, 0.0, no.velocity));
                } else if e.r#type == Event_::EventTypes_::kNoteOffEvent as u16 {
                    let id = e.__field0.noteOff.noteId;
                    let pitch = e.__field0.noteOff.pitch;
                    st.voices.retain(|v| v.1 != id && !(id == 0 && v.0 == pitch));
                }
            }
            let g = st.gain * 2.0;
            let mut s = 0.0f64;
            for v in st.voices.iter_mut() {
                let f = 440.0 * 2f64.powf((v.0 as f64 - 69.0) / 12.0);
                v.2 += f / sr;
                s += (v.2 * std::f64::consts::TAU).sin() * 0.4 * v.3 as f64;
            }
            l[i] = (s * g) as f32;
            r[i] = (s * g) as f32;
        }
        kResultOk
    }
    unsafe fn getTailSamples(&self) -> u32 { 0 }
}
impl IProcessContextRequirementsTrait for TestProc { unsafe fn getProcessContextRequirements(&self) -> u32 { 0 } }

pub struct TestCtrl { gain: Mutex<f64>, tune: Mutex<f64> }
impl Class for TestCtrl { type Interfaces = (IEditController,); }
impl IPluginBaseTrait for TestCtrl {
    unsafe fn initialize(&self, _c: *mut FUnknown) -> tresult { kResultOk }
    unsafe fn terminate(&self) -> tresult { kResultOk }
}
impl IEditControllerTrait for TestCtrl {
    unsafe fn setComponentState(&self, state: *mut IBStream) -> tresult {
        let s = ComRef::from_raw(state).unwrap();
        let mut b = [0u8; 8];
        let mut n = 0;
        s.read(b.as_mut_ptr() as *mut c_void, 8, &mut n);
        if n == 8 { *self.gain.lock().unwrap() = f64::from_le_bytes(b); }
        kResultOk
    }
    unsafe fn setState(&self, state: *mut IBStream) -> tresult {
        let s = ComRef::from_raw(state).unwrap();
        let mut b = [0u8; 8];
        let mut n = 0;
        s.read(b.as_mut_ptr() as *mut c_void, 8, &mut n);
        if n == 8 { *self.tune.lock().unwrap() = f64::from_le_bytes(b); }
        kResultOk
    }
    unsafe fn getState(&self, state: *mut IBStream) -> tresult {
        let s = ComRef::from_raw(state).unwrap();
        let mut b = self.tune.lock().unwrap().to_le_bytes();
        let mut n = 0;
        s.write(b.as_mut_ptr() as *mut c_void, 8, &mut n);
        kResultOk
    }
    unsafe fn getParameterCount(&self) -> i32 { 2 }
    unsafe fn getParameterInfo(&self, i: i32, info: *mut ParameterInfo) -> tresult {
        let p = &mut *info;
        match i {
            0 => { p.id = 7; copy_wstr("Gain", &mut p.title); copy_wstr("dB", &mut p.units); p.stepCount = 0; p.defaultNormalizedValue = 0.5; p.flags = 1; kResultOk }
            1 => { p.id = 9; copy_wstr("Tune", &mut p.title); copy_wstr("", &mut p.units); p.stepCount = 0; p.defaultNormalizedValue = 0.5; p.flags = 1; kResultOk }
            _ => kInvalidArgument,
        }
    }
    unsafe fn getParamStringByValue(&self, _id: u32, v: f64, s: *mut String128) -> tresult { copy_wstr(&format!("{:.1} dB", (v * 2.0).max(1e-6).log10() * 20.0), &mut *s); kResultOk }
    unsafe fn getParamValueByString(&self, _id: u32, _s: *mut TChar, _v: *mut f64) -> tresult { kNotImplemented }
    unsafe fn normalizedParamToPlain(&self, _id: u32, v: f64) -> f64 { v }
    unsafe fn plainParamToNormalized(&self, _id: u32, v: f64) -> f64 { v }
    unsafe fn getParamNormalized(&self, id: u32) -> f64 { match id { 7 => *self.gain.lock().unwrap(), 9 => *self.tune.lock().unwrap(), _ => 0.0 } }
    unsafe fn setParamNormalized(&self, id: u32, v: f64) -> tresult {
        match id { 7 => *self.gain.lock().unwrap() = v, 9 => *self.tune.lock().unwrap() = v, _ => return kInvalidArgument }
        kResultOk
    }
    unsafe fn setComponentHandler(&self, _h: *mut IComponentHandler) -> tresult { kResultOk }
    unsafe fn createView(&self, _n: *const c_char) -> *mut IPlugView { std::ptr::null_mut() }
}

pub struct Factory;
impl Class for Factory { type Interfaces = (IPluginFactory, IPluginFactory2); }
impl IPluginFactoryTrait for Factory {
    unsafe fn getFactoryInfo(&self, info: *mut PFactoryInfo) -> tresult {
        let i = &mut *info;
        copy_cstr("Testfirma", &mut i.vendor);
        copy_cstr("https://example.invalid", &mut i.url);
        copy_cstr("test@example.invalid", &mut i.email);
        i.flags = PFactoryInfo_::FactoryFlags_::kUnicode as i32;
        kResultOk
    }
    unsafe fn countClasses(&self) -> i32 { 2 }
    unsafe fn getClassInfo(&self, index: i32, info: *mut PClassInfo) -> tresult {
        let i = &mut *info;
        i.cardinality = PClassInfo_::ClassCardinality_::kManyInstances as i32;
        copy_cstr(NAME, &mut i.name);
        match index {
            0 => { i.cid = PROC_CID; copy_cstr("Audio Module Class", &mut i.category); kResultOk }
            1 => { i.cid = CTRL_CID; copy_cstr("Component Controller Class", &mut i.category); kResultOk }
            _ => kInvalidArgument,
        }
    }
    unsafe fn createInstance(&self, cid: FIDString, iid: FIDString, obj: *mut *mut c_void) -> tresult {
        let unk = match *(cid as *const TUID) {
            PROC_CID => ComWrapper::new(TestProc::new()).to_com_ptr::<FUnknown>(),
            CTRL_CID => ComWrapper::new(TestCtrl { gain: Mutex::new(0.5), tune: Mutex::new(0.5) }).to_com_ptr::<FUnknown>(),
            _ => None,
        };
        match unk { Some(u) => { let p = u.as_ptr(); ((*(*p).vtbl).queryInterface)(p, iid as *mut TUID, obj) } None => kInvalidArgument }
    }
}
impl IPluginFactory2Trait for Factory {
    unsafe fn getClassInfo2(&self, index: i32, info: *mut PClassInfo2) -> tresult {
        let i = &mut *info;
        i.cardinality = PClassInfo_::ClassCardinality_::kManyInstances as i32;
        copy_cstr(NAME, &mut i.name);
        copy_cstr("Testfirma GmbH", &mut i.vendor);
        copy_cstr("1.2.3", &mut i.version);
        match index {
            0 => { i.cid = PROC_CID; copy_cstr("Audio Module Class", &mut i.category); copy_cstr("Instrument|Synth", &mut i.subCategories); kResultOk }
            1 => { i.cid = CTRL_CID; copy_cstr("Component Controller Class", &mut i.category); kResultOk }
            _ => kInvalidArgument,
        }
    }
}

/// Module without a library that provides the test factory
pub fn test_module() -> Module {
    let f: ComPtr<IPluginFactory> = ComWrapper::new(Factory).to_com_ptr::<IPluginFactory>().unwrap();
    Module::from_factory(f)
}

// ====================================================================================================================
#[cfg(test)]
mod tests {
    use super::*;
    use crate::module::PluginKind;
    use crate::plugin::{self, decode_state, encode_state};
    use pt_audio::voices::vst::{VstLoaded, VstNote};
    use pt_core::VstState;

    fn load() -> VstLoaded {
        let m = test_module();
        let c = m.classes()[0].clone();
        plugin::load_from_module(m, &hex_to_tuid(&c.class_id).unwrap(), &c.name, &c.vendor, c.kind, &VstState::default(), 48000.0, 512).unwrap()
    }
    fn note(offset: u32, on: bool, pitch: u8, id: i32) -> VstNote { VstNote { offset, on, pitch, velocity: 1.0, tuning: 0.0, id } }
    fn run(l: &mut VstLoaded, notes: &[VstNote], n: usize) -> (Vec<f32>, Vec<f32>) {
        let (mut a, mut b) = (vec![0.0; n], vec![0.0; n]);
        l.audio.process(notes, &mut a, &mut b);
        (a, b)
    }
    fn rms(x: &[f32]) -> f32 { (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt() }

    #[test]
    fn lists_classes_with_kind_and_vendor() {
        let m = test_module();
        let c = m.classes();
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].name, NAME);
        assert_eq!(c[0].vendor, "Testfirma GmbH");
        assert_eq!(c[0].kind, PluginKind::Instrument);
        assert_eq!(c[0].subcategories, "Instrument|Synth");
        assert_eq!(hex_to_tuid(&c[0].class_id), Some(PROC_CID));
        assert_eq!(m.vendor(), "Testfirma");
    }

    #[test]
    fn plays_notes_with_offsets_and_note_off() {
        let mut p = load();
        assert!(p.control.params().len() == 2 && p.control.name() == NAME);
        let (l, r) = run(&mut p, &[note(100, true, 69, 1), note(400, false, 69, 1)], 512);
        assert!(l[..100].iter().all(|x| *x == 0.0), "vor dem Einsatz Stille");
        assert!(rms(&l[100..400]) > 0.1);
        assert_eq!(l[100..400], r[100..400]);
        assert!(l[401..].iter().all(|x| *x == 0.0), "nach Note-Off Stille");
        // frequency: 440 Hz over 300 frames at 48 kHz ≈ 2.75 periods
        let zc = l[100..400].windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count();
        assert!((2..=3).contains(&zc), "{zc}");
        // time continues across blocks (phase is not restarted)
        let (l2, _) = run(&mut p, &[note(0, true, 81, 2)], 480);
        let zc2 = l2.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count();
        assert!((8..=9).contains(&zc2), "880 Hz → 8,8 Perioden in 480 Frames: {zc2}");
    }

    #[test]
    fn parameters_reach_processor_and_controller() {
        let mut p = load();
        let ps = p.control.params();
        assert_eq!(ps[0].id, 7);
        assert_eq!(ps[0].title, "Gain");
        assert!((ps[0].default_normalized - 0.5).abs() < 1e-9);
        let (l, _) = run(&mut p, &[note(0, true, 69, 1)], 256);
        let base = rms(&l);
        p.control.set_param(7, 0.25); // half level
        assert!((p.control.param_value(7) - 0.25).abs() < 1e-9);
        let (l, _) = run(&mut p, &[], 256);
        assert!((rms(&l) / base - 0.5).abs() < 0.08, "{}", rms(&l) / base);
        // path of control a/b/c: VstAudio::set_param
        p.audio.set_param(7, 0.5);
        let (l, _) = run(&mut p, &[], 256);
        assert!((rms(&l) / base - 1.0).abs() < 0.08);
        assert!(p.control.param_text(7, 0.5).contains("dB"));
    }

    #[test]
    fn state_roundtrip_through_container_and_b64() {
        let mut a = load();
        a.control.set_param(7, 0.125);
        a.control.set_param(9, 0.75);
        run(&mut a, &[], 64); // parameter changes reach the processor (as in operation) with the next block
        let bytes = a.control.save_state().unwrap();
        assert_eq!(&bytes[..4], b"PTV3");
        let (comp, ctrl) = decode_state(&bytes);
        assert_eq!(comp.len(), 8);
        assert_eq!(ctrl.len(), 8);
        assert_eq!(encode_state(&comp, &ctrl), bytes);
        // new instance from the saved state (as when opening a table)
        let st = VstState { state_b64: crate::state_to_b64(&bytes), ..Default::default() };
        let m = test_module();
        let c = m.classes()[0].clone();
        let mut b = plugin::load_from_module(m, &hex_to_tuid(&c.class_id).unwrap(), &c.name, &c.vendor, c.kind, &st, 48000.0, 512).unwrap();
        assert!((b.control.param_value(7) - 0.125).abs() < 1e-9);
        assert!((b.control.param_value(9) - 0.75).abs() < 1e-9);
        let (l, _) = run(&mut b, &[note(0, true, 69, 1)], 256);
        let (l0, _) = run(&mut load(), &[note(0, true, 69, 1)], 256);
        assert!(rms(&l) < 0.4 * rms(&l0), "Gain 0.125 statt 0.5 muss deutlich leiser sein");
        // garbage state: error instead of a crash
        assert!(b.control.load_state(&[]).is_err());
        decode_state(&[b'P', b'T', b'V', b'3', 1, 255, 255, 255, 255]);
    }

    #[test]
    fn long_blocks_and_stress_are_finite() {
        let mut p = load();
        for i in 0..200 {
            let notes = [note((i * 7 % 128) as u32, true, 40 + (i % 40) as u8, i as i32 + 1), note(300, false, 40 + (i % 40) as u8, i as i32 + 1)];
            let (l, r) = run(&mut p, &notes, 512);
            assert!(l.iter().chain(r.iter()).all(|x| x.is_finite() && x.abs() < 5.0));
        }
    }

    #[test]
    fn teardown_calls_terminate() {
        let before = TERMINATED.load(Ordering::SeqCst);
        drop(load());
        assert!(TERMINATED.load(Ordering::SeqCst) > before);
    }

    #[test]
    fn engine_integration_via_registered_factory() {
        use pt_audio::api::{Ctx, NoteEvent, Params, Source};
        use pt_audio::voices::vst::{self, VstSource, VstStatus};
        vst::register_vst_factory(std::sync::Arc::new(|st: &VstState, sr, mb| {
            if st.path.contains("fehler") { return Err("kaputt".into()); }
            let m = test_module();
            let c = m.classes()[0].clone();
            plugin::load_from_module(m, &hex_to_tuid(&c.class_id).unwrap(), &c.name, &c.vendor, c.kind, st, sr, mb)
        }));
        let mut scene = pt_core::Scene::default();
        let id = scene.add_puck("vst", 0.0, 0.0);
        scene.puck_mut(id).unwrap().vst = Some(VstState { path: "/x/test.vst3".into(), class_id: "AA".into(), name: NAME.into(), ..Default::default() });
        vst::sync_scene(&scene, 48000.0, 512);
        for _ in 0..300 { if vst::status(id) == VstStatus::Ready { break; } std::thread::sleep(std::time::Duration::from_millis(10)); }
        assert_eq!(vst::status(id), VstStatus::Ready);
        let pk = scene.puck(id).unwrap().clone();
        let ctx = Ctx { sr: 48000.0, bpm: 120.0, step_secs: 0.125, key: 0, scale: "minor".into(), prog_shift: 0, bar: 0, step_global: 0, playing: true, rng: 1 };
        let p = Params { a: 0.3, b: 0.5, c: 0.5, level: 0.8 };
        let mut s = VstSource::new(48000.0);
        s.render(&ctx, &pk, &p, &mut vec![0.0; 8], &mut vec![0.0; 8]); // adopt plugin
        s.trigger(&ctx, &pk, &p, &NoteEvent { offset: 10, step: Some(0), note: 69.0, velocity: 1.0, accent: false, slide: false, hold_frames: 2000, ratchet: (0, 1), off: false });
        let mut out = vec![];
        for _ in 0..24 { let (mut l, mut r) = (vec![0.0; 256], vec![0.0; 256]); s.render(&ctx, &pk, &p, &mut l, &mut r); out.extend(l); }
        assert!(out[..10].iter().all(|x| *x == 0.0));
        assert!(rms(&out[100..1900]) > 0.05);
        assert!(out[2100..].iter().all(|x| *x == 0.0), "Note-Off nach hold_frames");
        // save state -> model
        let st = crate::snapshot_state(id, scene.puck(id).unwrap().vst.as_ref().unwrap()).unwrap();
        assert!(!st.state_b64.is_empty() && st.params.contains_key(&7));
        // parameter via control a (ex.vst_a = 7)
        let mut pk2 = pk.clone();
        pk2.ex.insert("vst_a".into(), serde_json::json!(7));
        let loud = Params { a: 1.0, ..p };
        s.trigger(&ctx, &pk2, &loud, &NoteEvent { offset: 0, step: Some(1), note: 69.0, velocity: 1.0, accent: false, slide: false, hold_frames: 2000, ratchet: (0, 1), off: false });
        let (mut l, mut r) = (vec![0.0; 256], vec![0.0; 256]);
        s.render(&ctx, &pk2, &loud, &mut l, &mut r);
        assert!(rms(&l) > 1.5 * rms(&out[100..1900]), "Gain 1.0 gegenüber 0.5");
    }
}
