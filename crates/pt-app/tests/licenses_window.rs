//! Help → Licences …: the window opens through the action and the command palette, draws both texts (with scrolling)
//! and closes again; "About Patchtable" shows the licence.
use pt_app::actions::Action;
use pt_app::app::App;
use pt_app::settings::Settings;

fn frames(app: &mut App, ctx: &egui::Context, n: usize, t0: f64, events: Vec<egui::Event>) {
    for k in 0..n {
        let mut raw = egui::RawInput::default();
        raw.screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1100.0, 700.0)));
        raw.time = Some(t0 + k as f64 * 0.05);
        if k == 0 { raw.events = events.clone(); }
        let mut out = ctx.run_ui(raw, |ui| app.ui_frame(ui));
        out.textures_delta.clear();
    }
}

#[test]
fn licenses_window_opens_draws_both_texts_and_closes() {
    let dir = std::env::temp_dir().join(format!("pt-lic-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    std::env::set_var("HOME", &dir); std::env::set_var("XDG_CONFIG_HOME", &dir); std::env::set_var("XDG_DATA_HOME", &dir);
    std::env::set_var("PATCHTABLE_HOME", &dir);
    let ctx = egui::Context::default();
    let mut s = Settings::default();
    s.tour_done = true; s.welcome_seen = true; s.show_tips = false;
    let mut app = App::with_ctx(&ctx, s);
    assert!(!app.win.licenses);
    app.queue.push(Action::Licenses);
    frames(&mut app, &ctx, 4, 1.0, vec![]);
    assert!(app.win.licenses, "Action::Licenses öffnet das Fenster");
    // Patchtable text, then third-party components (both with the scroll wheel through the long text)
    for tab in [0usize, 1] {
        app.dlg.license_tab = tab;
        frames(&mut app, &ctx, 3, 2.0 + tab as f64, vec![egui::Event::PointerMoved(egui::pos2(400.0, 300.0)), egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Line, delta: egui::vec2(0.0, -40.0), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers: egui::Modifiers::NONE }]);
        assert!(app.win.licenses);
    }
    // Esc closes the window
    frames(&mut app, &ctx, 2, 5.0, vec![egui::Event::Key { key: egui::Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE }]);
    assert!(!app.win.licenses, "Esc schließt das Lizenzfenster");
    // "About Patchtable" can be drawn as well
    app.queue.push(Action::About);
    frames(&mut app, &ctx, 4, 6.0, vec![]);
    assert!(app.win.about);
}

#[test]
fn palette_offers_licenses_command() {
    let cmds = pt_app::actions::commands();
    assert!(cmds.iter().any(|c| matches!(c.action, Action::Licenses)), "Befehlspalette: „Lizenzen …“");
}
