//! Menu bar: File, Edit, View, Table, Help (with submenu "Website"). The settings are at the bottom of "Edit".
use crate::actions::{Action, TableDlg};
use crate::app::App;
use crate::i18n::tr;
use crate::level::{Feature, Level};
use crate::theme as th;
use egui::Ui;

fn item(ui: &mut Ui, q: &mut Vec<Action>, label: &str, sc: &str, a: Action) {
    let mut b = egui::Button::new(tr(label));
    if let Some(t) = crate::i18n::key_hint_text(sc) { b = b.shortcut_text(t); }
    if ui.add(b).clicked() { q.push(a); ui.close(); }
}
fn item_if(ui: &mut Ui, q: &mut Vec<Action>, on: bool, label: &str, sc: &str, a: Action) {
    let mut b = egui::Button::new(tr(label));
    if let Some(t) = crate::i18n::key_hint_text(sc) { b = b.shortcut_text(t); }
    if ui.add_enabled(on, b).clicked() { q.push(a); ui.close(); }
}

impl App {
    pub fn ui_menu_bar(&mut self, ui: &mut Ui) {
        let lvl = self.settings.level;
        let sel = !self.table.selected.is_empty();
        let can_undo = self.doc.history.can_undo();
        let can_redo = self.doc.history.can_redo();
        let recent: Vec<String> = self.settings.recent.clone();
        let mut q: Vec<Action> = vec![];
        let pal = th::pal(ui.ctx());
        let bar = egui::Frame::new().fill(th::mix(pal.panel, pal.bg, 0.5)).inner_margin(egui::Margin::symmetric(12, 3));
        let custom = crate::titlebar::custom_frame(&self.settings);
        egui::Panel::top("menubar").frame(bar).show_separator_line(false).show(ui, |ui| {
            // own title bar: the empty area of the bar moves the window (menus and buttons lie on top of it)
            if custom { let r = ui.max_rect(); crate::titlebar::drag_region(ui, r); }
            egui::MenuBar::new().ui(ui, |ui| {
                th::brand(ui);
                ui.menu_button(tr("Datei"), |ui| {
                    item(ui, &mut q, "Neu", "Strg+N", Action::New);
                    item(ui, &mut q, "Öffnen …", "Strg+O", Action::Open);
                    ui.menu_button(tr("Zuletzt geöffnet"), |ui| {
                        if recent.is_empty() { ui.label(tr("(leer)")); }
                        for (i, r) in recent.iter().enumerate() {
                            let name = std::path::Path::new(r).file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| r.clone());
                            if ui.button(name).on_hover_text(r).clicked() { q.push(Action::OpenRecent(i)); ui.close(); }
                        }
                    });
                    ui.separator();
                    item(ui, &mut q, "Speichern", "Strg+S", Action::Save);
                    item(ui, &mut q, "Speichern unter …", "Strg+Umschalt+S", Action::SaveAs);
                    ui.separator();
                    item(ui, &mut q, "Vorlage laden …", "", Action::Gallery);
                    item(ui, &mut q, "Idee: Zufallstisch", "", Action::Idea);
                    item_if(ui, &mut q, lvl >= Level::Advanced, "Idee mit Startwert …", "", Action::IdeaSeed);
                    ui.separator();
                    ui.menu_button(tr("Exportieren"), |ui| {
                        item(ui, &mut q, "WAV …", "", Action::ExportWav);
                        item_if(ui, &mut q, Feature::Stems.allowed(lvl), "Stems (einzelne Spuren) …", "", Action::ExportStems);
                        item(ui, &mut q, "Loop (nahtlos) …", "", Action::ExportLoop);
                        item_if(ui, &mut q, Feature::Smf.allowed(lvl), "MIDI-Datei …", "", Action::ExportMidi);
                    });
                    if Feature::RecoverList.allowed(lvl) { item(ui, &mut q, "Wiederherstellungspunkte …", "", Action::Recover); }
                    item(ui, &mut q, "Fehlende Dateien prüfen …", "", Action::CheckMissing);
                    ui.separator();
                    item(ui, &mut q, "Beenden", "Strg+Q", Action::Quit);
                });
                ui.menu_button(tr("Bearbeiten"), |ui| {
                    item_if(ui, &mut q, can_undo, "Rückgängig", "Strg+Z", Action::Undo);
                    item_if(ui, &mut q, can_redo, "Wiederholen", "Strg+Y", Action::Redo);
                    ui.separator();
                    item_if(ui, &mut q, sel, "Ausschneiden", "Strg+X", Action::Cut);
                    item_if(ui, &mut q, sel, "Kopieren", "Strg+C", Action::Copy);
                    item_if(ui, &mut q, self.clipboard.is_some(), "Einfügen", "Strg+V", Action::Paste);
                    item_if(ui, &mut q, sel, "Duplizieren", "Strg+D", Action::Duplicate);
                    item(ui, &mut q, "Alles auswählen", "Strg+A", Action::SelectAll);
                    item_if(ui, &mut q, sel, "Löschen", "Entf", Action::Delete);
                    ui.separator();
                    if Feature::History.allowed(lvl) { item(ui, &mut q, "Verlauf", "Strg+Alt+Z", Action::HistoryList); }
                    if Feature::Commands.allowed(lvl) { item(ui, &mut q, "Befehlspalette …", "Strg+K", Action::Commands); }
                    ui.separator();
                    item(ui, &mut q, "Einstellungen …", "Strg+,", Action::Settings);
                });
                ui.menu_button(tr("Ansicht"), |ui| {
                    item(ui, &mut q, "Vollbild", "F11", Action::Fullscreen);
                    item(ui, &mut q, "Alles zeigen", "0", Action::FitAll);
                    item(ui, &mut q, "Vergrößern", "+", Action::ZoomIn);
                    item(ui, &mut q, "Verkleinern", "-", Action::ZoomOut);
                    ui.menu_button(tr("Fenstergröße"), |ui| {
                        for (w, h) in [(1280.0, 800.0), (1500.0, 900.0), (1920.0, 1080.0)] {
                            if ui.button(format!("{} × {}", w as i32, h as i32)).clicked() { ui.ctx().send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(w, h))); ui.close(); }
                        }
                    });
                    ui.menu_button(tr("Oberflächen-Zoom"), |ui| {
                        for s in [0.8f32, 0.9, 1.0, 1.15, 1.3, 1.5, 2.0] {
                            if ui.selectable_label((self.settings.ui_scale - s).abs() < 0.01, format!("{} %", (s * 100.0) as i32)).clicked() { self.settings.ui_scale = s; self.settings_dirty = true; self.apply_pending_appearance = true; ui.close(); }
                        }
                    });
                    ui.separator();
                    ui.menu_button(tr("Ansicht-Stufe"), |ui| {
                        for l in Level::ALL { if ui.selectable_label(self.settings.level == l, l.name()).on_hover_text(l.desc()).clicked() { q.push(Action::SetLevel(l)); ui.close(); } }
                    });
                    if lvl >= Level::Advanced { let on = self.settings.mixer_open; if ui.selectable_label(on, tr("Mixer")).clicked() { q.push(Action::ToggleMixer); ui.close(); } }
                    if Feature::Bank.allowed(lvl) { let on = self.settings.bank_open; if ui.selectable_label(on, tr("Bank")).clicked() { q.push(Action::ToggleBank); ui.close(); } }
                    item(ui, &mut q, "Bühne", "P", Action::Stage);
                    let mut h = self.settings.help_texts;
                    if ui.checkbox(&mut h, tr("Hilfetexte")).changed() { q.push(Action::ToggleTips); }
                    let mut o = self.settings.show_overlay;
                    if ui.checkbox(&mut o, tr("Hinweise auf dem Tisch")).changed() { q.push(Action::ToggleOverlay); }
                });
                ui.menu_button(tr("Tisch"), |ui| {
                    item(ui, &mut q, "Tonart und Skala …", "", Action::OpenTableMenu(TableDlg::Key));
                    if Feature::Prog.allowed(lvl) { item(ui, &mut q, "Akkordfolge …", "", Action::OpenTableMenu(TableDlg::Prog)); }
                    if Feature::Groove.allowed(lvl) { item(ui, &mut q, "Groove …", "", Action::OpenTableMenu(TableDlg::Groove)); }
                    ui.separator();
                    if lvl >= Level::Advanced {
                        item(ui, &mut q, "Szenen", "", Action::OpenTableMenu(TableDlg::Scenes));
                        item(ui, &mut q, "Bewegungen", "", Action::OpenTableMenu(TableDlg::Motion));
                    }
                    if Feature::SceneNotes.allowed(lvl) { item(ui, &mut q, "Notizen zum Tisch …", "", Action::OpenTableMenu(TableDlg::Notes)); }
                    ui.separator();
                    item_if(ui, &mut q, Feature::Cables.allowed(lvl), "Kabel-Modus", "K", Action::ToggleCables);
                    item_if(ui, &mut q, Feature::Cables.allowed(lvl) && self.doc.scene.manual_cables, "Eigene Kabel entfernen", "", Action::UnplugAll);
                    item_if(ui, &mut q, sel, "Auswahl in die Bank", "", Action::SelectionToBank);
                    item_if(ui, &mut q, lvl >= Level::Advanced, "Noten aufnehmen (MIDI/Klavier)", "", Action::NoteRecord);
                });
                ui.menu_button(tr("Hilfe"), |ui| {
                    item(ui, &mut q, "Hilfe und Hilfetexte", "F1", Action::Help);
                    if crate::i18n::key_hints() { item(ui, &mut q, "Tastenkürzel", "?", Action::Shortcuts); }
                    item(ui, &mut q, "Lektionen", "", Action::Lessons);
                    item(ui, &mut q, "Abzeichen …", "", Action::Achievements);
                    item(ui, &mut q, "Rundgang", "", Action::Tour);
                    item(ui, &mut q, "Willkommen", "", Action::Welcome);
                    item(ui, &mut q, "Audio-Latenz prüfen …", "", Action::LatencyCheck);
                    item(ui, &mut q, "Fehler melden …", "", Action::BugReport);
                    ui.menu_button(tr("Webseite"), |ui| {
                        // The app works without a network; the website is only a reference (download, changes, course)
                        let base = crate::settings::SITE_URL;
                        let en = crate::i18n::language() == "en";
                        for (de, en_p, label) in [
                            ("/herunterladen", "/en/download", "Download und neue Versionen"),
                            ("/changelog", "/en/changelog", "Änderungen"),
                            ("/lernen", "/en/learn", "Lernen (Lehrgang)"),
                            ("/kontakt", "/en/contact", "Kontakt"),
                        ] {
                            if ui.button(tr(label)).clicked() { ui.ctx().open_url(egui::OpenUrl::new_tab(format!("{}{}", base, if en { en_p } else { de }))); ui.close(); }
                        }
                    });
                    ui.separator();
                    item(ui, &mut q, "Über Patchtable", "", Action::About);
                    item(ui, &mut q, "Lizenzen …", "", Action::Licenses);
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if custom { crate::titlebar::window_buttons(ui, &mut q); }
                    if self.jobs.busy > 0 {
                        // background job running: calm dot indicator at 4 frames/s instead of the spinner (which draws at full frame rate)
                        let n = ((ui.input(|i| i.time) * 4.0) as usize) % 4;
                        ui.label(egui::RichText::new(["·  ", "·· ", "···", "·· "][n]).monospace());
                        ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
                    }
                    // beta badge (clicking it shows the notes under "About Patchtable")
                    if crate::beta::BETA && ui.available_width() > 170.0 && th::chip(ui, "BETA", th::pal(ui.ctx()).warn, false).on_hover_text(tr(crate::beta::BADGE_TIP)).clicked() { q.push(Action::About); }
                    // Android: "?" opens the help (there are no keyboard shortcuts there)
                    let (tip, act) = if crate::i18n::key_hints() { ("Tastenkürzel", Action::Shortcuts) } else { ("Hilfe", Action::Help) };
                    if th::pill_button(ui, "?", false, None).on_hover_text(tr(tip)).clicked() { q.push(act); }
                    // document name only if room remains next to the menus (otherwise it covers "Help"); with little room without the name
                    if ui.available_width() > 190.0 { th::doc_chip(ui, self.doc.title().trim_end_matches(" •"), self.doc.dirty); }
                });
            });
        });
        self.queue.extend(q);
    }
}
