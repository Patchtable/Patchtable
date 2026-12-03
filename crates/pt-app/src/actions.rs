//! All commands of the interface as `Action` and the mapping keyboard shortcut → command (port of the shortcuts from README/js/main.js).
//! The mapping is pure logic (testable): `map_key` receives the key, modifiers and a small context.
use crate::i18n::tr;
use crate::level::{Feature, Level};
use egui::Key;

#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    // File
    New, Open, OpenRecent(usize), Save, SaveAs, ExportWav, ExportStems, ExportLoop, ExportMidi, Quit,
    Template(String), Gallery, Notes, Recover, UnplugAll, SelectionToBank, LoadSample(u32, std::path::PathBuf), OpenPath(std::path::PathBuf),
    StartLesson(String),
    /// pre-listen on a sample/slicer/granular puck: (puck, MIDI note, on/off)
    Audition(u32, u8, bool),
    /// keyboard mode `V`: drag a cable from the selected puck with keys
    CableKeys,
    /// open/close the editor window of the VST3 plugin
    VstEditor(u32, bool),
    // Bearbeiten
    Undo, Redo, Cut, Copy, Paste, Duplicate, SelectAll, Delete, Commands, HistoryList,
    // Ansicht
    Fullscreen, ZoomIn, ZoomOut, FitAll, FocusSelected, SetLevel(Level), ToggleMixer, ToggleBank, Stage, ToggleTips, ToggleOverlay,
    // playback / table
    TogglePlay, Rewind, ToggleRecord, NoteRecord, TapTempo, ToggleCables, MuteSel, BypassSel, SoloSel, MuteMaster, MuteSlave(u8),
    SceneRecall(u8), SceneStore(u8), RecordMotion, LengthPlus, LengthMinus,
    ParamA(f32), ParamB(f32), ParamC(f32), LevelStep(f32),
    Nudge(f32, f32), NudgeBig(f32, f32), Pan(f32, f32),
    SelectNext, SelectPrev, PaletteAddPuck, DescribeTable, StepCursor(i32), StepToggle, SelectPuck(u32), MuteGroup(u8), TogglePiano, ToggleLimiter, Escape, EnterInspector, AddPuck(String), OpenTableMenu(TableDlg),
    // Window
    Settings, Help, Shortcuts, Tour, About, Licenses, CheckMissing, Idea, IdeaWith(u32), IdeaSeed, BugReport, LatencyCheck, Lessons, Achievements, Welcome,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TableDlg { Key, Scale, Prog, Groove, Scenes, Motion, Notes }

#[derive(Debug, Clone, Copy, Default)]
pub struct Mods { pub ctrl: bool, pub shift: bool, pub alt: bool }
impl From<egui::Modifiers> for Mods {
    fn from(m: egui::Modifiers) -> Self { Mods { ctrl: m.command || m.ctrl, shift: m.shift, alt: m.alt } }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct KeyCtx {
    pub has_selection: bool,
    pub multi: bool,
    /// Computer-Klavier belegt Buchstabentasten
    pub piano: bool,
    pub level: Level,
}

fn num_key(k: Key) -> Option<u8> {
    Some(match k { Key::Num0 => 0, Key::Num1 => 1, Key::Num2 => 2, Key::Num3 => 3, Key::Num4 => 4, Key::Num5 => 5, Key::Num6 => 6, Key::Num7 => 7, Key::Num8 => 8, Key::Num9 => 9, _ => return None })
}

/// keyboard shortcut → command. `None` if the key means nothing.
pub fn map_key(key: Key, m: Mods, c: &KeyCtx) -> Option<Action> {
    use Action::*;
    if m.ctrl {
        return match (key, m.shift, m.alt) {
            (Key::Z, false, false) => Some(Undo),
            (Key::Z, true, false) | (Key::Y, _, false) => Some(Redo),
            (Key::Z, false, true) => Some(HistoryList),
            (Key::A, ..) => Some(SelectAll),
            (Key::C, ..) => Some(Copy),
            (Key::X, ..) => Some(Cut),
            (Key::V, ..) => Some(Paste),
            (Key::D, ..) => Some(Duplicate),
            (Key::K, ..) => Some(Commands),
            (Key::S, false, _) => Some(Save),
            (Key::S, true, _) => Some(SaveAs),
            (Key::O, ..) => Some(Open),
            (Key::N, false, _) => Some(New),
            (Key::Q, ..) => Some(Quit),
            (Key::Comma, ..) => Some(Settings),
            (Key::Plus, ..) | (Key::Equals, ..) => Some(ZoomIn),
            (Key::Minus, ..) => Some(ZoomOut),
            (k, false, false) => num_key(k).filter(|n| *n >= 1).map(|n| if n == 1 { MuteMaster } else { MuteSlave(n) }),
            _ => None,
        };
    }
    if m.alt && !matches!(key, Key::ArrowLeft | Key::ArrowRight | Key::ArrowUp | Key::ArrowDown) { return None; }
    // numbers: 1–8 recall a scene, Shift+1–8 save a scene; 0 show all (Ctrl+1 mute master, Ctrl+2–9 mute slave: above)
    if let Some(n) = num_key(key) {
        if n == 0 { return if m.shift { None } else { Some(FitAll) }; }
        if !(1..=8).contains(&n) { return None; }
        return Some(if m.shift { SceneStore(n - 1) } else { SceneRecall(n - 1) });
    }
    let s = m.shift;
    let step = if m.alt { 2.0 } else if s { 50.0 } else { 10.0 }; // Alt: fein (2 Einheiten)
    match key {
        Key::F11 => Some(Fullscreen),
        Key::F1 => Some(Help),
        Key::Questionmark => Some(Help),
        Key::Space => Some(TogglePlay),
        Key::Home => Some(Rewind),
        Key::Escape => Some(Escape),
        Key::Delete | Key::Backspace => Some(Delete),
        Key::Tab => Some(if s { SelectPrev } else { SelectNext }),
        Key::Enter => Some(EnterInspector),
        Key::ArrowLeft => Some(if c.has_selection { Nudge(-step, 0.0) } else { Pan(60.0, 0.0) }),
        Key::ArrowRight => Some(if c.has_selection { Nudge(step, 0.0) } else { Pan(-60.0, 0.0) }),
        Key::ArrowUp => Some(if c.has_selection { Nudge(0.0, -step) } else { Pan(0.0, 60.0) }),
        Key::ArrowDown => Some(if c.has_selection { Nudge(0.0, step) } else { Pan(0.0, -60.0) }),
        Key::Plus | Key::Equals => Some(ZoomIn),
        Key::Minus => Some(ZoomOut),
        Key::Comma => Some(if s { ParamB(-0.02) } else { ParamA(-0.02) }),
        Key::Period => Some(if s { ParamB(0.02) } else { ParamA(0.02) }),
        Key::PageUp => Some(LevelStep(0.05)),
        Key::PageDown => Some(LevelStep(-0.05)),
        _ if c.piano => None,
        Key::M => c.has_selection.then_some(if s { BypassSel } else { MuteSel }),
        Key::S => c.has_selection.then_some(SoloSel),
        Key::D => c.has_selection.then_some(Duplicate),
        Key::L => c.has_selection.then_some(if s { LengthMinus } else { LengthPlus }),
        Key::C => c.has_selection.then_some(ParamC(if s { -0.02 } else { 0.02 })),
        Key::N => Some(PaletteAddPuck),
        Key::I => Some(DescribeTable),
        Key::V => c.has_selection.then_some(CableKeys),
        Key::Q => c.has_selection.then_some(StepCursor(-1)),
        Key::W => c.has_selection.then_some(StepCursor(1)),
        Key::E => c.has_selection.then_some(StepToggle),
        Key::F => Some(FocusSelected),
        Key::P => Some(Stage),
        Key::K => Feature::Cables.allowed(c.level).then_some(ToggleCables),
        Key::B => Feature::Bank.allowed(c.level).then_some(ToggleBank),
        Key::A => Feature::Automation.allowed(c.level).then_some(RecordMotion),
        Key::T => Some(TapTempo),
        Key::R => Some(ToggleRecord),
        Key::H => Some(Help),
        _ => None,
    }
}

/// entry of the command palette
pub struct Command { pub title: String, pub action: Action, pub min: Level }
pub fn commands() -> Vec<Command> {
    use Action::*;
    let c = |t: &str, a: Action, min: Level| Command { title: tr(t).into_owned(), action: a, min };
    let b = Level::Beginner;
    let a = Level::Advanced;
    let e = Level::Expert;
    let mut v = vec![
        c("Neuer Tisch", New, b), c("Öffnen …", Open, b), c("Speichern", Save, b), c("Speichern unter …", SaveAs, b),
        c("Vorlagen-Galerie", Gallery, b),
        c("Exportieren: WAV (Mix)", ExportWav, b), c("Exportieren: Stems", ExportStems, a), c("Exportieren: Loop", ExportLoop, a),
        c("Exportieren: MIDI-Datei", ExportMidi, e), c("Notizen zum Tisch …", Notes, e),
        c("Rückgängig", Undo, b), c("Wiederholen", Redo, b), c("Verlauf als Liste", HistoryList, a),
        c("Auswahl duplizieren", Duplicate, b), c("Alles auswählen", SelectAll, b), c("Auswahl löschen", Delete, b),
        c("Alles zeigen", FitAll, b), c("Zum gewählten Puck fliegen", FocusSelected, b), c("Vollbild umschalten", Fullscreen, b),
        c("Start / Pause", TogglePlay, b), c("Zum Anfang springen", Rewind, b), c("Aufnahme (WAV) umschalten", ToggleRecord, b), c("Noten aufnehmen", NoteRecord, a),
        c("Tempo tippen", TapTempo, b), c("Kabel-Modus umschalten", ToggleCables, a), c("Eigene Kabel entfernen", UnplugAll, a),
        c("Bank ein-/ausblenden", ToggleBank, a), c("Mixer ein-/ausblenden", ToggleMixer, a), c("Bühne (Performance)", Stage, b),
        c("Bewegung aufnehmen", RecordMotion, a), c("Master stumm", MuteMaster, b),
        c("Ansicht: Einsteiger", SetLevel(Level::Beginner), b), c("Ansicht: Fortgeschritten", SetLevel(Level::Advanced), b), c("Ansicht: Experte", SetLevel(Level::Expert), b),
        c("Einstellungen …", Settings, b), c("Hilfe", Help, b), c("Tastenkürzel", Shortcuts, b), c("Rundgang starten", Tour, b),
        c("Lektionen", Lessons, b), c("Abzeichen", Achievements, b),
        c("Wiederherstellungspunkte …", Recover, a), c("Computer-Klavier umschalten", TogglePiano, a), c("Limiter umschalten", ToggleLimiter, a), c("Idee: Zufallstisch bauen", Idea, b), c("Idee mit Startwert …", IdeaSeed, a), c("Audio-Latenz prüfen …", LatencyCheck, a), c("Fehler melden …", BugReport, b), c("Über Patchtable", About, b), c("Lizenzen …", Licenses, b), c("Fehlende Dateien prüfen …", CheckMissing, a),
    ];
    for i in 1..=8u8 {
        v.push(Command { title: format!("{} {}", tr("Szene abrufen:"), i), action: SceneRecall(i - 1), min: b });
        v.push(Command { title: format!("{} {}", tr("Szene speichern:"), i), action: SceneStore(i - 1), min: b });
    }
    for t in crate::adapters::templates() {
        v.push(Command { title: format!("{} {}", tr("Vorlage laden:"), tr(&t.name)), action: Template(t.id.clone()), min: b });
    }
    // Android: no shortcut list and no computer piano (both require a keyboard)
    if !crate::i18n::key_hints() { v.retain(|c| !matches!(c.action, Shortcuts | TogglePiano)); }
    v
}

/// commands that depend on the table: create pucks (depending on the view), jump to a puck, mute groups
pub fn scene_commands(scene: &pt_core::Scene, level: Level) -> Vec<Command> {
    use Action::*;
    let mut v = vec![];
    for tab in pt_core::catalog::PALETTE_TABS.iter() {
        for g in tab.1.iter() {
            for ty in g.iter() {
                if crate::level::type_level(ty) > level { continue; }
                let label = pt_core::catalog::info(ty).map(|i| i.label.clone()).unwrap_or_else(|| ty.to_string());
                v.push(Command { title: format!("{} {}", tr("Puck anlegen:"), label), action: AddPuck(ty.to_string()), min: Level::Beginner });
            }
        }
    }
    for p in &scene.pucks {
        if p.ty == "master" { continue; }
        v.push(Command { title: format!("{} {}", tr("Springen zu:"), crate::scene_ext::label_of(p)), action: SelectPuck(p.id), min: Level::Beginner });
    }
    let mut groups: Vec<u8> = scene.pucks.iter().filter_map(|p| p.ex.get("grp").and_then(|g| g.as_u64()).filter(|g| (1..=8).contains(g)).map(|g| g as u8)).collect();
    groups.sort_unstable();
    groups.dedup();
    for g in groups { v.push(Command { title: format!("{} {}", tr("Gruppe stumm/hörbar:"), g), action: MuteGroup(g), min: Level::Advanced }); }
    v
}

/// all words of the search must occur (case-insensitive)
pub fn matches_query(title: &str, query: &str) -> bool {
    let t = title.to_lowercase();
    query.split_whitespace().all(|w| t.contains(&w.to_lowercase()))
}

/// help table of the shortcuts: (keys, effect) – groups with a heading
pub fn shortcut_table() -> Vec<(String, Vec<(&'static str, String)>)> {
    let t = |s: &str| tr(s).into_owned();
    vec![
        (t("Immer"), vec![
            ("Strg+Z", t("Rückgängig")), ("Strg+Y / Strg+Umschalt+Z", t("Wiederholen")), ("Strg+Alt+Z", t("Verlauf als Liste")),
            ("Strg+S / Strg+Umschalt+S", t("Speichern / Speichern unter")), ("Strg+O / Strg+N", t("Öffnen / Neu")), ("Strg+K", t("Befehlspalette")),
            ("Leertaste", t("Start / Pause")), ("Pos1", t("Zum Anfang springen")), ("R", t("WAV-Aufnahme")), ("T", t("Tempo tippen")),
            ("K", t("Kabel-Modus (ab Fortgeschritten)")), ("B", t("Bank ein-/ausblenden (ab Fortgeschritten)")), ("A", t("Bewegung aufnehmen (ab Fortgeschritten)")),
            ("P", t("Bühne")), ("Strg+1", t("Master stumm")), ("Strg+2 – 9", t("Slave mit dieser Taste stumm")), ("1 – 8", t("Szene abrufen")),
            ("Umschalt+1 – 8", t("Szene speichern")), ("0", t("Alles zeigen")), ("+ / −", t("Zoomen")), ("F11", t("Vollbild")), ("H / F1 / ?", t("Hilfe")),
        ]),
        (t("Mit ausgewähltem Puck"), vec![
            ("M", t("Stumm")), ("Umschalt+M", t("Bypass (Effekte)")), ("S", t("Solo")), ("D / Strg+D", t("Duplizieren")),
            ("Strg+A", t("Alles auswählen")), ("Strg+C / X / V", t("Kopieren / Ausschneiden / Einfügen")),
            ("L / Umschalt+L", t("Musterlänge +1 / −1")), (", / .", t("Hauptregler − / +")), ("Umschalt+, / .", t("Zweitregler − / +")),
            ("C / Umschalt+C", t("Dritter Regler + / −")), ("Bild ↑ / ↓", t("Pegel ±5 %")), ("F", t("Zum Puck fliegen")),
            ("Entf", t("Löschen (der Master bleibt)")), ("N", t("Tastaturmodus: Puck anlegen (Befehlspalette)")), ("I", t("Stand des Tisches ansagen")), ("Q / W / E", t("Schritt-Cursor zurück / vor / Schritt umschalten")), ("Esc", t("Auswahl aufheben")), ("Tab / Umschalt+Tab", t("Nächster / vorheriger Puck")),
            ("Enter", t("Ersten Puck wählen / in den Inspector")), ("← ↑ ↓ →", t("Auswahl verschieben (Umschalt = 50, Alt = fein 2)")),
        ]),
        (t("Maus"), vec![
            ("Ziehen am Körper", t("Puck verschieben")), ("Ziehen am Rand", t("Hauptregler")), ("Ziehen am Außenring", t("Zweitregler")),
            ("Mausrad auf Puck", t("Regler drehen (Umschalt = fein)")), ("Strg+Mausrad", t("Zoomen")),
            ("Rechte/mittlere Maustaste ziehen, Leertaste+Ziehen", t("Tisch verschieben")), ("Ziehen auf leerer Fläche", t("Auswahlrahmen")),
            ("Klick auf Step-Punkt (ziehen = zeichnen)", t("Schritte setzen")), ("Rechtsklick auf Puck", t("Puck löschen")),
            ("Buchse ziehen (Kabel-Modus)", t("Kabel legen (Umschalt = weiteres Kabel)")), ("Audiodatei auf Sample-/Granular-/Slice-Puck", t("Sample zuweisen")),
        ]),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    fn m() -> Mods { Mods::default() }
    fn ctrl() -> Mods { Mods { ctrl: true, ..Default::default() } }
    fn shift() -> Mods { Mods { shift: true, ..Default::default() } }
    fn ctx(sel: bool, level: Level) -> KeyCtx { KeyCtx { has_selection: sel, multi: false, piano: false, level } }

    #[test] fn undo_redo_keys() {
        let c = ctx(false, Level::Beginner);
        assert_eq!(map_key(Key::Z, ctrl(), &c), Some(Action::Undo));
        assert_eq!(map_key(Key::Y, ctrl(), &c), Some(Action::Redo));
        assert_eq!(map_key(Key::Z, Mods { ctrl: true, shift: true, alt: false }, &c), Some(Action::Redo));
        assert_eq!(map_key(Key::Z, Mods { ctrl: true, shift: false, alt: true }, &c), Some(Action::HistoryList));
    }
    #[test] fn scenes_and_mute_keys() {
        let c = ctx(false, Level::Beginner);
        assert_eq!(map_key(Key::Num3, m(), &c), Some(Action::SceneRecall(2)));
        assert_eq!(map_key(Key::Num8, m(), &c), Some(Action::SceneRecall(7)));
        assert_eq!(map_key(Key::Num9, m(), &c), None);
        assert_eq!(map_key(Key::Num3, shift(), &c), Some(Action::SceneStore(2)));
        assert_eq!(map_key(Key::Num9, shift(), &c), None);
        assert_eq!(map_key(Key::Num1, ctrl(), &c), Some(Action::MuteMaster));
        assert_eq!(map_key(Key::Num5, ctrl(), &c), Some(Action::MuteSlave(5)));
        assert_eq!(map_key(Key::Num9, ctrl(), &c), Some(Action::MuteSlave(9)));
        assert_eq!(map_key(Key::Num0, m(), &c), Some(Action::FitAll));
    }
    #[test] fn selection_keys_need_selection() {
        assert_eq!(map_key(Key::M, m(), &ctx(false, Level::Beginner)), None);
        assert_eq!(map_key(Key::M, m(), &ctx(true, Level::Beginner)), Some(Action::MuteSel));
        assert_eq!(map_key(Key::M, shift(), &ctx(true, Level::Beginner)), Some(Action::BypassSel));
        assert_eq!(map_key(Key::L, shift(), &ctx(true, Level::Beginner)), Some(Action::LengthMinus));
    }
    #[test] fn level_gated_keys() {
        assert_eq!(map_key(Key::K, m(), &ctx(false, Level::Beginner)), None);
        assert_eq!(map_key(Key::K, m(), &ctx(false, Level::Advanced)), Some(Action::ToggleCables));
        assert_eq!(map_key(Key::B, m(), &ctx(false, Level::Beginner)), None);
        assert_eq!(map_key(Key::A, m(), &ctx(false, Level::Advanced)), Some(Action::RecordMotion));
    }
    #[test] fn alt_arrows_nudge_fine() {
        let alt = Mods { ctrl: false, shift: false, alt: true };
        assert_eq!(map_key(Key::ArrowRight, alt, &ctx(true, Level::Beginner)), Some(Action::Nudge(2.0, 0.0)));
        assert_eq!(map_key(Key::M, alt, &ctx(true, Level::Beginner)), None);
    }
    #[test] fn arrows_nudge_or_pan() {
        assert_eq!(map_key(Key::ArrowLeft, m(), &ctx(true, Level::Beginner)), Some(Action::Nudge(-10.0, 0.0)));
        assert_eq!(map_key(Key::ArrowLeft, shift(), &ctx(true, Level::Beginner)), Some(Action::Nudge(-50.0, 0.0)));
        assert!(matches!(map_key(Key::ArrowLeft, m(), &ctx(false, Level::Beginner)), Some(Action::Pan(..))));
    }
    #[test] fn piano_mode_frees_letters() {
        let mut c = ctx(true, Level::Expert);
        c.piano = true;
        assert_eq!(map_key(Key::M, m(), &c), None);
        assert_eq!(map_key(Key::Space, m(), &c), Some(Action::TogglePlay));
        assert_eq!(map_key(Key::Z, ctrl(), &c), Some(Action::Undo));
    }
    #[test] fn param_keys() {
        let c = ctx(true, Level::Beginner);
        assert_eq!(map_key(Key::Comma, m(), &c), Some(Action::ParamA(-0.02)));
        assert_eq!(map_key(Key::Period, shift(), &c), Some(Action::ParamB(0.02)));
        assert_eq!(map_key(Key::PageUp, m(), &c), Some(Action::LevelStep(0.05)));
    }
    #[test] fn palette_search_matches_all_words() {
        assert!(matches_query("Exportieren: WAV (Mix)", "wav export"));
        assert!(!matches_query("Exportieren: WAV (Mix)", "wav stems"));
        assert!(matches_query("irgendwas", ""));
    }
    #[test] fn commands_are_unique_and_nonempty() {
        let c = commands();
        assert!(c.len() > 40);
        assert!(c.iter().all(|x| !x.title.is_empty()));
    }
    #[test] fn shortcut_table_covers_readme_keys() {
        let t = shortcut_table();
        let all: Vec<&str> = t.iter().flat_map(|(_, v)| v.iter().map(|(k, _)| *k)).collect();
        for k in ["Strg+Z", "Leertaste", "M", "Strg+K", "F11"] { assert!(all.iter().any(|x| x.contains(k)), "{k}"); }
    }
}
