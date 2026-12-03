//! MIDI hub: inputs (midir) → `pt_audio::midi::Router` → play aids (chord mode, hold, arpeggio) → engine.
//! Note recording runs through events to the interface (it owns the table). The computer piano uses the same path.
use crate::play::{self, ArpDir, ArpRate, ChordShape, PlayMode};
use crossbeam_like::{channel, Receiver, Sender};
use parking_lot::Mutex;
#[cfg(target_os = "android")]
use pt_audio::midi_backend as midir; // Android: no midir
use pt_audio::device::EngineHandle;
use pt_audio::api::ModKind;
use pt_audio::midi::{self, apply, ClockIn, ClockOut, MidiMsg, MpeMode, Out, Router, UiAction};
use pt_core::automation::Param;
use pt_core::midimap::{MidiAction, MidiMap};
use pt_core::{PuckId, Scene};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, Instant};

mod crossbeam_like {
    pub use std::sync::mpsc::{channel, Receiver, Sender};
}

#[derive(Debug, Clone)]
pub enum HubEvent {
    Ui(UiAction),
    /// note for note recording (raw input, not the arpeggio output)
    Note { puck: PuckId, ty: String, note: u8, vel: f32, step: i64, playing: bool },
    /// control moved by a controller (value in the range of the control)
    Param { puck: PuckId, key: &'static str, v: f32 },
    /// key pressed in the key range: root 0–11
    Key(u8),
    /// detected chord name of the held keys
    Chord(Option<String>),
}

struct PlayState {
    mode: PlayMode, dir: ArpDir, rate: ArpRate, shape: ChordShape,
    key: i32, scale: String, bpm: f32,
    types: HashMap<PuckId, String>,
    down: Vec<(PuckId, u8, f32)>,
    sounding: HashMap<(PuckId, u8), Vec<u8>>,
    latched: Vec<(PuckId, u8)>,
    arp_count: u64, arp_next: Option<Instant>,
    pending_off: Vec<(Instant, PuckId, u8)>,
    rec: bool,
}

struct Shared {
    router: Mutex<Router>,
    play: Mutex<PlayState>,
    handle: EngineHandle,
    tx: Sender<HubEvent>,
    stop: AtomicBool,
    /// learned mapping waits to be taken over into the scene
    learned: AtomicBool,
    /// CC numbers of the follow controls (edge, outer ring, 3rd control, level): turn the selected puck
    follow: Mutex<[Option<u8>; 4]>,
    /// key by key: keys below this note or this channel (0–15) set the key instead of sounding
    zone: Mutex<(Option<u8>, Option<u8>)>,
    follow_mode: Mutex<crate::settings::FollowMode>,
}

pub struct MidiHub {
    sh: Arc<Shared>,
    pub rx: Receiver<HubEvent>,
    inputs: Vec<(String, midir::MidiInputConnection<()>)>,
    clock_out: Option<ClockOut>,
    notes_out: Option<crate::notes_out::NotesOut>,
    th: Option<std::thread::JoinHandle<()>>,
}

impl Shared {
    fn send(&self, e: HubEvent) { let _ = self.tx.send(e); }

    fn process(&self, outs: Vec<Out>) {
        for o in outs {
            match o {
                Out::NoteOn { puck, note, vel } => self.note_in(puck, note, vel),
                Out::NoteOff { puck, note } => self.note_out(puck, note),
                Out::Modulate { puck, note, kind, value } => self.modulate(puck, note, kind, value),
                other => { if let Out::SetParam { puck, key, v } = &other { self.send(HubEvent::Param { puck: *puck, key, v: *v }); }
                    if let Some(a) = apply(&self.handle, &other) { if a == UiAction::Learned { self.learned.store(true, Relaxed); } self.send(HubEvent::Ui(a)); } }
            }
        }
    }

    /// Pitch bend, pressure and slide to the engine. Per note (MPE, poly aftertouch): with chord shapes several notes sound for one key,
    /// they all get the value; in arpeggio mode the key of the played note applies unchanged.
    fn modulate(&self, puck: PuckId, note: Option<u8>, kind: ModKind, value: f32) {
        match note {
            None => self.handle.modulate(puck, None, kind, value),
            Some(n) => {
                let tones = self.play.lock().sounding.get(&(puck, n)).cloned();
                match tones {
                    Some(t) => for x in t { self.handle.modulate(puck, Some(x), kind, value); },
                    None => self.handle.modulate(puck, Some(n), kind, value),
                }
            }
        }
    }

    fn release_key(&self, ps: &mut PlayState, key: (PuckId, u8)) {
        if let Some(tones) = ps.sounding.remove(&key) { for t in tones { self.handle.note_off(key.0, t); } }
    }

    fn note_in(&self, puck: PuckId, note: u8, vel: f32) {
        let mut ps = self.play.lock();
        let ty = ps.types.get(&puck).cloned().unwrap_or_default();
        if ps.rec {
            let pos = self.handle.position();
            self.send(HubEvent::Note { puck, ty: ty.clone(), note, vel, step: pos.step, playing: pos.playing });
        }
        let drum = play::is_drum(&ty);
        if ps.mode == PlayMode::Arp && !drum {
            ps.down.retain(|d| !(d.0 == puck && d.1 == note));
            ps.down.push((puck, note, vel));
            self.detect_chord(&ps);
            return;
        }
        if ps.mode == PlayMode::Latch && ps.down.is_empty() {
            let l: Vec<_> = ps.latched.drain(..).collect();
            for k in l { self.release_key(&mut ps, k); }
        }
        ps.down.retain(|d| !(d.0 == puck && d.1 == note));
        ps.down.push((puck, note, vel));
        self.release_key(&mut ps, (puck, note));
        let tones = if !drum && ps.shape != ChordShape::Off && play::chordable(&ty) { play::chord_notes(note, ps.shape, ps.key, &ps.scale) } else { vec![note] };
        for t in &tones { self.handle.note_on(puck, *t, vel); }
        ps.sounding.insert((puck, note), tones);
        self.detect_chord(&ps);
    }

    fn note_out(&self, puck: PuckId, note: u8) {
        let mut ps = self.play.lock();
        ps.down.retain(|d| !(d.0 == puck && d.1 == note));
        match ps.mode {
            PlayMode::Arp => {}
            PlayMode::Latch => { if ps.sounding.contains_key(&(puck, note)) && !ps.latched.contains(&(puck, note)) { ps.latched.push((puck, note)); } }
            PlayMode::Normal => self.release_key(&mut ps, (puck, note)),
        }
        if ps.down.is_empty() { self.send(HubEvent::Chord(None)); }
    }

    fn detect_chord(&self, ps: &PlayState) {
        let names = crate::i18n::note_names();
        let notes: Vec<u8> = ps.down.iter().map(|d| d.1).collect();
        let name = if notes.len() >= 2 { play::chord_name(&notes, names) }
            else if ps.shape != ChordShape::Off { notes.first().and_then(|n| play::chord_name(&play::chord_notes(*n, ps.shape, ps.key, &ps.scale), names)) } else { None };
        self.send(HubEvent::Chord(name));
    }

    fn all_off(&self) {
        let mut ps = self.play.lock();
        let keys: Vec<_> = ps.sounding.keys().copied().collect();
        for k in keys { self.release_key(&mut ps, k); }
        ps.down.clear(); ps.latched.clear();
        let p: Vec<_> = ps.pending_off.drain(..).collect();
        for (_, id, n) in p { self.handle.note_off(id, n); }
        self.handle.silence_all();
    }

    /// one beat of the arpeggio thread (every few milliseconds)
    fn arp_tick(&self) {
        let now = Instant::now();
        let mut ps = self.play.lock();
        let due: Vec<_> = ps.pending_off.iter().filter(|p| p.0 <= now).cloned().collect();
        if !due.is_empty() { ps.pending_off.retain(|p| p.0 > now); for (_, id, n) in due { self.handle.note_off(id, n); } }
        if ps.mode != PlayMode::Arp || ps.down.is_empty() { ps.arp_next = None; return; }
        let bpm = { let b = self.handle.position().bpm; if b > 20.0 { b } else { ps.bpm.max(30.0) } };
        let interval = Duration::from_secs_f64(15.0 / bpm as f64 * ps.rate.steps());
        let next = *ps.arp_next.get_or_insert(now);
        if now < next { return; }
        let mut pucks: Vec<PuckId> = ps.down.iter().map(|d| d.0).collect();
        pucks.sort(); pucks.dedup();
        let count = ps.arp_count;
        for id in pucks {
            let ty = ps.types.get(&id).cloned().unwrap_or_default();
            let mut notes: Vec<u8> = vec![];
            for d in ps.down.iter().filter(|d| d.0 == id) {
                let tones = if ps.shape != ChordShape::Off && play::chordable(&ty) { play::chord_notes(d.1, ps.shape, ps.key, &ps.scale) } else { vec![d.1] };
                for t in tones { if !notes.contains(&t) { notes.push(t); } }
            }
            notes.sort();
            let vel = ps.down.iter().find(|d| d.0 == id).map(|d| d.2).unwrap_or(0.8);
            if let Some(n) = play::arp_pick(&notes, ps.dir, count) {
                self.handle.note_on(id, n, vel);
                ps.pending_off.push((now + interval.mul_f32(0.8), id, n));
            }
        }
        ps.arp_count += 1;
        ps.arp_next = Some(if now > next + Duration::from_millis(100) { now + interval } else { next + interval });
    }
}

impl MidiHub {
    pub fn new(handle: EngineHandle) -> MidiHub {
        let (tx, rx) = channel();
        let ps = PlayState { mode: PlayMode::Normal, dir: ArpDir::Up, rate: ArpRate::Sixteenth, shape: ChordShape::Off, key: 0, scale: "minPent".into(), bpm: 120.0,
            types: HashMap::new(), down: vec![], sounding: HashMap::new(), latched: vec![], arp_count: 0, arp_next: None, pending_off: vec![], rec: false };
        let sh = Arc::new(Shared { router: Mutex::new(Router::new()), play: Mutex::new(ps), handle, tx, stop: AtomicBool::new(false), learned: AtomicBool::new(false), follow: Mutex::new([None; 4]), zone: Mutex::new((None, None)), follow_mode: Mutex::new(Default::default()) });
        let s2 = sh.clone();
        let th = std::thread::Builder::new().name("pt-arp".into()).spawn(move || { while !s2.stop.load(Relaxed) { s2.arp_tick(); std::thread::sleep(Duration::from_millis(2)); } }).ok();
        MidiHub { sh, rx, inputs: vec![], clock_out: None, notes_out: None, th }
    }

    /// take over scene and selection (call on every change)
    /// returns `false`: a learned mapping is still waiting (first write `map()` into the scene and `ack_learned`), nothing taken over
    pub fn set_scene(&self, scene: &Scene, selected: Option<PuckId>) -> bool {
        if self.sh.learned.load(Relaxed) { return false; }
        { let mut r = self.sh.router.lock(); r.set_scene(scene); r.selected = selected; }
        let mut ps = self.sh.play.lock();
        ps.key = scene.key; ps.scale = scene.scale.clone(); ps.bpm = scene.bpm();
        ps.types = scene.pucks.iter().map(|p| (p.id, p.ty.clone())).collect();
        true
    }
    pub fn learned_pending(&self) -> bool { self.sh.learned.load(Relaxed) }
    pub fn ack_learned(&self) { self.sh.learned.store(false, Relaxed); }
    /// MPE detection: `Auto` (default: according to the MPE configuration of the controller), `On` or `Off`
    pub fn set_mpe(&self, mode: MpeMode) { self.sh.router.lock().set_mpe(mode); }
    pub fn gm_drums(&self, on: bool) { self.sh.router.lock().gm_drums = on; }
    pub fn set_selected(&self, selected: Option<PuckId>) { self.sh.router.lock().selected = selected; }
    pub fn set_options(&self, s: &crate::settings::MidiSettings) {
        // pitch wheel range (± semitones) for channels without MPE and the MPE master; MPE members: ±48 or RPN 0 of the controller
        { let mut r = self.sh.router.lock(); r.program_scenes = s.program_change_scenes; r.bend_range = s.bend_range.clamp(1, 48) as f32; r.set_mpe(s.mpe.to_mode()); }
        let mut ps = self.sh.play.lock();
        if ps.mode != s.play_mode && s.play_mode != PlayMode::Latch { drop(ps); self.sh.all_off(); ps = self.sh.play.lock(); }
        ps.mode = s.play_mode; ps.dir = s.arp_dir; ps.rate = s.arp_rate; ps.shape = s.chord_shape;
    }
    pub fn set_follow(&self, ccs: [Option<u8>; 4], mode: crate::settings::FollowMode) { *self.sh.follow.lock() = ccs; *self.sh.follow_mode.lock() = mode; }
    pub fn set_key_zone(&self, split: Option<u8>, channel: Option<u8>) { *self.sh.zone.lock() = (split, channel); }
    pub fn set_recording(&self, on: bool) { self.sh.play.lock().rec = on; }
    pub fn map(&self) -> MidiMap { self.sh.router.lock().map().clone() }
    pub fn learn_knob(&self, puck: PuckId, k: Param) { self.sh.router.lock().learn_knob(puck, k); }
    pub fn learn_action(&self, a: MidiAction, puck: Option<PuckId>) { self.sh.router.lock().learn_action(a, puck); }
    pub fn cancel_learn(&self) { self.sh.router.lock().cancel_learn(); }
    pub fn learning(&self) -> bool { self.sh.router.lock().learning().is_some() }
    pub fn all_notes_off(&self) { self.sh.all_off(); }

    /// note from the computer piano (or from the interface): runs through the same play aids
    pub fn note_on(&self, puck: PuckId, note: u8, vel: f32) { self.sh.process(vec![Out::NoteOn { puck, note, vel }]); }
    pub fn note_off(&self, puck: PuckId, note: u8) { self.sh.process(vec![Out::NoteOff { puck, note }]); }

    pub fn connected(&self) -> Vec<String> { self.inputs.iter().map(|i| i.0.clone()).collect() }

    /// connect inputs as desired (names); returns error messages for those that cannot be connected
    pub fn sync_inputs(&mut self, want: &[String], follow_clock: bool) -> Vec<String> {
        let mut errs = vec![];
        self.inputs.retain(|(n, _)| want.contains(n));
        for n in want {
            if self.inputs.iter().any(|(x, _)| x == n) { continue; }
            match connect_input(n, self.sh.clone(), follow_clock) { Ok(c) => self.inputs.push((n.clone(), c)), Err(e) => errs.push(format!("{n}: {e}")) }
        }
        errs
    }
    /// reconnect all inputs (clock setting changed)
    pub fn reconnect(&mut self, want: &[String], follow_clock: bool) -> Vec<String> { self.inputs.clear(); self.sync_inputs(want, follow_clock) }

    pub fn set_clock_out(&mut self, on: bool, port: Option<&str>) -> Option<String> {
        if !on { self.clock_out = None; return None; }
        if self.clock_out.is_some() { return None; }
        match ClockOut::start(port, self.sh.handle.clone()) { Ok(c) => { self.clock_out = Some(c); None } Err(e) => Some(e.to_string()) }
    }
    /// switch "Output notes" on/off (patterns of the pucks to a MIDI output)
    pub fn set_notes_out(&mut self, on: bool, port: Option<&str>, scene: &Scene) -> Option<String> {
        if !on { self.notes_out = None; return None; }
        if self.notes_out.is_some() { return None; }
        match crate::notes_out::NotesOut::start(port, self.sh.handle.clone(), scene) { Ok(n) => { self.notes_out = Some(n); None } Err(e) => Some(e) }
    }
    pub fn notes_scene(&self, scene: &Scene) { if let Some(n) = &self.notes_out { n.set_scene(scene); } }
    pub fn notes_out_port(&self) -> Option<String> { self.notes_out.as_ref().map(|n| n.port.clone()) }
    pub fn clock_out_port(&self) -> Option<String> { self.clock_out.as_ref().map(|c| c.port.clone()) }
}

impl Drop for MidiHub {
    fn drop(&mut self) {
        self.sh.stop.store(true, Relaxed);
        self.inputs.clear();
        self.clock_out = None;
        self.notes_out = None;
        if let Some(t) = self.th.take() { let _ = t.join(); }
        self.sh.all_off();
    }
}

fn connect_input(name: &str, sh: Arc<Shared>, follow_clock: bool) -> Result<midir::MidiInputConnection<()>, String> {
    let mut input = midir::MidiInput::new("Patchtable").map_err(|e| format!("MIDI nicht verfügbar: {e}"))?;
    input.ignore(midir::Ignore::ActiveSense);
    let port = input.ports().into_iter().find(|p| input.port_name(p).is_ok_and(|x| x == name)).ok_or_else(|| "Eingang nicht gefunden".to_string())?;
    let mut clock = ClockIn::new();
    input.connect(&port, "patchtable-in", move |ts, bytes, _| {
        let msg = midi::parse(bytes);
        if msg == MidiMsg::Clock {
            if follow_clock { if let Some(bpm) = clock.tick(ts) { sh.handle.set_tempo_bpm(bpm); } }
            return;
        }
        if !follow_clock && matches!(msg, MidiMsg::Start | MidiMsg::Continue | MidiMsg::Stop) { return; }
        if msg == MidiMsg::Start { clock.reset(); }
        // Key per MIDI note
        if let MidiMsg::NoteOn { ch, note, .. } | MidiMsg::NoteOff { ch, note, .. } = msg {
            let (split, chan) = *sh.zone.lock();
            let drums = sh.router.lock().gm_drums && ch == 9;
            let zone = split.is_some_and(|s| note < s && !drums) || (chan == Some(ch));
            if zone { if matches!(msg, MidiMsg::NoteOn { .. }) { sh.send(HubEvent::Key(note % 12)); } return; }
        }
        let mode = *sh.follow_mode.lock();
        if let (MidiMsg::Cc { cc, val, .. }, true) = (msg, mode != crate::settings::FollowMode::Own) {
            let f = *sh.follow.lock();
            if let Some(i) = f.iter().position(|c| *c == Some(cc)) {
                let sel = sh.router.lock().selected;
                if let Some(puck) = sel {
                    let key = ["a", "b", "c", "level"][i];
                    let hi = if i == 3 { 1.2 } else { 1.0 };
                    sh.process(vec![Out::SetParam { puck, key, v: val as f32 / 127.0 * hi }]);
                    return;
                }
            }
        }
        // "Follows the selection": the own control mappings stay silent (except while learning)
        if mode == crate::settings::FollowMode::Follow && matches!(msg, MidiMsg::Cc { .. }) && sh.router.lock().learning().is_none() { return; }
        let outs = sh.router.lock().handle(msg);
        sh.process(outs);
    }, ()).map_err(|e| format!("lässt sich nicht öffnen: {e}"))
}
