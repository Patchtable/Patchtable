//! Operation without a mouse and for screen readers (port of `js/keyfocus.js`): text version of the table (`#table-summary`),
//! description per puck for the AccessKit nodes and the keyboard mode `V` (drag cables with keys).
//! Pure logic without a user interface so that it can be tested.
use crate::i18n::{tr, trn};
use crate::scene_ext as se;
use pt_core::world::{Dest, Links};
use pt_core::{catalog, PuckId, Scene, Target};

fn kind_label(p: &pt_core::Puck) -> &'static str {
    match se::kind(p) { se::Kind::Source => "Quelle", se::Kind::Fx => "Effekt", se::Kind::Mod => "Modulator", se::Kind::Bus => "Bus", se::Kind::Master => "Master" }
}

/// where a puck is connected ("Master", name of the target or empty)
pub fn target_text(scene: &Scene, links: &Links, p: &pt_core::Puck) -> String {
    let name = |d: Dest| match d { Dest::Master => tr("Master").into_owned(), Dest::Puck(i) => scene.puck(i).map(se::label_of).unwrap_or_default() };
    if se::kind(p) == se::Kind::Mod {
        return match links.modulation.get(&p.id).copied().flatten() { Some(i) => scene.puck(i).map(se::label_of).unwrap_or_default(), None => String::new() };
    }
    if p.ty == "master" { return String::new(); }
    match (p.to, links.audio.get(&p.id)) {
        (Target::None, _) => String::new(),
        (_, Some(d)) => name(*d),
        (Target::Master, None) => tr("Master").into_owned(),
        (Target::Puck(i), None) => scene.puck(i).map(se::label_of).unwrap_or_default(),
        (Target::Auto, None) => String::new(),
    }
}

/// one line of the list: "KICK (source), muted → Master, selected"
pub fn puck_line(scene: &Scene, links: &Links, p: &pt_core::Puck, selected: bool) -> String {
    let mut s = se::label_of(p);
    if p.ty != "master" { s.push_str(&format!(" ({})", tr(kind_label(p)))); }
    if p.mute { s.push_str(&format!(", {}", tr("stumm"))); }
    if p.bypass { s.push_str(", Bypass"); }
    let to = target_text(scene, links, p);
    if !to.is_empty() { s.push_str(&format!(" → {to}")); }
    if selected { s.push_str(&format!(", {}", tr("ausgewählt"))); }
    s
}

/// the state of the table as text (like `summaryText` of the HTML version)
pub fn table_summary(scene: &Scene, selection: &[PuckId], playing: bool, bpm: f32) -> String {
    let ps: Vec<_> = scene.pucks.iter().filter(|p| p.ty != "master").collect();
    let mut parts: Vec<String> = vec![];
    if ps.is_empty() { parts.push(tr("Der Tisch ist leer").into_owned()); }
    else {
        let n = |k: se::Kind| ps.iter().filter(|p| se::kind(p) == k).count() as i64;
        let mut kinds = vec![];
        if n(se::Kind::Source) > 0 { kinds.push(trn(n(se::Kind::Source), "{n} Quelle|{n} Quellen")); }
        if n(se::Kind::Fx) > 0 { kinds.push(trn(n(se::Kind::Fx), "{n} Effekt|{n} Effekte")); }
        if n(se::Kind::Mod) > 0 { kinds.push(trn(n(se::Kind::Mod), "{n} Modulator|{n} Modulatoren")); }
        if n(se::Kind::Bus) > 0 { kinds.push(trn(n(se::Kind::Bus), "{n} Bus|{n} Busse")); }
        parts.push(format!("{} ({})", trn(ps.len() as i64, "Tisch mit {n} Puck|Tisch mit {n} Pucks"), kinds.join(", ")));
    }
    parts.push(format!("{}{}", tr(if playing { "Wiedergabe läuft" } else { "Wiedergabe steht" }), if bpm > 0.0 { format!(", {} BPM", bpm.round() as i32) } else { String::new() }));
    let names = crate::i18n::note_names();
    parts.push(format!("{} {} {}", tr("Tonart"), names[scene.key.rem_euclid(12) as usize], tr(pt_core::music::scale(&scene.scale).name)));
    match selection.len() {
        0 => {}
        1 => if let Some(p) = scene.puck(selection[0]) { parts.push(format!("{}: {}", tr("Ausgewählt"), se::label_of(p))); },
        n => parts.push(trn(n as i64, "{n} Puck ausgewählt|{n} Pucks ausgewählt")),
    }
    format!("{}.", parts.join(". "))
}

/// lines of the pucks (at most 60, without master)
pub fn table_lines(scene: &Scene, links: &Links, selection: &[PuckId]) -> Vec<String> {
    scene.pucks.iter().filter(|p| p.ty != "master").take(60).map(|p| puck_line(scene, links, p, selection.contains(&p.id))).collect()
}

/// text for the screen reader: summary and one line per puck (cached as long as nothing changes)
#[derive(Debug, Clone, Default, PartialEq)]
pub struct A11y { pub summary: String, pub lines: Vec<(PuckId, String)> }
impl A11y {
    pub fn build(scene: &Scene, links: &Links, selection: &[PuckId], playing: bool, bpm: f32) -> A11y {
        A11y {
            summary: table_summary(scene, selection, playing, bpm),
            lines: scene.pucks.iter().filter(|p| p.ty != "master").take(60).map(|p| (p.id, puck_a11y_label(scene, links, p.id, selection.contains(&p.id)))).collect(),
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------- Key V
/// state of the keyboard mode `V`: cable from `from` to the chosen target
#[derive(Debug, Clone, PartialEq)]
pub struct CableKb { pub from: PuckId, pub list: Vec<(Dest, String)>, pub i: usize }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CableKey { Next, Prev, First, Last, Connect, ConnectExtra, Remove, Cancel }

/// start the mode: only with exactly one selected puck that has an output and a possible target
pub fn start_cable(scene: &Scene, selection: &[PuckId]) -> Result<CableKb, String> {
    let [id] = selection else { return Err(tr("Erst einen Puck wählen (V = Kabel ziehen)").into_owned()) };
    let Some(p) = scene.puck(*id) else { return Err(tr("Erst einen Puck wählen (V = Kabel ziehen)").into_owned()) };
    if p.ty == "master" { return Err(format!("{} {}", se::label_of(p), tr("hat keinen Ausgang"))); }
    let list: Vec<(Dest, String)> = scene.cable_targets(*id).into_iter().map(|t| (t.dest, t.label)).collect();
    if list.is_empty() { return Err(format!("{}: {}", se::label_of(p), tr("kein mögliches Ziel"))); }
    let cur = match p.to { Target::Master => Some(Dest::Master), Target::Puck(i) => Some(Dest::Puck(i)), _ => None };
    let i = cur.and_then(|c| list.iter().position(|(d, _)| *d == c)).unwrap_or(0);
    Ok(CableKb { from: *id, list, i })
}

impl CableKb {
    pub fn current(&self) -> &(Dest, String) { &self.list[self.i.min(self.list.len() - 1)] }
    pub fn step(&mut self, k: CableKey) {
        let n = self.list.len();
        match k {
            CableKey::Next => self.i = (self.i + 1) % n,
            CableKey::Prev => self.i = (self.i + n - 1) % n,
            CableKey::First => self.i = 0,
            CableKey::Last => self.i = n - 1,
            _ => {}
        }
    }
    /// announcement for the current target
    pub fn announce(&self, scene: &Scene) -> String {
        let (d, label) = self.current();
        let from = scene.puck(self.from).map(se::label_of).unwrap_or_default();
        let now = scene.puck(self.from).is_some_and(|p| p.to == d.to_target() || scene.extra_cables(self.from).contains(d));
        format!("{} {}: {} {} ({} {} {})", tr("Kabel von"), from, tr("Ziel"), label, self.i + 1, tr("von"), self.list.len())
            + &if now { format!(" – {}", tr("schon verbunden")) } else { String::new() }
            + &format!(". {}", tr("Enter verbindet, Umschalt+Enter zusätzlich, Entf nimmt ab, Esc bricht ab."))
    }
    /// apply a key: result = announcement; `done` = mode ended. The table is changed on connect/disconnect (`changed`).
    pub fn apply(&mut self, k: CableKey, scene: &mut Scene) -> CableResult {
        if scene.puck(self.from).is_none() { return CableResult { say: tr("Kabel abgebrochen").into_owned(), done: true, changed: None }; }
        // drop targets that no longer exist
        let cur = self.current().0;
        self.list.retain(|(d, _)| match d { Dest::Master => true, Dest::Puck(i) => scene.puck(*i).is_some() });
        if self.list.is_empty() { return CableResult { say: tr("kein mögliches Ziel").into_owned(), done: true, changed: None }; }
        self.i = self.list.iter().position(|(d, _)| *d == cur).unwrap_or(0);
        let (dest, label) = self.current().clone();
        let from_name = scene.puck(self.from).map(se::label_of).unwrap_or_default();
        match k {
            CableKey::Next | CableKey::Prev | CableKey::First | CableKey::Last => { self.step(k); CableResult { say: self.announce(scene), done: false, changed: None } }
            CableKey::Cancel => CableResult { say: tr("Kabel abgebrochen").into_owned(), done: true, changed: None },
            CableKey::Connect | CableKey::ConnectExtra => {
                let ok = if k == CableKey::ConnectExtra {
                    if !scene.manual_cables { scene.set_cable_mode(true); }
                    scene.add_cable(self.from, dest)
                } else { scene.set_cable(self.from, dest.to_target()) };
                if ok {
                    let t = format!("{} → {}{}", from_name, label, if k == CableKey::ConnectExtra { format!(" {}", tr("(zusätzliches Kabel)")) } else { String::new() });
                    CableResult { say: t.clone(), done: true, changed: Some(t) }
                } else { CableResult { say: tr("Dieses Kabel geht nicht").into_owned(), done: true, changed: None } }
            }
            CableKey::Remove => {
                let p = scene.puck(self.from).cloned();
                let ok = match p { Some(_) if scene.extra_cables(self.from).contains(&dest) => scene.remove_cable(self.from, dest), Some(p) if p.to == dest.to_target() => { scene.unplug(self.from); true } _ => false };
                if ok { let t = format!("{} {} → {} {}", tr("Kabel"), from_name, label, tr("entfernt")); CableResult { say: t.clone(), done: true, changed: Some(t) } }
                else { CableResult { say: tr("Zu diesem Ziel gibt es kein eigenes Kabel").into_owned(), done: true, changed: None } }
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CableResult { pub say: String, pub done: bool, pub changed: Option<String> }

/// Key → wire command
pub fn cable_key(key: egui::Key, shift: bool) -> Option<CableKey> {
    use egui::Key::*;
    Some(match key {
        ArrowRight | ArrowDown => CableKey::Next,
        ArrowLeft | ArrowUp => CableKey::Prev,
        Tab => if shift { CableKey::Prev } else { CableKey::Next },
        Home => CableKey::First,
        End => CableKey::Last,
        Enter => if shift { CableKey::ConnectExtra } else { CableKey::Connect },
        Delete | Backspace => CableKey::Remove,
        Escape => CableKey::Cancel,
        _ => return None,
    })
}

/// label of a puck for the screen reader (role: button/control with name and state)
pub fn puck_a11y_label(scene: &Scene, links: &Links, id: PuckId, selected: bool) -> String {
    scene.puck(id).map(|p| {
        let mut s = puck_line(scene, links, p, selected);
        if let Some(i) = catalog::info(&p.ty) {
            let (na, nb, nc) = crate::table::fmt::names(&p.ty);
            let _ = i;
            s.push_str(&format!(". {} {}, {} {}", na, crate::table::fmt::fmt(p, 'a'), nb, crate::table::fmt::fmt(p, 'b')));
            if let Some(nc) = nc { s.push_str(&format!(", {} {}", nc, crate::table::fmt::fmt(p, 'c'))); }
        }
        s
    }).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use pt_core::world::compute_links;

    fn scene() -> (Scene, PuckId, PuckId, PuckId) {
        let mut s = Scene::default();
        let k = se::add_puck(&mut s, "kick", 100.0, 0.0).unwrap();
        let b = se::add_puck(&mut s, "bass", 200.0, 120.0).unwrap();
        let d = se::add_puck(&mut s, "delay", -150.0, 80.0).unwrap();
        s.toggle_mute(k);
        (s, k, b, d)
    }
    #[test] fn summary_counts_kinds_and_selection() {
        let _g = crate::i18n::lang_lock();
        crate::i18n::set_language("de");
        let (s, _, b, _) = scene();
        let t = table_summary(&s, &[b], true, 120.4);
        assert!(t.contains("3 Pucks") && t.contains("2 Quellen") && t.contains("1 Effekt"), "{t}");
        assert!(t.contains("Wiedergabe läuft, 120 BPM") && t.contains("Tonart") && t.contains("Ausgewählt: BASS"), "{t}");
        assert!(t.ends_with('.'));
        let e = table_summary(&Scene::default(), &[], false, 0.0);
        assert!(e.starts_with("Der Tisch ist leer. Wiedergabe steht"), "{e}");
        let m = table_summary(&s, &[1, 2], false, 100.0);
        assert!(m.contains("2 Pucks ausgewählt"), "{m}");
    }
    #[test] fn lines_name_kind_mute_target_selection() {
        let _g = crate::i18n::lang_lock();
        crate::i18n::set_language("de");
        let (s, k, b, _) = scene();
        let l = compute_links(&s);
        let lines = table_lines(&s, &l, &[b]);
        assert_eq!(lines.len(), 3);
        assert!(lines.iter().any(|x| x.starts_with("KICK (Quelle)") && x.contains("stumm")), "{lines:?}");
        assert!(lines.iter().any(|x| x.starts_with("BASS") && x.ends_with("ausgewählt")), "{lines:?}");
        assert!(lines.iter().any(|x| x.contains("→")), "{lines:?}");
        let _ = k;
        assert!(puck_a11y_label(&s, &l, b, true).contains("ausgewählt"));
    }
    #[test] fn english_summary() {
        let _g = crate::i18n::lang_lock();
        crate::i18n::set_language("en");
        let (s, ..) = scene();
        let t = table_summary(&s, &[], false, 90.0);
        crate::i18n::set_language("de");
        assert!(t.contains("sources") && !t.contains("Quellen"), "{t}");
    }
    #[test] fn cable_mode_start_rules() {
        let (s, k, b, _) = scene();
        assert!(start_cable(&s, &[]).is_err());
        assert!(start_cable(&s, &[k, b]).is_err());
        let m = s.master_id().unwrap();
        assert!(start_cable(&s, &[m]).is_err(), "Master hat keinen Ausgang");
        let c = start_cable(&s, &[k]).unwrap();
        assert!(c.list.len() >= 2 && c.list.iter().any(|(d, _)| *d == Dest::Master));
    }
    #[test] fn cable_mode_cycle_and_connect() {
        let (mut s, k, _, d) = scene();
        let mut c = start_cable(&s, &[k]).unwrap();
        let n = c.list.len();
        for _ in 0..n { c.apply(CableKey::Next, &mut s); }
        assert_eq!(c.i, c.list.iter().position(|(x, _)| *x == c.current().0).unwrap());
        // jump to the delay and connect
        let idx = c.list.iter().position(|(x, _)| *x == Dest::Puck(d)).unwrap();
        c.i = idx;
        let r = c.apply(CableKey::Connect, &mut s);
        assert!(r.done && r.changed.is_some(), "{r:?}");
        assert_eq!(s.puck(k).unwrap().to, Target::Puck(d));
        assert!(r.say.contains("KICK") && r.say.contains("→"));
    }
    #[test] fn cable_mode_extra_remove_cancel() {
        let (mut s, k, _, d) = scene();
        let mut c = start_cable(&s, &[k]).unwrap();
        c.i = c.list.iter().position(|(x, _)| *x == Dest::Master).unwrap();
        let r = c.apply(CableKey::ConnectExtra, &mut s);
        assert!(s.manual_cables, "zusätzliche Kabel schalten in den Kabel-Modus");
        assert!(r.done);
        let mut c2 = start_cable(&s, &[k]).unwrap();
        c2.i = c2.list.iter().position(|(x, _)| *x == Dest::Puck(d)).unwrap();
        let r = c2.apply(CableKey::Remove, &mut s);
        assert!(r.changed.is_none() && r.done, "kein eigenes Kabel dorthin: {r:?}");
        let mut c3 = start_cable(&s, &[k]).unwrap();
        assert!(c3.apply(CableKey::Cancel, &mut s).done);
    }
    #[test] fn cable_mode_survives_deleted_target() {
        let (mut s, k, _, d) = scene();
        let mut c = start_cable(&s, &[k]).unwrap();
        s.remove_puck(d);
        let r = c.apply(CableKey::Next, &mut s);
        assert!(!r.done && c.list.iter().all(|(x, _)| *x != Dest::Puck(d)));
        s.remove_puck(k);
        assert!(c.apply(CableKey::Next, &mut s).done);
    }
    #[test] fn key_mapping() {
        use egui::Key::*;
        assert_eq!(cable_key(Tab, true), Some(CableKey::Prev));
        assert_eq!(cable_key(Tab, false), Some(CableKey::Next));
        assert_eq!(cable_key(Enter, true), Some(CableKey::ConnectExtra));
        assert_eq!(cable_key(Delete, false), Some(CableKey::Remove));
        assert_eq!(cable_key(A, false), None);
    }
}
