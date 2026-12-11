//! Connection to the engine (pt-audio) and the MIDI hub: regular upkeep, events, scene fetch,
//! learning, note recording. Runs once per frame (`App::engine_frame`).
use crate::app::App;
use crate::actions::Action;
use crate::i18n::tr;
use crate::midi_hub::{HubEvent, MidiHub};
use crate::noterec::NoteRec;
use crate::play;
use crate::state::ToastKind;
use pt_audio::engine::EngineEvent;
use pt_audio::midi::UiAction;
use pt_core::automation::Param;
use pt_core::{catalog, PuckId};

/// How long a control's controller must rest before the movement counts as one history step
const MIDI_SETTLE: f64 = 0.6;

impl App {
    /// After the engine (re)starts: set the limiter and the master volume
    pub fn after_engine_start(&mut self) {
        self.link = Default::default();
        if !self.engine.running() { return; }
        pt_audio::pool::set_threads(self.settings.audio_threads as usize);
        pt_audio::dsp::set_quality(self.settings.audio_quality);
        self.engine.set_limiter(self.settings.limiter);
        self.engine.set_master_volume(self.settings.volume);
    }

    /// Once per frame: maintain the device, collect events, sync MIDI and solo
    pub fn engine_frame(&mut self) {
        let mut toasts: Vec<(String, ToastKind)> = vec![];
        if self.engine.running() {
            if self.hub.is_none() {
                if let Some(h) = self.engine.handle() { self.hub = Some(MidiHub::new(h.clone())); }
                self.link = Default::default();
            }
            if self.now - self.link.tick >= 1.0 {
                self.link.tick = self.now;
                if let Some(m) = self.engine.tick() { toasts.push((m, ToastKind::Warn)); }
            }
            let mut ended = false;
            for e in self.engine.poll_events() {
                match e {
                    EngineEvent::SongStep(i) => self.on_song_step(i),
                    EngineEvent::SongEnded => ended = true,
                    EngineEvent::Error(m) => toasts.push((format!("{}: {m}", tr("Audio")), ToastKind::Error)),
                    EngineEvent::DeviceLost(m) => toasts.push((format!("{}: {m}", tr("Audio-Gerät weg")), ToastKind::Warn)),
                    EngineEvent::RecordingFinished(r) => {
                        self.recording_wav = false;
                        self.song_rec = false;
                        match r { Ok(p) => {
                            if let Some((scene, t0)) = self.rec_scene.take() {
                                if let Some(pl) = crate::wav_scene::payload(&scene, &crate::app::now_iso(), (self.now - t0) as f32) { if let Err(e) = crate::wav_scene::append_chunk(&p, &pl) { log::warn!("Szene in Aufnahme: {e}"); } }
                            }
                            toasts.push((format!("{}: {}", tr("Aufnahme gespeichert"), p.display()), ToastKind::Ok))
                        } Err(m) => toasts.push((format!("{}: {m}", tr("Aufnahme fehlgeschlagen")), ToastKind::Error)) }
                    }
                    EngineEvent::Bar(_) => { if let Some(k) = self.link.pending_key.take() { self.apply_key(k); } }
                    EngineEvent::Recalled(_) => {}
                    EngineEvent::Fault(id) => {
                        let name = self.doc.scene.puck(id).map(|p| p.ty.clone()).unwrap_or_else(|| id.to_string());
                        toasts.push((format!("{}: {name} (#{id})", tr("Puck wegen Fehler stummgeschaltet")), ToastKind::Error));
                    }
                }
            }
            if self.link.solo != Some(self.table.solo) { self.link.solo = Some(self.table.solo); self.engine.set_solo(self.table.solo); }
            if ended && self.song_playing { self.end_song(); }
            let song = self.song_playing;
            if self.link.song != Some(song) { self.link.song = Some(song); self.engine.set_song(song); }
            self.hub_frame(&mut toasts);
        } else if self.hub.is_some() {
            self.hub = None;
            self.note_rec = None;
        }
        for (t, k) in toasts { self.toast(t, k); }
    }

    fn hub_frame(&mut self, toasts: &mut Vec<(String, ToastKind)>) {
        // 1. Events from the MIDI hub
        let evs: Vec<HubEvent> = match &self.hub { Some(h) => h.rx.try_iter().collect(), None => return };
        let mut params: Vec<(PuckId, &'static str, f32)> = vec![];
        for e in evs {
            match e {
                HubEvent::Ui(a) => match a {
                    UiAction::Undo => self.queue.push(Action::Undo),
                    UiAction::Redo => self.queue.push(Action::Redo),
                    UiAction::Rec => self.queue.push(Action::NoteRecord),
                    UiAction::Tap => self.queue.push(Action::TapTempo),
                    UiAction::Learned => {}
                },
                HubEvent::Chord(c) => self.chord_label = c,
                HubEvent::Key(k) => self.set_key_from_midi(k),
                HubEvent::Param { puck, key, v } => { params.retain(|p| !(p.0 == puck && p.1 == key)); params.push((puck, key, v)); }
                HubEvent::Note { puck, ty, note, vel, step, playing } => self.record_note(puck, &ty, note, vel, step, playing),
            }
        }
        for (id, key, v) in params {
            if let Some(p) = Param::from_key(key) { crate::table::view::set_knob(&mut self.doc, id, p, v); self.link.midi_moved = Some(self.now); }
        }
        if let Some(t) = self.link.midi_moved { if self.now - t > MIDI_SETTLE { self.link.midi_moved = None; self.doc.commit_key(&tr("MIDI-Regler bewegt"), Some("midi-knob")); } }
        let Some(hub) = self.hub.as_mut() else { return };

        // 2. Write the learned mapping into the scene (`router.map()` → `scene.midi`)
        if hub.learned_pending() {
            let map = hub.map();
            if self.doc.scene.midi != map { self.doc.scene.midi = map; self.doc.commit(&tr("MIDI-Zuordnung gelernt")); self.runner.event("midi_map"); }
            hub.ack_learned();
        }
        // 3. Scene and selection for the router
        let sel = self.table.single();
        if (self.link.hub_rev != Some(self.doc.rev) || self.link.hub_sel != Some(sel))
            && hub.set_scene(&self.doc.scene, sel) { self.link.hub_rev = Some(self.doc.rev); self.link.hub_sel = Some(sel); }
        // 4. Settings
        let m = &self.settings.midi;
        if self.link.opts.as_ref() != Some(m) {
            hub.set_options(m);
            hub.set_follow(m.follow_ccs, m.follow_mode);
            hub.set_key_zone(m.key_split, m.key_channel);
            self.link.opts = Some(m.clone());
        }
        let want = (m.inputs.clone(), m.clock_follow);
        if self.link.inputs.as_ref() != Some(&want) {
            let clock_changed = self.link.inputs.as_ref().is_some_and(|l| l.1 != want.1);
            let errs = if clock_changed { hub.reconnect(&want.0, want.1) } else { hub.sync_inputs(&want.0, want.1) };
            for e in errs { toasts.push((format!("MIDI {e}"), ToastKind::Warn)); }
            self.link.inputs = Some(want);
            self.link.retry = self.now;
        } else if self.now - self.link.retry > 5.0 {
            // Devices that are plugged in later
            self.link.retry = self.now;
            if hub.connected().len() < want.0.len() { let _ = hub.sync_inputs(&want.0, want.1); }
        }
        if self.link.notes_out != Some((m.notes_send, m.output.clone())) {
            self.link.notes_out = Some((m.notes_send, m.output.clone()));
            if let Some(er) = hub.set_notes_out(m.notes_send, m.output.as_deref(), &self.doc.scene) { toasts.push((format!("{}: {er}", tr("Noten ausgeben")), ToastKind::Warn)); }
        }
        if m.notes_send && self.link.notes_rev != Some(self.doc.rev) { self.link.notes_rev = Some(self.doc.rev); hub.notes_scene(&self.doc.scene); }
        if self.link.clock_out != Some(m.clock_send) {
            self.link.clock_out = Some(m.clock_send);
            if let Some(e) = hub.set_clock_out(m.clock_send, m.output.as_deref()) { toasts.push((format!("{}: {e}", tr("MIDI-Takt senden")), ToastKind::Warn)); }
        }
    }

    /// Key by key press: immediately or at the start of the next bar
    fn set_key_from_midi(&mut self, k: u8) {
        if self.settings.midi.key_at_bar && self.pos.playing { self.link.pending_key = Some(k); return; }
        self.apply_key(k);
    }
    pub fn apply_key(&mut self, k: u8) {
        let k = k as i32 % 12;
        if self.doc.scene.key != k {
            self.doc.scene.key = k;
            self.doc.commit_key(&format!("{}: {}", tr("Tonart"), crate::i18n::note_names()[k as usize]), Some("key"));
        }
    }

    /// Song step has begun in the engine: adopt the scene into the document (the engine is already crossfading)
    fn on_song_step(&mut self, idx: usize) {
        let Some(slot) = self.doc.scene.scenes.song.steps.get(idx).map(|s| s.slot as usize) else { return };
        let mut s = self.doc.scene.clone();
        let bank = self.doc.scene.scenes.clone();
        if bank.recall(slot, &mut s, &self.doc.scene.auto.clone()) {
            let label = format!("{} {}", tr("Szene abgerufen:"), crate::scene_ext::scene_label(&bank, slot));
            self.doc.commit_external(&label, s);
            self.runner.event("scene_switch");
        }
    }

    // ------------------------------------------------------------------ Note recording
    /// Recording target: the selected puck with a note sequence, otherwise the first melodic one
    fn rec_target(&self) -> Option<PuckId> {
        let ok = |id: PuckId| self.doc.scene.puck(id).is_some_and(|p| catalog::note_cfg(&p.ty).is_some() && catalog::has_pattern(&p.ty));
        self.table.single().filter(|i| ok(*i)).or_else(|| self.doc.scene.pucks.iter().map(|p| p.id).find(|i| ok(*i)))
    }
    pub fn toggle_note_rec(&mut self) {
        if self.note_rec.is_some() { self.stop_note_rec(); return; }
        let Some(hub) = &self.hub else { self.warn(tr("Ohne Audio-Gerät lassen sich keine Noten aufnehmen.")); return };
        let Some(target) = self.rec_target() else { self.warn(tr("Kein Melodie-Puck auf dem Tisch.")); return };
        hub.cancel_learn();
        hub.set_recording(true);
        let mut rec = NoteRec::start(Some(target));
        if self.settings.midi.rec_clear { rec.clear_first(&mut self.doc.scene, target, true); self.doc.live_structure(); }
        self.note_rec = Some(rec);
        self.table.selected.clear();
        self.table.selected.insert(target);
        if self.engine.playing { self.info(tr("Aufnahme läuft: spiele Töne, sie landen auf dem klingenden Schritt. Esc beendet.")); }
        else { self.info(tr("Schritt-Eingabe: spiele Töne. → Pause, ← zurück, Esc beendet.")); }
    }
    pub fn stop_note_rec(&mut self) {
        let Some(rec) = self.note_rec.take() else { return };
        if let Some(h) = &self.hub { h.set_recording(false); }
        if rec.count > 0 {
            self.doc.commit(&tr("Noten aufgenommen"));
            self.ok(format!("{} {}", rec.count, if rec.count == 1 { tr("Ton aufgenommen") } else { tr("Töne aufgenommen") }));
            self.unlock("first_steps");
        } else { self.info(tr("Aufnahme beendet, nichts aufgenommen")); }
    }
    fn record_note(&mut self, puck: PuckId, ty: &str, note: u8, vel: f32, step: i64, playing: bool) {
        let clear = self.settings.midi.rec_clear;
        let Some(rec) = self.note_rec.as_mut() else { return };
        let done = if play::is_drum(ty) { rec.drum(&mut self.doc.scene, puck, step, playing, clear) } else { rec.note(&mut self.doc.scene, puck, note, vel, step, playing, clear) };
        if done.is_some() { self.doc.live_structure(); }
    }
    /// Recording keys: Esc ends, → / ← while stopped at the bar (step entry). `true` = consumed
    pub fn note_rec_key(&mut self, key: egui::Key, m: egui::Modifiers, pressed: bool) -> bool {
        if self.note_rec.is_none() || !pressed || m.ctrl || m.alt || m.command { return false; }
        match key {
            egui::Key::Escape => { self.stop_note_rec(); true }
            egui::Key::ArrowRight | egui::Key::ArrowLeft if !self.pos.playing => {
                let fwd = key == egui::Key::ArrowRight;
                if let Some(rec) = self.note_rec.as_mut() { if rec.advance(&mut self.doc.scene, fwd) { self.doc.live_structure(); } }
                true
            }
            _ => false,
        }
    }
}
