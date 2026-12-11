//! Android tablets: entry point, folders, file hand-over, lifecycle, on-screen keyboard.
//!
//! The code is split into two parts:
//! 1. **platform-independent and testable on the desktop:** minimum size (`is_tablet_size`), inbox folder (`collect_inbox`),
//!    target file names (`unique_dest`), text reconciliation of the on-screen keyboard (`text_diff`);
//! 2. **Android only** (`cfg(target_os = "android")`): `run` (start of eframe with `AndroidApp`), JNI calls to `MainActivity`,
//!    `frame` (per frame), `on_save` (app is paused) and the `rfd` replacement for the file dialogs.
//!
//! Structure of the file hand-over (no JNI callback needed): the Java side (`MainActivity`) copies everything that comes from outside
//! (intent "Open with …", system picker `ACTION_OPEN_DOCUMENT`) as a file into the folder `inbox/` in the
//! internal app folder. The UI looks there about twice a second, moves tables into the table folder,
//! audio files into the sample folder.
//!
//! The entry point `android_main` itself is in the crate `pt-android` (cdylib `libpt_android.so`).
use std::path::{Path, PathBuf};

/// shortest side in dp from which the UI is usable (tablet). Also in the manifest (`requiresSmallestWidthDp`).
pub const MIN_SMALLEST_WIDTH_DP: f32 = 600.0;

/// Is the display large enough (shortest side in dp or egui points at scale 1)?
pub fn is_tablet_size(width_dp: f32, height_dp: f32) -> bool { width_dp.min(height_dp) >= MIN_SMALLEST_WIDTH_DP }

/// what has arrived in the inbox folder
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Inbound {
    /// table (`.ptbl`/old `.ptable`, `.json`, WAV with an embedded table), already in the table folder
    Table(PathBuf),
    /// audio file, already in the sample folder
    Audio(PathBuf),
}

const AUDIO_EXT: [&str; 7] = ["wav", "aif", "aiff", "flac", "mp3", "ogg", "m4a"];

fn ext_of(p: &Path) -> String { p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default() }

/// free target name in the folder: `name.ext`, otherwise `name (2).ext`, `name (3).ext` …
pub fn unique_dest(dir: &Path, name: &str) -> PathBuf {
    let name = sanitize_file_name(name);
    let first = dir.join(&name);
    if !first.exists() { return first; }
    let (stem, ext) = match name.rsplit_once('.') { Some((s, e)) if !s.is_empty() => (s.to_string(), format!(".{e}")), _ => (name.clone(), String::new()) };
    (2..10_000).map(|n| dir.join(format!("{stem} ({n}){ext}"))).find(|p| !p.exists()).unwrap_or(first)
}

/// file name without path parts and without characters that Android file systems dislike
pub fn sanitize_file_name(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let s: String = base.chars().map(|c| if c.is_control() || "<>:\"|?*".contains(c) { '_' } else { c }).collect();
    let s = s.trim().trim_start_matches('.').to_string();
    if s.is_empty() { "Unbenannt".into() } else { s.chars().take(120).collect() }
}

fn move_file(from: &Path, to: &Path) -> std::io::Result<()> {
    if std::fs::rename(from, to).is_ok() { return Ok(()); }
    // different file system (internal → external): copy and delete
    std::fs::copy(from, to)?;
    let _ = std::fs::remove_file(from);
    Ok(())
}

/// empty the inbox folder: tables to `tables`, audio files to `samples`.
/// files ending in `.part` (still being written) and hidden files stay. Other file types are deleted.
pub fn collect_inbox(inbox: &Path, tables: &Path, samples: &Path) -> Vec<Inbound> {
    let Ok(rd) = std::fs::read_dir(inbox) else { return vec![] };
    let mut files: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.is_file()).collect();
    files.sort();
    let mut out = vec![];
    for p in files {
        let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        if name.starts_with('.') || name.ends_with(".part") { continue; }
        let ext = ext_of(&p);
        let is_table = ext == "ptbl" || ext == "ptable" || ext == "json" || (ext == "wav" && crate::wav_scene::file_has_scene(&p));
        let is_audio = !is_table && AUDIO_EXT.contains(&ext.as_str());
        let dir = if is_table { tables } else if is_audio { samples } else { let _ = std::fs::remove_file(&p); continue };
        let _ = std::fs::create_dir_all(dir);
        let to = unique_dest(dir, &name);
        match move_file(&p, &to) {
            Ok(()) => out.push(if is_table { Inbound::Table(to) } else { Inbound::Audio(to) }),
            Err(e) => { log::warn!("Eingang {name}: {e}"); let _ = std::fs::remove_file(&p); }
        }
    }
    out
}

/// reconcile the text of the on-screen keyboard with what egui has already received:
/// returns (number of backspaces, text to insert anew). Equal beginnings stay untouched.
pub fn text_diff(old: &str, new: &str) -> (usize, String) {
    let o: Vec<char> = old.chars().collect();
    let n: Vec<char> = new.chars().collect();
    let common = o.iter().zip(n.iter()).take_while(|(a, b)| a == b).count();
    (o.len() - common, n[common..].iter().collect())
}

// =====================================================================================================================
// Android only
// =====================================================================================================================
#[cfg(target_os = "android")]
pub use android_activity::AndroidApp;

#[cfg(target_os = "android")]
mod imp {
    use super::*;
    use crate::app::App;
    use crate::i18n::is_german;
    use crate::settings::Settings;
    use android_activity::AndroidApp;
    use parking_lot::Mutex;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::OnceLock;
    use std::time::{Duration, Instant};

    static APP: OnceLock<AndroidApp> = OnceLock::new();
    /// Is the app running in the background (window gone)? Set in `on_save`, cleared in the first frame after that.
    static BACKGROUND: AtomicBool = AtomicBool::new(false);

    #[derive(Default)]
    struct State {
        inited: bool,
        last_inbox: Option<Instant>,
        /// notice "Display too small" dismissed
        small_dismissed: bool,
        /// last path "saved" via a dialog (for the "Share" button) and time
        last_saved: Option<(PathBuf, Instant)>,
        /// text of the on-screen keyboard as egui has already received it
        ime_seen: String,
        ime_active: bool,
        /// last reported orientation change (landscape/portrait) and size in points, for the log only
        last_size: Option<(i32, i32)>,
    }
    static STATE: OnceLock<Mutex<State>> = OnceLock::new();
    fn st() -> parking_lot::MutexGuard<'static, State> { STATE.get_or_init(|| Mutex::new(State::default())).lock() }

    /// the `AndroidApp` with which the app was started (after `run`)
    pub fn app() -> Option<&'static AndroidApp> { APP.get() }

    // ------------------------------------------------------------------------------------------------- Start
    /// prepare folders, environment and language. Afterwards `Settings::config_dir`, `pt_net::AppDirs`, `temp_dir` etc. work.
    fn setup_env(app: &AndroidApp) {
        let internal = app.internal_data_path().unwrap_or_else(|| PathBuf::from("/data/local/tmp/patchtable"));
        let cache = internal.parent().map(|p| p.join("cache")).unwrap_or_else(|| internal.join("cache"));
        // documents (tables, samples, exports): folder of the app on the "external" storage (reachable via USB/file manager),
        // otherwise internal. No access permission needed.
        let docs = app.external_data_path().unwrap_or_else(|| internal.clone());
        for d in [&internal, &cache, &docs, &internal.join("inbox"), &internal.join("config"), &internal.join("data")] { let _ = std::fs::create_dir_all(d); }
        let set = |k: &str, v: &Path| { if std::env::var_os(k).is_none() { std::env::set_var(k, v); } };
        set("HOME", &internal);
        set("TMPDIR", &cache);
        set("PATCHTABLE_HOME", &internal);
        set("PATCHTABLE_CONFIG_DIR", &internal.join("config"));
        set("PATCHTABLE_DATA_DIR", &internal.join("data"));
        set("PATCHTABLE_DOCS_DIR", &docs);
        std::env::set_var("PATCHTABLE_MULTI", "1"); // no single instance via loopback
        if std::env::var_os("LANG").is_none() {
            if let Some(l) = app.config().language() { std::env::set_var("LANG", format!("{l}.UTF-8")); }
        }
    }

    /// folder into which the Java side puts files from outside
    pub fn inbox_dir() -> PathBuf { std::env::var_os("PATCHTABLE_HOME").map(PathBuf::from).unwrap_or_default().join("inbox") }

    /// entry point, called from `android_main` of the crate `pt-android`. Returns only when the activity ends.
    pub fn run(app: AndroidApp) {
        android_logger::init_once(android_logger::Config::default().with_max_level(log::LevelFilter::Info).with_tag("Patchtable"));
        std::panic::set_hook(Box::new(|info| log::error!("Absturz: {info}")));
        setup_env(&app);
        let _ = APP.set(app.clone());
        let mut settings = Settings::load();
        settings.single_instance = false;
        settings.start_mode = crate::settings::StartMode::Fullscreen;
        let viewport = egui::ViewportBuilder::default().with_title("Patchtable");
        let opts = eframe::NativeOptions {
            viewport,
            android_app: Some(app),
            // without a storage path eframe has no storage on Android and never calls `App::save`; we need the call
            // when pausing (see `on_save`).
            persistence_path: Some(PathBuf::from(std::env::var_os("PATCHTABLE_DATA_DIR").unwrap_or_default()).join("eframe.ron")),
            ..Default::default()
        };
        let res = eframe::run_native("Patchtable", opts, Box::new(move |cc| Ok(Box::new(App::new(cc, settings)))));
        if let Err(e) = res { log::error!("eframe beendet mit Fehler: {e}"); }
    }

    // ------------------------------------------------------------------------------------------------- Java
    /// call a method of `MainActivity` (return value ignored). `args` are strings.
    fn call_activity(method: &str, args: &[&str]) -> bool {
        use jni::objects::{JObject, JValue};
        use jni::signature::RuntimeMethodSignature;
        use jni::strings::JNIString;
        let Some(app) = APP.get() else { return false };
        let run = || -> jni::errors::Result<()> {
            // jni 0.22: `from_raw` returns the process-wide JavaVM singleton (android-activity may have set it already)
            let vm = unsafe { jni::JavaVM::from_raw(app.vm_as_ptr().cast()) };
            vm.attach_current_thread(|env| -> jni::errors::Result<()> {
                let activity = unsafe { JObject::from_raw(env, app.activity_as_ptr() as jni::sys::jobject) };
                let jargs: Vec<_> = args.iter().map(|a| env.new_string(a)).collect::<Result<_, _>>()?;
                let vals: Vec<JValue> = jargs.iter().map(|j| JValue::Object(j)).collect();
                let sig = RuntimeMethodSignature::from_str(format!("({})V", "Ljava/lang/String;".repeat(args.len())))?;
                let name = JNIString::from(method);
                let res = env.call_method(&activity, &name, sig.method_signature(), &vals);
                // a Java exception MUST be cleared before another JNI call follows (otherwise abort under CheckJNI/undefined, E-12).
                // So check before the `?` – otherwise `call_method` only reports it as an error and leaves it pending on the thread.
                if env.exception_check() { env.exception_describe(); env.exception_clear(); }
                res?;
                Ok(())
            })
        };
        match run() { Ok(()) => true, Err(e) => { log::warn!("JNI {method}: {e}"); false } }
    }

    /// open the system picker for a file; the result appears later in the inbox folder. `kind`: "table" or "audio".
    pub fn request_pick(kind: &str) -> bool { call_activity("pickFile", &[kind]) }
    /// pass a file on via the Android share menu (save to Drive/"Files", send …)
    pub fn share_file(path: &Path) -> bool { call_activity("shareFile", &[&path.to_string_lossy()]) }

    // ------------------------------------------------------------------------------------------------- per frame
    /// touch-friendlier minimum sizes, once on the first frame.
    fn apply_touch_style(ctx: &egui::Context) {
        ctx.global_style_mut(|s| {
            s.spacing.interact_size.y = s.spacing.interact_size.y.max(34.0);
            s.spacing.interact_size.x = s.spacing.interact_size.x.max(40.0);
            s.spacing.item_spacing = s.spacing.item_spacing.max(egui::vec2(8.0, 6.0));
            s.interaction.tooltip_delay = 0.0;
        });
    }

    /// called from `App::ui` (right at the start of the frame).
    pub fn frame(app: &mut App, ctx: &egui::Context) {
        let mut s = st();
        if !s.inited {
            s.inited = true;
            apply_touch_style(ctx);
        }
        // back from the background: start audio again
        if BACKGROUND.swap(false, Ordering::Relaxed) {
            app.engine.set_suspended(false);
            log::info!("Fortgesetzt: Audio läuft wieder");
        }
        // size change (rotating, multi-window) is only reported; egui lays out by itself
        let r = ctx.content_rect();
        let size = (r.width().round() as i32, r.height().round() as i32);
        if s.last_size != Some(size) { log::info!("Anzeige {}×{} dp, Skalierung {:.2}", size.0, size.1, ctx.pixels_per_point()); s.last_size = Some(size); }

        // input from outside
        if s.last_inbox.map_or(true, |t| t.elapsed() > Duration::from_millis(500)) {
            s.last_inbox = Some(Instant::now());
            let tables = app.settings.paths.tables_dir();
            let samples = app.settings.paths.samples_dir();
            let items = collect_inbox(&inbox_dir(), &tables, &samples);
            drop(s);
            for it in items { handle_inbound(app, ctx, it); }
            s = st();
        }

        text_bridge(&mut s, ctx);
        let last_saved = s.last_saved.clone();
        let show_small = !s.small_dismissed && !is_tablet_size(r.width(), r.height()) && r.width() > 10.0;
        drop(s);
        if let Some((p, t)) = last_saved { share_button(ctx, &p, t); }
        if show_small { small_screen_notice(ctx); }
    }

    fn handle_inbound(app: &mut App, ctx: &egui::Context, it: Inbound) {
        use crate::actions::Action;
        match it {
            Inbound::Table(p) => app.run_launch(crate::launch::LaunchAction::OpenFile(p), ctx),
            Inbound::Audio(p) => {
                // target: the chosen puck if it uses samples (the same one whose inspector showed the pick button)
                let target = app.table.single().filter(|id| app.doc.scene.puck(*id).map(|q| crate::scene_ext::uses_sample(&q.ty)).unwrap_or(false));
                match target {
                    Some(id) => app.queue.push(Action::LoadSample(id, p)),
                    None => app.info(if is_german() { "Audiodatei im Sample-Ordner abgelegt – Sample-, Slicer- oder Granular-Puck wählen und erneut laden." } else { "Audio file stored in the sample folder – select a sample, slicer or granular puck and load it again." }),
                }
            }
        }
    }

    /// on-screen keyboard → egui. winit 0.30 does not pass text input of the GameTextInput keyboard on as an Ime event
    /// (only keys like backspace/enter arrive). So the keyboard text is reconciled every frame and passed to egui as
    /// `Event::Text` or backspace. The state is reset when no text field has the focus.
    fn text_bridge(s: &mut State, ctx: &egui::Context) {
        let Some(app) = APP.get() else { return };
        let wants = ctx.egui_wants_keyboard_input();
        if !wants {
            if s.ime_active {
                s.ime_active = false;
                s.ime_seen.clear();
                app.set_text_input_state(android_activity::input::TextInputState { text: String::new(), selection: android_activity::input::TextSpan { start: 0, end: 0 }, compose_region: None });
            }
            return;
        }
        if !s.ime_active {
            s.ime_active = true;
            s.ime_seen.clear();
            app.set_text_input_state(android_activity::input::TextInputState { text: String::new(), selection: android_activity::input::TextSpan { start: 0, end: 0 }, compose_region: None });
            app.show_soft_input(true);
            return;
        }
        let now = app.text_input_state().text;
        if now == s.ime_seen { return; }
        let (back, add) = text_diff(&s.ime_seen, &now);
        ctx.input_mut(|i| {
            for _ in 0..back {
                for pressed in [true, false] {
                    i.events.push(egui::Event::Key { key: egui::Key::Backspace, physical_key: Some(egui::Key::Backspace), pressed, repeat: false, modifiers: egui::Modifiers::NONE });
                }
            }
            if !add.is_empty() { i.events.push(egui::Event::Text(add)); }
        });
        // keep the buffer small: with long text start over (egui has received everything)
        if now.chars().count() > 200 {
            s.ime_seen.clear();
            app.set_text_input_state(android_activity::input::TextInputState { text: String::new(), selection: android_activity::input::TextSpan { start: 0, end: 0 }, compose_region: None });
        } else {
            s.ime_seen = now;
        }
        ctx.request_repaint();
    }

    fn share_button(ctx: &egui::Context, path: &Path, since: Instant) {
        if since.elapsed() > Duration::from_secs(60) || !path.exists() { return; }
        let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        egui::Area::new(egui::Id::new("pt_android_share")).anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-16.0, -16.0)).order(egui::Order::Foreground).show(ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.horizontal(|ui| {
                    if ui.button(format!("{} {name}", if is_german() { "Teilen / Speichern:" } else { "Share / save:" })).clicked() { share_file(path); }
                    if ui.small_button("×").clicked() { st().last_saved = None; }
                });
            });
        });
        ctx.request_repaint_after(Duration::from_secs(1));
    }

    fn small_screen_notice(ctx: &egui::Context) {
        let r = ctx.content_rect();
        let (de, en) = (
            format!("Patchtable ist für Tablets gedacht (kürzeste Seite ab {} dp). Diese Anzeige hat nur {:.0} × {:.0} dp; die Bedienung wird eng.", MIN_SMALLEST_WIDTH_DP, r.width(), r.height()),
            format!("Patchtable is designed for tablets (shortest side from {} dp). This display is only {:.0} × {:.0} dp; controls will be cramped.", MIN_SMALLEST_WIDTH_DP, r.width(), r.height()),
        );
        egui::Window::new(if is_german() { "Anzeige zu klein" } else { "Display too small" }).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0)).show(ctx, |ui| {
            ui.set_max_width(420.0);
            ui.label(if is_german() { de } else { en });
            if ui.button("OK").clicked() { st().small_dismissed = true; }
        });
    }

    /// called on `App::save`: eframe does this when paused (window gone), but also cyclically (window present).
    pub fn on_save(app: &mut App) {
        let hidden = APP.get().map_or(false, |a| a.native_window().is_none());
        if !hidden { return; }
        // Save state, pause audio
        let _ = app.recovery.write_latest(&app.doc.scene);
        app.save_settings();
        app.engine.set_suspended(true);
        BACKGROUND.store(true, Ordering::Relaxed);
        log::info!("Angehalten: Zustand gesichert, Audio pausiert");
    }

    // ------------------------------------------------------------------------------------------------- replacement for rfd
    /// the same calls as `rfd::FileDialog` (only those Patchtable needs), but without a window:
    /// - open: system picker of the Java side; the result arrives through the inbox folder (the return value here is always `None`).
    /// - save/folder: immediately a path in the folder of the app (tables, exports); with "Share" the file can be passed on.
    pub mod rfd {
        use super::*;

        #[derive(Default, Clone)]
        pub struct FileDialog { dir: Option<PathBuf>, name: Option<String>, exts: Vec<String> }

        impl FileDialog {
            pub fn new() -> Self { Self::default() }
            pub fn add_filter(mut self, _name: impl Into<String>, exts: &[impl ToString]) -> Self { self.exts.extend(exts.iter().map(|e| e.to_string().to_lowercase())); self }
            pub fn set_directory<P: AsRef<Path>>(mut self, p: P) -> Self { self.dir = Some(p.as_ref().to_path_buf()); self }
            pub fn set_file_name(mut self, n: impl Into<String>) -> Self { self.name = Some(n.into()); self }
            pub fn set_title(self, _t: impl Into<String>) -> Self { self }

            pub fn pick_file(self) -> Option<PathBuf> {
                let audio = self.exts.iter().any(|e| AUDIO_EXT.contains(&e.as_str())) && !self.exts.iter().any(|e| e == "ptbl" || e == "ptable");
                request_pick(if audio { "audio" } else { "table" });
                None
            }
            pub fn save_file(self) -> Option<PathBuf> {
                let dir = self.dir.clone().or_else(|| std::env::var_os("PATCHTABLE_DOCS_DIR").map(|d| PathBuf::from(d).join("Patchtable")))?;
                let _ = std::fs::create_dir_all(&dir);
                let path = unique_dest(&dir, self.name.as_deref().unwrap_or("Patchtable"));
                st().last_saved = Some((path.clone(), Instant::now()));
                Some(path)
            }
            pub fn pick_folder(self) -> Option<PathBuf> {
                let d = self.dir?;
                let _ = std::fs::create_dir_all(&d);
                Some(d)
            }
        }
    }
}

#[cfg(target_os = "android")]
pub use imp::*;

#[cfg(test)]
mod tests {
    use super::*;
    fn tmp(n: &str) -> PathBuf { let d = std::env::temp_dir().join(format!("pt-android-{}-{}", n, std::process::id())); let _ = std::fs::remove_dir_all(&d); std::fs::create_dir_all(&d).unwrap(); d }

    #[test]
    fn tablet_groesse() {
        assert!(is_tablet_size(1280.0, 800.0));
        assert!(is_tablet_size(800.0, 1280.0));
        assert!(is_tablet_size(600.0, 960.0));
        assert!(!is_tablet_size(411.0, 891.0)); // typisches Smartphone
        assert!(!is_tablet_size(360.0, 780.0));
    }

    #[test]
    fn namen_und_ziele() {
        assert_eq!(sanitize_file_name("../../etc/pass:wd"), "pass_wd");
        assert_eq!(sanitize_file_name("  "), "Unbenannt");
        assert_eq!(sanitize_file_name(".hidden.ptbl"), "hidden.ptbl");
        let d = tmp("ziel");
        assert_eq!(unique_dest(&d, "a.ptbl"), d.join("a.ptbl"));
        std::fs::write(d.join("a.ptbl"), b"x").unwrap();
        assert_eq!(unique_dest(&d, "a.ptbl"), d.join("a (2).ptbl"));
        std::fs::write(d.join("a (2).ptbl"), b"x").unwrap();
        assert_eq!(unique_dest(&d, "a.ptbl"), d.join("a (3).ptbl"));
        assert_eq!(unique_dest(&d, "ohne"), d.join("ohne"));
    }

    #[test]
    fn eingang_sortiert() {
        let root = tmp("eingang");
        let (inbox, tables, samples) = (root.join("inbox"), root.join("t"), root.join("s"));
        std::fs::create_dir_all(&inbox).unwrap();
        std::fs::write(inbox.join("a.ptbl"), b"PTBL").unwrap();
        std::fs::write(inbox.join("kick.WAV"), b"RIFF").unwrap();
        std::fs::write(inbox.join("b.ptbl.part"), b"halb").unwrap();
        std::fs::write(inbox.join("x.link"), "patchtable://join?room=abcdefg2\nzweite Zeile").unwrap(); // link files are discarded
        std::fs::write(inbox.join("boese.link"), "patchtable://exec?cmd=rm").unwrap();
        std::fs::write(inbox.join("virus.exe"), b"MZ").unwrap();
        let got = collect_inbox(&inbox, &tables, &samples);
        assert!(got.contains(&Inbound::Table(tables.join("a.ptbl"))));
        assert!(got.contains(&Inbound::Audio(samples.join("kick.WAV"))));
        assert_eq!(got.len(), 2);
        // unfinished stays, the rest is gone
        assert!(inbox.join("b.ptbl.part").exists());
        assert!(!inbox.join("virus.exe").exists() && !inbox.join("a.ptbl").exists() && !inbox.join("boese.link").exists() && !inbox.join("x.link").exists());
        // zweiter Durchlauf findet nichts Neues
        assert!(collect_inbox(&inbox, &tables, &samples).is_empty());
    }

    #[test]
    fn tastatur_abgleich() {
        assert_eq!(text_diff("", "ab"), (0, "ab".to_string()));
        assert_eq!(text_diff("ab", "abc"), (0, "c".to_string()));
        assert_eq!(text_diff("abc", "ab"), (1, String::new()));
        assert_eq!(text_diff("hallo", "hallä"), (1, "ä".to_string())); // Vorschlag ersetzt letztes Zeichen
        assert_eq!(text_diff("ha", "hallo"), (0, "llo".to_string()));
        assert_eq!(text_diff("abc", "xyz"), (3, "xyz".to_string()));
        assert_eq!(text_diff("ä", "äö"), (0, "ö".to_string())); // umlauts count as one character
    }
}
