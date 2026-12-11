//! The application: state, main loop (eframe), command dispatch, files, engine sync, autosave.
use crate::actions::{self, Action, KeyCtx, Mods, TableDlg};
#[cfg(target_os = "android")]
use crate::android::rfd; // Android: replacement for the file dialogs (see android.rs)
use crate::adapters::{self, Engine};
use crate::doc::Doc;
use crate::i18n::{self, tr};
use crate::lessons::{self, Library, Progress, Runner};
use crate::level::{Feature, Level};
use crate::midi_hub::MidiHub;
use crate::noterec::NoteRec;
use crate::jobs::{JobResult, Jobs};
use crate::panels::inspector::InspState;
use crate::recovery::Recovery;
use crate::scene_ext as se;
use crate::settings::{Settings, Theme};
use crate::state::{Bank, Pending, Toast, ToastKind, Windows};
use crate::table::view::{self, TableEnv, TableEvent, TableState};
use egui::{Context, Key, ViewportCommand};
use pt_audio::device::{Meters, Position};
use pt_core::edit::Snapshot;
use pt_core::{PuckId, Scene};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use crate::achievements;
use std::time::Instant;

pub const APP_NAME: &str = "Patchtable";

/// fallback font for arrows, symbols and transport characters that the built-in egui fonts lack (DejaVu Sans, free licence,
/// see assets/fonts/LICENSE-DejaVu.txt). It sits behind the default fonts, so it only replaces missing characters.
pub fn install_fonts(ctx: &Context) { crate::theme::install_fonts(ctx); }

/// crossfade between scenes (crossfade time in bars)
pub struct Blend { pub from: Scene, pub slot: usize, pub start: f64, pub dur: f64 }

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ShotFor { Preview }

#[derive(Default)]
pub struct Tips { pub shown: std::collections::HashSet<String> }

pub struct App {
    pub settings: Settings,
    pub doc: Doc,
    pub table: TableState,
    pub engine: Engine,
    pub recovery: Recovery,
    pub jobs: Jobs,
    pub win: Windows,
    pub toasts: Vec<Toast>,
    pub pending: Option<Pending>,
    pub queue: Vec<Action>,
    pub clipboard: Option<Snapshot>,
    pub ach: crate::achievements::AchState,
    pub paste_count: u32,
    pub bank: Bank,
    pub insp: InspState,
    pub side: crate::panels::side::SideState,
    pub dlg: crate::dialogs::DialogState,
    pub lib: Library,
    pub progress: Progress,
    pub runner: Runner,
    pub t0: Instant,
    pub now: f64,
    pub dt: f32,
    /// frames drawn per second (smoothed, Settings → Audio) and the counter for it
    pub fps: f32,
    fps_frames: u32,
    fps_t: f64,
    /// All images drawn so far (diagnostics, tests)
    pub frames: u64,
    pub pos: Position,
    pub meters: Meters,
    pub sim_t: f64,
    pub recording_wav: bool,
    pub tap_times: Vec<f64>,
    pub fullscreen: bool,
    pub preview: Option<Vec<u8>>,
    pub shot_for: Option<ShotFor>,
    pub last_shot: f64,
    pub last_latest_rev: u64,
    pub last_point: f64,
    pub last_point_rev: u64,
    pub last_settings_save: f64,
    pub settings_dirty: bool,
    pub blend: Option<Blend>,
    pub song_playing: bool,
    /// the running WAV recording was started with "Record song" (ends together with the song)
    pub song_rec: bool,
    pub last_song_bar: i64,
    pub tour_step: usize,
    pub lesson_tick: f64,
    pub last_title: String,
    pub tips: Tips,
    pub quit_ok: bool,
    /// "Restart now" was chosen after a self-update (point in time); on quitting the new version then starts
    pub restart_after_exit: Option<f64>,
    pub piano_down: std::collections::HashSet<Key>,
    pub last_pos_step: i64,
    pub light: bool,
    pub crash_recovered: bool,
    pub apply_pending_appearance: bool,
    pub shot_slot: Arc<std::sync::Mutex<Option<Arc<egui::ColorImage>>>>,
    /// MIDI hub (only with a running engine) and note recording
    pub hub: Option<MidiHub>,
    pub note_rec: Option<NoteRec>,
    pub chord_label: Option<String>,
    pub link: EngineLink,
    /// single instance: receiving files/links that a second start passes on
    pub instance: Option<crate::launch::Instance>,
    /// dropout monitoring for "load too high"
    pub overload: crate::perf::Overload,
    /// last error messages for "Report a bug" (in memory only)
    pub error_log: Vec<String>,
    /// table and start time of the running WAV recording (for the `sona` block)
    pub rec_scene: Option<(Scene, f64)>,
    /// open editor windows of the VST3 plugins (feature `editor`)
    pub editors: crate::editor_window::Editors,
    /// keyboard mode `V` (drag cables with keys)
    pub cable_kb: Option<crate::access::CableKb>,
    /// text for screen readers (cached) and the last announcement
    pub a11y: crate::access::A11y,
    pub a11y_key: (u64, Vec<PuckId>, bool, i32),
    pub live: String,
    /// the loaded table needs a higher view than the chosen one (notice bar "Switch view?")
    pub level_hint: Option<Level>,
    /// notices that have already been shown (level + types), so that they do not return
    pub level_told: std::collections::HashSet<String>,
    /// `Doc::rev` and time of the last change
    pub last_change: (u64, f64),
    /// preview of the templates in the gallery (drawn): identifier → points
    pub tpl_previews: std::collections::HashMap<String, crate::dialogs::previews::TplPreview>,
    /// notice about a new program version, self-update
    pub updates: crate::dialogs::updates::UpdateState,
}

/// what the UI last reported to the engine (so that only changes are sent)
#[derive(Default)]
pub struct EngineLink {
    pub tick: f64,
    pub hub_rev: Option<u64>,
    pub hub_sel: Option<Option<PuckId>>,
    pub opts: Option<crate::settings::MidiSettings>,
    pub inputs: Option<(Vec<String>, bool)>,
    pub retry: f64,
    pub solo: Option<Option<PuckId>>,
    pub song: Option<bool>,
    pub clock_out: Option<bool>,
    pub midi_moved: Option<f64>,
    pub pending_key: Option<u8>,
    pub notes_out: Option<(bool, Option<String>)>,
    pub notes_rev: Option<u64>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, settings: Settings) -> App { Self::with_ctx(&cc.egui_ctx, settings) }

    /// like `new`, but only with the egui context (for tests without a window)
    pub fn with_ctx(ctx: &egui::Context, settings: Settings) -> App {
        let mut settings = settings;
        settings.sanitize();
        pt_audio::dsp::set_quality(settings.audio_quality);
        i18n::set_language(settings.effective_language());
        install_fonts(ctx);
        ctx.set_zoom_factor(settings.ui_scale.clamp(0.6, 3.0));
        let light = settings.theme == Theme::Light;
        crate::theme::begin_frame(ctx, light, cfg!(target_os = "android"), None);
        adapters::register_vst();
        adapters::sync_vst_trust(&settings.paths);
        let recovery = Recovery::new(Settings::data_dir().join("recovery"), settings.saving.max_recovery_points as usize);
        let crashed = settings.saving.recovery && recovery.begin_session();
        let mut engine = Engine::default();
        let doc = { let mut s0 = Scene::default(); s0.master.b = settings.volume; s0.sync_master(); Doc::new(s0) };
        engine.start(&settings.audio, &doc.scene);
        let start_err = engine.error.clone();
        let mut jobs = Jobs::new();
        jobs.set_ctx(ctx.clone());
        let mut lib = Library::builtin();
        lib.add_dir(&Settings::data_dir().join("lessons"));
        let mut app = App {
            win: Windows { welcome: !settings.welcome_seen, ..Default::default() },
            settings, doc, table: TableState::default(), engine, recovery, jobs, toasts: vec![], pending: None, queue: vec![],
            clipboard: None, ach: Default::default(), paste_count: 0, bank: Bank::load(), insp: InspState::default(), side: Default::default(), dlg: Default::default(), lib,
            progress: Progress::load(), runner: Runner::default(), t0: Instant::now(), now: 0.0, dt: 0.016, fps: 0.0, fps_frames: 0, fps_t: 0.0, frames: 0, pos: Position::default(), meters: Meters::default(),
            sim_t: 0.0, recording_wav: false, tap_times: vec![], fullscreen: false, preview: None, shot_for: None, last_shot: -100.0, last_latest_rev: 0,
            last_point: 0.0, last_point_rev: 0, last_settings_save: 0.0, settings_dirty: false, blend: None, song_playing: false, song_rec: false, last_song_bar: -1, tour_step: 0,
            lesson_tick: 0.0, last_title: String::new(), tips: Tips::default(), quit_ok: false, restart_after_exit: None, piano_down: Default::default(), last_pos_step: -1, light, crash_recovered: false, apply_pending_appearance: false, shot_slot: Default::default(),
            hub: None, note_rec: None, chord_label: None, link: EngineLink::default(), instance: None, overload: Default::default(), error_log: vec![], rec_scene: None, editors: Default::default(), cable_kb: None, a11y: Default::default(), a11y_key: (u64::MAX, vec![], false, 0), live: String::new(),
            level_hint: None, level_told: Default::default(), last_change: (0, 0.0), tpl_previews: Default::default(), updates: Default::default(),
        };
        app.after_engine_start();
        if let Some(e) = start_err { app.warn(format!("{}: {}", tr("Kein Audio-Gerät"), e)); }
        if crashed && app.recovery.load_latest().is_some() { app.pending = Some(Pending::RestoreSession); app.win.welcome = false; }
        if !app.settings.tour_done && app.settings.welcome_seen && app.pending.is_none() { app.win.tour = false; }
        app
    }

    // ------------------------------------------------------------------ Notices
    pub fn toast(&mut self, text: impl Into<String>, kind: ToastKind) { self.toasts.push(Toast { text: text.into(), kind, born: self.now }); if self.toasts.len() > 6 { self.toasts.remove(0); } }
    pub fn info(&mut self, t: impl Into<String>) { self.toast(t, ToastKind::Info) }
    pub fn ok(&mut self, t: impl Into<String>) { self.toast(t, ToastKind::Ok) }
    pub fn warn(&mut self, t: impl Into<String>) { self.toast(t, ToastKind::Warn) }
    /// announcement for screen readers (live region) and at the same time visible as a notice
    pub fn announce(&mut self, t: impl Into<String>) { let t = t.into(); self.live = t.clone(); self.toast(t, ToastKind::Info); }
    pub fn error(&mut self, t: impl Into<String>) { let t = t.into(); self.error_log.push(t.clone()); if self.error_log.len() > 20 { self.error_log.remove(0); } self.toast(t, ToastKind::Error) }
    /// also count an event for lesson goals and badges
    pub fn ev(&mut self, name: &str) {
        self.runner.event(name);
        crate::achievements::bump(&mut self.settings.stats, &format!("ev:{name}"), 1);
        self.ach.stats_dirty = true; self.settings_dirty = true;
        if name == "play" && self.doc.scene.pucks.iter().all(|p| p.ty == "master") { self.unlock("secret_silence"); }
    }
    /// unlock a badge (without a notice); `true` if it is new
    fn unlock_quiet(&mut self, id: &str) -> bool {
        if crate::achievements::def(id).is_none() || self.settings.achievements.iter().any(|a| a == id) { return false; }
        self.settings.achievements.push(id.to_string());
        self.settings_dirty = true;
        true
    }
    pub fn unlock(&mut self, id: &str) {
        if !self.unlock_quiet(id) { return; }
        if let Some(d) = crate::achievements::def(id) { self.toast(format!("★ {}", if d.4 { format!("{} ({})", tr(d.2), tr("Geheim")) } else { tr(d.2).into_owned() }), ToastKind::Ok); }
        self.unlock_meta();
    }
    /// several at once (for example on the first start with an old table): at most two single notices, otherwise one collective message
    fn unlock_many(&mut self, ids: &[&str]) {
        let new: Vec<&str> = ids.iter().copied().filter(|i| self.unlock_quiet(i)).collect();
        if new.is_empty() { return; }
        if new.len() <= 2 { for id in &new { if let Some(d) = crate::achievements::def(id) { self.toast(format!("★ {}", tr(d.2)), ToastKind::Ok); } } }
        else { self.toast(format!("★ {} {}", new.len(), tr("neue Abzeichen")), ToastKind::Ok); }
        self.unlock_meta();
    }
    /// collective badges ("Ten badges" …) after every unlocking
    fn unlock_meta(&mut self) {
        let n = self.settings.achievements.iter().filter(|a| crate::achievements::def(a).is_some()).count();
        let total = crate::achievements::DEFS.len();
        let mut hit = vec![];
        for (min, id) in [(10, "ach_10"), (25, "ach_25"), (50, "ach_50")] { if n >= min { hit.push(id); } }
        if n + 1 >= total { hit.push("ach_all"); }
        let new: Vec<&str> = hit.into_iter().filter(|i| self.unlock_quiet(i)).collect();
        for id in new { if let Some(d) = crate::achievements::def(id) { self.toast(format!("★ {}", tr(d.2)), ToastKind::Ok); } }
    }
    pub fn lang(&self) -> &'static str { i18n::language() }

    pub fn selection(&self) -> Vec<PuckId> { self.table.sorted() }
    fn non_master_selection(&self) -> Vec<PuckId> { self.table.sorted().into_iter().filter(|i| self.doc.scene.puck(*i).map(|p| p.ty != "master").unwrap_or(false)).collect() }

    // ------------------------------------------------------------------ Files
    pub fn new_doc(&mut self, scene: Scene, path: Option<PathBuf>) { self.new_doc_with(scene, path, true); }
    /// like `new_doc`; `announce_level = false` for tables loaded by the system (templates): no notice "uses features from …"
    pub fn new_doc_with(&mut self, mut scene: Scene, path: Option<PathBuf>, announce_level: bool) {
        self.force_volume(&mut scene); // the volume of the program applies to every table, not the saved one
        self.doc.replace(scene, path);
        self.ach.peak = 0;
        self.ach.settled = false; // loading does not count: the new table is only recorded as the starting point
        self.table = TableState::default();
        self.engine.rewind();
        self.blend = None;
        self.note_rec = None;
        if let Some(h) = &self.hub { h.set_recording(false); h.all_notes_off(); }
        self.sync_engine(true);
        self.check_level_hint_with(announce_level);
        self.check_missing(false);
    }
    /// If the table needs a higher view, ask once per table content whether to switch
    /// (not in lessons: there the lesson sets the level).
    pub fn check_level_hint(&mut self) { self.check_level_hint_with(true); }
    fn check_level_hint_with(&mut self, announce: bool) {
        if self.runner.active.is_some() { return; }
        if crate::level::scene_needs(&self.doc.scene) <= self.settings.level { self.level_hint = None; return; }
        match crate::level::level_hint_for(&self.doc.scene, self.settings.level, &mut self.level_told, announce) {
            Some(n) => self.level_hint = Some(n),
            None => { if !announce { self.level_hint = None; } }
        }
    }
    /// "Idea": random table in the chosen key and scale (`seed` empty = new random)
    pub fn do_idea(&mut self, seed: Option<u32>) {
        let seed = seed.unwrap_or_else(crate::idea::fresh_seed);
        let prog = if self.doc.scene.prog == "custom" { "off".to_string() } else { self.doc.scene.prog.clone() };
        match crate::idea::make(seed, self.doc.scene.key, &self.doc.scene.scale, &prog) {
            Some((s, shape)) => { let name = s.name.clone(); self.new_doc(s, None); self.doc.dirty = true; self.table.fit_pending = true; self.info(format!("„{}“ ({}) – {}", name, tr(shape), tr("derselbe Startwert baut denselben Tisch"))); }
            None => self.error(tr("Idee konnte nicht gebaut werden")),
        }
    }
    pub fn do_new(&mut self) { self.new_doc(Scene::default(), None); self.info(tr("Neuer Tisch")); }
    pub fn open_dialog(&mut self) {
        let mut d = rfd::FileDialog::new().add_filter("Patchtable", &["ptbl", "ptable", "wav"]).add_filter(tr("Alle Dateien").into_owned(), &["*"]);
        let dir = self.settings.paths.tables_dir();
        if dir.is_dir() { d = d.set_directory(dir); }
        if let Some(p) = d.pick_file() { self.open_path(&p); }
    }
    pub fn open_path(&mut self, p: &Path) {
        match adapters::load_scene(p) {
            Ok(l) => {
                let path = if pt_core::format::has_table_extension(p) { Some(p.to_path_buf()) } else { None };
                self.new_doc(l.scene, path);
                self.table.fit_pending = l.needs_fit;
                self.settings.push_recent(p);
                self.settings_dirty = true;
                for n in l.legacy_notes { self.warn(n); }
                self.ok(format!("{}: {}", tr("Geöffnet"), p.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()));
            }
            Err(e) => self.error(format!("{}: {}", tr("Öffnen fehlgeschlagen"), e)),
        }
    }
    pub fn save(&mut self) -> bool {
        match self.doc.path.clone() { Some(p) => self.save_to(&p), None => self.save_as() }
    }
    pub fn save_as(&mut self) -> bool {
        let mut d = rfd::FileDialog::new().add_filter("Patchtable", &["ptbl"]).set_file_name(format!("{}.ptbl", sanitize_name(&self.doc.scene.name)));
        let dir = self.settings.paths.tables_dir();
        let _ = std::fs::create_dir_all(&dir);
        if dir.is_dir() { d = d.set_directory(dir); }
        match d.save_file() {
            Some(mut p) => { if p.extension().is_none() { p.set_extension("ptbl"); } self.save_to(&p) }
            None => false,
        }
    }
    pub fn save_to(&mut self, p: &Path) -> bool {
        let s = adapters::with_vst_state(&self.doc.scene);
        match adapters::save_scene(p, &s, self.preview.as_deref(), self.settings.saving.backup_on_save) {
            Ok(()) => {
                self.doc.mark_saved(Some(p.to_path_buf()));
                self.settings.push_recent(p);
                self.settings_dirty = true;
                self.ok(tr("Gespeichert"));
                achievements::bump(&mut self.settings.stats, "saves", 1); self.ach.stats_dirty = true;
                self.unlock("first_save");
                true
            }
            Err(e) => { self.error(format!("{}: {}", tr("Speichern fehlgeschlagen"), e)); false }
        }
    }
    /// action that would discard unsaved changes: ask first
    fn guard(&mut self, a: Action) -> bool {
        if self.doc.dirty && self.doc.scene.pucks.len() > 1 { self.pending = Some(Pending::DiscardThen(a)); false } else { true }
    }

    // ------------------------------------------------------------------ Engine
    /// scene for the engine (solo acts in the engine itself: `EngineHandle::set_solo`)
    pub fn engine_scene(&self) -> Scene { self.doc.scene.clone() }
    /// changes of the document to the engine: structure → `set_scene`, dragging a control → `set_param`
    pub fn sync_engine(&mut self, force: bool) {
        let sync = self.doc.take_sync();
        let mut full = sync.full || force;
        if !full {
            for (id, k, v) in &sync.params {
                // the engine knows only a, b, c and level as a fast path; everything else goes through the whole scene
                if matches!(*k, "a" | "b" | "c" | "level") { self.engine.set_param(*id, k, *v); } else { full = true; break; }
            }
        }
        if full { self.engine.set_scene(&self.doc.scene); self.link.solo = None; }
    }

    // ------------------------------------------------------------------ Time, position
    fn tick_clock(&mut self, ctx: &Context) {
        let t = self.t0.elapsed().as_secs_f64();
        self.dt = ((t - self.now) as f32).clamp(0.0, 0.1);
        self.now = t;
        self.frames += 1;
        self.fps_frames += 1;
        if t - self.fps_t >= 1.0 { self.fps = (self.fps_frames as f64 / (t - self.fps_t)) as f32; self.fps_frames = 0; self.fps_t = t; }
        if self.engine.running() {
            self.pos = self.engine.position();
            self.meters = self.engine.meters();
            self.overload.update(t, self.meters.xruns, self.pos.playing);
        } else {
            // without an audio device the display keeps running with its own clock (playhead, scenes, song)
            let bpm = self.doc.scene.bpm() as f64;
            if self.engine.playing { self.sim_t += self.dt as f64; }
            let step = (self.sim_t / (15.0 / bpm)).floor() as i64;
            self.pos = Position { playing: self.engine.playing, bar: step.div_euclid(16), step, bpm: bpm as f32 };
            self.meters = Meters::default();
        }
        if let Some(d) = repaint_delay(self.engine.playing) { ctx.request_repaint_after(d); }
    }

    // ------------------------------------------------------------------ Tastatur
    fn handle_keys(&mut self, ctx: &Context) {
        // text input swallows all keys. If only a button has the focus (it stays there after a click), the keyboard shortcuts still apply –
        // except space, enter, tab and arrows, which egui itself then needs for the button and the keyboard navigation.
        let text_focus = ctx.text_edit_focused();
        if text_focus { return; }
        let button_focus = ctx.egui_wants_keyboard_input();
        let level = self.settings.level;
        let kc = KeyCtx { has_selection: !self.table.selected.is_empty(), multi: self.table.selected.len() > 1, piano: self.settings.midi.computer_piano, level };
        let events: Vec<(Key, egui::Modifiers, bool, bool)> = ctx.input(|i| i.events.iter().filter_map(|e| match e { egui::Event::Key { key, pressed, modifiers, repeat, .. } => Some((*key, *modifiers, *pressed, *repeat)), _ => None }).collect());
        for (key, m, pressed, repeat) in events {
            if self.cable_kb.is_some() { if pressed && !repeat || pressed && matches!(key, Key::ArrowLeft | Key::ArrowRight | Key::ArrowUp | Key::ArrowDown | Key::Tab) { self.cable_key(key, m); } continue; }
            if self.note_rec_key(key, m, pressed) { continue; }
            if self.settings.midi.computer_piano && !m.command && !m.alt && self.piano_key(key, pressed, repeat) { continue; }
            if !pressed { continue; }
            if button_focus && matches!(key, Key::Space | Key::Enter | Key::Tab | Key::ArrowLeft | Key::ArrowRight | Key::ArrowUp | Key::ArrowDown) { continue; }
            if repeat && !matches!(key, Key::ArrowLeft | Key::ArrowRight | Key::ArrowUp | Key::ArrowDown | Key::Comma | Key::Period | Key::PageUp | Key::PageDown | Key::Plus | Key::Minus | Key::Equals) { continue; }
            if let Some(a) = actions::map_key(key, Mods::from(m), &kc) { self.queue.push(a); }
        }
    }
    fn piano_key(&mut self, key: Key, pressed: bool, repeat: bool) -> bool {
        const ROW: [Key; 12] = [Key::A, Key::W, Key::S, Key::E, Key::D, Key::F, Key::T, Key::G, Key::Z, Key::H, Key::U, Key::J];
        let Some(i) = ROW.iter().position(|k| *k == key) else { return false };
        let Some(target) = self.settings.midi.keyboard_target.or_else(|| self.table.single()) else { return true };
        let note = 60 + i as u8;
        // the computer piano runs through the same play aids as a MIDI keyboard (chord, hold, arpeggio, recording)
        if pressed && !repeat {
            if let Some(h) = &self.hub { h.note_on(target, note, 0.8); } else { self.engine.note_on(target, note, 0.8); }
            self.piano_down.insert(key);
        }
        if !pressed {
            if let Some(h) = &self.hub { h.note_off(target, note); } else { self.engine.note_off(target, note); }
            self.piano_down.remove(&key);
        }
        true
    }

    // ------------------------------------------------------------------ Befehle
    pub fn run_queue(&mut self, ctx: &Context) {
        let mut guard = 0;
        while !self.queue.is_empty() && guard < 64 {
            guard += 1;
            let a = self.queue.remove(0);
            self.dispatch(a, ctx);
        }
    }

    pub fn set_level(&mut self, l: Level) {
        self.settings.level = l;
        self.settings_dirty = true;
        if l == Level::Expert { self.unlock("expert"); }
        // types that the level does not know stay on the table; only the bar switches
        if crate::level::type_level("kick") > l { self.settings.level = Level::Beginner; }
        let tab = self.settings.palette_tab.clone();
        if crate::panels::palette::tab_groups(&tab, l).is_empty() { self.settings.palette_tab = "source".into(); }
    }

    pub fn dispatch(&mut self, a: Action, ctx: &Context) {
        use Action::*;
        let can_edit = true;
        match a.clone() {
            New => { if self.guard(a) { self.do_new(); } }
            Open => { if self.guard(a) { self.open_dialog(); } }
            OpenRecent(i) => { if let Some(p) = self.settings.recent.get(i).cloned() { if self.guard(a) { self.open_path(Path::new(&p)); } } }
            OpenPath(p) => { if self.guard(a) { self.open_path(&p); } }
            StartLesson(id) => { if self.lib.lessons.contains_key(&id) { if self.guard(a) { self.start_lesson(&id); } } else { self.warn(format!("{}: {}", tr("Lektion unbekannt"), id)); } }
            Save => { self.save(); }
            SaveAs => { self.save_as(); }
            ExportWav | ExportStems | ExportLoop | ExportMidi => { self.dlg.export_kind = match a { ExportStems => adapters::ExportKind::Stems, ExportLoop => adapters::ExportKind::Loop, ExportMidi => adapters::ExportKind::Midi, _ => adapters::ExportKind::Wav }; self.win.export = true; self.ev(if matches!(a, ExportMidi) { "export_midi" } else { "export" }); }
            Quit => { if self.doc.dirty && self.doc.scene.pucks.len() > 1 && !self.quit_ok { self.pending = Some(Pending::DiscardThen(Quit)); } else { self.quit_ok = true; ctx.send_viewport_cmd(ViewportCommand::Close); } }
            Template(id) => { if self.guard(a) { let s = adapters::template(&id); self.new_doc_with(s, None, false); self.table.fit_pending = true; self.info(tr("Vorlage geladen")); } }
            Gallery => self.win.gallery = true,
            Notes => self.win.notes = true,
            Recover => self.win.recover = true,
            UnplugAll => { self.doc.scene.clear_cables(); self.doc.commit(&tr("Eigene Kabel entfernt")); }
            SelectionToBank => self.to_bank(),
            LoadSample(id, path) => self.load_sample(id, &path),
            Audition(id, note, on) => { if on { self.engine.note_on(id, note, 0.9); } else { self.engine.note_off(id, note); } }
            VstEditor(id, on) => self.vst_editor(id, on),
            Undo => { if self.doc.undo() { self.table.prune(&self.doc.scene); self.ev("undo"); } }
            Redo => { if self.doc.redo() { self.table.prune(&self.doc.scene); self.ev("redo"); } }
            Cut => { self.copy_sel(); self.delete_sel(); self.ev("cut"); }
            Copy => { self.copy_sel(); self.ev("copy"); }
            Paste => self.paste(),
            Duplicate => {
                let ids = self.non_master_selection();
                if let Some(r) = self.doc.scene.duplicate_group(&ids) {
                    if !r.made.is_empty() { self.table.selected = r.made.iter().copied().collect(); self.doc.commit(&tr("Dupliziert")); self.ev("duplicate"); }
                    if r.skipped > 0 { self.warn(tr("Nicht alle Slaves konnten dupliziert werden (keine freie Taste).")); }
                }
            }
            SelectAll => { self.table.selected = self.doc.scene.pucks.iter().map(|p| p.id).collect(); self.ev("select"); }
            Delete => self.delete_sel(),
            Commands => { self.win.palette = true; self.dlg.palette_query.clear(); self.dlg.palette_sel = 0; self.ev("commands"); }
            HistoryList => self.win.history = true,
            Fullscreen => { self.fullscreen = !self.fullscreen; ctx.send_viewport_cmd(ViewportCommand::Fullscreen(self.fullscreen)); }
            ZoomIn => { view::zoom_by(&mut self.doc, &self.table, 1.2); self.ev("zoom"); }
            ZoomOut => { view::zoom_by(&mut self.doc, &self.table, 1.0 / 1.2); self.ev("zoom"); }
            FitAll => { view::fit_all(&mut self.table, &self.doc); self.ev("fit"); }
            PaletteAddPuck => { self.win.palette = true; self.dlg.palette_query = format!("{} ", tr("Puck anlegen:")); self.dlg.palette_sel = 0; self.dlg.palette_cursor_end = true; }
            DescribeTable => {
                let t = crate::access::table_summary(&self.doc.scene, &self.table.sorted(), self.engine.playing, self.doc.scene.bpm());
                self.announce(t);
            }
            CableKeys => {
                match crate::access::start_cable(&self.doc.scene, &self.table.sorted()) {
                    Ok(c) => { let t = c.announce(&self.doc.scene); self.cable_kb = Some(c); self.update_cable_preview(); self.announce(t); }
                    Err(e) => self.announce(e),
                }
            }
            StepCursor(d) => {
                if let Some(id) = self.table.single() {
                    if let Some(p) = self.doc.scene.puck(id).filter(|p| pt_core::catalog::has_pattern(&p.ty)) {
                        let len = pt_core::catalog::pat_len(p).max(1) as i32;
                        let cur = self.table.step_cursor.filter(|c| c.0 == id).map(|c| c.1 as i32).unwrap_or(if d > 0 { -1 } else { 0 });
                        self.table.step_cursor = Some((id, (cur + d).rem_euclid(len) as usize));
                    }
                }
            }
            StepToggle => {
                if let Some((id, i)) = self.table.step_cursor.filter(|c| self.table.single() == Some(c.0)) {
                    if let Some(on) = self.doc.scene.toggle_step(id, i, None) { self.doc.commit(&format!("{} {} {}", se::label_of(self.doc.scene.puck(id).unwrap()), tr("Schritt"), i + 1)); let _ = on; }
                }
            }
            SelectPuck(id) => { if self.doc.scene.puck(id).is_some() { self.table.select_one(id); view::focus_on(&mut self.table, &self.doc, &[id]); } }
            MuteGroup(g) => {
                let ids: Vec<PuckId> = self.doc.scene.pucks.iter().filter(|p| p.ty != "master" && p.ex.get("grp").and_then(|x| x.as_u64()) == Some(g as u64)).map(|p| p.id).collect();
                if !ids.is_empty() {
                    let all_muted = ids.iter().all(|i| self.doc.scene.puck(*i).is_some_and(|p| p.mute));
                    for i in ids { if let Some(p) = self.doc.scene.puck_mut(i) { p.mute = !all_muted; } }
                    self.doc.commit(&format!("{} {}", tr("Gruppe stumm/hörbar:"), g));
                }
            }
            TogglePiano => { self.settings.midi.computer_piano = !self.settings.midi.computer_piano; self.settings_dirty = true; self.info(if self.settings.midi.computer_piano { tr("Computer-Klavier an") } else { tr("Computer-Klavier aus") }); }
            ToggleLimiter => { self.settings.limiter = !self.settings.limiter; self.settings_dirty = true; if let Some(h) = self.engine.handle() { h.set_limiter(self.settings.limiter); } }
            FocusSelected => { let ids = self.selection(); if !ids.is_empty() { view::focus_on(&mut self.table, &self.doc, &ids); } }
            SetLevel(l) => self.set_level(l),
            ToggleMixer => { self.settings.mixer_open = !self.settings.mixer_open; if self.settings.mixer_open { self.settings.side_tab = "mixer".into(); self.ev("tab_mixer"); } self.settings_dirty = true; }
            ToggleBank => { if Feature::Bank.allowed(self.settings.level) { self.settings.bank_open = !self.settings.bank_open; self.settings_dirty = true; } }
            Stage => { self.win.stage = !self.win.stage; if self.win.stage { self.ev("stage"); } }
            ToggleTips => { self.settings.help_texts = !self.settings.help_texts; self.settings_dirty = true; }
            ToggleOverlay => { self.settings.show_overlay = !self.settings.show_overlay; self.settings_dirty = true; }
            TogglePlay => {
                let on = !self.engine.playing;
                self.engine.set_playing(on);
                self.ev(if on { "play" } else { "stop" });
                if !on { self.recording_wav = false; self.engine.stop_recording(); }
            }
            Rewind => { self.engine.rewind(); self.sim_t = 0.0; self.last_song_bar = -1; self.ev("rewind"); }
            ToggleRecord => self.toggle_record(),
            NoteRecord => self.toggle_note_rec(),
            TapTempo => self.tap(),
            ToggleCables => { let m = !self.doc.scene.manual_cables; self.doc.scene.set_cable_mode(m); self.doc.commit(&if m { tr("Kabel-Modus an") } else { tr("Kabel-Modus aus") }); self.ev("cable_mode"); }
            MuteSel => { for id in self.non_master_selection() { self.doc.scene.toggle_mute(id); } self.doc.commit(&tr("Stumm geschaltet")); }
            BypassSel => { for id in self.non_master_selection() { if self.doc.scene.puck(id).map(|p| se::kind(p) == se::Kind::Fx).unwrap_or(false) { self.doc.scene.toggle_bypass(id); } } self.doc.commit(&tr("Bypass umgeschaltet")); }
            SoloSel => { if let Some(id) = self.table.single() { self.table.solo = if self.table.solo == Some(id) { None } else { Some(id) }; self.doc.sync.full = true; self.doc.rev += 1; } }
            MuteMaster => { if let Some(m) = self.doc.scene.master_id() { self.doc.scene.toggle_mute(m); self.doc.commit(&tr("Master stumm")); } }
            MuteSlave(k) => { if let Some(id) = self.doc.scene.bus_by_key(k).map(|p| p.id) { self.doc.scene.toggle_mute(id); self.doc.commit(&format!("{} {}", tr("Slave stumm"), k)); } }
            SceneRecall(i) => self.recall_scene(i as usize),
            SceneStore(i) => self.store_scene(i as usize),
            RecordMotion => { self.side.motion_toggle(&mut self.doc, self.now); self.ev("record_motion"); }
            LengthPlus | LengthMinus => {
                let d: i32 = if matches!(a, LengthPlus) { 1 } else { -1 };
                for id in self.non_master_selection() { if let Some(p) = self.doc.scene.puck(id) { let n = (se::pat_len(p) as i32 + d).max(2) as usize; self.doc.scene.set_length(id, n); } }
                self.doc.commit_key(&tr("Musterlänge"), Some("len"));
            }
            ParamA(d) | ParamB(d) | ParamC(d) => {
                let (which, key) = match a { ParamA(_) => (pt_core::automation::Param::A, 'a'), ParamB(_) => (pt_core::automation::Param::B, 'b'), _ => (pt_core::automation::Param::C, 'c') };
                for id in self.selection() { if let Some(p) = self.doc.scene.puck(id) { let cur = match key { 'a' => p.a, 'b' => p.b, _ => p.c }; view::set_knob(&mut self.doc, id, which, cur + d); } }
                self.doc.commit_key(&tr("Regler gedreht"), Some(&format!("key:{key}")));
            }
            LevelStep(d) => { for id in self.non_master_selection() { if let Some(p) = self.doc.scene.puck(id) { let v = p.level + d; view::set_knob(&mut self.doc, id, pt_core::automation::Param::Level, v); } } self.doc.commit_key(&tr("Pegel"), Some("lvlstep")); }
            Nudge(dx, dy) | NudgeBig(dx, dy) => {
                for id in self.selection() { if let Some(p) = self.doc.scene.puck_mut(id) { p.x += dx; p.y += dy; } }
                if !self.table.selected.is_empty() { self.doc.live_structure(); self.doc.commit_key(&tr("Verschoben"), Some("nudge")); }
            }
            Pan(dx, dy) => view::pan_by(&mut self.doc, dx, dy),
            SelectNext | SelectPrev => {
                let ids: Vec<PuckId> = self.doc.scene.pucks.iter().filter(|p| p.ty != "master").map(|p| p.id).collect();
                if !ids.is_empty() {
                    let cur = self.table.single().and_then(|c| ids.iter().position(|i| *i == c));
                    let n = ids.len();
                    let next = match (cur, matches!(a, SelectNext)) { (Some(i), true) => (i + 1) % n, (Some(i), false) => (i + n - 1) % n, (None, true) => 0, (None, false) => n - 1 };
                    self.table.select_one(ids[next]);
                    self.ev("select");
                }
            }
            Escape => {
                self.table.step_cursor = None;
                if self.close_top_dialog() { return; }
                if self.win.stage { self.win.stage = false; } else if self.win.palette { self.win.palette = false; } else if !self.table.selected.is_empty() { self.table.selected.clear(); }
            }
            EnterInspector => {
                if self.table.selected.is_empty() { if let Some(p) = self.doc.scene.pucks.iter().find(|p| p.ty != "master") { self.table.select_one(p.id); } }
                self.settings.side_tab = "inspector".into();
                self.ev("open_inspector");
            }
            AddPuck(ty) => {
                let rect = self.table.rect;
                let v = crate::table::camera::View::new(crate::table::camera::Camera::from(&self.doc.scene.cam), if rect.width() > 10.0 { rect } else { egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(800.0, 600.0)) });
                let (cx, cy) = v.to_world(v.rect.center());
                let (x, y) = crate::table::hit::free_spot(&self.doc.scene, cx + 180.0, cy - 60.0);
                match se::add_puck(&mut self.doc.scene, &ty, x, y) {
                    Some(id) => { self.table.select_one(id); self.doc.commit(&format!("{} {}", se::label_of(self.doc.scene.puck(id).unwrap()), tr("hinzugefügt"))); self.after_table_events(&[TableEvent::Added(id, ty)]); }
                    None => self.warn(tr("Dieser Puck lässt sich nicht mehr hinzufügen (Höchstzahl erreicht oder keine Slave-Taste frei).")),
                }
            }
            OpenTableMenu(d) => match d { TableDlg::Key | TableDlg::Scale => self.win.key = true, TableDlg::Prog => self.win.prog = true, TableDlg::Groove => self.win.groove = true, TableDlg::Scenes => { self.settings.side_tab = "scenes".into(); } TableDlg::Motion => { self.settings.side_tab = "motion".into(); } TableDlg::Notes => self.win.notes = true },
            Settings => self.win.settings = true,
            Help => self.win.help = true,
            Shortcuts => self.win.shortcuts = true,
            Tour => { self.tour_step = 0; self.win.tour = true; }
            About => self.win.about = true,
            Licenses => self.win.licenses = true,
            CheckMissing => { self.check_missing(true); }
            Idea => { if self.guard(a) { self.do_idea(None); } }
            IdeaWith(seed) => { if self.guard(a) { self.do_idea(Some(seed)); } }
            IdeaSeed => self.win.idea_seed = true,
            BugReport => self.win.report = true,
            LatencyCheck => { self.dlg.settings_tab = 0; self.win.settings = true; }
            Welcome => self.win.welcome = true,
            Lessons => { self.settings.side_tab = "lessons".into(); }
            Achievements => self.win.achievements = true,
        }
        let _ = can_edit;
    }

    fn copy_sel(&mut self) {
        let ids = self.non_master_selection();
        if let Some(s) = self.doc.scene.snapshot(&ids) { self.clipboard = Some(s); self.paste_count = 0; }
    }
    fn paste(&mut self) {
        let Some(snap) = self.clipboard.clone() else { return };
        self.paste_count += 1;
        let off = 40.0 * self.paste_count as f32;
        let r = self.doc.scene.spawn(&snap, off, off);
        if !r.made.is_empty() { self.table.selected = r.made.iter().copied().collect(); self.doc.commit(&tr("Eingefügt")); self.ev("paste"); }
        if r.skipped > 0 { self.warn(tr("Nicht alle Slaves konnten eingefügt werden (keine freie Taste).")); }
    }
    fn delete_sel(&mut self) {
        let ids = self.non_master_selection();
        if ids.is_empty() { return; }
        let n = self.doc.scene.remove_group(&ids);
        self.table.selected.clear();
        self.table.prune(&self.doc.scene);
        self.doc.commit(&format!("{} {}", n, tr("Pucks gelöscht")));
        self.ev("delete");
    }
    /// save the bank as a file (format of the HTML version)
    pub fn bank_export(&mut self) {
        if self.bank.entries.is_empty() { self.info(tr("Die Bank ist leer")); return; }
        let stamp = now_iso();
        let (v, skipped) = crate::bank_io::export(&self.bank, &stamp);
        let name = format!("patchtable-bank-{}.json", stamp.replace(':', "-").replace('T', "_").trim_end_matches('Z'));
        let mut d = rfd::FileDialog::new().set_file_name(name).add_filter("JSON", &["json"]);
        let dir = self.settings.paths.exports_dir();
        let _ = std::fs::create_dir_all(&dir);
        d = d.set_directory(dir);
        if let Some(p) = d.save_file() {
            match serde_json::to_vec_pretty(&v).map_err(|e| e.to_string()).and_then(|b| std::fs::write(&p, b).map_err(|e| e.to_string())) {
                Ok(()) => { self.ok(format!("{}: {}", tr("Bank gesichert"), p.display())); if skipped > 0 { self.warn(format!("{} {}", skipped, tr("Einträge mit Sample/VST sind nicht teilbar und fehlen"))); } }
                Err(e) => self.error(e),
            }
        }
    }
    /// read a bank file: entries are added
    pub fn bank_import(&mut self) {
        let mut d = rfd::FileDialog::new().add_filter("JSON", &["json"]);
        let dir = self.settings.paths.exports_dir();
        if dir.is_dir() { d = d.set_directory(dir); }
        let Some(p) = d.pick_file() else { return };
        match std::fs::read(&p).map_err(|e| e.to_string()).and_then(|b| crate::bank_io::import(&mut self.bank, &b)) {
            Ok(r) => { self.bank.save(); self.ok(format!("{} {} · {} {}", r.added, tr("Einträge hinzugefügt"), r.skipped, tr("übersprungen"))); }
            Err(e) => self.error(tr(&e).into_owned()),
        }
    }
    fn to_bank(&mut self) {
        let ids = self.non_master_selection();
        if let Some(pack) = self.doc.scene.pack_pucks(&ids) {
            let name = if ids.len() == 1 { self.doc.scene.puck(ids[0]).map(se::label_of).unwrap_or_default() } else { format!("{} {}", ids.len(), tr("Pucks")) };
            self.bank.entries.push(crate::state::BankEntry { name, group: String::new(), pack });
            self.bank.save();
            self.settings.bank_open = true;
            self.ev("bank_add");
            self.ok(tr("In die Bank gelegt"));
        }
    }
    fn load_sample(&mut self, id: PuckId, path: &Path) {
        match pt_audio::sampler::import_file(path, "") {
            Ok(sd) => {
                let mut key = sd.name.clone();
                let mut n = 1;
                while self.doc.scene.samples.contains_key(&key) { n += 1; key = format!("{} {}", sd.name, n); }
                let name = sd.name.clone();
                self.doc.scene.samples.insert(key.clone(), sd);
                // if the sample of this puck was missing, all pucks with the same missing sample get the new file
                let lost = self.doc.scene.puck(id).and_then(|p| p.missing.clone());
                if self.doc.scene.set_sample(id, &key) {
                    if let Some(l) = lost {
                        let same: Vec<PuckId> = self.doc.scene.pucks.iter().filter(|p| p.id != id && p.missing.as_deref() == Some(l.as_str())).map(|p| p.id).collect();
                        for o in same { self.doc.scene.set_sample(o, &key); }
                    }
                    self.doc.commit(&format!("{}: {}", tr("Sample"), name));
                    self.ok(format!("{}: {}", tr("Sample geladen"), name));
                    self.refresh_missing();
                }
            }
            Err(e) => self.error(format!("{}: {}", tr("Sample nicht lesbar"), e)),
        }
    }
    /// open or close the editor window of a VST3 plugin
    fn vst_editor(&mut self, id: PuckId, on: bool) {
        if !on { self.editors.close(id); self.insp.vst_editor_open = self.editors.ids(); return; }
        let Some(ctl) = pt_audio::voices::vst::control(id) else { self.warn(tr("Das Plugin ist noch nicht geladen.")); return; };
        let title = format!("{} – {}", ctl.name(), crate::beta::app_title());
        match self.editors.open(id, &title, ctl) { Ok(()) => {}, Err(e) => self.warn(tr(&e).into_owned()) }
        self.insp.vst_editor_open = self.editors.ids();
    }
    /// preview of the keyboard cable: world position of the chosen target
    fn update_cable_preview(&mut self) {
        self.table.cable_kb = self.cable_kb.as_ref().and_then(|c| {
            let (d, _) = c.current();
            let id = match d { pt_core::world::Dest::Master => self.doc.scene.master_id()?, pt_core::world::Dest::Puck(i) => *i };
            self.doc.scene.puck(id).map(|p| (c.from, (p.x, p.y)))
        });
    }
    fn cable_key(&mut self, key: Key, m: egui::Modifiers) {
        let Some(mut c) = self.cable_kb.take() else { return };
        let Some(k) = crate::access::cable_key(key, m.shift) else { self.cable_kb = Some(c); return }; // other keys rest
        let r = c.apply(k, &mut self.doc.scene);
        if let Some(label) = &r.changed { self.doc.commit(label); self.ev("cable_key"); self.unlock("first_cable"); }
        if !r.done { self.cable_kb = Some(c); }
        self.update_cable_preview();
        self.announce(r.say);
    }
    /// release the pre-listen note as soon as the mouse/finger button is no longer pressed
    fn release_audition(&mut self, ctx: &Context) {
        if let Some((id, note)) = self.insp.aud {
            if !ctx.input(|i| i.pointer.any_down()) { self.engine.note_off(id, note); self.insp.aud = None; }
        }
    }
    fn tap(&mut self) {
        let t = self.now;
        self.tap_times.retain(|x| t - x < 2.5);
        self.tap_times.push(t);
        self.ev("tap_tempo");
        if self.tap_times.len() >= 2 {
            let iv: Vec<f64> = self.tap_times.windows(2).map(|w| w[1] - w[0]).collect();
            let avg = iv.iter().sum::<f64>() / iv.len() as f64;
            let bpm = (60.0 / avg).clamp(70.0, 180.0) as f32;
            if let Some(m) = self.doc.scene.master_id() { view::set_knob(&mut self.doc, m, pt_core::automation::Param::A, se::a_from_bpm(bpm)); self.doc.commit_key(&tr("Tempo getippt"), Some("tap")); }
        }
    }
    fn toggle_record(&mut self) {
        if self.recording_wav { self.engine.stop_recording(); self.recording_wav = false; self.song_rec = false; self.ok(tr("Aufnahme beendet")); return; }
        self.start_wav_recording();
        if !self.engine.playing { self.engine.set_playing(true); }
    }
    /// starts the WAV recording (without touching playback)
    fn start_wav_recording(&mut self) {
        let dir = self.settings.paths.exports_dir();
        let _ = std::fs::create_dir_all(&dir);
        let ts = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let p = dir.join(format!("{}-{}.wav", sanitize_name(&self.doc.scene.name), ts));
        self.engine.start_recording(p.clone());
        self.recording_wav = true;
        self.rec_scene = if self.settings.saving.scene_in_recording { Some((self.doc.scene.clone(), self.now)) } else { None };
        self.ev("rec_wav");
        if !self.engine.running() { self.warn(tr("Ohne Audio-Gerät wird nichts aufgenommen.")); } else { self.info(format!("{}: {}", tr("Aufnahme läuft"), p.display())); }
    }
    /// "Record song": plays the song from the start and records it as WAV; without a loop the recording ends together with the song
    pub fn record_song(&mut self) {
        if self.song_rec { self.stop_song_rec(); return; }
        if self.doc.scene.scenes.song.steps.is_empty() { return; }
        // start from a clean state: pause, go to the start, record, then play
        self.engine.set_playing(false);
        self.engine.rewind();
        self.sim_t = 0.0;
        self.last_song_bar = -1;
        if !self.recording_wav { self.start_wav_recording(); }
        self.song_rec = true;
        self.song_playing = true;
        self.engine.set_playing(true);
        self.ev("song_play");
    }
    /// stops a song recording started with `record_song` together with the song playback
    pub fn stop_song_rec(&mut self) {
        if !self.song_rec { return; }
        self.song_rec = false;
        self.song_playing = false;
        self.last_song_bar = -1;
        if self.engine.playing { self.engine.set_playing(false); }
        if self.recording_wav { self.engine.stop_recording(); self.recording_wav = false; self.ok(tr("Aufnahme beendet")); }
    }

    // ------------------------------------------------------------------ Szenen
    pub fn recall_scene(&mut self, i: usize) {
        if self.doc.scene.scenes.slots.get(i).map(|s| s.is_none()).unwrap_or(true) { self.info(format!("{} {} {}", tr("Szene"), i + 1, tr("ist leer"))); return; }
        let fade = pt_core::scenes::FADES[self.side.fade_idx.min(pt_core::scenes::FADES.len() - 1)];
        if self.engine.running() {
            // the engine crossfades by itself (immediately or at the start of the bar); afterwards the target state is in its scene
            self.sync_engine(false);
            self.engine.set_fade(fade);
            if self.engine.recall(i, self.engine.playing) {
                if let Some(s) = self.engine.scene() { let label = format!("{} {}", tr("Szene abgerufen:"), crate::scene_ext::scene_label(&self.doc.scene.scenes, i)); self.doc.commit_external(&label, s); }
                self.ev("scene_switch");
                return;
            }
        }
        if fade == 0 || !self.engine.playing {
            let bank = self.doc.scene.scenes.clone();
            let auto = self.doc.scene.auto.clone();
            bank.recall(i, &mut self.doc.scene, &auto);
            self.doc.commit(&format!("{} {}", tr("Szene abgerufen:"), crate::scene_ext::scene_label(&bank, i)));
        } else {
            let dur = fade as f64 * self.doc.scene.bar_dur() as f64;
            self.blend = Some(Blend { from: self.doc.scene.clone(), slot: i, start: self.now, dur });
        }
        self.ev("scene_switch");
    }
    pub fn store_scene(&mut self, i: usize) {
        let snap = self.doc.scene.clone();
        if self.doc.scene.scenes.store(i, &snap) { self.doc.commit(&format!("{} {}", tr("Szene gespeichert:"), i + 1)); self.ev("scene_store"); self.unlock("first_scene"); }
    }
    fn tick_blend(&mut self) {
        let Some(b) = &self.blend else { return };
        let k = (((self.now - b.start) / b.dur.max(0.05)) as f32).clamp(0.0, 1.0);
        let (slot, from) = (b.slot, b.from.clone());
        let bank = self.doc.scene.scenes.clone();
        let auto = self.doc.scene.auto.clone();
        bank.blend(slot, &from, &mut self.doc.scene, k, &auto);
        self.doc.live_structure();
        if k >= 1.0 { self.blend = None; self.doc.commit(&format!("{} {}", tr("Szene abgerufen:"), crate::scene_ext::scene_label(&bank, slot))); }
    }
    fn tick_song(&mut self) {
        if self.engine.running() {
            // with an engine it fetches the song steps itself (EngineEvent::SongStep); here only the end of a song that is not repeated
            let song = &self.doc.scene.scenes.song;
            // (safety net: normally the engine reports the end itself as `EngineEvent::SongEnded`)
            if self.song_playing && !song.looped && self.pos.playing && self.pos.bar >= song.total_bars() as i64 && song.total_bars() > 0 { self.end_song(); }
            return;
        }
        if !self.song_playing || !self.engine.playing { self.last_song_bar = -1; return; }
        if self.pos.bar == self.last_song_bar { return; }
        self.last_song_bar = self.pos.bar;
        if let Some((_, slot, within)) = self.doc.scene.scenes.song.at_bar(self.pos.bar.max(0) as u32) {
            if within == 0 { self.recall_scene(slot as usize); }
        } else if !self.doc.scene.scenes.song.looped { self.end_song(); }
    }
    /// a song without a loop has finished: stop playback and go to the start, end running recordings (WAV, notes, motion)
    pub fn end_song(&mut self) {
        self.song_playing = false;
        self.last_song_bar = -1;
        self.engine.set_playing(false);
        self.engine.rewind();
        self.sim_t = 0.0;
        self.song_rec = false;
        if self.recording_wav { self.engine.stop_recording(); self.recording_wav = false; }
        if self.note_rec.is_some() { self.stop_note_rec(); }
        if self.side.recording() { self.side.motion_toggle(&mut self.doc, self.now); }
        self.info(tr("Song zu Ende"));
    }

    // ------------------------------------------------------------------ Tischereignisse
    pub fn after_table_events(&mut self, evs: &[TableEvent]) {
        for e in evs {
            match e {
                TableEvent::Selected(ids) => { if !ids.is_empty() { self.ev("select"); } }
                TableEvent::Added(_, _) => { self.unlock("first_puck"); if self.doc.scene.pucks.len() > 5 { self.unlock("five_pucks"); } }
                TableEvent::Deleted(_) => self.ev("delete"),
                TableEvent::Cable => { self.unlock("first_cable"); }
                TableEvent::Step(_) => self.unlock("first_steps"),
                TableEvent::Zoomed => {}
                TableEvent::Limit(t) => self.warn(t.clone()),
                TableEvent::DropBank(i, x, y) => {
                    if let Some(entry) = self.bank.entries.get(*i).cloned() {
                        let r = self.doc.scene.spawn_packed(&entry.pack, *x, *y);
                        if !r.made.is_empty() { self.table.selected = r.made.iter().copied().collect(); self.doc.commit(&format!("{} {}", entry.name, tr("aus der Bank"))); }
                        if r.skipped > 0 { self.warn(tr("Nicht alle Slaves passten (keine freie Taste).")); }
                    }
                }
                TableEvent::ToBank(ids) => {
                    // the selection was dragged off the table: dropped onto the bank/bar = copy into the bank (advanced only), otherwise delete
                    if Feature::Bank.allowed(self.settings.level) && self.settings.bank_open { self.table.selected = ids.iter().copied().collect(); self.to_bank(); }
                    else { self.table.selected = ids.iter().copied().collect(); self.delete_sel(); }
                }
                _ => {}
            }
        }
    }

    // ------------------------------------------------------------------ Jobs
    fn poll_jobs(&mut self) {
        for r in self.jobs.poll() {
            match r {
                JobResult::Export(r) => { self.dlg.export_busy = false; match r { Ok(m) => { self.dlg.export_msg = Some(m.clone()); self.ok(format!("{}: {}", tr("Exportiert"), m)); } Err(e) => { self.dlg.export_msg = Some(e.clone()); self.error(e); } } }
                other => { self.update_job(other); }
            }
        }
    }

    // ------------------------------------------------------------------ Lektionen, Abzeichen
    fn tick_lessons(&mut self) {
        // level "belongs"
        let peak = self.meters.peak_l.max(self.meters.peak_r);
        let db = crate::panels::transport::db_of(peak);
        let heard = if self.engine.running() { db } else if self.engine.playing && self.doc.scene.pucks.iter().any(|p| se::kind(p) == se::Kind::Source && !p.mute) { -6.0 } else { -120.0 };
        if heard > self.runner.heard_db { self.runner.heard_db = heard; }
        if self.now - self.lesson_tick < 0.15 { return; }
        self.lesson_tick = self.now;
        let Some(id) = self.runner.active.clone() else { return };
        let Some(lesson) = self.lib.lessons.get(&id).cloned() else { return };
        let snap = lessons::snapshot(&lessons::SnapIn {
            scene: &self.doc.scene, links: self.table.links(), solo: self.table.solo,
            selected: self.table.selected.iter().filter_map(|i| self.doc.scene.puck(*i)).map(|p| p.ty.clone()).collect(), playing: self.engine.playing,
            bank: self.bank.entries.len(), heard_db: self.runner.heard_db, events: &self.runner.events,
        });
        self.runner.check(&lesson, &snap);
        if self.runner.all_done() && self.runner.quiz_ok(&lesson) && !self.runner.finished {
            self.runner.finished = true;
            let at = now_iso();
            self.progress.mark(&lesson.id, &at);
            self.progress.save();
            self.unlock("first_lesson");
            if self.progress.done.len() >= 10 { self.unlock("ten_lessons"); }
            let badge = lessons::loc(&lesson.badge, self.lang()).to_string();
            self.ok(if badge.is_empty() { tr("Lektion geschafft").into_owned() } else { format!("★ {}", badge) });
        }
    }
    pub fn start_lesson(&mut self, id: &str) {
        let Some(l) = self.lib.lessons.get(id).cloned() else { return };
        // Startszene
        let scene = match &l.start {
            serde_json::Value::Object(_) => adapters::import_legacy_value(&l.start).map(|x| x.scene).ok(),
            serde_json::Value::String(s) if s == "empty" => Some(Scene::default()),
            serde_json::Value::String(s) if s.starts_with("template:") => Some(adapters::template(&s["template:".len()..])),
            _ => None,
        };
        if let Some(s) = scene { self.new_doc(s, None); self.table.fit_pending = true; }
        self.set_level_for_lesson(&l.level);
        self.runner.start(id);
        self.settings.side_tab = "lessons".into();
        self.lesson_tick = -1.0;
    }
    fn set_level_for_lesson(&mut self, level: &str) {
        let need = Level::from_code(level);
        if self.settings.level < need { self.set_level(need); self.info(format!("{} {}", tr("Ansicht gewechselt auf"), need.name())); }
    }
    /// write the overall volume of the program into a table (master control a/b/c: b = volume)
    pub fn force_volume(&self, scene: &mut Scene) { scene.master.b = self.settings.volume; scene.sync_master(); }
    /// apply the volume from the settings to the open table and the engine (without marking the table as changed)
    pub fn apply_volume(&mut self) {
        let v = self.settings.volume;
        let Some(mid) = self.doc.scene.master_id() else { return };
        if (self.doc.scene.master.b - v).abs() < 1e-6 { self.engine.set_master_volume(v); return; }
        let was_dirty = self.doc.dirty;
        crate::table::view::set_knob(&mut self.doc, mid, pt_core::automation::Param::B, v);
        self.doc.commit_key(&tr("Lautstärke"), Some("mastervol"));
        if !was_dirty { self.doc.dirty = false; self.doc.saved_rev = self.doc.rev; }
    }
    /// if the volume changes at the master puck on the table (or by undo), it becomes the volume of the program
    fn tick_volume(&mut self) {
        let b = self.doc.scene.master.b;
        if b.is_finite() && (b - self.settings.volume).abs() > 1e-4 { self.settings.volume = b.clamp(0.0, 1.0); self.settings_dirty = true; }
    }
    /// every frame: count play time, check table (only on change), counters, learning progress and settings for badges
    fn tick_achievements(&mut self) {
        use crate::achievements as ach;
        let mut hits: Vec<&'static str> = vec![];
        // Spielzeit
        if self.engine.playing {
            self.ach.play_acc += self.dt as f64;
            if self.ach.play_acc >= 1.0 { let w = self.ach.play_acc as u64; self.ach.play_acc -= w as f64; ach::bump(&mut self.settings.stats, "play_s", w); self.ach.stats_dirty = true; self.settings_dirty = true; }
        }
        // days and streak: once per program start
        if !self.ach.day_done {
            self.ach.day_done = true;
            let today = (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) / 86400) as u64;
            let last = ach::stat(&self.settings.stats, "last_day");
            if today > 0 && today != last {
                ach::bump(&mut self.settings.stats, "days", 1);
                let streak = if last != 0 && today == last + 1 { ach::stat(&self.settings.stats, "streak") + 1 } else { 1 };
                self.settings.stats.insert("streak".into(), streak);
                self.settings.stats.insert("last_day".into(), today);
                self.ach.stats_dirty = true; self.settings_dirty = true;
            }
        }
        // table
        if self.ach.rev != Some(self.doc.rev) {
            self.ach.rev = Some(self.doc.rev);
            let n = self.doc.scene.pucks.iter().filter(|p| p.ty != "master").count();
            let now = ach::scene_hits(&self.doc.scene);
            if !self.ach.settled {
                // freshly loaded (template, file, session): remember the starting point, unlock nothing
                self.ach.settled = true;
                self.ach.peak = 0;
                self.ach.prev_keys = ach::scene_keys(&self.doc.scene);
            } else {
                self.ach.peak = self.ach.peak.max(n);
                if n == 0 && self.ach.peak >= 5 { hits.push("secret_tabula_rasa"); self.ach.peak = 0; }
                if ach::note_scene_new(&mut self.settings.stats, &self.doc.scene, &mut self.ach.prev_keys) { self.ach.stats_dirty = true; self.settings_dirty = true; }
                hits.extend(now.iter().copied().filter(|h| !self.ach.prev_hits.contains(h)));
            }
            self.ach.prev_hits = now;
        }
        if self.engine.playing {
            let src: Vec<&pt_core::Puck> = self.doc.scene.pucks.iter().filter(|p| pt_core::catalog::is_source(&p.ty)).collect();
            if src.len() >= 3 && src.iter().all(|p| p.mute) { hits.push("secret_all_mute"); }
        }
        // counters
        if self.ach.stats_dirty { self.ach.stats_dirty = false; hits.extend(ach::count_hits(&self.settings.stats)); }
        // Lernfortschritt
        if self.ach.lessons_seen != Some(self.progress.done.len()) {
            self.ach.lessons_seen = Some(self.progress.done.len());
            let done = |id: &str| self.progress.is_done(id);
            let l: Vec<String> = ach::lesson_hits(&done, self.progress.done.len(), &self.lib);
            for id in l { if let Some(d) = ach::def(&id) { hits.push(d.0); } }
        }
        // Einstellungen
        if self.settings.level >= Level::Advanced { hits.push("view_advanced"); }
        if self.settings.level == Level::Expert { hits.push("expert"); }
        if self.settings.theme == crate::settings::Theme::Light { hits.push("theme_light"); }
        if self.settings.language != "auto" { hits.push("language"); }
        if self.settings.tour_done { hits.push("tour_done"); }
        hits.retain(|id| !self.settings.achievements.iter().any(|a| a == id));
        if !hits.is_empty() { hits.sort_unstable(); hits.dedup(); self.unlock_many(&hits); }
    }

    // ------------------------------------------------------------------ Autospeichern, Einstellungen
    /// after every change of the table check whether a higher view is needed
    fn tick_level_hint(&mut self) {
        if self.doc.rev != self.last_change.0 { self.last_change = (self.doc.rev, self.now); self.check_level_hint(); }
    }
    fn tick_autosave(&mut self) {
        let s = &self.settings.saving;
        if !s.recovery && !s.autosave { return; }
        if self.doc.rev != self.last_latest_rev && self.now - self.last_point > 3.0 && self.now > 3.0 {
            if s.recovery { let _ = self.recovery.write_latest(&self.doc.scene); }
            self.last_latest_rev = self.doc.rev;
        }
        if s.autosave && self.doc.dirty && self.doc.rev != self.last_point_rev && self.now - self.last_point > s.autosave_secs.max(10) as f64 {
            self.last_point = self.now;
            self.last_point_rev = self.doc.rev;
            if s.autosave_to_file { if let Some(p) = self.doc.path.clone() { self.save_to(&p); return; } }
            if s.recovery { let _ = self.recovery.add_point(&self.doc.scene); }
        }
    }
    fn track_window(&mut self, ctx: &Context) {
        let (inner, outer, maxi, full) = ctx.input(|i| { let v = i.viewport(); (v.inner_rect, v.outer_rect, v.maximized.unwrap_or(false), v.fullscreen.unwrap_or(false)) });
        self.fullscreen = full;
        if full { return; }
        let w = &mut self.settings.window;
        let mut changed = false;
        if maxi != w.maximized { w.maximized = maxi; changed = true; }
        if !maxi {
            if let Some(r) = inner { if (r.width() - w.w).abs() > 1.0 || (r.height() - w.h).abs() > 1.0 { w.w = r.width(); w.h = r.height(); changed = true; } }
            if let Some(r) = outer { if w.x != Some(r.min.x) || w.y != Some(r.min.y) { w.x = Some(r.min.x); w.y = Some(r.min.y); changed = true; } }
        }
        if changed { self.settings_dirty = true; }
    }
    /// style for this frame: light/dark, touch sizes, accent = colour of the chosen puck (softly crossfaded)
    fn update_theme(&mut self, ctx: &Context) {
        let accent = self.table.single().and_then(|id| self.doc.scene.puck(id)).filter(|p| p.ty != "master").map(|p| { let c = se::color_of(p); egui::Color32::from_rgb(c[0], c[1], c[2]) });
        // PATCHTABLE_TOUCH=1 forces the touch sizes (≥ 44) even without a touchscreen (test, tablet mode on the computer)
        static FORCE_TOUCH: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        let force = *FORCE_TOUCH.get_or_init(|| std::env::var_os("PATCHTABLE_TOUCH").is_some_and(|v| v != "0"));
        let touch = self.table.touch_seen || cfg!(target_os = "android") || force;
        crate::theme::begin_frame(ctx, self.light, touch, accent);
        crate::theme::set_reduced_motion(ctx, self.settings.reduced_motion);
    }
    pub fn apply_appearance(&mut self, ctx: &Context) {
        self.light = self.settings.theme == Theme::Light;
        crate::theme::invalidate(ctx);
        ctx.set_zoom_factor(self.settings.ui_scale.clamp(0.6, 3.0));
        i18n::set_language(self.settings.effective_language());
    }
    pub fn save_settings(&mut self) {
        match self.settings.save() { Ok(()) => {}, Err(e) => log::warn!("Einstellungen speichern: {e}") }
        self.settings_dirty = false;
    }
    pub fn restart_audio(&mut self) {
        let s = self.engine_scene();
        let playing = self.engine.playing;
        self.hub = None;
        self.link = EngineLink::default();
        self.engine.start(&self.settings.audio, &s);
        self.after_engine_start();
        self.engine.set_playing(playing);
    }

    // ------------------------------------------------------------------ Screenshot
    fn handle_screenshot(&mut self, ctx: &Context) {
        let got = self.shot_slot.lock().ok().and_then(|mut g| g.take());
        if let Some(img) = got {
            let ppp = ctx.pixels_per_point();
            if let Some(png) = crate::shot::crop_png(&img, self.table.rect, ppp, 480) {
                self.shot_for = None;
                self.preview = Some(png);
            } else { self.shot_for = None; }
        }
        if self.shot_for.is_none() && self.doc.dirty && self.now - self.last_shot > 45.0 && self.table.rect.width() > 100.0 { self.request_shot(ctx, ShotFor::Preview); }
    }
    pub fn request_shot(&mut self, ctx: &Context, f: ShotFor) {
        self.shot_for = Some(f);
        self.last_shot = self.now;
        let slot = self.shot_slot.clone();
        let c2 = ctx.clone();
        ctx.request_screenshot(move |img| { if let Ok(mut g) = slot.lock() { *g = Some(img); } c2.request_repaint(); });
    }
}

pub fn sanitize_name(s: &str) -> String {
    let t: String = s.chars().map(|c| if c.is_alphanumeric() || c == '-' || c == '_' || c == ' ' { c } else { '_' }).collect();
    let t = t.trim().to_string();
    if t.is_empty() { "Tisch".into() } else { t.chars().take(60).collect() }
}
pub fn now_iso() -> String {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) as i64;
    let days = secs.div_euclid(86400);
    let rem = secs.rem_euclid(86400);
    // civil date from days since 1970 (Howard Hinnant)
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z", y, m, d, rem / 3600, (rem % 3600) / 60, rem % 60)
}

/// when the UI at the latest draws again during playback (`None` = only on occasion: input, animation,
/// message). Without playback the UI draws only on occasion (no constant redrawing when idle). On Android
/// 30 frames/s are enough – that saves tablets a good part of the compute time that the audio thread would otherwise lack.
pub fn repaint_delay(playing: bool) -> Option<std::time::Duration> {
    if !playing { return None; }
    if cfg!(target_os = "android") { Some(std::time::Duration::from_millis(33)) } else { Some(std::time::Duration::ZERO) }
}

impl App {
    /// one frame of the whole UI (from `eframe::App::ui`; separate so that tests can call it without a window)
    pub fn ui_frame(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        #[cfg(target_os = "android")]
        crate::android::frame(self, &ctx);
        self.update_theme(&ctx);
        self.tick_clock(&ctx);
        self.poll_jobs();
        self.update_tick(&ctx);
        self.track_window(&ctx);
        self.poll_launch(&ctx);
        self.handle_dropped_files(&ctx);
        self.handle_keys(&ctx);
        self.run_queue(&ctx);
        self.tick_blend();
        self.tick_song();
        self.side.tick_motion(&mut self.doc, &self.pos, self.now, self.engine.playing);

        // UI
        self.ui_menu_bar(ui);
        self.ui_main(ui);
        self.ui_windows(&ctx);
        self.ui_toasts(&ctx);

        // after drawing
        self.run_queue(&ctx);
        self.release_audition(&ctx);
        if !self.editors.is_empty() { self.editors.tick(pt_audio::voices::vst::control); self.insp.vst_editor_open = self.editors.ids(); ctx.request_repaint_after(std::time::Duration::from_millis(100)); }
        self.sync_engine(false);
        // VST3 plugins are created in the UI thread (as the standard demands); at most one per frame so that the UI stays fluid
        if pt_audio::voices::vst::pump_main_thread() { ctx.request_repaint(); }
        self.engine_frame();
        self.tick_lessons();
        self.tick_volume();
        self.tick_achievements();
        self.tick_autosave();
        self.tick_level_hint();
        self.handle_screenshot(&ctx);
        if crate::titlebar::custom_frame(&self.settings) { crate::titlebar::frame_chrome(&ctx); }
        let title = format!("{} – {}", self.doc.title(), crate::beta::app_title());
        if title != self.last_title { ctx.send_viewport_cmd(ViewportCommand::Title(title.clone())); self.last_title = title; }
        // "Restart now" cancelled (question about the unsaved table answered with no)? Then do not restart later without asking.
        if let Some(t) = self.restart_after_exit { if self.now - t > 1.0 && self.pending.is_none() && !self.quit_ok { self.restart_after_exit = None; } }
        if self.settings_dirty && self.now - self.last_settings_save > 2.0 { self.last_settings_save = self.now; self.save_settings(); }
        if ctx.input(|i| i.viewport().close_requested()) && !self.quit_ok
            && self.doc.dirty && self.doc.scene.pucks.len() > 1 { ctx.send_viewport_cmd(ViewportCommand::CancelClose); self.pending = Some(Pending::DiscardThen(Action::Quit)); }
        if self.blend.is_some() || self.song_playing || !self.toasts.is_empty() { ctx.request_repaint_after(std::time::Duration::from_millis(250)); }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) { self.ui_frame(ui); }

    /// Android: eframe calls this when the app is paused (window gone): save state, pause audio
    #[cfg(target_os = "android")]
    fn save(&mut self, _storage: &mut dyn eframe::Storage) { crate::android::on_save(self); }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] { crate::theme::pal_of(self.light).bg.to_normalized_gamma_f32() }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.editors.close_all();
        self.save_settings();
        self.recovery.end_session();
        self.bank.save();
        self.note_rec = None;
        self.hub = None;
        self.engine.stop_recording();
        // after "Restart now" (self-update): release the single instance, then start the new version
        if self.restart_after_exit.is_some() {
            if let crate::dialogs::updates::InstallState::Done(d) = &self.updates.install {
                self.instance = None;
                if let Err(e) = crate::selfupdate::spawn_restart(&d.target) { log::warn!("Neustart nach dem Update fehlgeschlagen: {e}"); }
            }
        }
    }
}

/// what a file dragged into the window is
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DropKind { Table, Audio, Other }
pub fn classify_drop(path: &Path) -> DropKind {
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if ["ptbl", "ptable", "json"].contains(&ext.as_str()) { DropKind::Table }
    else if ["wav", "aif", "aiff", "flac", "mp3", "ogg", "m4a", "aac"].contains(&ext.as_str()) { DropKind::Audio }
    else { DropKind::Other }
}

impl App {
    /// run a start from outside (command line, file association, second start).
    pub fn run_launch(&mut self, a: crate::launch::LaunchAction, ctx: &Context) {
        use crate::launch::LaunchAction as L;
        self.win.welcome = false;
        match a {
            L::OpenFile(p) => self.queue.push(Action::OpenPath(p)),
            L::Focus => {}
        }
        ctx.send_viewport_cmd(ViewportCommand::Focus);
    }

    fn poll_launch(&mut self, ctx: &Context) {
        let todo: Vec<_> = match &self.instance { Some(i) => std::mem::take(&mut *i.inbox.lock()), None => return };
        for a in todo { self.run_launch(a, ctx); }
    }

    fn handle_dropped_files(&mut self, ctx: &Context) {
        let (files, pos) = ctx.input(|i| (i.raw.dropped_files.clone(), i.pointer.latest_pos().or(i.pointer.hover_pos())));
        for f in files {
            let path = f.path().to_path_buf();
            match classify_drop(&path) {
                DropKind::Table => self.queue.push(Action::OpenPath(path)),
                DropKind::Audio => {
                    let rect = self.table.rect;
                    let v = crate::table::camera::View::new(crate::table::camera::Camera::from(&self.doc.scene.cam), rect);
                    let target = pos.and_then(|p| view::drop_target(&self.doc.scene, &v, p, false)).or_else(|| self.table.single().filter(|id| self.doc.scene.puck(*id).map(|p| se::uses_sample(&p.ty)).unwrap_or(false)));
                    match target {
                        Some(id) => self.queue.push(Action::LoadSample(id, path)),
                        None if crate::wav_scene::file_has_scene(&path) => self.queue.push(Action::OpenPath(path)),
                        None => self.info(tr("Audiodatei auf einen Sample-, Slicer- oder Granular-Puck ziehen.")),
                    }
                }
                DropKind::Other => self.info(format!("{}: {}", tr("Dateityp nicht unterstützt"), path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default())),
            }
        }
    }

    fn ui_main(&mut self, ui: &mut egui::Ui) {
        let level = self.settings.level;
        let ctx = ui.ctx().clone();
        let pal = crate::theme::pal(&ctx);
        // Werkzeugleiste oben
        let r = egui::Panel::top("transport").frame(crate::theme::bar_frame(&ctx, true)).show_separator_line(false).show(ui, |ui| { self.ui_transport(ui); });
        crate::theme::bar_line(ui, r.response.rect, true);
        // status bar at the very bottom, above it the puck bar (collapsible, slides)
        self.ui_status_bar(ui);
        let mut dock_open = !crate::theme::is_collapsed(&ctx, "palette", false);
        let h_open = crate::panels::palette::dock_height(&ctx);
        let exp = egui::Panel::bottom("palette").frame(crate::theme::bar_frame(&ctx, false)).exact_size(h_open).show_separator_line(false);
        let col = egui::Panel::bottom("palette_c").frame(crate::theme::bar_frame(&ctx, false)).exact_size(crate::panels::palette::dock_collapsed(&ctx)).show_separator_line(false);
        let r = egui::Panel::show_switched(ui, &mut dock_open, col, exp, |ui, expanded| { self.ui_palette(ui, expanded); });
        crate::theme::bar_line(ui, r.response.rect, false);
        if self.settings.bank_open && Feature::Bank.allowed(level) {
            egui::Panel::left("bank").default_size(220.0).resizable(true).show_separator_line(false).frame(crate::theme::side_frame(&ctx, None)).show(ui, |ui| { self.ui_bank(ui); });
        }
        // side bar on the right (collapsible, slides); accent stripe in the colour of the chosen puck
        let mut side_open = !crate::theme::is_collapsed(&ctx, "side", ctx.content_rect().width() < 1000.0);
        let acc = self.table.single().and_then(|id| self.doc.scene.puck(id)).filter(|p| p.ty != "master").map(|p| { let c = se::color_of(p); egui::Color32::from_rgb(c[0], c[1], c[2]) });
        let wide = ctx.content_rect().width();
        let exp = egui::Panel::right("side").frame(crate::theme::side_frame(&ctx, acc)).default_size((wide * 0.27).clamp(300.0, 380.0)).size_range(280.0..=(wide * 0.42).clamp(320.0, 560.0)).resizable(true).show_separator_line(false);
        let col = egui::Panel::right("side_c").frame(crate::theme::side_frame(&ctx, None)).exact_size(54.0).show_separator_line(false);
        let r = egui::Panel::show_switched(ui, &mut side_open, col, exp, |ui, expanded| {
            if expanded { self.ui_side(ui); } else {
                ui.vertical_centered(|ui| {
                    if crate::theme::icon_button(ui, crate::theme::Icon::ChevL, &tr("Seitenleiste ein-/ausblenden"), false, None).clicked() { crate::theme::set_collapsed(&ctx, "side", false); }
                    if let Some(c) = acc { ui.add_space(6.0); let (r, _) = ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::hover()); crate::theme::glow(ui.painter(), r.center(), 12.0, 0.3, crate::theme::alpha(c, 0.5)); ui.painter().circle_filled(r.center(), 5.0, c); }
                });
            }
        });
        if let Some(c) = acc { if side_open { let rr = r.response.rect; let bar = egui::Rect::from_min_max(egui::pos2(rr.min.x + 26.0, rr.min.y + 8.0), egui::pos2(rr.max.x - 30.0, rr.min.y + 11.0)); ui.painter().rect_filled(bar, egui::CornerRadius::same(2), c); } }
        let _ = pal;
        egui::CentralPanel::default().frame(egui::Frame::new()).show(ui, |ui| {
            let kb_mark = self.table.step_cursor.filter(|c| self.table.single() == Some(c.0));
            let rec_mark = self.note_rec.as_ref().filter(|_| !self.pos.playing).and_then(|r| r.puck.and_then(|id| self.doc.scene.puck(id).map(|p| (id, r.pos % pt_core::catalog::pat_len(p)))));
            let sel = self.table.sorted();
            let key = (self.doc.rev, sel.clone(), self.engine.playing, self.doc.scene.bpm().round() as i32);
            if self.a11y_key != key { self.a11y = crate::access::A11y::build(&self.doc.scene, self.table.links(), &sel, self.engine.playing, self.doc.scene.bpm()); self.a11y_key = key; }
            let mut env = TableEnv {
                doc: &mut self.doc, playing: self.engine.playing, play_step: if self.engine.playing { Some(self.pos.step) } else { None }, rec_mark, time: self.now as f32, dt: self.dt,
                coarse: false, light: self.light, can_edit: true, prog_bar: self.pos.bar.max(0) as usize, a11y: Some(&self.a11y),
            };
            env.rec_mark = env.rec_mark.or(kb_mark);
            let evs = view::show(ui, &mut self.table, &mut env);
            self.after_table_events(&evs);
            if self.settings.show_overlay { self.ui_overlay(ui); }
        });
    }

    /// notices above the table (empty table, zoom)
    fn ui_overlay(&mut self, ui: &mut egui::Ui) {
        if self.doc.scene.pucks.len() <= 1 {
            let r = self.table.rect;
            ui.painter().text(r.center() + egui::vec2(0.0, 120.0), egui::Align2::CENTER_CENTER, tr("Ziehe einen Puck aus der Leiste unten auf den Tisch"), crate::theme::font(17.0), crate::theme::pal(ui.ctx()).muted);
        }
        if let Some(line) = self.doc.scene.credit.as_ref().and_then(se::credit_line) {
            let r = self.table.rect;
            ui.painter().text(r.right_bottom() + egui::vec2(-10.0, -10.0), egui::Align2::RIGHT_BOTTOM, format!("♪ {line}"), crate::theme::font(12.0), crate::theme::pal(ui.ctx()).muted);
        }
    }

    fn ui_toasts(&mut self, ctx: &Context) {
        // live region for screen readers: invisible outside the window, `Live::Polite`
        if !self.live.is_empty() {
            let text = self.live.clone();
            egui::Area::new(egui::Id::new("sr_live")).fixed_pos(egui::pos2(-2000.0, -2000.0)).interactable(false).order(egui::Order::Background).show(ctx, |ui| {
                let r = ui.label(text);
                ctx.accesskit_node_builder(r.id, |n| n.set_live(egui::accesskit::Live::Polite));
            });
        }
        if self.cable_kb.is_some() && ctx.input(|i| i.pointer.primary_pressed()) { self.cable_kb = None; self.table.cable_kb = None; self.announce(tr("Kabel abgebrochen").into_owned()); }
        self.toasts.retain(|t| self.now - t.born < 5.0);
        let mut y = if crate::theme::is_collapsed(ctx, "palette", false) { crate::panels::palette::dock_collapsed(ctx) } else { crate::panels::palette::dock_height(ctx) } + 26.0;
        let tp = crate::theme::pal(ctx);
        for (i, t) in self.toasts.iter().enumerate() {
            let col = match t.kind { ToastKind::Info => tp.accent, ToastKind::Ok => tp.ok, ToastKind::Warn => tp.warn, ToastKind::Error => tp.danger };
            let fade = ((5.0 - (self.now - t.born)) / 0.6).clamp(0.0, 1.0) as f32;
            let grow = (((self.now - t.born) / 0.18).clamp(0.0, 1.0)) as f32;
            egui::Area::new(egui::Id::new(("toast", i))).anchor(egui::Align2::CENTER_BOTTOM, egui::vec2(0.0, -(y) + (1.0 - grow) * 14.0)).order(egui::Order::Tooltip).interactable(false).show(ctx, |ui| {
                ui.set_opacity(fade.min(grow));
                egui::Frame::new().fill(crate::theme::mix(tp.panel, col, 0.16)).stroke(egui::Stroke::new(1.0, crate::theme::alpha(col, 0.7))).corner_radius(egui::CornerRadius::same(18)).inner_margin(egui::Margin::symmetric(16, 10))
                    .shadow(egui::epaint::Shadow { offset: [0, 8], blur: 24, spread: 0, color: egui::Color32::from_black_alpha(110) })
                    .show(ui, |ui| { ui.horizontal(|ui| { let (r, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover()); crate::theme::glow(ui.painter(), r.center(), 9.0, 0.3, crate::theme::alpha(col, 0.5)); ui.painter().circle_filled(r.center(), 4.0, col); ui.label(egui::RichText::new(&t.text).color(tp.text)); }); });
            });
            y += 40.0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn drop_kinds() {
        assert_eq!(classify_drop(Path::new("/x/a.PTABLE")), DropKind::Table);
        assert_eq!(classify_drop(Path::new("b.json")), DropKind::Table);
        assert_eq!(classify_drop(Path::new("c.Wav")), DropKind::Audio);
        assert_eq!(classify_drop(Path::new("d.mp3")), DropKind::Audio);
        assert_eq!(classify_drop(Path::new("neu.ptbl")), DropKind::Table);
        assert_eq!(classify_drop(Path::new("alt.PTABLE")), DropKind::Table);
        assert_eq!(classify_drop(Path::new("e.txt")), DropKind::Other);
        assert_eq!(classify_drop(Path::new("noext")), DropKind::Other);
    }
    #[test] fn sanitize_names() {
        assert_eq!(sanitize_name("Mein Tisch/1"), "Mein Tisch_1");
        assert_eq!(sanitize_name("  "), "Tisch");
        assert!(sanitize_name(&"x".repeat(100)).len() <= 60);
    }
    #[test] fn iso_date_known_value() {
        // 2026-11-21 is a Saturday; only check the format and plausible numbers
        let s = now_iso();
        assert_eq!(s.len(), 20);
        assert!(s.starts_with("20"));
        assert!(s.ends_with('Z'));
    }
}
