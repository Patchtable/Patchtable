//! Notice about a new program version (bar above the table) and the self-update.
//! The only network connection: a look at the latest GitHub release, at startup and only when
//! enabled under Settings → Program version. State in [`UpdateState`]; results of the background jobs end up in
//! [`App::update_job`].
use crate::app::App;
use crate::i18n::{tr, trf};
use crate::jobs::{JobResult, UpdateNotice};
use crate::theme as th;
use egui::{pos2, Context};

/// State of the self-update (notice bar at the top)
#[derive(Default, Clone)]
pub enum InstallState {
    #[default]
    Idle,
    /// Downloading and verifying; progress comes from the background job
    Running(std::sync::Arc<crate::selfupdate::Progress>),
    /// Installed, the new version starts on the next launch
    Done(crate::selfupdate::Installed),
    Failed(String),
}

#[derive(Default)]
pub struct UpdateState {
    pub update: Option<UpdateNotice>,
    pub update_asked: bool,
    pub update_dismissed: bool,
    /// "Check now" was pressed: also report "up to date"
    pub update_manual: bool,
    pub install: InstallState,
}

impl App {
    /// Results of this area's background jobs; `true` if handled
    pub fn update_job(&mut self, r: JobResult) -> bool {
        match r {
            JobResult::Update(res) => {
                let manual = std::mem::take(&mut self.updates.update_manual);
                match res {
                    Ok(Some(n)) => {
                        let auto = n.self_update && self.settings.updates.auto_install && matches!(self.updates.install, InstallState::Idle);
                        self.updates.update = Some(n);
                        if auto { self.start_install(); }
                    }
                    Ok(None) => { if manual { self.info(tr("Du hast die neueste Version.")); } }
                    Err(e) => { if manual { self.warn(e); } }
                }
            }
            JobResult::Installed(res) => match res {
                Ok(done) => { self.updates.update_dismissed = false; self.updates.install = InstallState::Done(done); }
                Err(e) if e.contains("bgebrochen") || e.to_lowercase().contains("cancel") => self.updates.install = InstallState::Idle,
                Err(e) => { self.updates.update_dismissed = false; self.updates.install = InstallState::Failed(e); }
            },
            _ => return false,
        }
        true
    }

    /// Download and verify the new version and replace the program's own executable (background job, progress in the notice bar)
    pub fn start_install(&mut self) {
        if matches!(self.updates.install, InstallState::Running(_)) { return; }
        let prog = std::sync::Arc::new(crate::selfupdate::Progress::default());
        self.updates.install = InstallState::Running(prog.clone());
        let lang = self.settings.effective_language();
        self.jobs.spawn(move || JobResult::Installed(crate::updates::install_update(env!("CARGO_PKG_VERSION"), lang, &prog)));
    }

    /// Per frame: check the version once at startup (only if enabled)
    pub fn update_tick(&mut self, _ctx: &Context) {
        if !self.updates.update_asked && self.settings.updates.check_updates && !cfg!(target_os = "android") && self.now > 4.0 {
            self.updates.update_asked = true;
            let lang = self.settings.effective_language();
            self.jobs.spawn(move || JobResult::Update(crate::updates::check_update(env!("CARGO_PKG_VERSION"), lang)));
        }
    }

    /// Notice bar at the top above the table: new version
    pub fn ui_notice_bars(&mut self, ctx: &Context) {
        // do not burn into thumbnails (capture)
        if self.shot_for.is_some() { return; }
        let avail = if self.table.rect.width() > 100.0 { self.table.rect } else { ctx.content_rect() };
        let mut y = avail.top() + 10.0;
        // If the view's notice window is already there, start below it
        if self.level_hint.is_some_and(|n| n > self.settings.level) { y += 54.0; }
        let mut close_update = false;
        let mut start_install = false;
        let mut restart = false;
        if let Some(n) = self.updates.update.clone().filter(|_| !self.updates.update_dismissed) {
            let url = crate::updates::DOWNLOAD_URL;
            egui::Area::new(egui::Id::new("update_notice")).pivot(egui::Align2::CENTER_TOP).fixed_pos(pos2(avail.center().x, y)).order(egui::Order::Middle).show(ctx, |ui| {
                th::card(ui, Some(th::accent(ctx)), |ui| {
                    ui.set_max_width((ctx.content_rect().width() - 60.0).clamp(240.0, 620.0));
                    ui.horizontal_wrapped(|ui| {
                        match &self.updates.install {
                            InstallState::Running(p) => {
                                ui.label(egui::RichText::new(trf("Version {v} wird geladen … {p} %", &[("v", &n.version), ("p", &p.percent().to_string())])).strong());
                                ui.add(egui::ProgressBar::new(p.percent() as f32 / 100.0).desired_width(160.0));
                                if th::pill_button(ui, &tr("Abbrechen"), false, None).clicked() { p.cancel.store(true, std::sync::atomic::Ordering::Relaxed); }
                                ctx.request_repaint_after(std::time::Duration::from_millis(200));
                            }
                            InstallState::Done(d) => {
                                ui.label(egui::RichText::new(trf("Version {v} ist installiert. Starte Patchtable neu, um sie zu nutzen.", &[("v", &d.version)])).strong());
                                if th::pill_button(ui, &tr("Jetzt neu starten"), true, None).clicked() { restart = true; }
                                if th::pill_button(ui, &tr("Später"), false, None).clicked() { close_update = true; }
                            }
                            InstallState::Failed(e) => {
                                ui.label(egui::RichText::new(trf("Die Aktualisierung ist fehlgeschlagen: {e}", &[("e", e)])).strong());
                                if th::pill_button(ui, &tr("Herunterladen"), true, None).clicked() { ctx.open_url(egui::OpenUrl::new_tab(url)); }
                                if th::pill_button(ui, &tr("Später"), false, None).clicked() { close_update = true; }
                            }
                            InstallState::Idle => {
                                ui.label(egui::RichText::new(trf("Neue Version {v} von Patchtable", &[("v", &n.version)])).strong());
                                if n.self_update {
                                    if th::pill_button(ui, &tr("Jetzt aktualisieren"), true, None).clicked() { start_install = true; }
                                } else if th::pill_button(ui, &tr("Herunterladen"), true, None).clicked() { ctx.open_url(egui::OpenUrl::new_tab(url)); }
                                if th::pill_button(ui, &tr("Später"), false, None).clicked() { close_update = true; }
                            }
                        }
                    });
                });
            });
            y += 66.0;
        }
        let _ = y;
        if close_update { self.updates.update_dismissed = true; }
        if start_install { self.start_install(); }
        if restart { self.restart_after_exit = Some(self.now); self.queue.push(crate::actions::Action::Quit); }
    }
}
