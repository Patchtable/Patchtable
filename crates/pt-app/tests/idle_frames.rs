//! Idle behaviour of the user interface: without playback and without input the app must not redraw constantly (battery, heat, and on
//! tablets the audio thread would otherwise lack processing time). The test runs the whole interface (`App::ui_frame`) without a window
//! through egui and counts how often egui asks for an immediate redraw.
use pt_app::app::App;
use pt_app::settings::Settings;
use std::time::Duration;

fn frame(ctx: &egui::Context, app: &mut App, t: f64, events: Vec<egui::Event>) -> Duration {
    let mut raw = egui::RawInput::default();
    raw.screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 800.0)));
    raw.time = Some(t);
    raw.events = events;
    let mut out = ctx.run_ui(raw, |ui| app.ui_frame(ui));
    out.textures_delta.clear(); // there is no painter taking over the textures
    out.viewport_output.values().map(|v| v.repaint_delay).min().unwrap_or(Duration::MAX)
}

#[test]
fn idle_ui_does_not_repaint_continuously() {
    // own folder, so that the test creates nothing in the real user directory
    let dir = std::env::temp_dir().join(format!("pt-idle-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    std::env::set_var("HOME", &dir);
    std::env::set_var("XDG_CONFIG_HOME", &dir);
    std::env::set_var("XDG_DATA_HOME", &dir);
    std::env::set_var("PATCHTABLE_HOME", &dir);
    std::env::set_var("PATCHTABLE_SERVER", "http://127.0.0.1:9"); // nothing listens there: requests fail immediately
    let ctx = egui::Context::default();
    let mut s = Settings::default();
    s.tour_done = true; s.welcome_seen = true; s.show_tips = false;
    let mut app = App::with_ctx(&ctx, s);
    // settle in: start-up jobs (sign-in, lessons) and messages run out; until then redrawing is allowed
    let mut t = 0.0;
    let start = std::time::Instant::now();
    let mut quiet = 0;
    while start.elapsed() < Duration::from_secs(30) && quiet < 120 {
        t += 1.0 / 60.0;
        frame(&ctx, &mut app, t, vec![]);
        std::thread::sleep(Duration::from_millis(16));
        if app.jobs.busy == 0 && app.toasts.is_empty() { quiet += 1; } else { quiet = 0; }
    }
    println!("eingeschwungen nach {:.1} s (Aufgaben {}, Meldungen {})", start.elapsed().as_secs_f32(), app.jobs.busy, app.toasts.len());
    // ten seconds of idle at a 60 Hz clock: how often does egui want to redraw immediately afterwards?
    let mut immediate = 0;
    let mut soon = 0;
    let mut causes = std::collections::BTreeMap::<String, u32>::new();
    for _ in 0..600 {
        t += 1.0 / 60.0;
        let d = frame(&ctx, &mut app, t, vec![]);
        if d.is_zero() { immediate += 1; } else if d < Duration::from_millis(500) { soon += 1; }
        if d < Duration::from_millis(500) {
            for c in ctx.repaint_causes() { *causes.entry(format!("{}:{} {}", c.file, c.line, c.reason)).or_default() += 1; }
        }
    }
    for (k, v) in &causes { println!("  Anlass {v:>4}× {k}"); }
    println!("Leerlauf: sofort {immediate}, binnen 0,5 s {soon} von 600 Bildern");
    assert!(immediate == 0, "im Leerlauf verlangt die Oberfläche {immediate}× sofortiges Neuzeichnen");
    assert!(soon <= 20, "im Leerlauf verlangt die Oberfläche {soon}× Neuzeichnen binnen 0,5 s");
}

#[test]
fn repaint_rate_while_playing() {
    assert_eq!(pt_app::app::repaint_delay(false), None);
    let d = pt_app::app::repaint_delay(true).unwrap();
    if cfg!(target_os = "android") { assert_eq!(d, Duration::from_millis(33)); } else { assert!(d.is_zero()); }
}
