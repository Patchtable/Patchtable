//! MIDI: input (midir) with device list and connection, parser, router (channel 10 drums per General MIDI, channel assignment
//! `ex.ch`, MIDI learn for knobs and key actions from the scene's `MidiMap`, aftertouch/slide for TOUCH),
//! clock input (tempo and start/stop), clock output (24 pulses per quarter note) and export as Standard MIDI File
//! (type 1, 480 ticks per quarter note, port of js/smf.js).
//!
//! Playing expression: pitch bend, channel/poly aftertouch and CC 74 act on the sources (`Out::Modulate` → `Source::modulate`).
//! Pitch wheel: range `Router::bend_range` (default ±2 semitones). MPE (zone and member channels detected from the MPE configuration RPN 6
//! or forced with `set_mpe`): bend, pressure and CC 74 apply per note (member channel), range of the members ±48 (RPN 0 changes it),
//! master channel (1 or 16) acts on the whole zone.
//!
//! Not implemented (deliberately): arpeggiator, chord mode and note recording of the HTML version (UI/pattern editor).
use crate::api::ModKind;
#[cfg(target_os = "android")]
use crate::midi_backend as midir; // Android: no midir
use crate::device::EngineHandle;
use anyhow::{anyhow, Context, Result};
use parking_lot::Mutex;
use pt_core::automation::Param;
use pt_core::catalog::{self, Kind};
use pt_core::midimap::{MidiAction, MidiActBinding, MidiKnob, MidiMap, MsgKind};
use pt_core::{music, PuckId, Scene};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;

// ====================================================================================================== Parser
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MidiMsg {
    NoteOn { ch: u8, note: u8, vel: u8 },
    NoteOff { ch: u8, note: u8, vel: u8 },
    PolyPressure { ch: u8, note: u8, val: u8 },
    Cc { ch: u8, cc: u8, val: u8 },
    Program { ch: u8, prog: u8 },
    ChannelPressure { ch: u8, val: u8 },
    /// −8192 … 8191 (0 = center)
    PitchBend { ch: u8, value: i16 },
    Clock,
    Start,
    Continue,
    Stop,
    SongPosition(u16),
    SysEx,
    Other,
}

/// A MIDI message from raw bytes. Note On with velocity 0 becomes Note Off.
pub fn parse(b: &[u8]) -> MidiMsg {
    let Some(&s) = b.first() else { return MidiMsg::Other };
    let d1 = b.get(1).copied().unwrap_or(0) & 0x7f;
    let d2 = b.get(2).copied().unwrap_or(0) & 0x7f;
    let ch = s & 0x0f;
    match s {
        0xf8 => MidiMsg::Clock,
        0xfa => MidiMsg::Start,
        0xfb => MidiMsg::Continue,
        0xfc => MidiMsg::Stop,
        0xf0 => MidiMsg::SysEx,
        0xf2 if b.len() >= 3 => MidiMsg::SongPosition(d1 as u16 | ((d2 as u16) << 7)),
        _ => match s & 0xf0 {
            0x80 if b.len() >= 3 => MidiMsg::NoteOff { ch, note: d1, vel: d2 },
            0x90 if b.len() >= 3 => if d2 == 0 { MidiMsg::NoteOff { ch, note: d1, vel: 0 } } else { MidiMsg::NoteOn { ch, note: d1, vel: d2 } },
            0xa0 if b.len() >= 3 => MidiMsg::PolyPressure { ch, note: d1, val: d2 },
            0xb0 if b.len() >= 3 => MidiMsg::Cc { ch, cc: d1, val: d2 },
            0xc0 if b.len() >= 2 => MidiMsg::Program { ch, prog: d1 },
            0xd0 if b.len() >= 2 => MidiMsg::ChannelPressure { ch, val: d1 },
            0xe0 if b.len() >= 3 => MidiMsg::PitchBend { ch, value: (d1 as i16 | ((d2 as i16) << 7)) - 8192 },
            _ => MidiMsg::Other,
        },
    }
}

/// General MIDI drum note → puck type (like `GM_DRUM` in midi.js)
pub fn gm_drum_type(note: u8) -> Option<&'static str> {
    Some(match note { 35 | 36 => "kick", 37..=40 => "snare", 42 | 44 | 46 => "hat", 41 | 43 | 45 | 47 | 48 | 50 => "perc", 54 | 69 | 70 => "noise", _ => return None })
}
/// MIDI note a drum puck gets on export (`GM_DRUM`/`GM_PERC` in smf.js)
pub fn gm_note_of(ty: &str, c: f32) -> Option<u8> {
    const PERC: [u8; 5] = [45, 37, 56, 46, 75];
    Some(match ty { "kick" => 36, "snare" => 38, "hat" => 42, "noise" => 70, "perc" => PERC[((c * 5.0).floor().max(0.0) as usize).min(4)], _ => return None })
}

// ====================================================================================================== Devices
/// Names of the MIDI inputs
pub fn list_inputs() -> Vec<String> {
    match midir::MidiInput::new("Patchtable-Liste") {
        Ok(m) => m.ports().iter().filter_map(|p| m.port_name(p).ok()).collect(),
        Err(_) => Vec::new(),
    }
}
/// Names of the MIDI outputs
pub fn list_outputs() -> Vec<String> {
    match midir::MidiOutput::new("Patchtable-Liste") {
        Ok(m) => m.ports().iter().filter_map(|p| m.port_name(p).ok()).collect(),
        Err(_) => Vec::new(),
    }
}

// ====================================================================================================== Router
#[derive(Debug, Clone)]
pub struct PuckInfo { pub id: PuckId, pub ty: String, /// MIDI channel 0–15 from `ex.ch` (1–16)
    pub ch: Option<u8>, pub mute: bool }

#[derive(Debug, Clone, PartialEq)]
pub enum Learn { Knob { puck: PuckId, k: Param }, Action { action: MidiAction, puck: Option<PuckId> } }

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Transport { Play, Pause, Rewind }

#[derive(Debug, Clone, PartialEq)]
pub enum Out {
    NoteOn { puck: PuckId, note: u8, vel: f32 },
    NoteOff { puck: PuckId, note: u8 },
    SetParam { puck: PuckId, key: &'static str, v: f32 },
    Action { action: MidiAction, puck: Option<PuckId> },
    Touch { press: f32, slide: f32 },
    /// Pitch bend −1…1 (raw value of the message, only reported; the effect comes via `Modulate`)
    Bend { ch: u8, value: f32 },
    /// Playing expression for a puck's source: `note` = key (engine note) or `None` for all voices; `Bend` in semitones
    /// (range applied), `Pressure`/`Slide` 0..1. `apply` forwards it to `EngineHandle::modulate`.
    Modulate { puck: PuckId, note: Option<u8>, kind: ModKind, value: f32 },
    Recall(u8),
    Tempo(f32),
    Transport(Transport),
    LearnedKnob(MidiKnob),
    LearnedAction(MidiActBinding),
}

/// Conversion MIDI note → value the source expects as `NoteEvent.note` (slicer: slice, otherwise the note itself)
pub fn engine_note(ty: &str, midi: u8) -> u8 {
    if ty == "slicer" { midi.saturating_sub(36).min(15) } else { midi }
}
fn melodic(ty: &str) -> bool { catalog::kind(ty) == Some(Kind::Source) && catalog::has_notes(ty) || ty == "vst" || ty == "pad" || ty == "pluck" }
fn drum(ty: &str) -> bool { matches!(ty, "kick" | "snare" | "hat" | "noise" | "perc") }

/// MPE detection of the router
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MpeMode {
    /// no MPE: bend/pressure/CC 74 apply per channel
    Off,
    /// MPE as soon as the controller sends the MPE configuration (RPN 6) (default)
    #[default]
    Auto,
    /// always MPE (lower zone, master channel 1, members 2–15)
    On,
}

pub struct Router {
    map: MidiMap,
    pucks: Vec<PuckInfo>,
    /// selected puck of the UI (target for keys without channel assignment)
    pub selected: Option<PuckId>,
    learn: Option<Learn>,
    /// Treat channel 10 as General MIDI drums
    pub gm_drums: bool,
    /// Program change 0–7 recalls scenes
    pub program_scenes: bool,
    held: HashMap<(u8, u8), Vec<(PuckId, u8)>>,
    cc_on: HashMap<(u8, u8), bool>,
    press: f32,
    slide: f32,
    /// Pitch wheel range in semitones (channels without MPE, MPE master); default 2
    pub bend_range: f32,
    /// Range of the MPE member channels in semitones (default 48; RPN 0 of the controller overrides it per channel)
    pub mpe_range: f32,
    mpe: MpeMode,
    /// Member channels of the lower zone (channels 2…) and upper zone (…15) from the MPE configuration
    zone_lo: u8,
    zone_hi: u8,
    /// RPN state per channel (MSB, LSB) and range in semitones set via RPN 0
    rpn: [(u8, u8); 16],
    ch_range: [Option<f32>; 16],
    /// last seen values per channel (bend −1…1, pressure, slide) for new MPE notes
    ch_bend: [f32; 16],
    ch_press: [f32; 16],
    ch_slide: [f32; 16],
    /// Notes with poly aftertouch (for resetting on release)
    poly_on: Vec<(u8, u8)>,
}

impl Router {
    pub fn new() -> Router {
        Router { map: MidiMap::default(), pucks: vec![], selected: None, learn: None, gm_drums: true, program_scenes: true, held: HashMap::new(), cc_on: HashMap::new(), press: 0.0, slide: 0.0,
            bend_range: 2.0, mpe_range: 48.0, mpe: MpeMode::Auto, zone_lo: 0, zone_hi: 0, rpn: [(127, 127); 16], ch_range: [None; 16],
            ch_bend: [0.0; 16], ch_press: [0.0; 16], ch_slide: [0.0; 16], poly_on: vec![] }
    }
    /// Choose MPE detection (`Auto`: only after the controller's MPE configuration, `On`: always, `Off`: never)
    pub fn set_mpe(&mut self, m: MpeMode) { self.mpe = m; }
    pub fn mpe_mode(&self) -> MpeMode { self.mpe }
    /// Is the router currently working in MPE mode?
    pub fn mpe_active(&self) -> bool { match self.mpe { MpeMode::Off => false, MpeMode::On => true, MpeMode::Auto => self.zone_lo > 0 || self.zone_hi > 0 } }
    /// Role of a channel: (lower zone?, is master) – None if the channel does not belong to an MPE zone
    fn mpe_role(&self, ch: u8) -> Option<(bool, bool)> {
        if !self.mpe_active() { return None; }
        let (lo, hi) = if self.mpe == MpeMode::On && self.zone_lo == 0 && self.zone_hi == 0 { (14, 0) } else { (self.zone_lo, self.zone_hi) };
        if ch == 0 && lo > 0 { return Some((true, true)); }
        if ch == 15 && hi > 0 { return Some((false, true)); }
        if lo > 0 && ch >= 1 && ch <= lo { return Some((true, false)); }
        if hi > 0 && ch <= 14 && ch >= 15 - hi { return Some((false, false)); }
        None
    }
    /// Master channel of the zone of a member channel (for puck assignment)
    fn master_of(&self, ch: u8) -> u8 { match self.mpe_role(ch) { Some((true, false)) => 0, Some((false, false)) => 15, _ => ch } }
    fn range_of(&self, ch: u8) -> f32 {
        match self.mpe_role(ch) {
            Some((_, false)) => self.ch_range[ch as usize].unwrap_or(self.mpe_range),
            Some((_, true)) => self.ch_range[ch as usize].unwrap_or(self.bend_range),
            None => self.bend_range,
        }
    }
    /// Pucks (melodic) that receive channel expression on `ch`: own channel, otherwise the selection, plus all that hold notes there
    /// (for the MPE master: also all that hold notes of the zone)
    fn expr_targets(&self, ch: u8) -> Vec<PuckId> {
        let mut v: Vec<PuckId> = self.pucks.iter().filter(|p| p.ch == Some(ch) && melodic(&p.ty)).map(|p| p.id).collect();
        if v.is_empty() && !(ch == 9 && self.gm_drums) {
            if let Some(sel) = self.selected.and_then(|id| self.pucks.iter().find(|p| p.id == id)) {
                if sel.ch.is_none() && melodic(&sel.ty) { v.push(sel.id); }
            }
        }
        let master = matches!(self.mpe_role(ch), Some((_, true)));
        let mut held: Vec<(&(u8, u8), &Vec<(PuckId, u8)>)> = self.held.iter().filter(|((c, _), _)| *c == ch || (master && self.master_of(*c) == ch)).collect();
        held.sort_by_key(|(k, _)| **k);
        for (_, list) in held { for (id, _) in list { if melodic(self.ty_of(*id)) && !v.contains(id) { v.push(*id); } } }
        v
    }
    /// Notes currently held on `ch`: (puck, engine note), sorted
    fn held_on(&self, ch: u8) -> Vec<(PuckId, u8)> {
        let mut keys: Vec<&(u8, u8)> = self.held.keys().filter(|k| k.0 == ch).collect();
        keys.sort();
        let mut out = Vec::new();
        for k in keys { for &(id, n) in &self.held[k] { if melodic(self.ty_of(id)) { out.push((id, n)); } } }
        out
    }
    /// Distribute bend/pressure/slide of a channel (raw values −1…1 or 0…1) to the pucks. `keyed`: per held note (MPE member), otherwise global.
    fn expr_out(&self, out: &mut Vec<Out>, ch: u8, kind: ModKind, raw: f32) {
        let value = if kind == ModKind::Bend { raw * self.range_of(ch) } else { raw };
        match self.mpe_role(ch) {
            Some((_, false)) => for (puck, note) in self.held_on(ch) { out.push(Out::Modulate { puck, note: Some(note), kind, value }); },
            _ => for puck in self.expr_targets(ch) { out.push(Out::Modulate { puck, note: None, kind, value }); },
        }
    }
    /// Take over the scene: pucks (for assignment) and MIDI mapping
    pub fn set_scene(&mut self, scene: &Scene) {
        self.map = scene.midi.clone();
        self.pucks = scene.pucks.iter().map(|p| PuckInfo {
            id: p.id, ty: p.ty.clone(), mute: p.mute,
            ch: p.ex.get("ch").and_then(|v| v.as_i64()).filter(|c| (1..=16).contains(c)).map(|c| (c - 1) as u8),
        }).collect();
    }
    pub fn map(&self) -> &MidiMap { &self.map }
    pub fn learning(&self) -> Option<&Learn> { self.learn.as_ref() }
    /// Wait for the next controller and assign it to the control
    pub fn learn_knob(&mut self, puck: PuckId, k: Param) { self.learn = Some(Learn::Knob { puck, k }); }
    /// Wait for the next key/button and assign the action
    pub fn learn_action(&mut self, action: MidiAction, puck: Option<PuckId>) { self.learn = Some(Learn::Action { action, puck }); }
    pub fn cancel_learn(&mut self) { self.learn = None; }

    fn drum_target(&self, note: u8) -> Option<PuckId> {
        let ty = gm_drum_type(note)?;
        if let Some(s) = self.selected.and_then(|id| self.pucks.iter().find(|p| p.id == id)) { if s.ty == ty { return Some(s.id); } }
        self.pucks.iter().find(|p| p.ty == ty && !p.mute).or_else(|| self.pucks.iter().find(|p| p.ty == ty)).map(|p| p.id)
    }
    /// Pucks that play this key on this channel: pucks with their own channel take precedence, then channel 10 (GM), then the selection
    fn targets(&self, note: u8, ch: u8) -> Vec<PuckId> {
        let own: Vec<PuckId> = self.pucks.iter().filter(|p| p.ch == Some(ch) && (melodic(&p.ty) || drum(&p.ty))).map(|p| p.id).collect();
        if !own.is_empty() { return own; }
        if ch == 9 && self.gm_drums { return self.drum_target(note).into_iter().collect(); }
        let Some(sel) = self.selected.and_then(|id| self.pucks.iter().find(|p| p.id == id)) else { return vec![] };
        if sel.ch.is_some() { return vec![]; }
        if melodic(&sel.ty) || drum(&sel.ty) { vec![sel.id] } else { vec![] }
    }
    fn ty_of(&self, id: PuckId) -> &str { self.pucks.iter().find(|p| p.id == id).map_or("", |p| p.ty.as_str()) }

    /// Process one message. `apply` carries out the result (or the UI itself).
    pub fn handle(&mut self, msg: MidiMsg) -> Vec<Out> {
        let mut out = Vec::new();
        match msg {
            MidiMsg::Cc { ch, cc, val } => {
                if let Some(Learn::Knob { puck, k }) = self.learn.clone() {
                    if cc < 120 {
                        let knob = MidiKnob { ch, cc, puck, k };
                        if self.map.bind(knob) { out.push(Out::LearnedKnob(knob)); }
                        self.learn = None;
                        return out;
                    }
                }
                if let Some(Learn::Action { action, puck }) = self.learn.clone() {
                    if cc < 120 && val >= 64 {
                        let b = MidiActBinding { kind: MsgKind::Cc, ch, key: cc, action, puck };
                        if self.map.bind_action(b) { out.push(Out::LearnedAction(b)); }
                        self.learn = None;
                        return out;
                    }
                }
                if let Some(k) = self.map.knob_for(ch, cc).copied() {
                    let key = k.k.key();
                    if key != "xy" { out.push(Out::SetParam { puck: k.puck, key, v: MidiMap::cc_value(k.k, val) }); }
                }
                if let Some(a) = self.map.action_for(MsgKind::Cc, ch, cc).copied() {
                    let was = self.cc_on.insert((ch, cc), val >= 64).unwrap_or(false);
                    if val >= 64 && !was { out.push(Out::Action { action: a.action, puck: a.puck }); }
                }
                // RPN: MPE configuration (RPN 6 on the master channel) and pitch wheel range (RPN 0)
                match cc {
                    101 => self.rpn[ch as usize & 15].0 = val,
                    100 => self.rpn[ch as usize & 15].1 = val,
                    6 => match self.rpn[ch as usize & 15] {
                        (0, 6) if ch == 0 => { self.zone_lo = val & 0x0f; self.zone_lo = self.zone_lo.min(15); }
                        (0, 6) if ch == 15 => { self.zone_hi = (val & 0x0f).min(15); }
                        (0, 0) => self.ch_range[ch as usize & 15] = Some((val as f32).clamp(1.0, 96.0)),
                        _ => {}
                    },
                    _ => {}
                }
                if cc == 74 {
                    self.slide = val as f32 / 127.0;
                    self.ch_slide[ch as usize & 15] = self.slide;
                    out.push(Out::Touch { press: self.press, slide: self.slide });
                    let s = self.slide;
                    self.expr_out(&mut out, ch, ModKind::Slide, s);
                }
                if cc == 123 || cc == 120 { // "All notes off"
                    let keys: Vec<_> = self.held.keys().copied().filter(|k| k.0 == ch).collect();
                    for k in keys { if let Some(v) = self.held.remove(&k) { for (id, n) in v { out.push(Out::NoteOff { puck: id, note: n }); } } }
                }
            }
            MidiMsg::NoteOn { ch, note, vel } => {
                if let Some(Learn::Action { action, puck }) = self.learn.clone() {
                    let b = MidiActBinding { kind: MsgKind::Note, ch, key: note, action, puck };
                    if self.map.bind_action(b) { out.push(Out::LearnedAction(b)); }
                    self.learn = None;
                    return out;
                }
                if self.learn.is_some() { return out; }
                if let Some(a) = self.map.action_for(MsgKind::Note, ch, note).copied() { out.push(Out::Action { action: a.action, puck: a.puck }); return out; }
                let mut v = Vec::new();
                let tch = self.master_of(ch);
                for id in self.targets(note, tch) {
                    let ty = self.ty_of(id).to_string();
                    let n = if drum(&ty) { 60 } else { engine_note(&ty, note) };
                    out.push(Out::NoteOn { puck: id, note: n, vel: vel as f32 / 127.0 });
                    v.push((id, n));
                }
                let started = v.clone();
                if let Some(old) = self.held.insert((ch, note), v) { for (id, n) in old { out.push(Out::NoteOff { puck: id, note: n }); } }
                // MPE: the expression of the member channel applies to the new note from the start (overrides leftovers of the last note)
                if matches!(self.mpe_role(ch), Some((_, false))) {
                    let (b, p, s) = (self.ch_bend[ch as usize & 15] * self.range_of(ch), self.ch_press[ch as usize & 15], self.ch_slide[ch as usize & 15]);
                    for (id, n) in started {
                        if !melodic(self.ty_of(id)) { continue; }
                        out.push(Out::Modulate { puck: id, note: Some(n), kind: ModKind::Bend, value: b });
                        out.push(Out::Modulate { puck: id, note: Some(n), kind: ModKind::Pressure, value: p });
                        out.push(Out::Modulate { puck: id, note: Some(n), kind: ModKind::Slide, value: s });
                    }
                }
            }
            MidiMsg::NoteOff { ch, note, .. } => {
                if let Some(v) = self.held.remove(&(ch, note)) {
                    let mpe_member = matches!(self.mpe_role(ch), Some((_, false)));
                    let had_poly = self.poly_on.iter().position(|k| *k == (ch, note)).map(|i| self.poly_on.swap_remove(i)).is_some();
                    for (id, n) in v {
                        out.push(Out::NoteOff { puck: id, note: n });
                        // Pressure/slide end with the note (pitch stays until the voice has died away)
                        if (mpe_member || had_poly) && melodic(self.ty_of(id)) {
                            out.push(Out::Modulate { puck: id, note: Some(n), kind: ModKind::Pressure, value: 0.0 });
                            if mpe_member { out.push(Out::Modulate { puck: id, note: Some(n), kind: ModKind::Slide, value: 0.0 }); }
                        }
                    }
                    if mpe_member { let c = ch as usize & 15; self.ch_bend[c] = 0.0; self.ch_press[c] = 0.0; self.ch_slide[c] = 0.0; }
                }
            }
            MidiMsg::ChannelPressure { ch, val } => {
                self.press = val as f32 / 127.0;
                self.ch_press[ch as usize & 15] = self.press;
                out.push(Out::Touch { press: self.press, slide: self.slide });
                let p = self.press;
                self.expr_out(&mut out, ch, ModKind::Pressure, p);
            }
            MidiMsg::PolyPressure { ch, note, val } => {
                self.press = val as f32 / 127.0;
                out.push(Out::Touch { press: self.press, slide: self.slide });
                if let Some(list) = self.held.get(&(ch, note)) {
                    let list: Vec<(PuckId, u8)> = list.iter().copied().filter(|(id, _)| melodic(self.ty_of(*id))).collect();
                    if !list.is_empty() && !self.poly_on.contains(&(ch, note)) { self.poly_on.push((ch, note)); }
                    for (puck, n) in list { out.push(Out::Modulate { puck, note: Some(n), kind: ModKind::Pressure, value: self.press }); }
                }
            }
            MidiMsg::PitchBend { ch, value } => {
                let v = (value as f32 / 8192.0).clamp(-1.0, 1.0);
                self.ch_bend[ch as usize & 15] = v;
                out.push(Out::Bend { ch, value: v });
                self.expr_out(&mut out, ch, ModKind::Bend, v);
            }
            MidiMsg::Program { prog, .. } => { if self.program_scenes && prog < 8 { out.push(Out::Recall(prog)); } }
            MidiMsg::Start => { out.push(Out::Transport(Transport::Rewind)); out.push(Out::Transport(Transport::Play)); }
            MidiMsg::Continue => out.push(Out::Transport(Transport::Play)),
            MidiMsg::Stop => out.push(Out::Transport(Transport::Pause)),
            _ => {}
        }
        out
    }
}
impl Default for Router { fn default() -> Self { Self::new() } }

/// Actions the UI has to carry out (undo, recording, tap tempo …)
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum UiAction { Undo, Redo, Rec, Tap, Learned }

/// Apply the router's result to the engine. Returns what the UI has to do itself.
pub fn apply(h: &EngineHandle, out: &Out) -> Option<UiAction> {
    match out {
        Out::NoteOn { puck, note, vel } => h.note_on(*puck, *note, *vel),
        Out::NoteOff { puck, note } => h.note_off(*puck, *note),
        Out::SetParam { puck, key, v } => h.set_param(*puck, key, *v),
        Out::Touch { press, slide } => h.set_touch(*press, *slide),
        Out::Recall(n) => { h.recall_scene(*n, true); }
        Out::Tempo(bpm) => h.set_tempo_bpm(*bpm),
        Out::Transport(t) => match t { Transport::Play => h.set_playing(true), Transport::Pause => h.set_playing(false), Transport::Rewind => h.rewind() },
        Out::Bend { .. } => {}
        Out::Modulate { puck, note, kind, value } => h.modulate(*puck, *note, *kind, *value),
        Out::LearnedKnob(_) | Out::LearnedAction(_) => return Some(UiAction::Learned),
        Out::Action { action, puck } => return run_action(h, *action, *puck),
    }
    None
}

fn run_action(h: &EngineHandle, a: MidiAction, puck: Option<PuckId>) -> Option<UiAction> {
    let toggle_mute = |id: PuckId| { let mut s = h.scene(); if let Some(p) = s.puck_mut(id) { p.mute = !p.mute; h.set_scene(s); } };
    match a {
        MidiAction::Play => h.set_playing(!h.position().playing),
        MidiAction::Rewind => h.rewind(),
        MidiAction::Scene(n) => { h.recall_scene(n, true); }
        MidiAction::SceneNext | MidiAction::ScenePrev => {
            let s = h.scene();
            let used: Vec<usize> = (0..8).filter(|i| matches!(s.scenes.slots.get(*i), Some(Some(_)))).collect();
            if !used.is_empty() {
                let cur = h.shared().last_recalled();
                let next = if a == MidiAction::SceneNext {
                    used.iter().copied().find(|i| (*i as i64) > cur).unwrap_or(used[0])
                } else {
                    used.iter().rev().copied().find(|i| (*i as i64) < cur).unwrap_or(*used.last().unwrap())
                };
                h.recall_scene(next as u8, true);
            }
        }
        MidiAction::Mute => if let Some(id) = puck { toggle_mute(id) },
        MidiAction::Solo => if let Some(id) = puck { h.set_solo(id, true) },
        MidiAction::Bus(n) => {
            let s = h.scene();
            let target = if n == 1 { s.master_id() } else { s.pucks.iter().find(|p| p.ty == "bus" && p.slot == Some(n)).map(|p| p.id) };
            if let Some(id) = target { toggle_mute(id); }
        }
        MidiAction::Key(k) => { let mut s = h.scene(); s.key = k as i32; h.set_scene(s); }
        MidiAction::Limiter => h.set_limiter(true),
        MidiAction::Undo => return Some(UiAction::Undo),
        MidiAction::Redo => return Some(UiAction::Redo),
        MidiAction::Rec => return Some(UiAction::Rec),
        MidiAction::Tap => return Some(UiAction::Tap),
    }
    None
}

// ====================================================================================================== Clock
/// Tempo estimate from MIDI clock (24 pulses per quarter note). Timestamps in microseconds.
pub struct ClockIn { last: Option<u64>, ring: [f64; 48], n: usize, w: usize, ticks: u32, reported: f32 }
impl ClockIn {
    pub fn new() -> Self { ClockIn { last: None, ring: [0.0; 48], n: 0, w: 0, ticks: 0, reported: 0.0 } }
    pub fn reset(&mut self) { *self = ClockIn::new(); }
    /// One clock pulse. Returns a new tempo if it changed by more than 0.3 BPM (at most once per quarter note).
    pub fn tick(&mut self, ts_us: u64) -> Option<f32> {
        if let Some(l) = self.last {
            let d = ts_us.saturating_sub(l) as f64;
            if d > 0.0 && d < 200_000.0 { self.ring[self.w] = d; self.w = (self.w + 1) % 48; self.n = (self.n + 1).min(48); }
        }
        self.last = Some(ts_us);
        self.ticks += 1;
        if !self.ticks.is_multiple_of(24) || self.n < 24 { return None; }
        let avg = self.ring[..self.n].iter().sum::<f64>() / self.n as f64;
        let bpm = (60_000_000.0 / (avg * 24.0)) as f32;
        if (bpm - self.reported).abs() > 0.3 && (30.0..=300.0).contains(&bpm) { self.reported = bpm; Some(bpm.clamp(70.0, 180.0)) } else { None }
    }
}
impl Default for ClockIn { fn default() -> Self { Self::new() } }

/// Active MIDI input connection (dropping disconnects)
pub struct MidiConnection { _conn: midir::MidiInputConnection<()>, pub port: String }

/// Connect to an input (`name` = None: first available). `on_ui` receives actions the UI has to carry out;
/// `follow_clock` adopts tempo and start/stop of an external clock.
pub fn connect(name: Option<&str>, router: Arc<Mutex<Router>>, handle: EngineHandle, follow_clock: bool, on_ui: Box<dyn Fn(UiAction) + Send>) -> Result<MidiConnection> {
    let mut input = midir::MidiInput::new("Patchtable").map_err(|e| anyhow!("MIDI nicht verfügbar: {e}"))?;
    input.ignore(midir::Ignore::ActiveSense);
    let ports = input.ports();
    let port = match name {
        Some(n) => ports.iter().find(|p| input.port_name(p).is_ok_and(|x| x == n)).ok_or_else(|| anyhow!("MIDI-Eingang „{n}“ nicht gefunden"))?.clone(),
        None => ports.first().ok_or_else(|| anyhow!("Kein MIDI-Eingang vorhanden"))?.clone(),
    };
    let pname = input.port_name(&port).unwrap_or_default();
    let mut clock = ClockIn::new();
    let conn = input.connect(&port, "patchtable-in", move |ts, bytes, _| {
        let msg = parse(bytes);
        if msg == MidiMsg::Clock {
            if follow_clock { if let Some(bpm) = clock.tick(ts) { handle.set_tempo_bpm(bpm); } }
            return;
        }
        if !follow_clock && matches!(msg, MidiMsg::Start | MidiMsg::Continue | MidiMsg::Stop) { return; }
        if msg == MidiMsg::Start { clock.reset(); }
        let outs = router.lock().handle(msg);
        for o in outs { if let Some(a) = apply(&handle, &o) { on_ui(a); } }
    }, ()).map_err(|e| anyhow!("MIDI-Eingang lässt sich nicht öffnen: {e}")).context(pname.clone())?;
    Ok(MidiConnection { _conn: conn, port: pname })
}

/// Send MIDI clock (24 pulses per quarter note, start/stop with the engine's transport). Runs in its own thread;
/// timing accuracy is within one to two milliseconds (thread sleep), sufficient for synths and DAWs.
pub struct ClockOut { stop: Arc<AtomicBool>, th: Option<std::thread::JoinHandle<()>>, pub port: String }
impl ClockOut {
    pub fn start(name: Option<&str>, handle: EngineHandle) -> Result<ClockOut> {
        let out = midir::MidiOutput::new("Patchtable-Uhr").map_err(|e| anyhow!("MIDI nicht verfügbar: {e}"))?;
        let ports = out.ports();
        let port = match name {
            Some(n) => ports.iter().find(|p| out.port_name(p).is_ok_and(|x| x == n)).ok_or_else(|| anyhow!("MIDI-Ausgang „{n}“ nicht gefunden"))?.clone(),
            None => ports.first().ok_or_else(|| anyhow!("Kein MIDI-Ausgang vorhanden"))?.clone(),
        };
        let pname = out.port_name(&port).unwrap_or_default();
        let mut conn = out.connect(&port, "patchtable-clock").map_err(|e| anyhow!("MIDI-Ausgang lässt sich nicht öffnen: {e}"))?;
        let stop = Arc::new(AtomicBool::new(false));
        let s2 = stop.clone();
        let th = std::thread::Builder::new().name("pt-midi-clock".into()).spawn(move || {
            let mut running = false;
            let mut next = std::time::Instant::now();
            while !s2.load(Relaxed) {
                let pos = handle.position();
                if pos.playing && !running { let _ = conn.send(&[0xfa]); running = true; next = std::time::Instant::now(); }
                if !pos.playing && running { let _ = conn.send(&[0xfc]); running = false; }
                if running {
                    let now = std::time::Instant::now();
                    if now >= next {
                        let _ = conn.send(&[0xf8]);
                        next += std::time::Duration::from_secs_f64(60.0 / pos.bpm.max(30.0) as f64 / 24.0);
                        if now > next + std::time::Duration::from_millis(50) { next = now; }
                    }
                    std::thread::sleep(std::time::Duration::from_micros(500));
                } else { std::thread::sleep(std::time::Duration::from_millis(5)); }
            }
            if running { let _ = conn.send(&[0xfc]); }
        }).context("Uhr-Thread")?;
        Ok(ClockOut { stop, th: Some(th), port: pname })
    }
}
impl Drop for ClockOut { fn drop(&mut self) { self.stop.store(true, Relaxed); if let Some(t) = self.th.take() { let _ = t.join(); } } }

// ====================================================================================================== SMF export
pub const PPQ: i64 = 480;
const STEP: i64 = PPQ / 4;

#[derive(Debug, Clone, Default)]
pub struct MidiExportOptions {
    /// Bars (default: 8 with chord progression, otherwise 4)
    pub bars: Option<u32>,
    pub bpm: Option<f32>,
    /// Only these pucks (default: all audible ones with a pattern)
    pub pucks: Option<Vec<PuckId>>,
}
pub fn default_bars(scene: &Scene) -> u32 { if music::prog_degrees(&scene.prog, scene.prog_deg.as_deref()).len() > 1 && scene.prog != "off" { 8 } else { 4 } }

fn vlq(mut n: u32) -> Vec<u8> {
    let mut b = vec![(n & 0x7f) as u8];
    n >>= 7;
    while n > 0 { b.insert(0, ((n & 0x7f) | 0x80) as u8); n >>= 7; }
    b
}
fn text_ev(kind: u8, s: &str) -> Vec<u8> {
    let b: Vec<u8> = s.chars().take(120).collect::<String>().into_bytes();
    let mut v = vec![0xff, kind]; v.extend(vlq(b.len() as u32)); v.extend(b); v
}
struct Ev { t: i64, o: i8, d: Vec<u8> }
fn track(mut ev: Vec<Ev>, end: i64) -> Vec<u8> {
    ev.sort_by(|a, b| a.t.cmp(&b.t).then(a.o.cmp(&b.o)));
    let mut bytes = Vec::new();
    let mut last = 0;
    for e in &ev { bytes.extend(vlq((e.t - last) as u32)); bytes.extend(&e.d); last = e.t; }
    bytes.extend(vlq((end - last).max(0) as u32)); bytes.extend([0xff, 0x2f, 0x00]);
    let mut t = b"MTrk".to_vec(); t.extend((bytes.len() as u32).to_be_bytes()); t.extend(bytes); t
}
/// Key as key signature (accidentals, 0 = major / 1 = minor)
pub fn key_signature(key: i32, scale: &str) -> (i8, u8) {
    let maj = |k: i32| -> i8 { match k.rem_euclid(12) { 0 => 0, 7 => 1, 2 => 2, 9 => 3, 4 => 4, 11 => 5, 6 => 6, 1 => -5, 8 => -4, 3 => -3, 10 => -2, 5 => -1, _ => 0 } };
    match scale {
        "major" | "majPent" => (maj(key), 0),
        "minor" | "minPent" => (maj(key + 3), 1),
        "dorian" => (maj(key + 10), 0),
        "phrygian" => (maj(key + 8), 0),
        _ => (0, 0),
    }
}
fn js_round(x: f64) -> i64 { (x + 0.5).floor() as i64 }

/// Is this puck audible? (not muted, path to the master without a muted node)
pub fn audible(scene: &Scene, id: PuckId) -> bool {
    use crate::engine::graph::{compute_links, outs_of, Dest};
    let links = compute_links(&scene.pucks, scene.manual_cables);
    let master_muted = scene.master_puck().is_some_and(|m| m.mute);
    fn walk(scene: &Scene, links: &crate::engine::graph::Links, id: PuckId, mm: bool, depth: u32) -> bool {
        if depth > 64 { return false; }
        let Some(p) = scene.puck(id) else { return false };
        if p.mute { return false; }
        let outs = outs_of(links, id);
        if outs.is_empty() { return !mm; }
        outs.iter().any(|d| match d { Dest::Master => !mm, Dest::Puck(t) => walk(scene, links, *t, mm, depth + 1) })
    }
    walk(scene, &links, id, master_muted, 0)
}

fn pitches_at(scene: &Scene, p: &pt_core::Puck, note: Option<i32>, bar: i64) -> Option<Vec<u8>> {
    if let Some(n) = gm_note_of(&p.ty, p.c) { return Some(vec![n]); }
    let cfg = catalog::note_cfg(&p.ty)?;
    let note = note?;
    match cfg.unit {
        catalog::NoteUnit::Slice => Some(vec![(36 + note).clamp(0, 127) as u8]),
        catalog::NoteUnit::Semi => Some(vec![(cfg.base + note).clamp(0, 127) as u8]),
        catalog::NoteUnit::Val => None,
        catalog::NoteUnit::Deg => {
            let shift = if p.noprog { 0 } else { music::prog_shift(&scene.prog, scene.prog_deg.as_deref(), &scene.scale, bar) };
            let degs: &[i32] = if p.ty == "chord" { catalog::CHORDS[catalog::pick(catalog::CHORDS.len(), p.b)].deg } else { &[0] };
            Some(degs.iter().map(|d| music::degree_to_midi(cfg.root_of(p) + note + d, cfg.base, scene.key, &scene.scale, shift).clamp(0, 127) as u8).collect())
        }
    }
}

/// Standard MIDI File (type 1) of the patterns of all audible pucks
pub fn export_smf(scene: &Scene, o: &MidiExportOptions) -> Vec<u8> {
    use crate::engine::seq;
    const PROGRAM: [(&str, u8); 8] = [("bass", 33), ("arp", 81), ("fm", 4), ("fat", 90), ("wave", 81), ("chord", 0), ("pluck", 25), ("modal", 12)];
    let bars = o.bars.unwrap_or_else(|| default_bars(scene)).clamp(1, 256) as i64;
    let bpm = o.bpm.unwrap_or(70.0 + 110.0 * scene.master.a.clamp(0.0, 1.0)).max(1.0);
    let master_swing = scene.master.c.clamp(0.0, 1.0);
    let end = bars * 16 * STEP;
    let (sf, mi) = key_signature(scene.key, &scene.scale);
    let mut tracks: Vec<Vec<u8>> = Vec::new();
    let tempo = (60e6 / bpm as f64).round() as u32;
    let first = vec![
        Ev { t: 0, o: -1, d: text_ev(0x03, "Patchtable") },
        Ev { t: 0, o: -1, d: vec![0xff, 0x51, 0x03, (tempo >> 16) as u8, (tempo >> 8) as u8, tempo as u8] },
        Ev { t: 0, o: -1, d: vec![0xff, 0x58, 0x04, 4, 2, 24, 8] },
        Ev { t: 0, o: -1, d: vec![0xff, 0x59, 0x02, sf as u8, mi] },
    ];
    let groove = seq::groove_table(scene.groove.as_ref().map_or("off", |g| g.0.as_str()));
    let groove_amt = scene.groove.as_ref().map_or(1.0, |g| g.1.clamp(0.0, 1.0));
    let links = crate::engine::graph::compute_links(&scene.pucks, scene.manual_cables);
    let list: Vec<&pt_core::Puck> = scene.pucks.iter().filter(|p| {
        let isd = gm_note_of(&p.ty, 0.0).is_some();
        let ism = catalog::kind(&p.ty) == Some(Kind::Source) && catalog::has_notes(&p.ty) && catalog::has_pattern(&p.ty);
        (isd || ism) && match &o.pucks { Some(l) => l.contains(&p.id), None => audible(scene, p.id) }
    }).collect();
    let mut next_ch = 0u8;
    let mut last = end;
    let mut bodies: Vec<Vec<Ev>> = Vec::new();
    for p in list {
        let isd = gm_note_of(&p.ty, 0.0).is_some();
        let mut ch = 9u8;
        if !isd { ch = next_ch % 15; if ch >= 9 { ch += 1; } next_ch += 1; }
        let label = p.ex.get("name").and_then(|v| v.as_str()).map(|s| s.to_string()).unwrap_or_else(|| p.ty.to_uppercase());
        let mut ev = vec![Ev { t: 0, o: -1, d: text_ev(0x03, &label) }];
        if !isd { if let Some((_, prog)) = PROGRAM.iter().find(|(t, _)| *t == p.ty) { ev.push(Ev { t: 0, o: -1, d: vec![0xc0 | ch, *prog] }); } }
        let n = catalog::pat_len(p);
        let pat = catalog::active_pattern(p).unwrap_or_else(|| vec![false; n]);
        let notes = if isd { vec![] } else { catalog::note_table(p).unwrap_or_default() };
        let sw = p.swing.unwrap_or(master_swing);
        let gate = links.gate.get(&p.id).and_then(|g| scene.puck(*g));
        struct On { t: i64, k: u8, vel: u8, len: i64 }
        let mut ons: Vec<On> = Vec::new();
        for gs in 0..bars * 16 {
            let i = (gs % n as i64) as usize;
            let s = gs % 16;
            if !pat[i] { continue; }
            if seq::prob_blocks(p, gs, n) { continue; }
            if let Some(g) = gate { if !g.mute && !seq::gate_allows(g.id, g.a, g.b, g.c, gs) { continue; } }
            let note = if isd { Some(0) } else { notes.get(i).copied().flatten() };
            let Some(keys) = pitches_at(scene, p, note, gs / 16) else { continue };
            let mut gshift = 0.0f64;
            if p.swing.is_none() { gshift += groove[s as usize] as f64 * groove_amt as f64 / 100.0; }
            if let Some(shf) = p.shf.as_ref() { if !shf.is_empty() { gshift += shf[(gs % shf.len() as i64) as usize] as f64 / 100.0; } }
            let t = (gs * STEP + if s % 2 == 1 { js_round(sw as f64 * 0.5 * STEP as f64) } else { 0 } + js_round(gshift * STEP as f64)).max(0);
            let vel = if catalog::acc_at(p, i) { 127 } else { 100 };
            let len = if isd { STEP / 2 } else { ((STEP as f64 * catalog::hold_at(p, i) as f64 * 0.92).round() as i64).max(1) };
            let rat = catalog::rat_at(p, i) as i64;
            let mut seen = std::collections::BTreeSet::new();
            let uniq: Vec<u8> = keys.into_iter().filter(|k| seen.insert(*k)).collect();
            if rat > 1 {
                let d = STEP as f64 / rat as f64;
                for r in 0..rat { for k in &uniq { ons.push(On { t: t + js_round(r as f64 * d), k: *k, vel, len: ((d * if isd { 0.5 } else { 0.92 }).round() as i64).max(1) }); } }
                continue;
            }
            for k in uniq { ons.push(On { t, k, vel, len }); }
        }
        ons.sort_by_key(|x| x.t);
        struct Rec { t: i64, k: u8, vel: u8, end: i64 }
        let mut recs: Vec<Rec> = Vec::new();
        let mut open: HashMap<u8, usize> = HashMap::new();
        for x in ons {
            if let Some(&pi) = open.get(&x.k) { if recs[pi].end > x.t { recs[pi].end = x.t; } }
            recs.push(Rec { t: x.t, k: x.k, vel: x.vel, end: x.t + x.len });
            open.insert(x.k, recs.len() - 1);
        }
        for r in &recs {
            ev.push(Ev { t: r.t, o: 1, d: vec![0x90 | ch, r.k, r.vel] });
            ev.push(Ev { t: (r.t + 1).max(r.end), o: 0, d: vec![0x80 | ch, r.k, 0] });
            last = last.max(r.end);
        }
        bodies.push(ev);
    }
    tracks.push(track(first, end));
    for b in bodies { tracks.push(track(b, last)); }
    let mut out = b"MThd".to_vec();
    out.extend([0, 0, 0, 6, 0, 1]);
    out.extend((tracks.len() as u16).to_be_bytes());
    out.extend((PPQ as u16).to_be_bytes());
    for t in tracks { out.extend(t); }
    out
}
/// Write MIDI file
pub fn write_smf(scene: &Scene, o: &MidiExportOptions, path: &std::path::Path) -> Result<()> {
    std::fs::write(path, export_smf(scene, o)).with_context(|| format!("MIDI-Datei nicht schreibbar: {}", path.display()))
}

#[cfg(test)]
mod tests;
