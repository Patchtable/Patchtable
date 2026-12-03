//! Help (topics), keyboard shortcuts, About, tour.
use super::window;
use crate::actions::{self, Action};
use crate::app::App;
use crate::i18n::tr;
use egui::{Color32, RichText};

/// Help topics: (heading, text) – German, translated through the catalog
pub const TOPICS: &[(&str, &str)] = &[
    ("Der Tisch", "Auf dem Tisch liegen Pucks. Quellen (Kick, Bass, Pad …) erzeugen Klang, Effekte formen ihn, Modulatoren bewegen Regler. Pucks verbinden sich selbst: Eine Quelle läuft in den nächsten Effekt in ihrer Nähe, sonst in den Master. Ziehe einen Puck aus der Leiste unten auf den Tisch oder klicke ihn an."),
    ("Regler am Puck", "Am Rand eines Pucks drehst du den Hauptregler, am Außenring den zweiten Regler. Das Mausrad über einem Puck dreht den Hauptregler (Umschalt = fein). Der dritte Regler und der Pegel liegen im Inspector. Umschalt+Mausrad stellt feiner."),
    ("Muster (Step-Ring)", "Rhythmus-Pucks tragen einen Ring aus Punkten. Klicke einen Punkt, um einen Schritt zu setzen, oder ziehe über mehrere. Im Inspector gibt es Würfeln, Verschieben, Länge, Swing sowie je Schritt Chance, Ratchets, Halten, Slide, Akzent und Mikro-Timing."),
    ("Kabel", "Im Kabel-Modus (K) legst du Verbindungen selbst: ziehe von der Buchse unter einem Puck zum Ziel. Umschalt beim Loslassen fügt ein weiteres Kabel hinzu. Mit „Eigene Kabel entfernen“ gilt wieder die automatische Verbindung."),
    ("Szenen und Song", "Acht Szenen speichern Reglerstände, Stumm und Muster. Tasten 1–8 rufen sie ab, Umschalt+1–8 speichern. Mit Überblenden gleiten die Regler über einige Takte. Der Song reiht Szenen mit Längen hintereinander."),
    ("Bewegungen", "Bewegung aufnehmen (A): Regler drehen, während die Aufnahme läuft; sie wird als Schleife mit 1–8 Takten weitergespielt. Im Reiter „Bewegung“ bearbeitest du die Kurve: Klick fügt Punkte ein, Ziehen verschiebt, Rechtsklick löscht."),
    ("Sampler und VST", "Ziehe eine Audiodatei auf einen Sample-, Slicer- oder Granular-Puck. VST3-Pucks laden Plugins aus den Suchordnern (Einstellungen → Pfade); die Parameter stellst du im Inspector ein. Tische mit Sampler- oder VST-Pucks lassen sich nicht in das alte JSON-Format der HTML-Version exportieren; als .ptbl-Datei bleiben sie vollständig erhalten."),
    ("MIDI", "Aktiviere Eingänge in den Einstellungen. Im Reiter MIDI weist du Controller-Knöpfe Reglern zu, Tasten Aktionen und stellst Folge-Regler ein. Das Computer-Klavier (A W S E D F …) spielt den gewählten Puck."),
    ("Speichern und Absturz", "Tische sind .ptbl-Dateien (alte .ptable-Dateien lassen sich weiter öffnen). Patchtable legt laufend Wiederherstellungspunkte an; nach einem Absturz bietet es den letzten Stand beim Start an. Alte JSON-Szenen der Web-Version importierst du über Datei → Alte JSON-Szene importieren."),
    ("Offline und Netzwerk", "Patchtable arbeitet komplett offline und sendet keine Telemetrie. Tische, Bank, Lektionsfortschritt und Abzeichen liegen als Dateien auf diesem Computer. Das Einzige, was ins Netz gehen kann: ein Blick auf das neueste GitHub-Release beim Start (Einstellungen → Netzwerk, abschaltbar)."),
    (crate::beta::HELP_BETA_TITLE, crate::beta::HELP_BETA),
];

/// Help texts without key and mouse details (Android tablets): same headings, key hints removed
pub const TOPICS_TOUCH: &[(&str, &str)] = &[
    ("Regler am Puck", "Am Rand eines Pucks drehst du den Hauptregler, am Außenring den zweiten Regler. Der dritte Regler und der Pegel liegen im Inspector."),
    ("Kabel", "Im Kabel-Modus legst du Verbindungen selbst: ziehe von der Buchse unter einem Puck zum Ziel. Mit „Eigene Kabel entfernen“ gilt wieder die automatische Verbindung."),
    ("Szenen und Song", "Acht Szenen speichern Reglerstände, Stumm und Muster. Im Reiter „Szenen“ rufst du sie ab und speicherst sie. Mit Überblenden gleiten die Regler über einige Takte. Der Song reiht Szenen mit Längen hintereinander."),
    ("Bewegungen", "Bewegung aufnehmen: Regler drehen, während die Aufnahme läuft; sie wird als Schleife mit 1–8 Takten weitergespielt. Im Reiter „Bewegung“ bearbeitest du die Kurve: Tippen fügt Punkte ein, Ziehen verschiebt."),
    ("MIDI", "Aktiviere Eingänge in den Einstellungen. Im Reiter MIDI weist du Controller-Knöpfe Reglern zu, Tasten Aktionen und stellst Folge-Regler ein."),
];
/// Text of a help topic: on Android without key hints
pub fn topic_body(i: usize) -> &'static str {
    let (t, body) = TOPICS[i.min(TOPICS.len() - 1)];
    if crate::i18n::key_hints() { body } else { TOPICS_TOUCH.iter().find(|(h, _)| *h == t).map(|(_, b)| *b).unwrap_or(body) }
}
/// Steps of the tour; on Android without keys and mouse
pub fn tour_steps(hints: bool) -> [(&'static str, &'static str); 7] {
    let k = |d: &'static str, t: &'static str| crate::i18n::pick_k(hints, d, t);
    [
        ("Willkommen", k("Dieser Rundgang zeigt in sieben Schritten, wie du loslegst. Du kannst ihn jederzeit mit Esc beenden.", "Dieser Rundgang zeigt in sieben Schritten, wie du loslegst. Du kannst ihn jederzeit mit „Überspringen“ beenden.")),
        ("Pucks anlegen", "Unten liegt die Puck-Leiste. Ziehe einen Puck auf den Tisch oder klicke ihn an. Beginne mit Kick und Hi-Hat."),
        ("Regler drehen", k("Ziehe am Rand eines Pucks, um den Hauptregler zu drehen, am Außenring für den zweiten. Das Mausrad geht auch.", "Ziehe am Rand eines Pucks, um den Hauptregler zu drehen, am Außenring für den zweiten.")),
        ("Muster setzen", "Wähle einen Rhythmus-Puck: Auf dem Ring erscheinen Punkte. Klicke sie an, um Schritte zu setzen."),
        ("Start", k("Mit der Leertaste oder ▶ oben links startest du die Wiedergabe. Tempo, Tonart und Skala stehen daneben.", "Mit ▶ oben links startest du die Wiedergabe. Tempo, Tonart und Skala stehen daneben.")),
        ("Inspector", "Rechts zeigt der Inspector alle Einstellungen des gewählten Pucks, darunter Namen, Farbe und Verbindungen."),
        ("Weiter lernen", k("Unter „Lektionen“ führen kurze Aufgaben durch alles Weitere. Mit Strg+K findest du jeden Befehl. Alles bleibt auf diesem Computer, ein Netz ist nicht nötig.", "Unter „Lektionen“ führen kurze Aufgaben durch alles Weitere. Alles bleibt auf diesem Gerät, ein Netz ist nicht nötig.")),
    ]
}

impl App {
    pub fn win_help(&mut self, ctx: &egui::Context) {
        if !self.win.help { return; }
        let mut open = true;
        window("Hilfe").open(&mut open).default_size([620.0, 420.0]).show(ctx, |ui| {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(150.0);
                    for (i, (t, _)) in TOPICS.iter().enumerate() { if ui.selectable_label(self.dlg.help_topic == i, tr(t)).clicked() { self.dlg.help_topic = i; } }
                    ui.separator();
                    if ui.button(tr("Rundgang")).clicked() { self.queue.push(Action::Tour); }
                    if crate::i18n::key_hints() && ui.button(tr("Tastenkürzel")).clicked() { self.queue.push(Action::Shortcuts); }
                    if ui.button(tr("Lektionen")).clicked() { self.queue.push(Action::Lessons); }
                });
                ui.separator();
                ui.vertical(|ui| {
                    let t = TOPICS[self.dlg.help_topic.min(TOPICS.len() - 1)].0;
                    ui.heading(tr(t));
                    ui.label(tr(topic_body(self.dlg.help_topic)));
                    ui.separator();
                    let mut h = self.settings.help_texts;
                    if ui.checkbox(&mut h, tr("Hilfetexte beim Überfahren zeigen")).changed() { self.settings.help_texts = h; self.settings_dirty = true; }
                });
            });
        });
        if !open { self.win.help = false; }
    }

    pub fn win_shortcuts(&mut self, ctx: &egui::Context) {
        if !self.win.shortcuts { return; }
        if !crate::i18n::key_hints() { self.win.shortcuts = false; return; }
        let mut open = true;
        window("Tastenkürzel").open(&mut open).default_size([560.0, 480.0]).show(ctx, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                for (title, rows) in actions::shortcut_table() {
                    ui.label(RichText::new(title).strong());
                    egui::Grid::new(("sc", ui.next_auto_id())).num_columns(2).spacing([20.0, 3.0]).show(ui, |ui| {
                        for (k, d) in rows { ui.label(RichText::new(crate::i18n::key_text(k)).monospace().color(Color32::from_rgb(0x9c, 0xc0, 0xff))); ui.label(d); ui.end_row(); }
                    });
                    ui.add_space(8.0);
                }
            });
        });
        if !open { self.win.shortcuts = false; }
    }

    pub fn win_about(&mut self, ctx: &egui::Context) {
        if !self.win.about { return; }
        let mut open = true;
        window("Über Patchtable").open(&mut open).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
            ui.heading("Patchtable");
            ui.label(format!("{} {}", tr("Version"), crate::beta::version_label(env!("CARGO_PKG_VERSION"))));
            crate::beta::notice_box(ui, true);
            ui.label(tr("Ein Klangtisch zum Spielen und Lernen – komplett offline, ohne Telemetrie."));
            ui.label(format!("{}: {}", tr("Audio"), if self.engine.running() { tr("läuft") } else { tr("aus") }));
            ui.label(format!("{}: {}", tr("Daten"), crate::settings::Settings::data_dir().display()));
            ui.label(format!("{}: {}", tr("Lizenz"), crate::licenses::SPDX));
            ui.horizontal(|ui| {
                if ui.button(tr("Lizenzen …")).clicked() { self.queue.push(Action::Licenses); }
                if ui.button(tr("Quellcode öffnen")).clicked() { ui.ctx().open_url(egui::OpenUrl::new_tab(crate::licenses::SOURCE_URL)); }
            });
        });
        if !open { self.win.about = false; }
    }

    /// Licences: Patchtable (GPL-3.0-or-later) and the third-party components; the texts are embedded (`crate::licenses`)
    pub fn win_licenses(&mut self, ctx: &egui::Context) {
        if !self.win.licenses { return; }
        let mut open = true;
        window("Lizenzen").open(&mut open).default_size([700.0, 500.0]).show(ctx, |ui| {
            ui.label(tr("Patchtable ist freie Software: Du darfst es nach den Bedingungen der GNU General Public License (Version 3 oder später) nutzen, weitergeben und ändern. Es gibt keine Gewährleistung."));
            ui.horizontal_wrapped(|ui| {
                if ui.selectable_label(self.dlg.license_tab == 0, tr("Patchtable (GPL-3.0)")).clicked() { self.dlg.license_tab = 0; }
                if ui.selectable_label(self.dlg.license_tab == 1, tr("Fremdkomponenten")).clicked() { self.dlg.license_tab = 1; }
                ui.separator();
                if ui.button(tr("Quellcode öffnen")).clicked() { ui.ctx().open_url(egui::OpenUrl::new_tab(crate::licenses::SOURCE_URL)); }
                if ui.button(tr("Text kopieren")).clicked() {
                    ui.ctx().copy_text(if self.dlg.license_tab == 1 { crate::licenses::THIRD_PARTY } else { crate::licenses::LICENSE }.to_string());
                    self.toast(tr("Kopiert"), crate::state::ToastKind::Ok);
                }
            });
            ui.separator();
            let third = self.dlg.license_tab == 1;
            let lines = crate::licenses::lines(third);
            let row_h = ui.text_style_height(&egui::TextStyle::Monospace);
            ui.spacing_mut().item_spacing.y = 0.0;
            egui::ScrollArea::vertical().id_salt(("licenses", third)).auto_shrink([false, false]).show_rows(ui, row_h, lines.len(), |ui, range| {
                for l in &lines[range] { ui.label(RichText::new(l.as_str()).monospace()); }
            });
        });
        if !open { self.win.licenses = false; }
    }

    pub fn win_tour(&mut self, ctx: &egui::Context) {
        if !self.win.tour { return; }
        let steps = tour_steps(crate::i18n::key_hints());
        let i = self.tour_step.min(steps.len() - 1);
        let mut next = None;
        egui::Window::new(RichText::new(format!("{} {}/{}", tr("Rundgang"), i + 1, steps.len())).strong()).collapsible(false).anchor(egui::Align2::CENTER_BOTTOM, [0.0, -90.0]).default_width(420.0).show(ctx, |ui| {
            ui.label(RichText::new(tr(steps[i].0)).heading());
            ui.label(tr(steps[i].1));
            ui.horizontal(|ui| {
                if i > 0 && ui.button(tr("Zurück")).clicked() { next = Some(i as i32 - 1); }
                if i + 1 < steps.len() { if ui.button(tr("Weiter")).clicked() { next = Some(i as i32 + 1); } } else if ui.button(tr("Fertig")).clicked() { next = Some(-1); }
                if ui.button(tr("Überspringen")).clicked() { next = Some(-1); }
            });
        });
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) { next = Some(-1); }
        match next { Some(n) if n >= 0 => self.tour_step = n as usize, Some(_) => { self.win.tour = false; self.settings.tour_done = true; self.settings_dirty = true; } None => {} }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Android versions: same headings, no key/mouse details, all also available in English in the catalog
    #[test] fn touch_texts_have_no_key_hints() {
        let bad = ["Strg", "Leertaste", "Esc", "Maus", "Rechtsklick", "Umschalt", "Tasten 1", "(K)", "(A)", "Entf"];
        for (t, body) in TOPICS_TOUCH {
            assert!(TOPICS.iter().any(|(h, _)| h == t), "Thema {t} fehlt im Desktop-Satz");
            for b in bad { assert!(!body.contains(b), "{t}: enthält {b}"); }
            assert!(crate::i18n::catalog_entry("en", body).is_some(), "keine englische Fassung: {body}");
        }
        for (t, body) in tour_steps(false) {
            for b in bad { assert!(!body.contains(b), "Rundgang {t}: enthält {b}"); }
            assert!(crate::i18n::catalog_entry("en", body).is_some() || tour_steps(true).iter().any(|(_, d)| *d == body), "keine englische Fassung: {body}");
        }
        // desktop version unchanged, with keys
        assert!(tour_steps(true)[4].1.contains("Leertaste"));
    }
    #[test] fn topics_nonempty() { assert!(TOPICS.len() >= 8); assert!(TOPICS.iter().all(|(a, b)| !a.is_empty() && b.len() > 40)); }
}
