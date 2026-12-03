//! Small windows: "Idea with a starting value" and "Report a problem" (report to copy).
use super::window;
use crate::app::App;
use crate::i18n::tr;

/// Report for "Report a problem": version, system, audio, latest error messages. Never contains the table or any audio data.
pub fn report_text(version: &str, os: &str, audio: &str, errors: &[String]) -> String {
    let mut s = format!("Patchtable {}\nSystem: {os}\nAudio: {audio}\n", crate::beta::version_label(version));
    if errors.is_empty() { s.push_str("Letzte Fehlermeldungen: keine\n"); } else {
        s.push_str("Letzte Fehlermeldungen:\n");
        for e in errors.iter().rev().take(10) { s.push_str(&format!("- {}\n", e.chars().take(300).collect::<String>().replace('\n', " "))); }
    }
    s.push_str("(Keine Szene, keine Audiodaten, keine persönlichen Daten.)\n");
    s
}

impl App {
    pub fn win_idea_seed(&mut self, ctx: &egui::Context) {
        if !self.win.idea_seed { return; }
        let mut open = true;
        let mut go = false;
        window("Idee mit Startwert").open(&mut open).show(ctx, |ui| {
            ui.label(tr("Derselbe Startwert baut in derselben Tonart und Skala immer denselben Tisch. Leer lassen für einen neuen Zufall."));
            let r = ui.add(egui::TextEdit::singleline(&mut self.dlg.idea_text).hint_text(tr("Startwert")).desired_width(160.0));
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) { go = true; }
            if ui.button(tr("Tisch bauen")).clicked() { go = true; }
        });
        if go {
            let seed = self.dlg.idea_text.trim().parse::<u64>().ok().map(|v| v as u32);
            open = false;
            self.queue.push(match seed { Some(s) => crate::actions::Action::IdeaWith(s), None => crate::actions::Action::Idea });
        }
        if !open { self.win.idea_seed = false; }
    }

    pub fn win_report(&mut self, ctx: &egui::Context) {
        if !self.win.report { return; }
        let mut open = true;
        let audio = if self.engine.running() { format!("läuft, {} Hz", self.engine.sample_rate().unwrap_or(0)) } else { format!("aus ({})", self.engine.error.clone().unwrap_or_default()) };
        let text = report_text(env!("CARGO_PKG_VERSION"), &format!("{} {}", std::env::consts::OS, std::env::consts::ARCH), &audio, &self.error_log);
        window("Fehler melden").open(&mut open).default_size([460.0, 300.0]).show(ctx, |ui| {
            ui.label(tr("Dieser Bericht enthält keine Szene und keine Audiodaten. Gesendet wird nichts von selbst."));
            let mut t = text.clone();
            ui.add(egui::TextEdit::multiline(&mut t).desired_width(f32::INFINITY).desired_rows(10).font(egui::TextStyle::Monospace));
            ui.horizontal(|ui| {
                if ui.button(tr("In die Zwischenablage kopieren")).clicked() { ui.ctx().copy_text(text.clone()); self.toast(tr("Kopiert"), crate::state::ToastKind::Ok); }
                // issue tracking on GitHub: the report is not sent automatically, you paste it yourself
                if ui.button(tr("Fehler auf GitHub melden")).on_hover_text(tr("Öffnet die Fehlerliste auf GitHub im Browser. Den Bericht fügst du selbst in die Nachricht ein; von Patchtable wird nichts gesendet.")).clicked() {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(format!("{}/issues/new", crate::licenses::SOURCE_URL)));
                }
            });
        });
        if !open { self.win.report = false; }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn bericht_ohne_szene() {
        let r = report_text("0.1.1", "linux x86_64", "aus", &["a".into(), "b\nzweite Zeile".into()]);
        assert!(r.contains("Patchtable 0.1.1 (Beta)") && r.contains("- b zweite Zeile") && r.contains("Keine Szene"));
        assert!(r.find("- b").unwrap() < r.find("- a").unwrap(), "neueste zuerst");
        assert!(report_text("v", "o", "a", &[]).contains("keine"));
    }
}
