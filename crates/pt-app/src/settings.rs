//! Persistent settings (config file in the user folder, platform-appropriate).
//! Linux `~/.config/Patchtable/settings.json`, Windows `%APPDATA%\Patchtable\settings.json`, macOS `~/Library/Application Support/Patchtable/`.
//! Missing fields get defaults, unknown ones are ignored, a broken file is set aside (`.defekt`).
use crate::level::Level;
use pt_audio::device::AudioSettings;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const SETTINGS_VERSION: u32 = 1;
/// Address of the website: only for links in the "Help → Website" menu and in the help text. The app never connects there on its own –
/// (The app never contacts patchtable.net on its own.)
pub const SITE_URL: &str = "https://patchtable.net";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    Dark,
    Light,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum StartMode {
    #[default]
    Window,
    Fullscreen,
    Maximized,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WindowGeom {
    pub x: Option<f32>,
    pub y: Option<f32>,
    pub w: f32,
    pub h: f32,
    pub maximized: bool,
}
impl Default for WindowGeom {
    fn default() -> Self { WindowGeom { x: None, y: None, w: 1500.0, h: 900.0, maximized: false } }
}
impl WindowGeom {
    /// Validate stored values (never invisible, never tiny)
    pub fn sane(&self) -> WindowGeom {
        let mut g = *self;
        g.w = g.w.clamp(640.0, 8000.0);
        g.h = g.h.clamp(420.0, 6000.0);
        if let (Some(x), Some(y)) = (g.x, g.y) {
            if !(-4000.0..=12000.0).contains(&x) || !(-200.0..=8000.0).contains(&y) { g.x = None; g.y = None; }
        }
        g
    }
}

/// MPE detection of the MIDI inputs
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum MpeSetting {
    /// MPE as soon as the controller enables it (default)
    #[default]
    Auto,
    On,
    Off,
}
impl MpeSetting {
    pub fn to_mode(self) -> pt_audio::midi::MpeMode { match self { MpeSetting::Auto => pt_audio::midi::MpeMode::Auto, MpeSetting::On => pt_audio::midi::MpeMode::On, MpeSetting::Off => pt_audio::midi::MpeMode::Off } }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum FollowMode {
    /// custom assignments (default)
    #[default]
    Own,
    /// controls follow the selection
    Follow,
    Both,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MidiSettings {
    /// Names of the enabled inputs (empty = none)
    pub inputs: Vec<String>,
    pub follow_mode: FollowMode,
    /// CC numbers of the follow controls for edge, outer ring, 3rd control, level
    pub follow_ccs: [Option<u8>; 4],
    pub clock_follow: bool,
    pub clock_send: bool,
    pub notes_send: bool,
    pub keyboard_target: Option<u32>,
    pub program_change_scenes: bool,
    pub bend_range: u8,
    /// MPE detection (Auto/On/Off)
    pub mpe: MpeSetting,
    pub computer_piano: bool,
    pub template: Option<String>,
    /// Key per key press: boundary (MIDI note) or channel
    pub key_split: Option<u8>,
    pub key_channel: Option<u8>,
    pub key_at_bar: bool,
    /// Play aids: Normal, Hold, Arpeggio; chord mode; recording clears the pattern first
    pub play_mode: crate::play::PlayMode,
    pub arp_dir: crate::play::ArpDir,
    pub arp_rate: crate::play::ArpRate,
    pub chord_shape: crate::play::ChordShape,
    pub rec_clear: bool,
    /// MIDI output for bar and notes (None = first available)
    pub output: Option<String>,
}
impl Default for MidiSettings {
    fn default() -> Self {
        MidiSettings {
            inputs: vec![], follow_mode: FollowMode::Own, follow_ccs: [None; 4], clock_follow: false, clock_send: false,
            notes_send: false, keyboard_target: None, program_change_scenes: true, bend_range: 2, mpe: MpeSetting::Auto, computer_piano: false,
            template: None, key_split: None, key_channel: None, key_at_bar: false,
            play_mode: Default::default(), arp_dir: Default::default(), arp_rate: Default::default(), chord_shape: Default::default(), rec_clear: false, output: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Paths {
    pub tables: Option<String>,
    pub samples: Option<String>,
    pub exports: Option<String>,
    pub vst: Vec<String>,
}
impl Paths {
    pub fn tables_dir(&self) -> PathBuf { dir_or(&self.tables, || documents_dir().map(|d| d.join("Patchtable"))) }
    pub fn samples_dir(&self) -> PathBuf { dir_or(&self.samples, || documents_dir().map(|d| d.join("Patchtable").join("Samples"))) }
    pub fn exports_dir(&self) -> PathBuf { dir_or(&self.exports, || documents_dir().map(|d| d.join("Patchtable").join("Export"))) }
    /// Search paths for VST3: custom plus the platform defaults
    pub fn vst_search_paths(&self) -> Vec<PathBuf> {
        let mut v: Vec<PathBuf> = self.vst.iter().filter(|s| !s.trim().is_empty()).map(PathBuf::from).collect();
        v.extend(default_vst_paths());
        v.dedup();
        v
    }
}
/// "Documents" folder. Android does not provide it via `dirs`; there `android::run` sets `PATCHTABLE_DOCS_DIR` (app folder on storage).
fn documents_dir() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("PATCHTABLE_DOCS_DIR").filter(|p| !p.is_empty()) { return Some(PathBuf::from(p)); }
    dirs::document_dir()
}
fn dir_or(opt: &Option<String>, fallback: impl Fn() -> Option<PathBuf>) -> PathBuf {
    match opt { Some(s) if !s.trim().is_empty() => PathBuf::from(s), _ => fallback().unwrap_or_else(|| PathBuf::from(".")) }
}
pub fn default_vst_paths() -> Vec<PathBuf> {
    #[allow(unused_mut)] // Android: no default folders
    let mut v = vec![];
    #[cfg(target_os = "windows")]
    {
        if let Ok(p) = std::env::var("COMMONPROGRAMFILES") { v.push(PathBuf::from(p).join("VST3")); }
        if let Ok(p) = std::env::var("LOCALAPPDATA") { v.push(PathBuf::from(p).join("Programs").join("Common").join("VST3")); }
    }
    #[cfg(target_os = "macos")]
    {
        v.push(PathBuf::from("/Library/Audio/Plug-Ins/VST3"));
        if let Some(h) = dirs::home_dir() { v.push(h.join("Library/Audio/Plug-Ins/VST3")); }
    }
    #[cfg(all(unix, not(target_os = "macos"), not(target_os = "android")))]
    {
        if let Some(h) = dirs::home_dir() { v.push(h.join(".vst3")); }
        v.push(PathBuf::from("/usr/lib/vst3"));
        v.push(PathBuf::from("/usr/local/lib/vst3"));
    }
    v
}

/// Program version: the only look at the network (latest GitHub release); can be turned off.
/// (`alias = "account"`: that is the section's name in older settings files; unknown old fields are ignored.)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdateSettings {
    /// Check at startup whether a newer program version exists (one anonymous request to GitHub)
    pub check_updates: bool,
    /// Download new versions itself and replace the program file (Windows/Linux; restart only on request)
    pub auto_install: bool,
}
impl Default for UpdateSettings {
    fn default() -> Self { UpdateSettings { check_updates: true, auto_install: true } }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SaveSettings {
    pub autosave: bool,
    /// Seconds between recovery points
    pub autosave_secs: u32,
    pub recovery: bool,
    /// Backup copies when saving (`.bak`)
    pub backup_on_save: bool,
    pub max_recovery_points: u32,
    /// Autosave saves into the file itself (otherwise recovery only)
    pub autosave_to_file: bool,
    /// WAV recordings carry the table with them as a `sona` block
    pub scene_in_recording: bool,
}
impl Default for SaveSettings {
    fn default() -> Self {
        SaveSettings { autosave: true, autosave_secs: 60, recovery: true, backup_on_save: true, max_recovery_points: 20, autosave_to_file: false, scene_in_recording: true }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub version: u32,
    /// "auto", "de", "en" …
    pub language: String,
    pub level: Level,
    pub theme: Theme,
    /// UI scaling (1.0 = system default)
    pub ui_scale: f32,
    pub start_mode: StartMode,
    pub window: WindowGeom,
    pub audio: AudioSettings,
    pub midi: MidiSettings,
    pub paths: Paths,
    #[serde(alias = "account")]
    pub updates: UpdateSettings,
    pub saving: SaveSettings,
    pub recent: Vec<String>,
    pub tour_done: bool,
    pub welcome_seen: bool,
    pub show_tips: bool,
    pub show_overlay: bool,
    pub limiter: bool,
    /// Master volume (0–1): applies to every table and scene, control in the toolbar; saved with the program
    pub volume: f32,
    /// Compute threads of the audio engine (0 = automatic)
    pub audio_threads: u32,
    /// Sound quality / performance mode: 0 Economical · 1 Balanced · 2 High (default: High; on Android Balanced). See `pt_audio::dsp::quality`.
    pub audio_quality: u8,
    pub bank_open: bool,
    pub mixer_open: bool,
    pub palette_tab: String,
    pub reduced_motion: bool,
    /// unlocked badges of the app
    pub achievements: Vec<String>,
    /// Counters for badges (events, play time, days, types used …); stay on this device
    pub stats: std::collections::BTreeMap<String, u64>,
    /// Show help texts on hover (tooltips)
    pub help_texts: bool,
    /// Sidebar: tabs ("inspector", "mixer", …)
    pub side_tab: String,
    /// Single instance only: a second launch (double-click on .ptbl, patchtable:// link) opens in the running window
    pub single_instance: bool,
    /// Operating-system window frame instead of the custom title bar (applies from the next start)
    pub system_frame: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Settings {
            version: SETTINGS_VERSION, language: "auto".into(), level: Level::Beginner, theme: Theme::Dark, ui_scale: 1.0,
            start_mode: StartMode::Window, window: WindowGeom::default(), audio: AudioSettings::default(), midi: MidiSettings::default(),
            paths: Paths::default(), updates: UpdateSettings::default(), saving: SaveSettings::default(), recent: vec![],
            tour_done: false, welcome_seen: false, show_tips: true, show_overlay: true, limiter: true, volume: 0.8, audio_threads: 0, audio_quality: if cfg!(target_os = "android") { 1 } else { 2 },
            bank_open: false, mixer_open: false, palette_tab: "source".into(), reduced_motion: false,
            achievements: vec![], stats: Default::default(), help_texts: true, side_tab: "inspector".into(), single_instance: true, system_frame: false,
        }
    }
}

pub const MAX_RECENT: usize = 12;

impl Settings {
    pub fn config_dir() -> PathBuf {
        if let Ok(p) = std::env::var("PATCHTABLE_CONFIG_DIR") { if !p.is_empty() { return PathBuf::from(p); } }
        dirs::config_dir().unwrap_or_else(|| PathBuf::from(".")).join("Patchtable")
    }
    pub fn data_dir() -> PathBuf {
        if let Ok(p) = std::env::var("PATCHTABLE_DATA_DIR") { if !p.is_empty() { return PathBuf::from(p); } }
        dirs::data_dir().unwrap_or_else(|| PathBuf::from(".")).join("Patchtable")
    }
    pub fn file_path() -> PathBuf { Self::config_dir().join("settings.json") }

    pub fn load() -> Settings { Self::load_from(&Self::file_path()) }
    pub fn load_from(path: &Path) -> Settings {
        let Ok(text) = std::fs::read_to_string(path) else { return Settings::default() };
        match serde_json::from_str::<Settings>(&text) {
            Ok(mut s) => { s.sanitize(); s }
            Err(e) => {
                log::warn!("settings.json defekt ({e}); lege sie zur Seite");
                let _ = std::fs::rename(path, path.with_extension("json.defekt"));
                Settings::default()
            }
        }
    }
    pub fn save(&self) -> anyhow::Result<()> { self.save_to(&Self::file_path()) }
    pub fn save_to(&self, path: &Path) -> anyhow::Result<()> {
        if let Some(dir) = path.parent() { std::fs::create_dir_all(dir)?; }
        pt_core::format::write_atomic(path, serde_json::to_string_pretty(self)?.as_bytes())?; // replace atomically, without following symlinks
        Ok(())
    }
    /// Bring values into sensible limits
    pub fn sanitize(&mut self) {
        self.ui_scale = if self.ui_scale.is_finite() { self.ui_scale.clamp(0.6, 3.0) } else { 1.0 };
        self.volume = if self.volume.is_finite() { self.volume.clamp(0.0, 1.0) } else { 0.8 };
        self.window = self.window.sane();
        self.recent.truncate(MAX_RECENT);
        self.saving.autosave_secs = self.saving.autosave_secs.clamp(10, 3600);
        self.saving.max_recovery_points = self.saving.max_recovery_points.clamp(1, 200);
        self.midi.bend_range = self.midi.bend_range.clamp(1, 48);
        if !matches!(self.palette_tab.as_str(), "source" | "tone" | "space" | "mod" | "mixer" | "scenes" | "auto" | "midi" | "lessons") {
            self.palette_tab = "source".into();
        }
    }
    /// Put the most recently opened file at the front
    pub fn push_recent(&mut self, p: &Path) {
        let s = p.to_string_lossy().to_string();
        self.recent.retain(|r| r != &s);
        self.recent.insert(0, s);
        self.recent.truncate(MAX_RECENT);
    }
    pub fn effective_language(&self) -> &'static str { crate::i18n::resolve(&self.language) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn old_account_section_keeps_the_update_switches() {
        let s: Settings = serde_json::from_str(r#"{"account":{"server_url":"https://x.example","email":"a@b.de","sync_last":true,"check_updates":false,"auto_install":false}}"#).unwrap();
        assert!(!s.updates.check_updates && !s.updates.auto_install, "alte Einstellung bleibt erhalten, unbekannte alte Felder werden ignoriert");
    }
    #[test] fn auto_install_is_on_by_default_and_for_old_files() {
        assert!(UpdateSettings::default().auto_install);
        let a: UpdateSettings = serde_json::from_str(r#"{"check_updates":true}"#).unwrap();
        assert!(a.auto_install, "alte Einstellungsdateien kennen das Feld nicht");
        let off: UpdateSettings = serde_json::from_str(r#"{"auto_install":false}"#).unwrap();
        assert!(!off.auto_install);
    }
    #[test] fn update_check_is_on_by_default_and_for_old_files() {
        assert!(UpdateSettings::default().check_updates);
        let a: UpdateSettings = serde_json::from_str(r#"{"server_url":"https://x.example","sync_last":true}"#).unwrap();
        assert!(a.check_updates, "alte Einstellungsdateien kennen das Feld nicht");
        let off: UpdateSettings = serde_json::from_str(r#"{"check_updates":false}"#).unwrap();
        assert!(!off.check_updates);
    }
    fn tmpdir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("pt-app-test-{}-{}", name, std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }
    #[test] fn roundtrip() {
        let d = tmpdir("rt");
        let p = d.join("settings.json");
        let mut s = Settings::default();
        s.language = "en".into(); s.level = Level::Expert; s.ui_scale = 1.5; s.theme = Theme::Light;
        s.paths.tables = Some("/tmp/tische".into()); s.audio.buffer = Some(256); s.window.w = 1111.0;
        s.push_recent(Path::new("/a/b.ptbl"));
        s.save_to(&p).unwrap();
        let t = Settings::load_from(&p);
        assert_eq!(s, t);
    }
    #[test] fn missing_fields_and_unknown_are_tolerated() {
        let d = tmpdir("tol");
        let p = d.join("settings.json");
        std::fs::write(&p, r#"{"language":"de","gibts_nicht":1,"window":{"w":900}}"#).unwrap();
        let s = Settings::load_from(&p);
        assert_eq!(s.language, "de");
        assert_eq!(s.window.w, 900.0);
        assert_eq!(s.window.h, WindowGeom::default().h);
        assert!(s.saving.autosave);
    }
    #[test] fn corrupt_file_is_moved_aside() {
        let d = tmpdir("bad");
        let p = d.join("settings.json");
        std::fs::write(&p, "{ kaputt").unwrap();
        let s = Settings::load_from(&p);
        assert_eq!(s, Settings::default());
        assert!(d.join("settings.json.defekt").exists());
    }
    #[test] fn sanitize_limits() {
        let mut s = Settings::default();
        s.ui_scale = 99.0; s.window.w = 5.0; s.recent = (0..50).map(|i| i.to_string()).collect();
        s.palette_tab = "quatsch".into();
        s.sanitize();
        assert_eq!(s.ui_scale, 3.0); assert_eq!(s.window.w, 640.0);
        assert_eq!(s.recent.len(), MAX_RECENT); assert_eq!(s.palette_tab, "source");
    }
    #[test] fn recent_dedup() {
        let mut s = Settings::default();
        s.push_recent(Path::new("a")); s.push_recent(Path::new("b")); s.push_recent(Path::new("a"));
        assert_eq!(s.recent, vec!["a".to_string(), "b".to_string()]);
    }
}
