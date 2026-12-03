//! Beta marking: one switch for all places where the app says that it is still in testing
//! (window title, "About", welcome window, help, bug report, badge in the menu bar).
//! At the end of the beta phase `BETA = false` is enough; all notices disappear, the texts stay in the catalogue.
use crate::i18n::tr;
use crate::theme as th;
use egui::{RichText, Ui};

/// Is this version a beta version? (Independent of the version number.)
pub const BETA: bool = true;

/// name in the window title
pub fn app_title() -> &'static str { if BETA { "Patchtable Beta" } else { "Patchtable" } }
/// version string with a beta suffix: "0.1.1 (Beta)"
pub fn version_label(version: &str) -> String { if BETA { format!("{version} (Beta)") } else { version.to_string() } }

/// Short notice (welcome window)
pub const NOTICE_SHORT: &str = "Beta-Version: Patchtable wird noch getestet. Es kann Fehler geben – sichere wichtige Tische zusätzlich als Datei.";
/// detailed notice ("About", help)
pub const NOTICE_LONG: &str = "Du nutzt eine Beta-Version von Patchtable. Sie ist zum Ausprobieren gedacht: Es kann Fehler, Abstürze und Änderungen geben, auch am Dateiformat und an der Bedienung. Sichere wichtige Tische zusätzlich als Datei. Fehler und Wünsche meldest du unter Hilfe → Fehler melden; das hilft uns sehr.";
/// help text for the topic "Beta version"
pub const HELP_BETA: &str = "Patchtable ist in der Beta-Phase: Der Funktionsumfang steht, aber nicht alles ist ausgiebig getestet. Rechne mit Fehlern, Abstürzen und kleinen Änderungen an der Bedienung, auch am Dateiformat. Sichere wichtige Tische zusätzlich als Datei (Datei → Speichern unter …); Wiederherstellungspunkte gibt es, ersetzen aber keine Sicherung. Fehler meldest du unter Hilfe → Fehler melden: Der Bericht enthält Version, System und Audiostatus, keine Tische. Hilfreich ist eine kurze Beschreibung, was du getan hast und ob sich der Fehler wiederholen lässt. Neue Fassungen findest du unter Webseite → Download und neue Versionen.";
/// help topic "Beta version" (heading)
pub const HELP_BETA_TITLE: &str = "Beta-Version";
/// tooltip of the badge in the menu bar
pub const BADGE_TIP: &str = "Beta-Version: Patchtable wird noch getestet. Klicke für Hinweise.";

/// notice box (yellow border) with the text; `long` chooses the detailed notice
pub fn notice_box(ui: &mut Ui, long: bool) {
    if !BETA { return; }
    let p = th::pal(ui.ctx());
    egui::Frame::new().stroke(egui::Stroke::new(1.0, p.warn)).corner_radius(6.0).inner_margin(8.0).show(ui, |ui| {
        ui.add(egui::Label::new(RichText::new(tr(if long { NOTICE_LONG } else { NOTICE_SHORT })).color(p.text)).wrap());
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test] fn titel_und_version() {
        assert!(BETA, "diese Fassung ist als Beta gekennzeichnet");
        assert_eq!(app_title(), "Patchtable Beta");
        assert_eq!(version_label("0.1.1"), "0.1.1 (Beta)");
    }

    #[test] fn alle_texte_sind_uebersetzt() {
        for t in [NOTICE_SHORT, NOTICE_LONG, HELP_BETA, HELP_BETA_TITLE, BADGE_TIP, "Beta-Version", "BETA"] {
            let en = crate::i18n::catalog_entry("en", t);
            assert!(en.as_deref().map(|s| !s.is_empty()).unwrap_or(false), "fehlt im englischen Katalog: {t}");
        }
    }

    #[test] fn hilfe_nennt_den_weg_zum_fehlerbericht() {
        // the menu entries that the text refers to really exist (wording from menus.rs)
        let menus = include_str!("menus.rs");
        for item in ["Fehler melden …", "Speichern unter …", "Download und neue Versionen"] { assert!(menus.contains(item), "Menüeintrag fehlt: {item}"); }
        assert!(HELP_BETA.contains("Fehler melden") && HELP_BETA.contains("Speichern unter"));
    }

    #[test] fn hilfethema_ist_registriert() {
        assert!(crate::dialogs::help::TOPICS.iter().any(|(t, b)| *t == HELP_BETA_TITLE && *b == HELP_BETA));
    }
}
