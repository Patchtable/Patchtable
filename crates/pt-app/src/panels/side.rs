//! Side bar on the right (tabs) and bank on the left: inspector, mixer, scenes, motion, MIDI, lessons, history.
use super::{dim, hint};
use crate::actions::Action;
use crate::app::App;
use crate::doc::Doc;
use crate::i18n::tr;
use crate::level::{Feature, Level};
use crate::scene_ext as se;
use crate::table::view::{set_knob, BankDrag};
use egui::{pos2, vec2, Color32, RichText, Sense, Stroke, Ui};
use pt_core::automation::{self, AutoLane, AutoPoint, Param};
use pt_core::midimap::{MidiAction, MidiActBinding, MidiKnob, MsgKind};
use pt_core::scenes::{FADES, SONG_BARS};
use pt_core::PuckId;
use std::collections::HashMap;

/// Is a motion recording running?
pub struct MotionRec {
    pub start: f64,
    pub bars: u8,
    pub last: HashMap<(PuckId, u8), f32>,
    pub pts: HashMap<(PuckId, u8), Vec<(f32, f32)>>,
    pub primed: bool,
}

pub struct SideState {
    pub fade_idx: usize,
    pub motion_bars: u8,
    pub rec: Option<MotionRec>,
    pub lane_sel: Option<usize>,
    pub scene_rename: Option<(usize, String)>,
    pub bank_filter: String,
    pub bank_group: Option<String>,
    pub lesson_open: Option<String>,
    pub midi_puck: Option<PuckId>,
    pub midi_param: u8,
    pub midi_ch: u8,
    pub midi_cc: u8,
    pub midi_act: u8,
    pub midi_arg: u8,
    pub midi_kind_note: bool,
    pub midi_key: u8,
    pub midi_templ: Option<String>,
    /// swipe in the bank (row, start) and last removed entry for restoring
    pub bank_swipe: (usize, crate::table::touch::SwipeTracker),
    pub bank_removed: Option<(usize, crate::state::BankEntry)>,
}
impl Default for SideState {
    fn default() -> Self {
        SideState { fade_idx: 0, motion_bars: 2, rec: None, lane_sel: None, scene_rename: None,
            bank_filter: String::new(), bank_group: None, lesson_open: None, midi_puck: None, midi_param: 0, midi_ch: 0, midi_cc: 1, midi_act: 0, midi_arg: 0,
            midi_kind_note: true, midi_key: 36, midi_templ: None, bank_swipe: (0, Default::default()), bank_removed: None }
    }
}

pub fn param_idx(p: Param) -> u8 { match p { Param::A => 0, Param::B => 1, Param::C => 2, Param::Level => 3, Param::Xy => 4 } }
pub fn param_of_idx(i: u8) -> Param { match i { 0 => Param::A, 1 => Param::B, 2 => Param::C, 3 => Param::Level, _ => Param::Xy } }
pub fn param_name(p: Param) -> String {
    match p { Param::A => tr("Hauptregler"), Param::B => tr("Zweiter Regler"), Param::C => tr("Dritter Regler"), Param::Level => tr("Pegel"), Param::Xy => tr("Position") }.into_owned()
}

impl SideState {
    pub fn recording(&self) -> bool { self.rec.is_some() }
    pub fn motion_toggle(&mut self, doc: &mut Doc, now: f64) {
        if self.rec.is_some() { self.finish_motion(doc); } else {
            self.rec = Some(MotionRec { start: now, bars: self.motion_bars, last: HashMap::new(), pts: HashMap::new(), primed: false });
        }
    }
    /// record control movements during the recording as points
    pub fn tick_motion(&mut self, doc: &mut Doc, _pos: &pt_audio::device::Position, now: f64, _playing: bool) {
        let bpm = doc.scene.bpm().max(30.0) as f64;
        let Some(r) = self.rec.as_mut() else { return };
        let len = r.bars as f32 * 16.0;
        let phase = ((now - r.start) * bpm / 15.0) as f32;
        for p in &doc.scene.pucks {
            for (k, v) in [(Param::A, p.a), (Param::B, p.b), (Param::C, p.c), (Param::Level, p.level)] {
                let key = (p.id, param_idx(k));
                match r.last.get(&key).copied() {
                    None => { r.last.insert(key, v); }
                    Some(old) if r.primed && (v - old).abs() > k.eps() * 0.5 => {
                        let e = r.pts.entry(key).or_default();
                        if e.is_empty() { e.push((0.0, old)); }
                        e.push((phase.min(len), v));
                        r.last.insert(key, v);
                    }
                    Some(_) => { r.last.insert(key, v); }
                }
            }
        }
        r.primed = true;
        if phase >= len { self.finish_motion(doc); }
    }
    pub fn finish_motion(&mut self, doc: &mut Doc) {
        let Some(r) = self.rec.take() else { return };
        let len = r.bars as f32 * 16.0;
        let mut n = 0;
        for ((id, ki), mut pts) in r.pts {
            let k = param_of_idx(ki);
            if pts.len() < 2 { continue; }
            if let Some(last) = r.last.get(&(id, ki)) { if pts.last().map(|l| l.0 < len).unwrap_or(false) { pts.push((len, *last)); } }
            let raw: Vec<(f32, f32, Option<f32>)> = pts.iter().map(|(t, v)| (*t, *v, None)).collect();
            if let Some(mut lane) = AutoLane::clean(id, k, r.bars, true, &raw) {
                lane.pts = automation::simplify(&lane.pts, k, None);
                doc.scene.auto.add(lane);
                n += 1;
            }
        }
        if n > 0 { doc.commit(&format!("{} {}", n, tr("Bewegung(en) aufgenommen"))); }
    }
}

fn name_of(doc: &Doc, id: PuckId) -> String { doc.scene.puck(id).map(se::label_of).unwrap_or_else(|| "?".into()) }

/// Icon of a side-bar tab
pub fn side_icon(id: &str) -> crate::theme::Icon {
    use crate::theme::Icon;
    match id { "mixer" => Icon::Mixer, "scenes" => Icon::Grid, "motion" => Icon::Wave, "midi" => Icon::Midi, "lessons" => Icon::Book, "history" => Icon::Clock, _ => Icon::Puck }
}

pub const SIDE_TABS: [(&str, &str, Level); 7] = [
    ("inspector", "Puck", Level::Beginner), ("mixer", "Mixer", Level::Advanced), ("scenes", "Szenen", Level::Advanced),
    ("motion", "Bewegung", Level::Advanced), ("midi", "MIDI", Level::Advanced),
    ("lessons", "Lektionen", Level::Beginner), ("history", "Verlauf", Level::Advanced),
];

/// result of the tab bar: chosen tab, hide pressed, and the position of the parts (for tests)
#[derive(Default)]
pub struct RailOut {
    pub picked: Option<&'static str>,
    pub collapse: bool,
    pub layout: RailLayout,
}
/// position of the tab bar: tab rectangles, hide button, visible scroll area and height of the whole content
#[derive(Clone)]
pub struct RailLayout {
    pub tabs: Vec<(&'static str, egui::Rect)>,
    /// whole area of the tab bar (46 pt wide); the content of the tabs ends to the left of it
    pub rail: egui::Rect,
    pub collapse_btn: egui::Rect,
    pub viewport: egui::Rect,
    pub content_h: f32,
}
impl Default for RailLayout { fn default() -> Self { Self { tabs: Vec::new(), rail: egui::Rect::NOTHING, collapse_btn: egui::Rect::NOTHING, viewport: egui::Rect::NOTHING, content_h: 0.0 } } }

/// tab bar (46 pt wide). The hide button has its **own fixed place at the bottom**; the tabs lie above it in a
/// scroll area (no visible bar, drag/mouse wheel). If the height is not enough, the tabs move closer together and finally become a little
/// smaller; only if it still does not fit is it scrolled. So no button ever lies over another (small tablets, landscape).
pub fn side_rail(ui: &mut Ui, lvl: Level, current: &str) -> RailOut {
    use crate::theme::{self as th, Icon};
    let ctx = ui.ctx().clone();
    let mut out = RailOut::default();
    let rail_resp = egui::Panel::right("side_rail").exact_size(46.0).frame(egui::Frame::new()).show_separator_line(false).show(ui, |ui| {
        let foot_h = th::target_h(&ctx) + 10.0;
        egui::Panel::bottom("side_rail_foot").exact_size(foot_h).frame(egui::Frame::new()).show_separator_line(false).show(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(6.0);
                let r = th::icon_button(ui, Icon::ChevR, &tr("Seitenleiste ein-/ausblenden"), false, None);
                out.layout.collapse_btn = r.rect;
                if r.clicked() { out.collapse = true; }
            });
        });
        let visible: Vec<&(&'static str, &'static str, Level)> = SIDE_TABS.iter().filter(|(_, _, l)| *l <= lvl).collect();
        let n = visible.len() as f32;
        let sep = |i: usize| if i == 5 { 4.0 + 1.0 + 4.0 } else { 0.0 };
        let sep_total: f32 = SIDE_TABS.iter().enumerate().filter(|(_, (_, _, l))| *l <= lvl).map(|(i, _)| sep(i)).sum();
        let avail = ui.available_height();
        let base = th::target_h(&ctx);
        let needed = |gap: f32, size: f32| n * size + (n - 1.0).max(0.0) * gap + sep_total;
        let (gap, scale) = if needed(6.0, base) <= avail { (6.0, 1.0) }
            else if needed(2.0, base) <= avail { (2.0, 1.0) }
            else { (2.0, (((avail - sep_total - (n - 1.0).max(0.0) * 2.0) / n.max(1.0)) / base).clamp(0.8, 1.0)) };
        let area = egui::ScrollArea::vertical().id_salt("side_rail_tabs").auto_shrink([false, false])
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.spacing_mut().item_spacing.y = gap;
                for (i, (id, name, l)) in SIDE_TABS.iter().enumerate() {
                    if *l > lvl { continue; }
                    if i == 5 { ui.add_space(4.0); ui.separator(); ui.add_space(4.0); }
                    let r = th::icon_button_sized(ui, side_icon(id), &tr(name), current == *id, None, scale);
                    out.layout.tabs.push((*id, r.rect));
                    if r.clicked() { out.picked = Some(*id); }
                }
            });
        });
        out.layout.viewport = area.inner_rect;
        out.layout.content_h = area.content_size.y;
    });
    out.layout.rail = rail_resp.response.rect;
    out
}

/// after the tab bar: everything the tab content draws is clipped horizontally to the area **left** of the bar.
/// A vertical scroll area does not clip the width by itself; if a row (e.g. in the mixer) stuck out over the edge, it lay over the tabs.
/// Returns the area in which the content may lie.
pub fn confine_to_content(ui: &mut Ui) -> egui::Rect {
    let avail = ui.available_rect_before_wrap();
    let mut clip = ui.clip_rect();
    clip.min.x = clip.min.x.max(avail.min.x);
    clip.max.x = clip.max.x.min(avail.max.x);
    ui.set_clip_rect(clip);
    avail
}

/// width of the level meter in a mixer row (pt)
pub const MIXER_METER_W: f32 = 36.0;
/// width of the name in a mixer row at `avail` pt row width: narrow panels get a narrower name (shortened with "…")
pub fn mixer_name_width(avail: f32) -> f32 { (avail * 0.24).clamp(40.0, 86.0) }
/// width of the control when `remaining` pt are still free in the row after name, M and S: space stays for the level meter and gaps,
/// so the row never becomes wider than the area left of the tab bar (before: fixed control width, the meter lay over the tabs).
pub fn mixer_slider_width(remaining: f32, spacing: f32) -> f32 { (remaining - MIXER_METER_W - 2.0 * spacing).clamp(24.0, 260.0) }

impl App {
    pub fn ui_side(&mut self, ui: &mut Ui) {
        use crate::theme as th;
        let lvl = self.settings.level;
        let mut tab = self.settings.side_tab.clone();
        if !SIDE_TABS.iter().any(|(id, _, l)| *id == tab && *l <= lvl) { tab = "inspector".into(); }
        let ctx = ui.ctx().clone();
        // toolbar at the right edge: at the top working on the table, below it interplay, learning and history
        let rail = side_rail(ui, lvl, &tab);
        if let Some(id) = rail.picked { tab = id.to_string(); self.settings_dirty = true; self.ev(&format!("tab_{id}")); }
        if rail.collapse { th::set_collapsed(&ctx, "side", true); }
        if tab != self.settings.side_tab { self.settings.side_tab = tab.clone(); }
        confine_to_content(ui);
        if tab == "inspector" { self.ui_inspector_tab(ui); return; }
        egui::ScrollArea::vertical().id_salt(("side", tab.clone())).auto_shrink([false, false]).show(ui, |ui| {
            match tab.as_str() {
                "mixer" => self.ui_mixer(ui),
                "scenes" => self.ui_scenes(ui),
                "motion" => self.ui_motion(ui),
                "midi" => self.ui_midi(ui),
                "lessons" => self.ui_lessons(ui),
                "history" => self.ui_history(ui),
                _ => {}
            }
        });
    }

    // ------------------------------------------------------------------ Bank
    pub fn ui_bank(&mut self, ui: &mut Ui) {
        ui.heading(tr("Bank"));
        dim(ui, &tr("Gruppen von Pucks mit allen Einstellungen. Auf den Tisch ziehen zum Einsetzen."));
        ui.horizontal(|ui| { ui.add(egui::TextEdit::singleline(&mut self.side.bank_filter).hint_text(tr("Suchen")).desired_width(110.0)); });
        let groups = self.bank.groups();
        ui.horizontal(|ui| {
            if ui.small_button(tr("Exportieren")).on_hover_text(tr("Alle Einträge als Datei sichern")).clicked() { self.bank_export(); }
            if ui.small_button(tr("Importieren")).on_hover_text(tr("Bank-Datei einlesen")).clicked() { self.bank_import(); }
            ui.label(RichText::new(format!("{}/{}", self.bank.entries.len(), crate::bank_io::MAX_ITEMS)).small().color(Color32::from_gray(140)));
        });
        if !groups.is_empty() {
            ui.horizontal_wrapped(|ui| {
                if ui.selectable_label(self.side.bank_group.is_none(), tr("Alle")).clicked() { self.side.bank_group = None; }
                for g in &groups { if ui.selectable_label(self.side.bank_group.as_deref() == Some(g.as_str()), g).clicked() { self.side.bank_group = Some(g.clone()); } }
            });
        }
        ui.separator();
        let filter = self.side.bank_filter.to_lowercase();
        let mut remove = None;
        let mut rename: Option<(usize, String)> = None;
        let mut name_edit: Option<(usize, String)> = None;
        let mut overwrite: Option<usize> = None;
        let touch = ui.ctx().input(|i| i.has_touch_screen());
        let row_h = if touch { 48.0 } else { 34.0 };
        if self.side.bank_removed.is_some() {
            ui.horizontal(|ui| {
                dim(ui, &tr("Eintrag entfernt."));
                if ui.button(tr("Rückgängig")).clicked() { if let Some((i, e)) = self.side.bank_removed.take() { let i = i.min(self.bank.entries.len()); self.bank.entries.insert(i, e); self.bank.save(); } }
            });
        }
        egui::ScrollArea::vertical().show(ui, |ui| {
            for (i, e) in self.bank.entries.iter().enumerate() {
                if !filter.is_empty() && !e.name.to_lowercase().contains(&filter) { continue; }
                if let Some(g) = &self.side.bank_group { if &e.group != g { continue; } }
                let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), row_h), Sense::click_and_drag());
                let p = ui.painter();
                p.rect_filled(rect, 6.0, if resp.hovered() { Color32::from_rgb(0x1e, 0x24, 0x34) } else { Color32::from_rgb(0x14, 0x18, 0x24) });
                p.text(rect.left_center() + vec2(8.0, -6.0), egui::Align2::LEFT_CENTER, &e.name, egui::FontId::proportional(13.0), Color32::from_gray(220));
                if !e.group.is_empty() { p.text(rect.left_center() + vec2(8.0, 9.0), egui::Align2::LEFT_CENTER, &e.group, egui::FontId::proportional(10.0), Color32::from_gray(140)); }
                if resp.drag_started() {
                    egui::DragAndDrop::set_payload(ui.ctx(), BankDrag(i));
                    if touch { if let Some(p) = ui.ctx().input(|inp| inp.pointer.press_origin()) { self.side.bank_swipe = (i, crate::table::touch::SwipeTracker::default()); let t0 = ui.ctx().input(|inp| inp.pointer.press_start_time().unwrap_or(inp.time)); self.side.bank_swipe.1.press(t0, p); } }
                }
                if resp.drag_stopped() && touch && self.side.bank_swipe.0 == i && self.side.bank_swipe.1.active() {
                    // swipe left = remove entry (with restoring); slow dragging stays insert
                    let (t, p) = ui.ctx().input(|inp| (inp.time, inp.pointer.latest_pos()));
                    if let Some(p) = p { if self.side.bank_swipe.1.release(t, p) == Some(crate::table::touch::Swipe::Left) { remove = Some(i); egui::DragAndDrop::clear_payload(ui.ctx()); } }
                    self.side.bank_swipe.1.cancel();
                }
                resp.context_menu(|ui| {
                    let mut g = e.group.clone();
                    ui.label(tr("Gruppe"));
                    if ui.text_edit_singleline(&mut g).changed() { rename = Some((i, g)); }
                    let mut n = e.name.clone();
                    ui.label(tr("Name"));
                    if ui.text_edit_singleline(&mut n).changed() { name_edit = Some((i, n.chars().take(24).collect())); }
                    if ui.button(tr("Mit Auswahl überschreiben")).clicked() { overwrite = Some(i); ui.close(); }
                    if ui.button(tr("Entfernen")).clicked() { remove = Some(i); ui.close(); }
                });
                resp.on_hover_text(crate::i18n::tr_k("Ziehen zum Einsetzen, Rechtsklick für Gruppe/Entfernen", "Ziehen zum Einsetzen, langes Drücken für Gruppe/Entfernen"));
            }
            if self.bank.entries.is_empty() { hint(ui, "Leer. Wähle Pucks aus und nimm „In die Bank“."); }
        });
        if let Some((i, g)) = rename { if let Some(e) = self.bank.entries.get_mut(i) { e.group = g; } self.bank.save(); }
        if let Some((i, n)) = name_edit { if let Some(e) = self.bank.entries.get_mut(i) { e.name = n; } self.bank.save(); }
        if let Some(i) = overwrite {
            let ids = self.table.sorted().into_iter().filter(|id| self.doc.scene.puck(*id).is_some_and(|p| p.ty != "master")).collect::<Vec<_>>();
            match self.doc.scene.pack_pucks(&ids) {
                Some(pack) => { if let Some(e) = self.bank.entries.get_mut(i) { e.pack = pack; } self.bank.save(); self.ok(tr("Eintrag überschrieben")); }
                None => self.info(tr("Erst Pucks auswählen")),
            }
        }
        if let Some(i) = remove { let e = self.bank.entries.remove(i); self.side.bank_removed = Some((i, e)); self.bank.save(); }
    }

    // ------------------------------------------------------------------ Mixer
    fn ui_mixer(&mut self, ui: &mut Ui) {
        ui.heading(tr("Mixer"));
        // Lautheit
        let l = self.meters.lufs_short;
        ui.horizontal(|ui| {
            ui.label(format!("{} {}", tr("Lautheit"), if l > -70.0 { format!("{:.1} LUFS", l) } else { "–".into() }));
            ui.label(format!("{} {:.1} dBFS", tr("Spitze"), crate::panels::transport::db_of(self.meters.peak_l.max(self.meters.peak_r))));
        });
        if Feature::Limiter.allowed(self.settings.level) {
            let mut lim = self.settings.limiter;
            if ui.checkbox(&mut lim, tr("Begrenzer am Ausgang")).changed() { self.settings.limiter = lim; self.settings_dirty = true; if let Some(h) = self.engine.handle() { h.set_limiter(lim); } }
        }
        ui.separator();
        let chans = self.doc.scene.channels();
        let master = self.doc.scene.master_id();
        let mut changes: Vec<(PuckId, f32)> = vec![];
        let mut toggles: Vec<PuckId> = vec![];
        let mut solos: Vec<PuckId> = vec![];
        for id in chans.iter().copied().chain(master) {
            let Some(p) = self.doc.scene.puck(id) else { continue };
            let is_master = p.ty == "master";
            let name = if is_master { "Master".to_string() } else { se::label_of(p) };
            let mut v = if is_master { self.doc.scene.master.b } else { p.level };
            let max = if is_master { 1.0 } else { 1.2 };
            let name_w = mixer_name_width(ui.available_width());
            ui.horizontal(|ui| {
                let c = crate::table::draw::rgb(se::color_of(p));
                ui.colored_label(c, "●");
                ui.add_sized([name_w, 18.0], egui::Label::new(name).truncate());
                if !is_master {
                    let mut m = p.mute;
                    if ui.toggle_value(&mut m, "M").on_hover_text(tr("Stumm")).changed() { toggles.push(id); }
                    if se::kind(p) == se::Kind::Source && ui.selectable_label(self.table.solo == Some(id), "S").on_hover_text("Solo").clicked() { solos.push(id); }
                }
                let lvl = self.engine.handle().map(|h| h.puck_level(id)).unwrap_or(0.0);
                let sp = ui.spacing().item_spacing.x;
                ui.spacing_mut().slider_width = mixer_slider_width(ui.available_width(), sp);
                if ui.add(egui::Slider::new(&mut v, 0.0..=max).show_value(false)).changed() { changes.push((id, v)); }
                let (rect, _) = ui.allocate_exact_size(vec2(36.0, 6.0), Sense::hover());
                ui.painter().rect_filled(rect, 2.0, Color32::from_gray(30));
                ui.painter().rect_filled(egui::Rect::from_min_size(rect.min, vec2(rect.width() * crate::panels::transport::meter_frac(lvl), rect.height())), 2.0, Color32::from_rgb(90, 220, 140));
            });
        }
        for (id, v) in changes {
            let which = if self.doc.scene.puck(id).map(|p| p.ty == "master").unwrap_or(false) { Param::B } else { Param::Level };
            set_knob(&mut self.doc, id, which, v);
            self.doc.commit_key(&tr("Pegel"), Some(&format!("mix:{id}")));
        }
        for id in toggles { self.doc.scene.toggle_mute(id); self.doc.commit(&format!("{} {}", name_of(&self.doc, id), tr("stumm/laut"))); }
        for id in solos { self.table.solo = if self.table.solo == Some(id) { None } else { Some(id) }; self.doc.sync.full = true; self.doc.rev += 1; }
        if self.doc.scene.pucks.len() <= 1 { hint(ui, "Noch keine Kanäle."); }
    }

    // ------------------------------------------------------------------ Szenen
    fn ui_scenes(&mut self, ui: &mut Ui) {
        ui.heading(tr("Szenen"));
        if crate::i18n::key_hints() { dim(ui, &tr("Tasten 1–8 rufen eine Szene ab, Umschalt+1–8 speichert sie.")); }
        ui.horizontal(|ui| {
            ui.label(tr("Überblenden"));
            let mut f = self.side.fade_idx;
            egui::ComboBox::from_id_salt("fade").selected_text(if FADES[f] == 0 { tr("sofort").into_owned() } else { format!("{} {}", FADES[f], tr("Takt(e)")) }).show_ui(ui, |ui| {
                for (i, n) in FADES.iter().enumerate() { ui.selectable_value(&mut f, i, if *n == 0 { tr("sofort").into_owned() } else { format!("{} {}", n, tr("Takt(e)")) }); }
            });
            self.side.fade_idx = f;
        });
        ui.separator();
        let mut acts: Vec<Action> = vec![];
        let mut clear = None;
        let mut rename: Option<(usize, String)> = None;
        for i in 0..8usize {
            let used = self.doc.scene.scenes.slots.get(i).map(|s| s.is_some()).unwrap_or(false);
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("{}", i + 1)).strong());
                match &mut self.side.scene_rename {
                    Some((j, buf)) if *j == i => {
                        let r = ui.add(egui::TextEdit::singleline(buf).desired_width(110.0));
                        if r.lost_focus() { rename = Some((i, buf.clone())); }
                        // only until the focus is there (not every frame: that makes the on-screen keyboard flicker on Android)
                        else if !r.has_focus() { r.request_focus(); }
                    }
                    _ => {
                        let lbl = crate::scene_ext::scene_label(&self.doc.scene.scenes, i);
                        let r = ui.add_sized([110.0, 20.0], egui::Button::new(if used { RichText::new(lbl) } else { RichText::new(tr("leer")).color(Color32::from_gray(120)) }).selected(false));
                        if r.clicked() && used { acts.push(Action::SceneRecall(i as u8)); }
                        if r.double_clicked() && used { self.side.scene_rename = Some((i, crate::scene_ext::scene_label(&self.doc.scene.scenes, i))); }
                        r.on_hover_text(tr("Klick ruft ab, Doppelklick benennt um"));
                    }
                }
                if ui.small_button(tr("Speichern")).clicked() { acts.push(Action::SceneStore(i as u8)); }
                if used && ui.small_button("✕").on_hover_text(tr("Leeren")).clicked() { clear = Some(i); }
            });
        }
        if let Some((i, n)) = rename { self.doc.scene.scenes.rename(i, &n); self.side.scene_rename = None; self.doc.commit(&tr("Szene umbenannt")); }
        if let Some(i) = clear { self.doc.scene.scenes.clear(i); self.doc.commit(&tr("Szene geleert")); }
        self.queue.extend(acts);
        if Feature::Song.allowed(self.settings.level) {
            ui.separator();
            ui.heading(tr("Song"));
            let mut song = self.doc.scene.scenes.song.clone();
            let mut remove = None;
            for (i, s) in song.steps.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    ui.label(format!("{}.", i + 1));
                    egui::ComboBox::from_id_salt(("sg", i)).width(90.0).selected_text(crate::scene_ext::scene_label(&self.doc.scene.scenes, s.slot as usize)).show_ui(ui, |ui| { for k in 0..8u8 { ui.selectable_value(&mut s.slot, k, crate::scene_ext::scene_label(&self.doc.scene.scenes, k as usize)); } });
                    egui::ComboBox::from_id_salt(("sb", i)).width(70.0).selected_text(format!("{} {}", s.bars, tr("Takte"))).show_ui(ui, |ui| { for b in SONG_BARS { ui.selectable_value(&mut s.bars, b, format!("{} {}", b, tr("Takte"))); } });
                    if ui.small_button("✕").clicked() { remove = Some(i); }
                });
            }
            if let Some(i) = remove { song.steps.remove(i); }
            ui.horizontal(|ui| {
                if ui.button(tr("+ Schritt")).clicked() && song.steps.len() < pt_core::scenes::SONG_MAX { song.steps.push(pt_core::scenes::SongStep { slot: 0, bars: 4 }); }
                ui.checkbox(&mut song.looped, tr("Schleife"));
            });
            if song != self.doc.scene.scenes.song { self.doc.scene.scenes.song = song; self.doc.commit_key(&tr("Song bearbeitet"), Some("song")); }
            ui.horizontal(|ui| {
                let can = !self.doc.scene.scenes.song.steps.is_empty();
                if ui.add_enabled(can, egui::Button::new(if self.song_playing { tr("Song stoppen") } else { tr("Song abspielen") })).clicked() {
                    self.song_playing = !self.song_playing;
                    self.last_song_bar = -1;
                    if self.song_playing { self.queue.push(Action::Rewind); if !self.engine.playing { self.queue.push(Action::TogglePlay); } self.ev("song_play"); }
                    // "Stop song" also stops playback (not only the progress through the steps)
                    else if self.song_rec { self.stop_song_rec(); self.ev("song_stop"); }
                    else if self.engine.playing { self.queue.push(Action::TogglePlay); self.ev("song_stop"); }
                }
                dim(ui, &format!("{} {}", self.doc.scene.scenes.song.total_bars(), tr("Takte")));
            });
            ui.horizontal(|ui| {
                let can = !self.doc.scene.scenes.song.steps.is_empty() && (!self.song_playing || self.song_rec);
                let label = if self.song_rec { tr("Song-Aufnahme stoppen") } else { tr("Song aufnehmen") };
                if ui.add_enabled(can, egui::Button::new(label)).on_hover_text(tr("Spielt den Song von vorn und nimmt ihn als WAV auf. Ohne Schleife endet die Aufnahme mit dem Song.")).clicked() { self.record_song(); }
            });
        }
    }

    // ------------------------------------------------------------------ Bewegung
    fn ui_motion(&mut self, ui: &mut Ui) {
        ui.heading(tr("Bewegung"));
        dim(ui, &tr("Aufnehmen, dann Regler drehen: die Bewegung läuft als Schleife weiter."));
        ui.horizontal(|ui| {
            let rec = self.side.recording();
            if ui.button(RichText::new(if rec { tr("■ Stopp") } else { tr("● Aufnehmen") }).color(if rec { Color32::from_rgb(255, 90, 90) } else { Color32::WHITE })).clicked() { self.queue.push(Action::RecordMotion); if !rec && !self.engine.playing { self.queue.push(Action::TogglePlay); } }
            let mut b = self.side.motion_bars;
            egui::ComboBox::from_id_salt("mbars").width(70.0).selected_text(format!("{} {}", b, tr("Takt(e)"))).show_ui(ui, |ui| { for x in automation::BARS { ui.selectable_value(&mut b, x, format!("{} {}", x, tr("Takt(e)"))); } });
            self.side.motion_bars = b;
        });
        if let Some(r) = &self.side.rec { let bpm = self.doc.scene.bpm() as f64; let ph = ((self.now - r.start) * bpm / 15.0) as f32 / (r.bars as f32 * 16.0); ui.add(egui::ProgressBar::new(ph.clamp(0.0, 1.0)).text(tr("Aufnahme läuft"))); }
        ui.separator();
        let n = self.doc.scene.auto.len();
        if n == 0 { hint(ui, "Noch keine Bewegungen."); return; }
        let mut del = None;
        let mut on_changes: Vec<(usize, bool)> = vec![];
        for i in 0..n {
            let l = &self.doc.scene.auto[i];
            let title = format!("{} · {}", name_of(&self.doc, l.puck), param_name(l.k));
            ui.horizontal(|ui| {
                if ui.selectable_label(self.side.lane_sel == Some(i), title).clicked() { self.side.lane_sel = if self.side.lane_sel == Some(i) { None } else { Some(i) }; self.win.curve = true; }
                let mut on = l.on;
                if ui.checkbox(&mut on, "").changed() { on_changes.push((i, on)); }
                dim(ui, &format!("{} {}", l.bars, tr("Takt(e)")));
                if ui.small_button("✕").clicked() { del = Some(i); }
            });
        }
        for (i, on) in on_changes { self.doc.scene.auto[i].on = on; self.doc.commit(&tr("Bewegung an/aus")); }
        if let Some(i) = del { self.doc.scene.auto.remove(i); self.side.lane_sel = None; self.doc.commit(&tr("Bewegung gelöscht")); }
        if let Some(i) = self.side.lane_sel.filter(|i| *i < self.doc.scene.auto.len()) {
            ui.separator();
            let mut lane = self.doc.scene.auto[i].clone();
            if lane_editor(ui, &mut lane, self.pos.step as f32) {
                self.doc.scene.auto[i] = lane;
                self.doc.commit_key(&tr("Kurve bearbeitet"), Some(&format!("curve{i}")));
            }
            dim(ui, &crate::i18n::tr_k("Klick fügt einen Punkt ein, Ziehen verschiebt, Rechtsklick löscht.", "Tippen fügt einen Punkt ein, Ziehen verschiebt."));
        }
    }

    // ------------------------------------------------------------------ MIDI
    fn ui_midi(&mut self, ui: &mut Ui) {
        ui.heading("MIDI");
        let lvl = self.settings.level;
        if self.hub.as_ref().is_some_and(|h| h.learning()) {
            ui.horizontal(|ui| {
                ui.colored_label(Color32::from_rgb(255, 190, 90), tr("Warte auf den Controller …"));
                if ui.small_button(tr("Abbrechen")).clicked() { if let Some(h) = &self.hub { h.cancel_learn(); } }
            });
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
        }
        match (&self.hub, &self.engine.error) {
            (None, Some(_)) => { ui.colored_label(Color32::from_rgb(255, 190, 90), tr("Kein Audio-Gerät: MIDI-Eingabe ist aus.")); }
            (Some(h), _) => { let c = h.connected(); if c.is_empty() { dim(ui, &tr("Kein MIDI-Eingang verbunden (Einstellungen → MIDI).")); } else { dim(ui, &format!("{}: {}", tr("Verbunden"), c.join(", "))); } }
            _ => {}
        }
        if crate::i18n::key_hints() { ui.checkbox(&mut self.settings.midi.computer_piano, tr("Computer-Klavier (A W S E D F …)")).on_hover_text(tr("Belegt die Buchstabentasten mit Noten.")); }
        if crate::i18n::key_hints() && self.settings.midi.computer_piano {
            let target = self.settings.midi.keyboard_target;
            egui::ComboBox::from_id_salt("kbt").selected_text(target.map(|t| name_of(&self.doc, t)).unwrap_or_else(|| tr("gewählter Puck").into_owned())).show_ui(ui, |ui| {
                if ui.selectable_label(target.is_none(), tr("gewählter Puck")).clicked() { self.settings.midi.keyboard_target = None; }
                for id in self.doc.scene.channels() { if ui.selectable_label(target == Some(id), name_of(&self.doc, id)).clicked() { self.settings.midi.keyboard_target = Some(id); } }
            });
        }
        ui.separator();
        self.ui_play_aids(ui);
        ui.separator();
        ui.label(RichText::new(tr("Regler-Zuweisungen")).strong());
        let mut remove = None;
        for (i, k) in self.doc.scene.midi.knobs.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.label(format!("Kanal {} · CC {} → {} · {}", k.ch + 1, k.cc, name_of(&self.doc, k.puck), param_name(k.k)));
                if ui.small_button("✕").clicked() { remove = Some(i); }
            });
        }
        if let Some(i) = remove { self.doc.scene.midi.knobs.remove(i); self.doc.commit(&tr("MIDI-Zuweisung entfernt")); }
        ui.horizontal_wrapped(|ui| {
            let ids = self.doc.scene.channels();
            let sel = self.side.midi_puck.filter(|i| self.doc.scene.puck(*i).is_some()).or(ids.first().copied());
            egui::ComboBox::from_id_salt("mpuck").width(110.0).selected_text(sel.map(|i| name_of(&self.doc, i)).unwrap_or_default()).show_ui(ui, |ui| { for id in &ids { if ui.selectable_label(sel == Some(*id), name_of(&self.doc, *id)).clicked() { self.side.midi_puck = Some(*id); } } });
            egui::ComboBox::from_id_salt("mparam").width(110.0).selected_text(param_name(param_of_idx(self.side.midi_param))).show_ui(ui, |ui| { for i in 0..4u8 { ui.selectable_value(&mut self.side.midi_param, i, param_name(param_of_idx(i))); } });
            ui.add(egui::DragValue::new(&mut self.side.midi_ch).range(0..=15).prefix(format!("{} ", tr("Kanal"))).custom_formatter(|v, _| format!("{}", v as i32 + 1)));
            ui.add(egui::DragValue::new(&mut self.side.midi_cc).range(0..=119).prefix("CC "));
            if ui.add_enabled(self.hub.is_some(), egui::Button::new(tr("Lernen"))).on_hover_text(tr("Dann am Controller drehen: der nächste Regler wird zugewiesen.")).clicked() {
                if let (Some(p), Some(h)) = (sel, &self.hub) { h.learn_knob(p, param_of_idx(self.side.midi_param)); }
            }
            if ui.button(tr("Zuweisen")).clicked() {
                if let Some(p) = sel { if self.doc.scene.midi.bind(MidiKnob { ch: self.side.midi_ch, cc: self.side.midi_cc, puck: p, k: param_of_idx(self.side.midi_param) }) { self.doc.commit(&tr("MIDI-Regler zugewiesen")); self.ev("midi_map"); } }
            }
        });
        if Feature::MidiExpert.allowed(lvl) {
            ui.separator();
            ui.label(RichText::new(tr("Tasten-Aktionen")).strong());
            let mut rm = None;
            for (i, a) in self.doc.scene.midi.acts.iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.label(format!("{} {} · {} → {}", if a.kind == MsgKind::Note { tr("Note") } else { tr("CC") }, a.key, a.ch + 1, action_name(a.action)));
                    if ui.small_button("✕").clicked() { rm = Some(i); }
                });
            }
            if let Some(i) = rm { self.doc.scene.midi.acts.remove(i); self.doc.commit(&tr("MIDI-Aktion entfernt")); }
            ui.horizontal_wrapped(|ui| {
                let acts = midi_actions(self.side.midi_arg);
                egui::ComboBox::from_id_salt("mact").width(130.0).selected_text(action_name(acts[(self.side.midi_act as usize).min(acts.len() - 1)])).show_ui(ui, |ui| { for (i, a) in acts.iter().enumerate() { ui.selectable_value(&mut self.side.midi_act, i as u8, action_name(*a)); } });
                ui.add(egui::DragValue::new(&mut self.side.midi_arg).range(0..=11).prefix(format!("{} ", tr("Arg"))));
                ui.checkbox(&mut self.side.midi_kind_note, tr("Note"));
                ui.add(egui::DragValue::new(&mut self.side.midi_key).range(0..=127).prefix(format!("{} ", tr("Nr"))));
                if ui.add_enabled(self.hub.is_some(), egui::Button::new(tr("Lernen"))).on_hover_text(tr("Dann eine Taste am Controller drücken.")).clicked() {
                    let acts = midi_actions(self.side.midi_arg);
                    let action = acts[(self.side.midi_act as usize).min(acts.len() - 1)];
                    let puck = if action.needs_puck() { self.table.single() } else { None };
                    if let Some(h) = &self.hub { h.learn_action(action, puck); }
                }
                if ui.button(tr("Zuweisen")).clicked() {
                    let acts = midi_actions(self.side.midi_arg);
                    let action = acts[(self.side.midi_act as usize).min(acts.len() - 1)];
                    let puck = if action.needs_puck() { self.table.single() } else { None };
                    if self.doc.scene.midi.bind_action(MidiActBinding { kind: if self.side.midi_kind_note { MsgKind::Note } else { MsgKind::Cc }, ch: self.side.midi_ch, key: self.side.midi_key, action, puck }) { self.doc.commit(&tr("MIDI-Aktion zugewiesen")); }
                }
            });
        }
        ui.separator();
        ui.label(RichText::new(tr("Folge-Regler (Controller dreht den gewählten Puck)")).strong());
        let labels = [tr("Hauptregler"), tr("Zweiter Regler"), tr("Dritter Regler"), tr("Pegel")];
        for (i, l) in labels.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.label(l.as_ref());
                let mut on = self.settings.midi.follow_ccs[i].is_some();
                let mut cc = self.settings.midi.follow_ccs[i].unwrap_or(70 + i as u8);
                if ui.checkbox(&mut on, "").changed() || ui.add_enabled(on, egui::DragValue::new(&mut cc).range(0..=119).prefix("CC ")).changed() { self.settings.midi.follow_ccs[i] = if on { Some(cc) } else { None }; self.settings_dirty = true; }
            });
        }
        ui.separator();
        ui.checkbox(&mut self.settings.midi.clock_follow, tr("MIDI-Takt folgen"));
        ui.checkbox(&mut self.settings.midi.clock_send, tr("MIDI-Takt senden"));
        ui.checkbox(&mut self.settings.midi.notes_send, tr("Noten ausgeben"));
        ui.checkbox(&mut self.settings.midi.program_change_scenes, tr("Programmwechsel ruft Szenen ab"));
        dim(ui, &tr("MIDI-Geräte stellst du unter Einstellungen → MIDI ein."));
    }

    /// Spielhilfen: Modus (Normal, Halten, Arpeggio), Akkord-Modus, Notenaufnahme
    fn ui_play_aids(&mut self, ui: &mut Ui) {
        use crate::play::{ArpDir, ArpRate, ChordShape, PlayMode};
        ui.label(RichText::new(tr("Spielhilfen")).strong());
        let m = &mut self.settings.midi;
        let mut changed = false;
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("Modus"));
            for (v, n) in [(PlayMode::Normal, "Normal"), (PlayMode::Latch, "Halten"), (PlayMode::Arp, "Arpeggio")] { changed |= ui.selectable_value(&mut m.play_mode, v, tr(n)).changed(); }
        });
        if m.play_mode == PlayMode::Arp {
            ui.horizontal_wrapped(|ui| {
                ui.label(tr("Tempo"));
                for r in ArpRate::ALL { changed |= ui.selectable_value(&mut m.arp_rate, r, r.name()).changed(); }
                egui::ComboBox::from_id_salt("arpdir").width(90.0).selected_text(match m.arp_dir { ArpDir::Up => tr("aufwärts"), ArpDir::Down => tr("abwärts"), ArpDir::UpDown => tr("auf und ab"), ArpDir::Random => tr("zufällig") }).show_ui(ui, |ui| {
                    for (v, n) in [(ArpDir::Up, "aufwärts"), (ArpDir::Down, "abwärts"), (ArpDir::UpDown, "auf und ab"), (ArpDir::Random, "zufällig")] { changed |= ui.selectable_value(&mut m.arp_dir, v, tr(n)).changed(); }
                });
            });
        }
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("Akkord"));
            egui::ComboBox::from_id_salt("chordshape").width(110.0).selected_text(tr(m.chord_shape.name())).show_ui(ui, |ui| { for c in ChordShape::ALL { changed |= ui.selectable_value(&mut m.chord_shape, c, tr(c.name())).changed(); } });
            if let Some(c) = &self.chord_label { ui.label(RichText::new(c).strong().color(Color32::from_rgb(120, 200, 255))); }
        });
        if changed { self.settings_dirty = true; }
        let rec = self.note_rec.is_some();
        ui.horizontal_wrapped(|ui| {
            let b = egui::Button::new(RichText::new(if rec { tr("■ Aufnahme beenden") } else { tr("● Noten aufnehmen") }).color(if rec { Color32::from_rgb(255, 90, 90) } else { ui.visuals().text_color() }));
            if ui.add_enabled(self.hub.is_some(), b).on_hover_text(tr("Schreibt gespielte Töne ins Muster: bei laufendem Takt auf den klingenden Schritt, sonst Schritt für Schritt (← →).")).clicked() { self.queue.push(Action::NoteRecord); }
            if ui.checkbox(&mut self.settings.midi.rec_clear, tr("Muster zuerst leeren")).changed() { self.settings_dirty = true; }
        });
        if let Some(r) = &self.note_rec {
            let txt = if self.pos.playing { format!("{} · {} {}", tr("Aufnahme läuft"), r.count, tr("Töne")) } else { format!("{} · {} {} · {} {}", tr("Schritt-Eingabe"), tr("Schritt"), r.pos + 1, r.count, tr("Töne")) };
            ui.label(RichText::new(txt).color(Color32::from_rgb(255, 120, 120)));
        }
    }

    // ------------------------------------------------------------------ Verlauf
    fn ui_history(&mut self, ui: &mut Ui) {
        ui.heading(tr("Verlauf"));
        dim(ui, &tr("Klick springt zu diesem Stand (Strg+Z / Strg+Y bleiben möglich)."));
        let cur = self.doc.history.cursor();
        let labels: Vec<String> = self.doc.history.entries().iter().map(|e| e.label.clone()).collect();
        let mut jump = None;
        for (i, l) in labels.iter().enumerate().rev() {
            if ui.selectable_label(i == cur, format!("{:>3}  {}", i, l)).clicked() { jump = Some(i); }
        }
        if let Some(i) = jump { if self.doc.jump(i) { self.table.prune(&self.doc.scene); } }
    }
}

pub fn midi_actions(arg: u8) -> Vec<MidiAction> {
    vec![MidiAction::Play, MidiAction::Rewind, MidiAction::Scene(arg.min(7)), MidiAction::SceneNext, MidiAction::ScenePrev, MidiAction::Mute, MidiAction::Solo,
         MidiAction::Bus((arg + 1).clamp(1, 9)), MidiAction::Undo, MidiAction::Redo, MidiAction::Rec, MidiAction::Tap, MidiAction::Key(arg.min(11)), MidiAction::Limiter]
}
pub fn action_name(a: MidiAction) -> String {
    match a {
        MidiAction::Play => tr("Start/Pause").into_owned(), MidiAction::Rewind => tr("Zum Anfang").into_owned(), MidiAction::Scene(n) => format!("{} {}", tr("Szene"), n + 1),
        MidiAction::SceneNext => tr("Nächste Szene").into_owned(), MidiAction::ScenePrev => tr("Vorige Szene").into_owned(), MidiAction::Mute => tr("Stumm").into_owned(),
        MidiAction::Solo => "Solo".into(), MidiAction::Bus(n) => if n == 1 { "Master stumm".into() } else { format!("{} {}", tr("Slave"), n) },
        MidiAction::Undo => tr("Rückgängig").into_owned(), MidiAction::Redo => tr("Wiederholen").into_owned(), MidiAction::Rec => tr("Aufnahme").into_owned(),
        MidiAction::Tap => tr("Tempo tippen").into_owned(), MidiAction::Key(n) => format!("{} {}", tr("Tonart"), crate::i18n::note_names()[(n % 12) as usize]), MidiAction::Limiter => tr("Begrenzer").into_owned(),
    }
}

/// curve editor of a motion. Returns true if something changed.
pub fn lane_editor(ui: &mut Ui, lane: &mut AutoLane, play_step: f32) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width().max(200.0), 120.0), Sense::click_and_drag());
    let len = lane.len_steps().max(1.0);
    let hi = lane.k.hi();
    let to_s = |t: f32, v: f32| pos2(rect.left() + 6.0 + (rect.width() - 12.0) * (t / len), rect.bottom() - 6.0 - (rect.height() - 12.0) * (v / hi));
    let from_s = |p: egui::Pos2| ((((p.x - rect.left() - 6.0) / (rect.width() - 12.0)) * len).clamp(0.0, len), (((rect.bottom() - 6.0 - p.y) / (rect.height() - 12.0)) * hi).clamp(0.0, hi));
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 6.0, Color32::from_rgb(0x0c, 0x10, 0x18));
    for b in 0..=(lane.bars as usize * 4) { let x = to_s(b as f32 * 4.0, 0.0).x; p.line_segment([pos2(x, rect.top()), pos2(x, rect.bottom())], Stroke::new(if b % 4 == 0 { 1.0 } else { 0.5 }, Color32::from_white_alpha(if b % 4 == 0 { 40 } else { 18 }))); }
    let line: Vec<egui::Pos2> = lane.pts.iter().map(|q| to_s(q.t, q.v)).collect();
    if line.len() >= 2 { p.add(egui::Shape::line(line.clone(), Stroke::new(2.0, Color32::from_rgb(0x7c, 0xe0, 0xff)))); }
    for q in &line { p.circle_filled(*q, 4.0, Color32::from_rgb(0xff, 0xd4, 0x6b)); }
    let ph = (play_step.rem_euclid(len)).clamp(0.0, len);
    p.line_segment([to_s(ph, 0.0), to_s(ph, hi)], Stroke::new(1.0, Color32::from_white_alpha(120)));
    let mut changed = false;
    let id = resp.id.with("drag");
    let near = |pos: egui::Pos2| line.iter().position(|q| q.distance(pos) < 9.0);
    if resp.drag_started() { if let Some(pos) = resp.interact_pointer_pos() { if let Some(i) = near(pos) { ui.data_mut(|d| d.insert_temp(id, i)); } } }
    if resp.dragged() {
        if let (Some(pos), Some(i)) = (resp.interact_pointer_pos(), ui.data(|d| d.get_temp::<usize>(id))) {
            let (t, v) = from_s(pos);
            let lo_t = if i > 0 { lane.pts[i - 1].t } else { 0.0 };
            let hi_t = if i + 1 < lane.pts.len() { lane.pts[i + 1].t } else { len };
            lane.pts[i].t = t.clamp(lo_t, hi_t); lane.pts[i].v = v; changed = true;
        }
    }
    if resp.clicked() { if let Some(pos) = resp.interact_pointer_pos() { if near(pos).is_none() && lane.pts.len() < automation::MAX_PTS { let (t, v) = from_s(pos); let at = lane.pts.iter().position(|q| q.t > t).unwrap_or(lane.pts.len()); lane.pts.insert(at, AutoPoint::new(t, v)); changed = true; } } }
    if resp.secondary_clicked() { if let Some(pos) = resp.interact_pointer_pos() { if let Some(i) = near(pos) { if lane.pts.len() > 2 { lane.pts.remove(i); changed = true; } } } }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    /// tab bar on tablets: the hide button never lies over a tab, all tabs stay reachable (space or scrolling)
    fn rail_layout(w: f32, h: f32, ppp: f32, touch: bool, lvl: Level) -> RailLayout {
        let ctx = egui::Context::default();
        let mut last = RailLayout::default();
        for k in 0..4 {
            let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(pos2(0.0, 0.0), vec2(w / ppp, h / ppp))), time: Some(1.0 + k as f64 * 0.05), ..Default::default() };
            ctx.set_pixels_per_point(ppp);
            let fo = ctx.run_ui(raw, |ui| {
                crate::theme::begin_frame(ui.ctx(), false, touch, None);
                // top and puck bars as in the screenshot of the tablet (menu + toolbar, expanded puck bar), below it the right side bar
                egui::Panel::top("t").exact_size(if touch { 131.0 } else { 90.0 }).show(ui, |_| {});
                egui::Panel::bottom("b").exact_size(if h / ppp < 560.0 { 98.0 } else if touch { 210.0 } else { 170.0 }).show(ui, |_| {});
                egui::Panel::right("side").exact_size(330.0).show(ui, |ui| { last = side_rail(ui, lvl, "inspector").layout; });
            });
            fo.drop_without_applying_deltas();
        }
        last
    }
    fn check_rail(name: &str, l: &RailLayout, expect_all_visible: Option<bool>) {
        assert!(!l.tabs.is_empty(), "{name}: keine Reiter");
        let btn = l.collapse_btn;
        assert!(btn.width() > 10.0 && btn.height() > 10.0, "{name}: Ausblende-Knopf fehlt: {btn:?}");
        // button below the scroll area, no overlap with a tab (not even in the scroll content: the area clips)
        assert!(btn.min.y >= l.viewport.max.y - 0.5, "{name}: Ausblende-Knopf {btn:?} ragt in den Reiter-Ausschnitt {:?}", l.viewport);
        for (id, r) in &l.tabs {
            let shown = r.intersect(l.viewport);
            if shown.is_positive() { assert!(!shown.intersects(btn), "{name}: Reiter {id} überlappt den Ausblende-Knopf"); }
        }
        for w in l.tabs.windows(2) { assert!(w[0].1.max.y <= w[1].1.min.y + 0.01, "{name}: Reiter {} und {} überlappen", w[0].0, w[1].0); }
        let fits = l.content_h <= l.viewport.height() + 1.0;
        if let Some(all) = expect_all_visible { assert_eq!(fits, all, "{name}: Platzbedarf {} gegen Ausschnitt {}", l.content_h, l.viewport.height()); }
        // tabs are not cut off if everything fits
        if fits { for (id, r) in &l.tabs { assert!(l.viewport.contains_rect(*r), "{name}: Reiter {id} ragt aus dem Ausschnitt ({r:?} / {:?})", l.viewport); } }
    }
    #[test] fn rail_never_overlaps_collapse_button() {
        // (width, height) in pixels, pixel density: like tablets in portrait and landscape (Android: touch on)
        let cases: [(&str, f32, f32, f32, bool); 8] = [
            ("Screenshot-Tablet 2000x1200 @1.45", 2000.0, 1200.0, 1.45, true),
            ("800x1280 @1.5", 800.0, 1280.0, 1.5, true),
            ("1280x800 @1.5 (Querformat)", 1280.0, 800.0, 1.5, true),
            ("1200x800 @1.0", 1200.0, 800.0, 1.0, true),
            ("1600x2560 @2.0", 1600.0, 2560.0, 2.0, true),
            ("2560x1600 @2.0", 2560.0, 1600.0, 2.0, true),
            ("Handy quer 1600x720 @2.0 (Puck-Leiste zu)", 1600.0, 720.0, 2.0, true),
            ("Desktop 1280x720", 1280.0, 720.0, 1.0, false),
        ];
        for (name, w, h, ppp, touch) in cases {
            let l = rail_layout(w, h, ppp, touch, Level::Expert);
            check_rail(name, &l, None);
        }
        // very low windows: scrolling needed, but nothing overlaps
        let l = rail_layout(1280.0, 640.0, 1.0, true, Level::Expert);
        check_rail("sehr niedrig", &l, Some(false));
        // the case from the screenshot: before, the button overlapped the history tab; now everything fits without scrolling
        let l = rail_layout(2000.0, 1200.0, 1.45, true, Level::Expert);
        assert!(l.tabs.iter().any(|(id, _)| *id == "history"));
        check_rail("Screenshot", &l, Some(true));
    }
    /// area left of the tab bar as `ui_side` has it after `side_rail` and `confine_to_content`: (tab bar, clip, content area, panel)
    fn content_area(w: f32, h: f32, ppp: f32, touch: bool, lvl: Level, panel_w: f32, confine: bool) -> (egui::Rect, egui::Rect, egui::Rect, egui::Rect) {
        let ctx = egui::Context::default();
        let mut last = (egui::Rect::NOTHING, egui::Rect::NOTHING, egui::Rect::NOTHING, egui::Rect::NOTHING);
        for k in 0..4 {
            let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(pos2(0.0, 0.0), vec2(w / ppp, h / ppp))), time: Some(1.0 + k as f64 * 0.05), ..Default::default() };
            ctx.set_pixels_per_point(ppp);
            let fo = ctx.run_ui(raw, |ui| {
                crate::theme::begin_frame(ui.ctx(), false, touch, None);
                egui::Panel::top("t").exact_size(if touch { 131.0 } else { 90.0 }).show(ui, |_| {});
                egui::Panel::bottom("b").exact_size(if touch { 210.0 } else { 170.0 }).show(ui, |_| {});
                egui::Panel::right("side").frame(crate::theme::side_frame(ui.ctx(), None)).exact_size(panel_w).show(ui, |ui| {
                    last.3 = ui.max_rect();
                    let rail = side_rail(ui, lvl, "mixer").layout;
                    let avail = if confine { confine_to_content(ui) } else { ui.available_rect_before_wrap() };
                    // a content that is far too wide (like the mixer row used to be): it may only be drawn clipped
                    egui::ScrollArea::vertical().id_salt("t").auto_shrink([false, false]).show(ui, |ui| {
                        ui.horizontal(|ui| { ui.allocate_exact_size(vec2(2000.0, 10.0), Sense::hover()); last.1 = ui.clip_rect(); });
                    });
                    last.0 = rail.rail; last.2 = avail;
                });
            });
            fo.drop_without_applying_deltas();
        }
        last
    }
    /// every tab content (puck, mixer, scenes, motion, MIDI, lessons, history) runs through `ui_side` with `confine_to_content`:
    /// its drawing area and clip end left of the tab bar, even with too wide content, at every size and density.
    #[test] fn tab_content_never_reaches_into_rail() {
        let cases: [(&str, f32, f32, f32, bool, f32); 9] = [
            ("Screenshot-Tablet 2000x1200 @1.45", 2000.0, 1200.0, 1.45, true, 465.0),
            ("Galaxy Tab A7 quer 2000x1200 @1.45 schmal", 2000.0, 1200.0, 1.45, true, 280.0),
            ("800x1280 @1.5", 800.0, 1280.0, 1.5, true, 330.0),
            ("1280x800 @1.5", 1280.0, 800.0, 1.5, true, 330.0),
            ("1200x800 @1.0", 1200.0, 800.0, 1.0, true, 300.0),
            ("1600x2560 @2.0", 1600.0, 2560.0, 2.0, true, 330.0),
            ("2560x1600 @2.0", 2560.0, 1600.0, 2.0, true, 380.0),
            ("Desktop 1280x720", 1280.0, 720.0, 1.0, false, 330.0),
            ("Desktop 1920x1080 breit", 1920.0, 1080.0, 1.0, false, 560.0),
        ];
        for lvl in [Level::Beginner, Level::Advanced, Level::Expert] {
            for (name, w, h, ppp, touch, pw) in cases {
                let (rail, clip, avail, panel) = content_area(w, h, ppp, touch, lvl, pw, true);
                assert!(rail.width() > 30.0 && panel.expand(1.0).contains_rect(rail), "{name}: Reiterleiste {rail:?} nicht in der Fläche des Panels {panel:?}");
                assert!(avail.max.x <= rail.min.x + 0.5, "{name}: Inhaltsfläche {avail:?} reicht in die Reiterleiste {rail:?}");
                assert!(clip.max.x <= rail.min.x + 0.5, "{name}: Beschneidung {clip:?} reicht in die Reiterleiste {rail:?} (zu breiter Inhalt würde über den Reitern gezeichnet)");
                assert!(clip.min.x >= panel.min.x - 0.5, "{name}: Beschneidung {clip:?} beginnt links vom Panel {panel:?}");
            }
        }
    }
    /// control test: without `confine_to_content` a too wide content really does reach into the tab bar (that was the bug in the mixer)
    #[test] fn without_confinement_the_test_would_catch_the_overlap() {
        let (rail, clip, _, _) = content_area(2000.0, 1200.0, 1.45, true, Level::Expert, 465.0, false);
        assert!(clip.max.x > rail.min.x + 5.0, "Gegenprobe: Beschneidung {clip:?} endet schon vor der Reiterleiste {rail:?}");
    }
    #[test] fn mixer_row_fits_in_the_space_left_of_the_rail() {
        // area for name, M, S, control and level meter: the control width always leaves room for the meter as long as there is room at all
        for sp in [6.0f32, 8.0] {
            let mut rem = 70.0;
            while rem <= 700.0 {
                let w = mixer_slider_width(rem, sp);
                if rem >= MIXER_METER_W + 2.0 * sp + 24.0 { assert!(w + MIXER_METER_W + 2.0 * sp <= rem + 0.001, "Rest {rem} pt: Regler {w} + Anzeige läuft über"); }
                assert!((24.0..=260.0).contains(&w));
                rem += 3.5;
            }
        }
        assert!(mixer_name_width(120.0) >= 40.0 && mixer_name_width(900.0) <= 86.0);
        // the tablet from the screenshot: name 86 pt, afterwards a usable control (> 100 pt) remains
        assert!(mixer_slider_width(465.0 - 50.0 - 46.0 - 14.0 - 86.0 - 2.0 * 40.0 - 24.0, 8.0) > 100.0);
    }
    #[test] fn param_roundtrip() { for i in 0..5u8 { assert_eq!(param_idx(param_of_idx(i)), i); } }
    #[test] fn midi_action_names_unique() {
        let names: Vec<String> = midi_actions(2).into_iter().map(action_name).collect();
        let mut s = names.clone(); s.sort(); s.dedup();
        assert_eq!(s.len(), names.len());
        assert!(midi_actions(99).into_iter().all(|a| a.valid()));
    }
    #[test] fn motion_records_a_lane() {
        let mut doc = Doc::new(pt_core::Scene::default());
        let id = se::add_puck(&mut doc.scene, "kick", 100.0, 0.0).unwrap();
        let mut s = SideState::default();
        s.motion_toggle(&mut doc, 0.0);
        let pos = pt_audio::device::Position::default();
        s.tick_motion(&mut doc, &pos, 0.01, true);
        for (i, v) in [0.2f32, 0.4, 0.6, 0.8].iter().enumerate() { doc.scene.puck_mut(id).unwrap().a = *v; s.tick_motion(&mut doc, &pos, 0.2 + i as f64 * 0.3, true); }
        s.finish_motion(&mut doc);
        assert_eq!(doc.scene.auto.len(), 1);
        assert_eq!(doc.scene.auto[0].k, Param::A);
        assert!(doc.scene.auto[0].pts.len() >= 2);
    }
}
