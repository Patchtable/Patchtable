//! Einstellungen → „Netzwerk“: Programmversion (GitHub).
//!
//! The software needs no network. The only thing set here: whether a new program version is looked for at start
//! and whether it is downloaded and installed automatically.
use super::dim_label;
use crate::app::App;
use crate::i18n::tr;
use egui::Ui;

/// tab "Network" in the settings (counted from 0)
pub const TAB_NETWORK: usize = 4;

impl App {
    /// content of the tab "Network"; `changed` is set when a setting was changed
    pub fn ui_network_tab(&mut self, ui: &mut Ui, changed: &mut bool) {
        // ---- Programmversion
        ui.heading(tr("Programmversion"));
        // Android: updates come through the Play Store; the app never checks there by itself
        #[cfg(target_os = "android")]
        dim_label(ui, &tr("Updates kommen über den Play Store."));
        #[cfg(not(target_os = "android"))]
        ui.horizontal_wrapped(|ui| {
            if ui.checkbox(&mut self.settings.updates.check_updates, tr("Beim Start nach einer neuen Programmversion sehen")).on_hover_text(tr("Fragt nur die Versionsliste des neuesten GitHub-Release ab und zeigt einen Hinweis. Ohne die Option darunter wird nichts von selbst geladen.")).changed() {
                *changed = true;
                if self.settings.updates.check_updates { self.updates.update_asked = false; }
            }
            let can_self = crate::selfupdate::available();
            if ui.add_enabled(can_self, egui::Checkbox::new(&mut self.settings.updates.auto_install, tr("Neue Version selbst laden und einsetzen"))).on_hover_text(tr("Lädt die neue Programmdatei aus dem neuesten GitHub-Release, prüft Signatur und Prüfsumme und ersetzt dann diese Datei. Neu gestartet wird nur, wenn du es wählst. Die alte Fassung bleibt 30 Sekunden als .old daneben liegen. Nicht möglich unter macOS, Android, als AppImage oder in einem Ordner ohne Schreibrecht.")).changed() { *changed = true; }
            if ui.button(tr("Jetzt prüfen")).clicked() {
                self.updates.update_asked = false; self.updates.update_manual = true; self.updates.update_dismissed = false; self.updates.update = None;
                self.settings.updates.check_updates = true; *changed = true;
                self.info(tr("Version wird geprüft …"));
            }
        });
        dim_label(ui, &tr("Sonst verbindet sich Patchtable mit niemandem, und es gibt keine Telemetrie."));
    }
}
