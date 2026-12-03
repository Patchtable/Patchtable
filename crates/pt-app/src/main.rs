//! Patchtable – native Anwendung.
//!
//! On Windows no console window appears in the release build (`windows_subsystem`); the debug build keeps the console for output.
//!
//! Call: `patchtable [file.ptbl]`. The file is opened after start; if a Patchtable is already running (setting
//! "Single window only"), the argument goes there and this start ends immediately.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use pt_app::launch::{self, Acquire, LaunchAction};
use pt_app::settings::{Settings, StartMode};

fn main() -> eframe::Result<()> {
    // `patchtable --version | --license | --licenses`: print the information and exit (for package builders; in the program: Help → Licences …)
    if let Some(text) = pt_app::licenses::cli(&std::env::args().skip(1).collect::<Vec<_>>()) { print!("{text}"); return Ok(()); }
    // scanner mode (`patchtable --vst-scan <plugin>`): the VST scan runs as a subprocess of this program file
    pt_vst::scan::run_scanner_if_requested();
    // clean up leftovers of a self-update (download folder, backup of the old version after 30 s); does not block the start
    pt_app::selfupdate::cleanup_in_background();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let settings = Settings::load();
    let instance = match launch::acquire(&args, settings.single_instance) {
        Acquire::Forwarded => return Ok(()),
        Acquire::Primary(i) => i,
    };
    let first = LaunchAction::from_args(args);
    let g = settings.window.sane();
    let mut vb = egui::ViewportBuilder::default().with_title(pt_app::beta::app_title()).with_inner_size([g.w, g.h]).with_min_inner_size([760.0, 480.0]).with_drag_and_drop(true).with_decorations(!pt_app::titlebar::custom_frame(&settings)).with_icon(std::sync::Arc::new(pt_app::icon::icon_data()));
    // Flatpak: window id = application id, otherwise the interface cannot find the .desktop file (and the icon) under Wayland
    if let Some(id) = std::env::var("FLATPAK_ID").ok().filter(|s| !s.is_empty()) { vb = vb.with_app_id(id); }
    if let (Some(x), Some(y)) = (g.x, g.y) { vb = vb.with_position([x, y]); }
    if g.maximized || settings.start_mode == StartMode::Maximized { vb = vb.with_maximized(true); }
    if settings.start_mode == StartMode::Fullscreen { vb = vb.with_fullscreen(true); }
    let opts = eframe::NativeOptions { viewport: vb, ..Default::default() };
    eframe::run_native("Patchtable", opts, Box::new(move |cc| {
        let mut app = pt_app::app::App::new(cc, settings);
        if let Some(i) = instance {
            let ctx = cc.egui_ctx.clone();
            // Wakes the interface as soon as a second start submits something (the receiver checks every frame).
            let ib = i.inbox.clone();
            std::thread::spawn(move || loop { std::thread::sleep(std::time::Duration::from_millis(300)); if !ib.lock().is_empty() { ctx.request_repaint(); } });
            app.instance = Some(i);
        }
        if let Some(a) = first { let ctx = cc.egui_ctx.clone(); app.run_launch(a, &ctx); }
        Ok(Box::new(app))
    }))
}
