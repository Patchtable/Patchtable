//! Puck tab on tablets: the header row must not take up almost the whole height, enough room must remain at the bottom for the scrolling
//! settings area (before: name, quick actions and sub-tabs took up ~60 % as fixed rows).
use pt_app::app::App;
use pt_app::settings::Settings;

fn run(touch: bool, w: f32, h: f32) -> pt_app::panels::inspector::InspLayout {
    let dir = std::env::temp_dir().join(format!("pt-insp-{}-{}", std::process::id(), touch));
    let _ = std::fs::create_dir_all(&dir);
    std::env::set_var("HOME", &dir); std::env::set_var("XDG_CONFIG_HOME", &dir); std::env::set_var("XDG_DATA_HOME", &dir);
    std::env::set_var("PATCHTABLE_HOME", &dir); std::env::set_var("PATCHTABLE_SERVER", "http://127.0.0.1:9");
    if touch { std::env::set_var("PATCHTABLE_TOUCH", "1"); } else { std::env::remove_var("PATCHTABLE_TOUCH"); }
    let ctx = egui::Context::default();
    let mut s = Settings::default();
    s.tour_done = true; s.welcome_seen = true; s.show_tips = false;
    s.level = pt_app::level::Level::Expert;
    let mut app = App::with_ctx(&ctx, s);
    let id = app.doc.scene.add_puck("bass", 0.4, 0.4);
    app.table.select_one(id);
    for k in 0..10 {
        let mut raw = egui::RawInput::default();
        raw.screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(w, h)));
        raw.time = Some(1.0 + k as f64 * 0.05);
        let mut out = ctx.run_ui(raw, |ui| app.ui_frame(ui));
        out.textures_delta.clear();
    }
    app.insp.layout
}

#[test]
fn touch_inspector_keeps_room_for_settings() {
    for (name, w, h) in [("Tab A7 quer 1000x560", 1000.0, 560.0), ("Tablet 1380x800", 1380.0, 800.0), ("Tablet 1280x720", 1280.0, 720.0)] {
        let l = run(true, w, h);
        println!("{name}: {l:?}");
        assert!(l.compact, "{name}: Touch muss die kompakte Kopfzeile nutzen");
        let total = l.fixed_h + l.body.height();
        assert!(l.fixed_h <= 56.0, "{name}: feste Kopfzeile {} pt ist zu hoch", l.fixed_h);
        assert!(l.body.height() >= 0.7 * total, "{name}: Einstellungsbereich nur {} von {} pt", l.body.height(), total);
    }
}
