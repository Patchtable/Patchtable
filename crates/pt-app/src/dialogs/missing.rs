//! "Missing files": when a table is loaded, it is checked whether the files of the sample and VST3 pucks are there.
//! If something is missing, this window opens; a replacement file can be chosen per puck.
use super::window;
use crate::actions::Action;
#[cfg(target_os = "android")]
use crate::android::rfd;
use crate::app::App;
use crate::i18n::tr;
use crate::scene_ext as se;
use egui::{Color32, RichText};
use pt_core::missing::MissingKind;
use pt_core::PuckId;

impl App {
    /// Check the table (on loading and through "File → Check missing files …"). `manual`: also report that everything is there.
    pub fn check_missing(&mut self, manual: bool) {
        self.refresh_missing();
        if self.dlg.missing.is_empty() {
            if manual { self.ok(tr("Alle Dateien dieses Tisches sind vorhanden")); }
        } else if manual || self.runner.active.is_none() {
            self.win.missing = true;
            if !manual { self.warn(format!("{} {}", self.dlg.missing.len(), tr("Datei(en) des Tisches fehlen – das Fenster „Fehlende Dateien“ hilft beim Ersetzen"))); }
        }
    }
    /// Recompute list and marker on the puck without opening the window (after a replacement choice)
    pub fn refresh_missing(&mut self) {
        let list = crate::missing::check(&self.doc.scene, &self.settings.paths);
        crate::missing::set_marks(&list);
        self.dlg.missing = list;
        self.dlg.missing_rev = self.doc.rev;
        if self.dlg.missing.is_empty() { self.win.missing = false; }
    }
    /// After changes to the table (replacement sound chosen, puck deleted, undo …) drop finished entries – without file access
    fn prune_missing(&mut self) {
        let sample_gone: std::collections::BTreeSet<PuckId> = pt_core::missing::collect(&self.doc.scene, &|_| true).into_iter().map(|f| f.puck).collect();
        let scene = &self.doc.scene;
        let before = self.dlg.missing.len();
        self.dlg.missing.retain(|f| match (f.kind, scene.puck(f.puck)) {
            (_, None) => false,
            (MissingKind::Sample, Some(_)) => sample_gone.contains(&f.puck),
            (MissingKind::Vst, Some(p)) => p.vst.as_ref().map(|v| v.path == f.stored).unwrap_or(false),
        });
        if self.dlg.missing.len() != before { crate::missing::set_marks(&self.dlg.missing); }
        if self.dlg.missing.is_empty() { self.win.missing = false; }
    }

    /// Replacement plugin for a VST3 puck: the user chose the file themselves, so it counts as trusted.
    /// The same class (or same name) is kept, together with state and controls.
    pub fn repair_vst(&mut self, id: PuckId, path: &std::path::Path) {
        let info = match pt_vst::scan::scanner_exe() { Some(e) => pt_vst::scan::scan_file_subprocess(&e, path, std::time::Duration::from_secs(20)), None => pt_vst::scan_file(path) };
        let Some(old) = self.doc.scene.puck(id).and_then(|p| p.vst.clone()) else { return };
        let pick = info.classes.iter().find(|c| !old.class_id.is_empty() && c.class_id == old.class_id)
            .or_else(|| info.classes.iter().find(|c| c.name == old.name))
            .or_else(|| info.classes.iter().find(|c| c.kind == pt_vst::PluginKind::Instrument))
            .or_else(|| info.classes.first());
        let Some(c) = pick else { self.error(info.error.unwrap_or_else(|| tr("Keine Klassen im Plugin gefunden.").into_owned())); return };
        pt_vst::trust::trust_path(&info.path);
        let mut st = pt_vst::state_for(&info, c);
        if c.class_id == old.class_id { st.state_b64 = old.state_b64; st.params = old.params; }
        let name = st.name.clone();
        if let Some(q) = self.doc.scene.puck_mut(id) { q.vst = Some(st); }
        self.doc.live_structure();
        self.doc.commit(&format!("{}: {}", tr("Plugin ersetzt"), name));
        self.ok(format!("{}: {}", tr("Plugin ersetzt"), name));
        self.refresh_missing();
    }

    pub fn win_missing(&mut self, ctx: &egui::Context) {
        if self.dlg.missing_rev != self.doc.rev { self.dlg.missing_rev = self.doc.rev; self.prune_missing(); }
        if !self.win.missing { return; }
        let mut open = true;
        let mut pick: Option<(PuckId, MissingKind)> = None;
        let mut recheck = false;
        let rows = self.dlg.missing.clone();
        window("Fehlende Dateien").open(&mut open).default_width(520.0).show(ctx, |ui| {
            ui.label(tr("Diesem Tisch fehlen Dateien. Wähle für jeden Puck eine Ersatzdatei. Bis dahin spielt ein Sample-Puck einen eingebauten Klang und ein VST3-Puck bleibt stumm."));
            ui.add_space(6.0);
            if rows.is_empty() { ui.label(RichText::new(tr("Alle Dateien sind vorhanden.")).color(Color32::from_rgb(0x6c, 0xd0, 0x8c))); }
            egui::ScrollArea::vertical().max_height(300.0).auto_shrink([true, true]).show(ui, |ui| {
                for f in &rows {
                    let label = self.doc.scene.puck(f.puck).map(se::label_of).unwrap_or_default();
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("⚠").color(Color32::from_rgb(0xff, 0xc0, 0x70)));
                        ui.vertical(|ui| {
                            ui.label(RichText::new(format!("{} – {}", label, tr(if f.kind == MissingKind::Vst { "VST3-Plugin" } else { "Sample" }))).strong());
                            ui.label(RichText::new(&f.name).small().weak()).on_hover_text(&f.stored);
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let (b, tip) = match f.kind {
                                MissingKind::Sample => ("Datei wählen …", "WAV, AIFF, FLAC, MP3, OGG, AAC: ersetzt das fehlende Sample (auch bei weiteren Pucks mit demselben Sample)"),
                                MissingKind::Vst => ("Plugin wählen …", "Die .vst3-Datei dieses Plugins auf diesem Rechner wählen (Zustand und Regler bleiben erhalten)"),
                            };
                            if ui.button(tr(b)).on_hover_text(tr(tip)).clicked() { pick = Some((f.puck, f.kind)); }
                        });
                    });
                    ui.separator();
                }
            });
            if rows.iter().any(|f| f.kind == MissingKind::Vst) {
                ui.label(RichText::new(tr("Plugins werden nur aus den Plugin-Ordnern oder von dir gewählten Dateien geladen. Eigene Ordner stehen unter Einstellungen → Pfade.")).small().weak());
            }
            ui.horizontal(|ui| { if ui.button(tr("Erneut prüfen")).clicked() { recheck = true; } });
        });
        if let Some((id, kind)) = pick {
            match kind {
                MissingKind::Sample => {
                    let mut d = rfd::FileDialog::new().add_filter(tr("Audio").into_owned(), &["wav", "aif", "aiff", "flac", "mp3", "ogg", "m4a", "aac"]);
                    let dir = self.settings.paths.samples_dir();
                    if dir.is_dir() { d = d.set_directory(dir); }
                    if let Some(path) = d.pick_file() { self.queue.push(Action::LoadSample(id, path)); }
                }
                MissingKind::Vst => {
                    if let Some(path) = rfd::FileDialog::new().add_filter("VST3", &["vst3"]).pick_file() { self.repair_vst(id, &path); }
                }
            }
        }
        if recheck { self.check_missing(true); }
        if !open { self.win.missing = false; }
    }
}
