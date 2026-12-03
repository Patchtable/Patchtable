//! When a table is loaded, sample and VST3 pucks are checked for missing files: window, marker, replacement.
use pt_app::actions::Action;
use pt_app::app::App;
use pt_app::settings::Settings;
use pt_core::missing::MissingKind;
use pt_core::{Puck, Scene, VstState};

fn frames(app: &mut App, ctx: &egui::Context, n: usize, t0: f64) {
    for k in 0..n {
        let mut raw = egui::RawInput::default();
        raw.screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1100.0, 700.0)));
        raw.time = Some(t0 + k as f64 * 0.05);
        let mut out = ctx.run_ui(raw, |ui| app.ui_frame(ui));
        out.textures_delta.clear();
    }
}

fn app() -> (App, egui::Context) {
    let dir = std::env::temp_dir().join(format!("pt-missing-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    std::env::set_var("HOME", &dir); std::env::set_var("XDG_CONFIG_HOME", &dir); std::env::set_var("XDG_DATA_HOME", &dir);
    std::env::set_var("PATCHTABLE_HOME", &dir);
    let ctx = egui::Context::default();
    let mut s = Settings::default();
    s.tour_done = true; s.welcome_seen = true; s.show_tips = false;
    (App::with_ctx(&ctx, s), ctx)
}

fn broken_scene() -> (Scene, u32, u32) {
    let mut s = Scene::default();
    let a = s.pucks.iter().map(|p| p.id).max().unwrap_or(1) + 1;
    let mut smp = Puck::new(a, "sample", 3.0, 2.0);
    smp.sample = Some("Verlorene Snare".into()); // data not in the table
    let b = a + 1;
    let mut vst = Puck::new(b, "vst", -3.0, 2.0);
    vst.vst = Some(VstState { path: "/gibt/es/nicht/Fehlt.vst3".into(), name: "Fehlt".into(), ..Default::default() });
    s.pucks.push(smp); s.pucks.push(vst);
    (s, a, b)
}

#[test]
fn loading_a_table_with_lost_files_opens_the_window_and_marks_pucks() {
    if cfg!(target_os = "android") { return; }
    let (mut app, ctx) = app();
    let (mut scene, a, b) = broken_scene();
    scene.sanitize(); // as when opening a file: sample data missing → built-in sound plus remembered name
    app.new_doc(scene, None);
    assert!(app.win.missing, "Fenster öffnet sich beim Laden");
    let kinds: Vec<_> = app.dlg.missing.iter().map(|f| (f.puck, f.kind)).collect();
    assert_eq!(kinds, vec![(a, MissingKind::Sample), (b, MissingKind::Vst)]);
    assert!(pt_app::missing::is_marked(a) && pt_app::missing::is_marked(b));
    frames(&mut app, &ctx, 4, 1.0); // window and puck marker draw without crashing

    // replacement sound chosen for the sample (as through the inspector menu): entry and marker disappear on their own
    assert!(app.doc.scene.set_sample(a, "builtin:rim"));
    app.doc.commit("Ersatzklang");
    frames(&mut app, &ctx, 3, 2.0);
    assert_eq!(app.dlg.missing.len(), 1);
    assert!(!pt_app::missing::is_marked(a) && pt_app::missing::is_marked(b));

    // puck deleted: nothing left to replace, window closes
    app.doc.scene.pucks.retain(|p| p.id != b);
    app.doc.commit("Puck gelöscht");
    frames(&mut app, &ctx, 3, 3.0);
    assert!(app.dlg.missing.is_empty() && !app.win.missing && !pt_app::missing::is_marked(b));
}

#[test]
fn check_command_reports_and_a_healthy_table_stays_quiet() {
    if cfg!(target_os = "android") { return; }
    let (mut app, ctx) = app();
    app.new_doc(Scene::default(), None);
    assert!(!app.win.missing && app.dlg.missing.is_empty(), "gesunder Tisch: kein Fenster");
    app.queue.push(Action::CheckMissing);
    frames(&mut app, &ctx, 3, 1.0);
    assert!(!app.win.missing);
    let (scene, _, _) = broken_scene();
    app.doc.scene = scene;
    app.queue.push(Action::CheckMissing);
    frames(&mut app, &ctx, 3, 2.0);
    assert!(app.win.missing && app.dlg.missing.len() >= 1, "Menü/Palette „Fehlende Dateien prüfen …“ öffnet das Fenster");
    // Esc closes it
    let mut raw = egui::RawInput::default();
    raw.screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1100.0, 700.0)));
    raw.time = Some(5.0);
    raw.events = vec![egui::Event::Key { key: egui::Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE }];
    let _ = ctx.run_ui(raw, |ui| app.ui_frame(ui));
    frames(&mut app, &ctx, 2, 6.0);
    assert!(!app.win.missing);
}

#[test]
fn palette_offers_the_check() {
    assert!(pt_app::actions::commands().iter().any(|c| matches!(c.action, Action::CheckMissing)));
}
