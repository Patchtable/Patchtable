//! Inspector: controls a/b/c, level, output, rhythm (step grid, dice), note roll, envelope, step properties,
//! properties (name, colour, group, MIDI channel, mod matrix, sidechain, ducking, sound variants), sample and VST selection.
use super::{dim, hint, knob, range_knob, section};
use crate::actions::Action;
use crate::app::App;
use crate::doc::Doc;
use crate::i18n::tr;
use crate::level::{Feature, Level};
use crate::scene_ext as se;
use crate::table::fmt;
use crate::table::view::set_knob;
use crate::variants;
use egui::{vec2, Color32, RichText, Sense, Stroke, StrokeKind, Ui};
use pt_core::automation::Param;
use pt_core::edit::{Rng, StepFlag};
use pt_core::world::Dest;
use pt_core::{catalog, PuckId, Target};
use serde_json::json;
use std::collections::HashMap;

pub mod sample_editor;
pub mod vst_editor;

#[derive(Default)]
pub struct InspState {
    /// chosen sub-tab of the inspector (0 sound, 1 rhythm, 2 output, 3 more)
    pub sub: u8,
    pub step_sel: usize,
    pub note_sel: usize,
    pub rng_seed: u64,
    pub wave_cache: HashMap<String, Vec<(f32, f32)>>,
    pub vst_list: Vec<pt_vst::PluginInfo>,
    pub vst_scanned: bool,
    pub vst_filter: String,
    pub vst_all: bool,
    pub vst_param_filter: String,
    pub vst_params: vst_editor::ParamCache,
    pub vst_job: Option<vst_editor::ScanJob>,
    /// pucks whose plugin editor window is open (mirrored from `App::editors`)
    pub vst_editor_open: Vec<PuckId>,
    pub name_buf: Option<(PuckId, String)>,
    /// sample editor: waveform cache, visible section, cut detection, undo steps, held pre-listen note
    pub wave: sample_editor::WaveCache,
    pub wave_zoom: (f32, f32),
    pub onset_key: String,
    pub onset_sample: Option<pt_audio::sampler::Sample>,
    pub sample_undo: Vec<sample_editor::SampleUndo>,
    pub aud: Option<(PuckId, u8)>,
    /// layout of the last frame (for tests): fixed height at the top, scroll area
    pub layout: InspLayout,
}

/// division of the puck tab: how much height is fixed at the top and where the scrolling content lies
#[derive(Clone, Copy, Debug)]
pub struct InspLayout { pub compact: bool, pub fixed_h: f32, pub body: egui::Rect }
impl Default for InspLayout { fn default() -> Self { Self { compact: false, fixed_h: 0.0, body: egui::Rect::NOTHING } } }

/// compact header (touch or little height): only the sub-tabs are fixed, name and quick actions scroll along
pub fn inspector_compact(ui: &Ui) -> bool { crate::theme::is_touch(ui.ctx()) || ui.available_height() < 420.0 }

pub struct InspCtx<'a> {
    pub doc: &'a mut Doc,
    pub st: &'a mut InspState,
    pub level: Level,
    pub queue: &'a mut Vec<Action>,
    pub play_step: Option<i64>,
    pub paths: &'a crate::settings::Paths,
    pub toast: &'a mut Vec<(String, bool)>,
}

fn name_of(doc: &Doc, id: PuckId) -> String { doc.scene.puck(id).map(se::label_of).unwrap_or_default() }

impl App {
    pub fn ui_inspector(&mut self, ui: &mut Ui) {
        let sel = self.table.sorted();
        match sel.len() {
            0 => {
                hint(ui, "Wähle einen Puck, um ihn hier zu bearbeiten.");
                ui.add_space(6.0);
                self.table_overview(ui);
            }
            1 => {} // one puck: `ui_inspector_tab` (fixed header, sub-tabs, scrolling content)
            n => {
                ui.label(RichText::new(format!("{} {}", n, tr("Pucks ausgewählt"))).strong());
                ui.horizontal_wrapped(|ui| {
                    if ui.button(tr("Duplizieren")).clicked() { self.queue.push(Action::Duplicate); }
                    if ui.button(tr("Stumm")).clicked() { self.queue.push(Action::MuteSel); }
                    if ui.button(tr("Löschen")).clicked() { self.queue.push(Action::Delete); }
                    if self.settings.level >= Level::Advanced && ui.button(tr("In die Bank")).clicked() { self.queue.push(Action::SelectionToBank); }
                });
                hint(ui, "Ziehen am Körper verschiebt alle gemeinsam.");
            }
        }
    }

    /// "Puck" tab: with exactly one chosen puck a fixed header with the quick actions, below it sub-tabs
    /// (sound, rhythm, output, more) and scrolling content; otherwise overview or multi-selection.
    pub fn ui_inspector_tab(&mut self, ui: &mut Ui) {
        let sel = self.table.sorted();
        if sel.len() != 1 {
            egui::ScrollArea::vertical().id_salt("insp_multi").auto_shrink([false, false]).show(ui, |ui| self.ui_inspector(ui));
            return;
        }
        let id = sel[0];
        let play_step = if self.engine.playing { Some(self.pos.step) } else { None };
        let mut toast = vec![];
        let mut sub = self.insp.sub;
        let compact = inspector_compact(ui);
        let body_rect;
        let fixed_h;
        {
            let top = ui.cursor().min.y;
            let mut c = InspCtx { doc: &mut self.doc, st: &mut self.insp, level: self.settings.level, queue: &mut self.queue, play_step, paths: &self.settings.paths, toast: &mut toast };
            if !compact { c.header(ui, id); }
            let tabs = c.subtabs(id);
            if !tabs.iter().any(|t| t.0 == sub) { sub = 0; }
            if tabs.len() > 1 {
                if compact {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    // a single row (swipeable sideways), so that room remains at the bottom for the settings
                    egui::ScrollArea::horizontal().id_salt("insp_subtabs").auto_shrink([false, true])
                        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                            for (n, name) in &tabs { if crate::theme::pill_button(ui, &tr(name), sub == *n, None).clicked() { sub = *n; } }
                        });
                    });
                } else {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                        for (n, name) in &tabs { if crate::theme::pill_button(ui, &tr(name), sub == *n, None).clicked() { sub = *n; } }
                    });
                }
            }
            if compact { ui.add_space(2.0); } else { ui.separator(); }
            fixed_h = ui.cursor().min.y - top;
            let area = egui::ScrollArea::vertical().id_salt(("insp", sub)).auto_shrink([false, false]).show(ui, |ui| {
                // narrow screens: name and quick actions scroll along, only the sub-tabs stay fixed
                if compact { c.header(ui, id); }
                c.body(ui, id, sub)
            });
            body_rect = area.inner_rect;
        }
        self.insp.layout = InspLayout { compact, fixed_h, body: body_rect };
        self.insp.sub = sub;
        for (t, err) in toast { if err { self.error(t) } else { self.info(t) } }
    }

    /// without a selection: overview of the table (name, key, notes, count)
    fn table_overview(&mut self, ui: &mut Ui) {
        let mut name = self.doc.scene.name.clone();
        ui.horizontal(|ui| { ui.label(tr("Name")); ui.text_edit_singleline(&mut name); });
        if name != self.doc.scene.name { self.doc.scene.name = name.chars().take(60).collect(); self.doc.commit_key(&tr("Tisch umbenannt"), Some("tname")); }
        dim(ui, &format!("{} {}", self.doc.scene.pucks.len().saturating_sub(1), tr("Pucks")));
        if self.doc.scene.pucks.len() <= 1 { hint(ui, "Ziehe einen Puck aus der Leiste unten auf den Tisch."); }
        if ui.button(tr("Vorlagen-Galerie")).clicked() { self.win.gallery = true; }
    }
}

impl InspCtx<'_> {
    fn commit(&mut self, label: String) { self.doc.commit(&label); }
    fn commit_k(&mut self, label: String, key: String) { self.doc.commit_key(&label, Some(&key)); }

    /// header of the inspector: puck name with a note and the quick actions (does not scroll along)
    pub fn header(&mut self, ui: &mut Ui, id: PuckId) {
        let Some(p) = self.doc.scene.puck(id).cloned() else { return };
        let ty = p.ty.clone();
        let kind = se::kind(&p);
        let color = crate::table::draw::rgb(se::color_of(&p));
        let light = !crate::theme::pal(ui.ctx()).dark;
        let muted = crate::theme::pal(ui.ctx()).muted;
        let is_master = ty == "master";
        crate::theme::card(ui, Some(color), |ui| {
            ui.set_width(ui.available_width());
            // on a light background the puck colour is darkened so that the heading stays legible
            ui.label(RichText::new(se::label_of(&p)).font(crate::theme::font_bold(19.0)).color(crate::theme::on_surface(color, light)));
            if let Some(i) = catalog::info(&ty) { ui.add(egui::Label::new(RichText::new(tr(i.hint.as_deref().unwrap_or("")).as_ref()).color(muted).small()).wrap()); }
        });
        ui.add_space(6.0);
        // quick actions: one style (pills); set switches glow
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            if kind != se::Kind::Master && crate::theme::pill_button(ui, &tr("Stumm"), p.mute, None).clicked() {
                self.doc.scene.toggle_mute(id);
                self.commit(format!("{} {}", name_of(self.doc, id), if !p.mute { tr("stumm") } else { tr("laut") }));
            }
            if kind == se::Kind::Fx && crate::theme::pill_button(ui, "Bypass", p.bypass, None).clicked() { self.doc.scene.toggle_bypass(id); self.commit(format!("{} Bypass", name_of(self.doc, id))); }
            if kind == se::Kind::Source && crate::theme::pill_button(ui, "Solo", false, None).clicked() { self.queue.push(Action::SoloSel); }
            if !is_master && crate::theme::pill_button(ui, &tr("Duplizieren"), false, None).clicked() { self.queue.push(Action::Duplicate); }
            if self.level >= Level::Advanced && !is_master && crate::theme::pill_button(ui, &tr("In die Bank"), false, None).clicked() { self.queue.push(Action::SelectionToBank); }
        });
        ui.add_space(4.0);
    }

    /// sub-tabs of the inspector for this puck: (number, name). 0 sound, 1 rhythm, 2 output, 3 more.
    pub fn subtabs(&self, id: PuckId) -> Vec<(u8, &'static str)> {
        let Some(p) = self.doc.scene.puck(id) else { return vec![] };
        let ty = p.ty.as_str();
        let kind = se::kind(p);
        let mut v = vec![(0u8, "Klang")];
        if catalog::has_pattern(ty) || (catalog::has_notes(ty) && Feature::Notes.allowed(self.level)) { v.push((1, "Rhythmus")); }
        if kind != se::Kind::Master && (kind != se::Kind::Bus || ty == "bus") { v.push((2, if kind == se::Kind::Mod { "Moduliert" } else { "Ausgang" })); }
        if Feature::Props.allowed(self.level) && ty != "master" { v.push((3, "Mehr")); }
        v
    }

    /// content of the inspector for a sub-tab (see `subtabs`)
    pub fn body(&mut self, ui: &mut Ui, id: PuckId, sub: u8) {
        let Some(p) = self.doc.scene.puck(id).cloned() else { return };
        let ty = p.ty.clone();
        let kind = se::kind(&p);
        let color = crate::table::draw::rgb(se::color_of(&p));
        let is_master = ty == "master";
        // ---------------- controls
        if sub == 0 { section(ui, "Regler", true, |ui| {
            let (na, nb, nc) = fmt::names(&ty);
            // main controls a, b (and c if continuous) as a row of rotary knobs; everything else as sliders
            let c_round = nc.is_some() && !variants::c_selects(&ty) && ty != "filter" && ty != "sample";
            let (mut va, mut vb, mut vc) = (p.a, p.b, p.c);
            let (mut ca, mut cb, mut cc) = (false, false, false);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 4.0);
                ca = crate::theme::knob(ui, &tr(&na), &mut va, &fmt::fmt(&p, 'a'), color).changed();
                cb = crate::theme::knob(ui, &tr(&nb), &mut vb, &fmt::fmt(&p, 'b'), color).changed();
                if c_round { if let Some(n) = &nc { cc = crate::theme::knob(ui, &tr(n), &mut vc, &fmt::fmt(&p, 'c'), color).changed(); } }
            });
            if ca { self.set(id, Param::A, va, &na); }
            if cb { self.set(id, Param::B, vb, &nb); }
            if cc { if let Some(n) = &nc { self.set(id, Param::C, vc, n); } }
            if let Some(nc) = nc {
                if variants::c_selects(&ty) {
                    let names: Vec<String> = variants::names(&ty).iter().map(|n| tr(n).into_owned()).collect();
                    let cur = variants::index(&p, &ty, p.c).unwrap_or(0);
                    ui.horizontal(|ui| {
                        ui.add_sized([104.0, 18.0], egui::Label::new(tr("Klangvariante")));
                        let mut pick = cur;
                        egui::ComboBox::from_id_salt("variant").selected_text(names[cur].as_str()).show_ui(ui, |ui| { for (i, n) in names.iter().enumerate() { ui.selectable_value(&mut pick, i, n.as_str()); } });
                        if pick != cur {
                            match variants::pick(&ty, pick) {
                                variants::Pick::C(c) => {
                                    if p.ex.contains_key("var") { self.doc.scene.set_ex(id, "var", None); }
                                    self.set(id, Param::C, c, &tr("Klangvariante"));
                                }
                                // appended variants: only through ex.var; c stays the character control
                                variants::Pick::Var(v) => { self.doc.scene.set_ex(id, "var", Some(json!(v))); self.commit(format!("{}: {}", name_of(self.doc, id), names[pick])); }
                            }
                        }
                    });
                    // remainder of c within the variant: only where the engine evaluates it
                    if let Some(lbl) = variants::rest_label(&ty, cur) {
                        let rest = variants::rest_of(&p, &ty, p.c);
                        let mut v = rest;
                        let txt = format!("{} %", (rest * 100.0).round());
                        if knob(ui, &tr(lbl), &mut v, &txt) {
                            let c = if p.ex.contains_key("var") { v } else { variants::c_from(cur, variants::legacy(&ty), v) };
                            self.set(id, Param::C, c, &tr(lbl));
                        }
                    }
                } else if ty == "filter" {
                    let kinds = fmt::filter_kinds();
                    let cur = pt_audio::fx::filter::filter_kind(p.c);
                    let mut pick = cur;
                    ui.horizontal(|ui| {
                        ui.add_sized([104.0, 18.0], egui::Label::new(nc.as_str()));
                        egui::ComboBox::from_id_salt("filterkind").selected_text(kinds[cur].as_str()).show_ui(ui, |ui| { for (i, n) in kinds.iter().enumerate() { ui.selectable_value(&mut pick, i, n.as_str()); } });
                    });
                    if pick != cur { const MID: [f32; 6] = [0.09, 0.26, 0.42, 0.585, 0.755, 0.92]; self.set(id, Param::C, MID[pick], &nc); }
                } else if ty == "sample" {
                    let modes = fmt::sample_modes();
                    let cur = fmt::sample_mode_index(&p);
                    let mut pick = cur;
                    ui.horizontal(|ui| {
                        ui.add_sized([104.0, 18.0], egui::Label::new(nc.as_str()));
                        egui::ComboBox::from_id_salt("samplemode").selected_text(modes[cur].as_str()).show_ui(ui, |ui| { for (i, n) in modes.iter().enumerate() { ui.selectable_value(&mut pick, i, n.as_str()); } });
                    });
                    if pick != cur {
                        if p.ex.contains_key("sm_mode") { self.doc.scene.set_ex(id, "sm_mode", None); }
                        self.set(id, Param::C, variants::band_center(pick, modes.len()), &nc);
                    }
                }
            }
            if !is_master && kind != se::Kind::Mod {
                let mut v = p.level;
                let t_ = format!("{} %", (v * 100.0).round()); if range_knob(ui, &tr("Pegel"), &mut v, 0.0, 1.2, &t_) { self.set(id, Param::Level, v, &tr("Pegel")); }
            }
        }); }

        // ---------------- variant of the effects and modulators (kind, mode, shape; values are in `ex`)
        if sub == 0 && !variants::fx_choices(&ty).is_empty() {
            section(ui, "Variante", true, |ui| {
                for chc in variants::fx_choices(&ty) {
                    let cur = variants::fx_choice_index(&p, chc);
                    let mut pick = cur;
                    ui.horizontal(|ui| {
                        ui.add_sized([104.0, 18.0], egui::Label::new(tr(chc.label)));
                        egui::ComboBox::from_id_salt(("fxch", chc.key)).selected_text(tr(chc.names[cur]).into_owned()).show_ui(ui, |ui| {
                            for (i, n) in chc.names.iter().enumerate() { ui.selectable_value(&mut pick, i, tr(n).into_owned()); }
                        });
                    });
                    if pick != cur {
                        self.doc.scene.set_ex(id, chc.key, Some(json!(chc.values[pick])));
                        self.doc.live_structure();
                        self.commit(format!("{}: {}", name_of(self.doc, id), tr(chc.names[pick])));
                    }
                }
            });
        }

        // ---------------- Slave key
        if sub == 0 && ty == "bus" {
            section(ui, "Slave", true, |ui| {
                let cur = p.slot.unwrap_or(2);
                let mut pick = cur;
                ui.horizontal(|ui| {
                    ui.add_sized([104.0, 18.0], egui::Label::new(tr("Taste")));
                    egui::ComboBox::from_id_salt("slot").selected_text(format!("{}", cur)).show_ui(ui, |ui| {
                        for k in catalog::BUS_KEYS { if k == cur || self.doc.scene.slot_free(k) { ui.selectable_value(&mut pick, k, format!("{}", k)); } }
                    });
                });
                if pick != cur { if let Some(q) = self.doc.scene.puck_mut(id) { q.slot = Some(pick); } self.commit(format!("{} → {}", tr("Slave-Taste"), pick)); }
                if crate::i18n::key_hints() { dim(ui, &tr("Mit Strg und dieser Zifferntaste wird der Slave stumm geschaltet.")); }
            });
        }

        // ---------------- Ausgang
        if sub == 2 && (kind != se::Kind::Master && kind != se::Kind::Bus || ty == "bus")
            && kind != se::Kind::Master { self.cable_ui(ui, id, &p); }

        // ---------------- Rhythmus
        if sub == 1 {
            if catalog::has_pattern(&ty) { section(ui, "Rhythmus", true, |ui| self.rhythm_ui(ui, id)); }
            if catalog::has_notes(&ty) && crate::level::Feature::Notes.allowed(self.level) { section(ui, "Noten", false, |ui| self.notes_ui(ui, id)); }
            if catalog::step_fx(&ty).is_some() && catalog::has_pattern(&ty) && Feature::Props.allowed(self.level) { section(ui, "Schritt-Eigenschaften", false, |ui| self.step_ui(ui, id)); }
        }
        if sub == 0 {
            if catalog::env_has(&ty) && !catalog::uses_sample(&ty) && crate::level::Feature::Env.allowed(self.level) { section(ui, "Hüllkurve", false, |ui| self.env_ui(ui, id)); }
            if catalog::uses_sample(&ty) { section(ui, "Sample", true, |ui| self.sample_ui(ui, id)); }
            if ty == "granular" { section(ui, "Granular", true, |ui| self.granular_ui(ui, id)); }
            if ty == "vst" { section(ui, "VST3-Plugin", true, |ui| self.vst_ui(ui, id)); }
            if is_master { section(ui, "Tisch", true, |ui| self.master_ui(ui)); }
        }
        if sub == 3 && Feature::Props.allowed(self.level) && !is_master { section(ui, "Eigenschaften", false, |ui| self.props_ui(ui, id)); }
    }

    fn set(&mut self, id: PuckId, which: Param, v: f32, label: &str) {
        set_knob(self.doc, id, which, v);
        let n = name_of(self.doc, id);
        let key = format!("insp:{}:{}", id, which.key());
        let txt = match which { Param::A => fmt::fmt(self.doc.scene.puck(id).unwrap(), 'a'), Param::B => fmt::fmt(self.doc.scene.puck(id).unwrap(), 'b'), Param::C => fmt::fmt(self.doc.scene.puck(id).unwrap(), 'c'), _ => String::new() };
        self.commit_k(format!("{}: {} {}", n, label, txt).trim().to_string(), key);
    }

    // ------------------------------------------------------------ Cable
    fn cable_ui(&mut self, ui: &mut Ui, id: PuckId, p: &pt_core::Puck) {
        let is_mod = se::kind(p) == se::Kind::Mod;
        section(ui, if is_mod { "Moduliert" } else { "Ausgang" }, true, |ui| {
            let targets = self.doc.scene.cable_targets(id);
            let cur_text = match p.to {
                Target::Auto => tr("Automatisch").into_owned(),
                Target::Master => "Master".into(),
                Target::None => tr("Kein Ziel").into_owned(),
                Target::Puck(i) => targets.iter().find(|t| t.dest == Dest::Puck(i)).map(|t| t.label.clone()).unwrap_or_else(|| "?".into()),
            };
            let mut new: Option<Target> = None;
            ui.horizontal(|ui| {
                ui.add_sized([104.0, 18.0], egui::Label::new(tr("Ziel")));
                egui::ComboBox::from_id_salt("cable").selected_text(cur_text).show_ui(ui, |ui| {
                    if ui.selectable_label(p.to == Target::Auto, tr("Automatisch")).clicked() { new = Some(Target::Auto); }
                    if is_mod && ui.selectable_label(p.to == Target::None, tr("Kein Ziel")).clicked() { new = Some(Target::None); }
                    for t in &targets { if ui.selectable_label(p.to == t.dest.to_target(), &t.label).clicked() { new = Some(t.dest.to_target()); } }
                });
            });
            if let Some(t) = new {
                let nm = name_of(self.doc, id);
                if t == Target::Auto { self.doc.scene.unplug(id); } else { self.doc.scene.set_cable(id, t); }
                self.commit(format!("{} → {}", nm, match t { Target::Auto => tr("Automatisch").into_owned(), Target::Master => "Master".into(), Target::None => tr("Kein Ziel").into_owned(), Target::Puck(i) => name_of(self.doc, i) }));
            }
            if self.doc.scene.manual_cables {
                let extra = self.doc.scene.extra_cables(id);
                for d in extra {
                    ui.horizontal(|ui| {
                        let lbl = match d { Dest::Master => "Master".into(), Dest::Puck(i) => name_of(self.doc, i) };
                        ui.label(format!("+ {}", lbl));
                        if ui.small_button("✕").clicked() { self.doc.scene.remove_cable(id, d); self.commit(format!("{} {}", tr("Kabel entfernt:"), lbl)); }
                    });
                }
                let mut add: Option<Dest> = None;
                egui::ComboBox::from_id_salt("addcable").selected_text(tr("Weiteres Kabel …")).show_ui(ui, |ui| {
                    for t in &targets { if ui.selectable_label(false, &t.label).clicked() { add = Some(t.dest); } }
                });
                if let Some(d) = add { if self.doc.scene.add_cable(id, d) { self.commit(tr("Weiteres Kabel").into_owned()); } }
            }
        });
    }

    // ------------------------------------------------------------ Rhythmus
    fn rhythm_ui(&mut self, ui: &mut Ui, id: PuckId) {
        let Some(p) = self.doc.scene.puck(id).cloned() else { return };
        let len = se::pat_len(&p);
        let pat = se::active_pattern(&p).unwrap_or_default();
        let play_i = self.play_step.map(|g| g.rem_euclid(len as i64) as usize);
        self.st.step_sel = self.st.step_sel.min(len.saturating_sub(1));
        let mut toggled: Option<usize> = None;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(2.0, 4.0);
            for (i, on) in pat.iter().enumerate() {
                let (rect, resp) = ui.allocate_exact_size(vec2(17.0, 24.0), Sense::click());
                let col = crate::table::draw::rgb(se::color_of(&p));
                let p_ = ui.painter();
                p_.rect_filled(rect, 3.0, if *on { col.gamma_multiply(0.85) } else { Color32::from_rgb(0x1b, 0x20, 0x2d) });
                if i % 4 == 0 { p_.rect_stroke(rect, 3.0, Stroke::new(1.0, Color32::from_white_alpha(40)), StrokeKind::Inside); }
                if play_i == Some(i) { p_.rect_stroke(rect, 3.0, Stroke::new(1.5, Color32::WHITE), StrokeKind::Inside); }
                if i == self.st.step_sel { p_.rect_stroke(rect.shrink(2.0), 2.0, Stroke::new(1.0, Color32::from_rgb(0x4d, 0x7c, 0xff)), StrokeKind::Inside); }
                if resp.clicked() { toggled = Some(i); }
                resp.on_hover_text(format!("{} {}", tr("Schritt"), i + 1));
            }
        });
        if let Some(i) = toggled {
            self.st.step_sel = i;
            self.doc.scene.toggle_step(id, i, None);
            self.commit_k(format!("{}: {} {}", name_of(self.doc, id), tr("Schritt"), i + 1), format!("steps:{}", id));
        }
        ui.horizontal_wrapped(|ui| {
            if ui.button("⚄").on_hover_text(tr("Zufälliges Muster")).clicked() {
                self.st.rng_seed = self.st.rng_seed.wrapping_add(0x9E37_79B9_7F4A_7C15).wrapping_mul(6364136223846793005).wrapping_add((self.doc.rev + id as u64) | 1);
                let mut rng = Rng::new(self.st.rng_seed);
                self.doc.scene.randomize_steps(id, &mut rng);
                self.commit(format!("{}: {}", name_of(self.doc, id), tr("Würfeln")));
            }
            if ui.button("◀").on_hover_text(tr("Nach links schieben")).clicked() { self.doc.scene.rotate_steps(id, -1); self.commit(format!("{}: {}", name_of(self.doc, id), tr("Muster verschoben"))); }
            if ui.button("▶").on_hover_text(tr("Nach rechts schieben")).clicked() { self.doc.scene.rotate_steps(id, 1); self.commit(format!("{}: {}", name_of(self.doc, id), tr("Muster verschoben"))); }
            if ui.button(tr("Leeren")).clicked() { self.doc.scene.clear_steps(id); self.commit(format!("{}: {}", name_of(self.doc, id), tr("Muster geleert"))); }
            if p.steps.is_some() && ui.button(tr("Automatisch")).on_hover_text(tr("Zurück zum Muster aus dem Hauptregler")).clicked() { self.doc.scene.reset_steps(id); self.commit(format!("{}: {}", name_of(self.doc, id), tr("Muster automatisch"))); }
        });
        ui.horizontal(|ui| {
            let mut n = len as i32;
            ui.label(tr("Länge"));
            if ui.add(egui::DragValue::new(&mut n).range(2..=64)).changed() { self.doc.scene.set_length(id, n as usize); self.commit_k(format!("{}: {} {}", name_of(self.doc, id), tr("Länge"), n), format!("len:{id}")); }
            let mut sw = p.swing.is_some();
            if ui.checkbox(&mut sw, tr("eigener Swing")).changed() { self.doc.scene.set_swing(id, if sw { Some(self.doc.scene.master.c) } else { None }); self.commit(format!("{}: Swing", name_of(self.doc, id))); }
            if let Some(s) = p.swing {
                let mut s2 = s;
                if ui.add(egui::Slider::new(&mut s2, 0.0..=1.0).show_value(false)).changed() { self.doc.scene.set_swing(id, Some(s2)); self.commit_k(format!("{}: Swing", name_of(self.doc, id)), format!("swing:{id}")); }
            }
        });
        if catalog::follows_prog(&p.ty) && Feature::Prog.allowed(self.level) {
            let mut f = !p.noprog;
            if ui.checkbox(&mut f, tr("folgt der Akkordfolge")).changed() { self.doc.scene.set_follow_prog(id, f); self.commit(format!("{}: {}", name_of(self.doc, id), tr("Akkordfolge"))); }
        }
    }

    // ------------------------------------------------------------ Notenrolle
    fn notes_ui(&mut self, ui: &mut Ui, id: PuckId) {
        let Some(p) = self.doc.scene.puck(id).cloned() else { return };
        let Some(cfg) = catalog::note_cfg(&p.ty) else { return };
        let len = se::pat_len(&p);
        let table = catalog::note_table(&p).unwrap_or_else(|| vec![None; len]);
        let rows = ((cfg.max - cfg.min + 1) as usize).min(24);
        let cell = vec2(15.0, 12.0);
        let col = crate::table::draw::rgb(se::color_of(&p));
        let mut set: Option<(usize, i32)> = None;
        egui::ScrollArea::horizontal().id_salt(("roll", id)).show(ui, |ui| {
            let (rect, resp) = ui.allocate_exact_size(vec2(cell.x * len as f32, cell.y * rows as f32), Sense::click_and_drag());
            let pt = ui.painter_at(rect);
            for r in 0..rows {
                let y = rect.min.y + r as f32 * cell.y;
                let v = cfg.max - r as i32;
                pt.rect_filled(egui::Rect::from_min_size(egui::pos2(rect.min.x, y), vec2(rect.width(), cell.y)), 0.0, if v % 2 == 0 { Color32::from_rgb(0x14, 0x18, 0x24) } else { Color32::from_rgb(0x18, 0x1d, 0x2b) });
            }
            for i in 0..len {
                let x = rect.min.x + i as f32 * cell.x;
                if i % 4 == 0 { pt.line_segment([egui::pos2(x, rect.min.y), egui::pos2(x, rect.max.y)], Stroke::new(1.0, Color32::from_white_alpha(24))); }
                if let Some(Some(n)) = table.get(i) {
                    let r = (cfg.max - n).clamp(0, rows as i32 - 1) as f32;
                    pt.rect_filled(egui::Rect::from_min_size(egui::pos2(x + 1.0, rect.min.y + r * cell.y + 1.0), cell - vec2(2.0, 2.0)), 2.0, col);
                }
            }
            if let (Some(pos), true) = (resp.interact_pointer_pos(), resp.is_pointer_button_down_on() || resp.clicked()) {
                let i = ((pos.x - rect.min.x) / cell.x).floor() as i64;
                let r = ((pos.y - rect.min.y) / cell.y).floor() as i64;
                if i >= 0 && (i as usize) < len && r >= 0 && (r as usize) < rows { set = Some((i as usize, cfg.max - r as i32)); }
            }
        });
        if let Some((i, v)) = set {
            let cur = table.get(i).copied().flatten();
            if cur != Some(v) || !se::active_pattern(&p).map(|a| a[i]).unwrap_or(false) {
                self.doc.scene.set_note(id, i, v as f32, true);
                self.doc.live_structure();
                self.doc.commit_key(&format!("{}: {} {}", name_of(self.doc, id), tr("Note"), i + 1), Some(&format!("notes:{id}")));
            }
        }
        ui.horizontal(|ui| {
            if ui.button(tr("Noten zurücksetzen")).clicked() { self.doc.scene.reset_notes(id); self.commit(format!("{}: {}", name_of(self.doc, id), tr("Noten zurückgesetzt"))); }
            if ui.button("⚄").on_hover_text(tr("Zufällige Melodie")).clicked() {
                self.st.rng_seed = self.st.rng_seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407 ^ self.doc.rev);
                let mut rng = Rng::new(self.st.rng_seed);
                self.doc.scene.randomize_notes(id, &mut rng);
                self.commit(format!("{}: {}", name_of(self.doc, id), tr("Zufällige Melodie")));
            }
        });
    }

    // ------------------------------------------------------------ envelope
    fn env_ui(&mut self, ui: &mut Ui, id: PuckId) {
        let Some(p) = self.doc.scene.puck(id).cloned() else { return };
        let Some(def) = catalog::env_defaults(&p.ty) else { return };
        let e = p.env.clone().unwrap_or(def);
        // Kurve zeichnen
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width().min(260.0), 54.0), Sense::hover());
        let pt = ui.painter_at(rect);
        pt.rect_filled(rect, 4.0, Color32::from_rgb(0x12, 0x16, 0x20));
        let (a, d, s, r) = (e.a.max(0.02), e.d.max(0.02), e.s, e.r.max(0.02));
        let tot = a + d + 0.3 + r;
        let x = |t: f32| rect.min.x + 4.0 + (rect.width() - 8.0) * (t / tot);
        let y = |v: f32| rect.max.y - 4.0 - (rect.height() - 8.0) * v;
        let pts = vec![egui::pos2(x(0.0), y(0.0)), egui::pos2(x(a), y(1.0)), egui::pos2(x(a + d), y(s)), egui::pos2(x(a + d + 0.3), y(s)), egui::pos2(x(tot), y(0.0))];
        pt.add(egui::Shape::line(pts, Stroke::new(2.0, crate::table::draw::rgb(se::color_of(&p)))));
        for (k, name, v) in [('a', "Attack", e.a), ('d', "Decay", e.d), ('s', "Sustain", e.s), ('r', "Release", e.r)] {
            let mut v2 = v;
            let t_ = format!("{} %", (v2 * 100.0).round()); if knob(ui, &tr(name), &mut v2, &t_) {
                self.doc.scene.set_env(id, k, v2);
                self.doc.live_structure();
                self.commit_k(format!("{}: {} {}", name_of(self.doc, id), tr(name), (v2 * 100.0).round()), format!("env:{id}:{k}"));
            }
        }
        if p.env.is_some() && ui.button(tr("Standard-Hüllkurve")).clicked() { self.doc.scene.reset_env(id); self.commit(format!("{}: {}", name_of(self.doc, id), tr("Hüllkurve zurückgesetzt"))); }
    }

    // ------------------------------------------------------------ Step properties
    fn step_ui(&mut self, ui: &mut Ui, id: PuckId) {
        let Some(p) = self.doc.scene.puck(id).cloned() else { return };
        let len = se::pat_len(&p);
        let i = self.st.step_sel.min(len - 1);
        let fx = catalog::step_fx(&p.ty).unwrap_or(catalog::StepFx { hold: false, slide: false, acc: false });
        ui.horizontal(|ui| {
            ui.label(format!("{} {} / {}", tr("Schritt"), i + 1, len));
            if ui.small_button("◀").clicked() { self.st.step_sel = (i + len - 1) % len; }
            if ui.small_button("▶").clicked() { self.st.step_sel = (i + 1) % len; }
        });
        // Chance
        let mut pr = catalog::prob_at(&p, i) as i32;
        ui.horizontal(|ui| { ui.label(tr("Chance")); if ui.add(egui::Slider::new(&mut pr, 0..=100).suffix(" %")).changed() { self.doc.scene.set_prob(id, i, pr as u8); self.commit_k(format!("{}: {} {} %", name_of(self.doc, id), tr("Chance"), pr), format!("prob:{id}:{i}")); } });
        let mut rt = catalog::rat_at(&p, i) as i32;
        ui.horizontal(|ui| { ui.label(tr("Ratchets")); if ui.add(egui::Slider::new(&mut rt, 1..=catalog::RAT_MAX as i32)).changed() { self.doc.scene.set_rat(id, i, rt as u8); self.commit_k(format!("{}: {} ×{}", name_of(self.doc, id), tr("Ratchets"), rt), format!("rat:{id}:{i}")); } });
        if fx.hold {
            let mut h = catalog::hold_at(&p, i) as i32;
            ui.horizontal(|ui| { ui.label(tr("Halten")); if ui.add(egui::Slider::new(&mut h, 0..=catalog::HOLD_MAX as i32)).changed() { self.doc.scene.set_hold(id, i, h as u8); self.commit_k(format!("{}: {} {}", name_of(self.doc, id), tr("Halten"), h), format!("hold:{id}:{i}")); } });
        }
        ui.horizontal(|ui| {
            if fx.slide { let mut s = catalog::slide_at(&p, i); if ui.checkbox(&mut s, "Slide").changed() { self.doc.scene.set_step_flag(id, StepFlag::Slide, i, Some(s)); self.commit(format!("{}: Slide {}", name_of(self.doc, id), i + 1)); } }
            if fx.acc { let mut a = catalog::acc_at(&p, i); if ui.checkbox(&mut a, tr("Akzent")).changed() { self.doc.scene.set_step_flag(id, StepFlag::Acc, i, Some(a)); self.commit(format!("{}: {} {}", name_of(self.doc, id), tr("Akzent"), i + 1)); } }
        });
        if Feature::StepShift.allowed(self.level) {
            let mut sh = catalog::shf_at(&p, i) as i32;
            ui.horizontal(|ui| { ui.label(tr("Mikro-Timing")); if ui.add(egui::Slider::new(&mut sh, -(catalog::SHIFT_MAX as i32)..=catalog::SHIFT_MAX as i32).suffix(" %")).changed() { self.doc.scene.set_shift(id, i, sh as i8); self.commit_k(format!("{}: {}", name_of(self.doc, id), tr("Mikro-Timing")), format!("shf:{id}:{i}")); } });
        }
        if ui.button(tr("Chance/Ratchets leeren")).clicked() { self.doc.scene.clear_step_chance(id, None); self.commit(format!("{}: {}", name_of(self.doc, id), tr("Chance/Ratchets geleert"))); }
        if (fx.hold || fx.slide || fx.acc) && ui.button(tr("Halten/Slide/Akzent leeren")).clicked() { self.doc.scene.clear_step_fx(id); self.commit(format!("{}: {}", name_of(self.doc, id), tr("Halten/Slide/Akzent geleert"))); }
    }

    // ------------------------------------------------------------ Eigenschaften
    fn props_ui(&mut self, ui: &mut Ui, id: PuckId) {
        let Some(p) = self.doc.scene.puck(id).cloned() else { return };
        // Name
        let mut name = catalog::ex_name(&p).unwrap_or("").to_string();
        ui.horizontal(|ui| {
            ui.label(tr("Name"));
            if ui.add(egui::TextEdit::singleline(&mut name).hint_text(catalog::info(&p.ty).map(|i| i.label.clone()).unwrap_or_default()).char_limit(24)).changed() {
                self.doc.scene.set_ex(id, "name", Some(json!(name.clone())));
                self.commit_k(format!("{} {}", tr("Umbenannt:"), name), format!("name:{id}"));
            }
        });
        // Colour
        ui.horizontal(|ui| {
            ui.label(tr("Farbe"));
            let cur = se::color_of(&p);
            let mut c = Color32::from_rgb(cur[0], cur[1], cur[2]);
            if ui.color_edit_button_srgba(&mut c).changed() {
                self.doc.scene.set_ex(id, "col", Some(json!(format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b()))));
                self.commit_k(format!("{}: {}", name_of(self.doc, id), tr("Farbe")), format!("col:{id}"));
            }
            if p.ex.contains_key("col") && ui.small_button(tr("Standard")).clicked() { self.doc.scene.set_ex(id, "col", None); self.commit(format!("{}: {}", name_of(self.doc, id), tr("Farbe"))); }
        });
        // Gruppe
        ui.horizontal(|ui| {
            ui.label(tr("Gruppe"));
            let cur = p.ex.get("grp").and_then(|v| v.as_i64()).unwrap_or(0);
            let mut g = cur;
            egui::ComboBox::from_id_salt("grp").selected_text(if cur == 0 { tr("keine").into_owned() } else { cur.to_string() }).show_ui(ui, |ui| {
                ui.selectable_value(&mut g, 0, tr("keine"));
                for k in 1..=8 { ui.selectable_value(&mut g, k, k.to_string()); }
            });
            if g != cur { self.doc.scene.set_ex(id, "grp", Some(json!(g))); self.commit(format!("{}: {} {}", name_of(self.doc, id), tr("Gruppe"), g)); }
        });
        // sound variant and additional controls
        if let Some(vk) = variants::var_knob(&p.ty) {
            if !variants::c_selects(&p.ty) {
                let names: Vec<String> = variants::names(&p.ty).iter().map(|n| tr(n).into_owned()).collect();
                let cur = variants::ex_get(&p, "var", 0.0) as usize;
                let mut pick = cur.min(names.len() - 1);
                ui.horizontal(|ui| {
                    ui.label(tr("Klangvariante"));
                    egui::ComboBox::from_id_salt("var2").selected_text(names[pick].as_str()).show_ui(ui, |ui| { for (i, n) in names.iter().enumerate() { ui.selectable_value(&mut pick, i, n.as_str()); } });
                });
                if pick != cur { self.doc.scene.set_ex(id, vk.key, Some(json!(pick))); self.commit(format!("{}: {}", name_of(self.doc, id), names[pick])); }
            } else if p.ex.contains_key("var") && variants::index(&p, &p.ty, p.c).unwrap_or(0) < variants::legacy(&p.ty) {
                ui.horizontal(|ui| { dim(ui, &tr("Variante fest über ex.var (überschreibt den Regler c)")); if ui.small_button(tr("zurück")).clicked() { self.doc.scene.set_ex(id, "var", None); self.commit(format!("{}: {}", name_of(self.doc, id), tr("Klangvariante"))); } });
            }
        }
        for kn in variants::ex_knobs(&p.ty) {
            let cur = variants::ex_get(&p, kn.key, kn.def);
            let mut v = cur;
            let txt = if kn.int { format!("{}", v.round() as i32) } else { format!("{:.2}", v) };
            if range_knob(ui, &tr(kn.label), &mut v, kn.min, kn.max, &txt) {
                let nv = if kn.int { json!(v.round() as i64) } else { json!((v * 1000.0).round() / 1000.0) };
                self.doc.scene.set_ex(id, kn.key, Some(nv));
                self.doc.live_structure();
                self.commit_k(format!("{}: {}", name_of(self.doc, id), tr(kn.label)), format!("ex:{id}:{}", kn.key));
            }
        }
        // MIDI-Kanal (Experte)
        if Feature::PropsExpert.allowed(self.level) {
            ui.horizontal(|ui| {
                ui.label(tr("MIDI-Kanal"));
                let cur = p.ex.get("ch").and_then(|v| v.as_i64()).unwrap_or(0);
                let mut c = cur;
                egui::ComboBox::from_id_salt("ch").selected_text(if cur == 0 { tr("alle").into_owned() } else { cur.to_string() }).show_ui(ui, |ui| {
                    ui.selectable_value(&mut c, 0, tr("alle"));
                    for k in 1..=16 { ui.selectable_value(&mut c, k, k.to_string()); }
                });
                if c != cur { self.doc.scene.set_ex(id, "ch", Some(json!(c))); self.commit(format!("{}: MIDI {}", name_of(self.doc, id), c)); }
            });
            // mod matrix: what does a modulator move on the target?
            if se::kind(&p) == se::Kind::Mod {
                let tgt_ty = self.doc.scene.puck(match p.to { Target::Puck(i) => i, _ => 0 }).map(|q| q.ty.clone());
                if let Some(tt) = tgt_ty {
                    let choices = catalog::tp_choices(&tt, &p.ty);
                    let cur = p.ex.get("tp").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    let (na, nb, nc) = fmt::names(&tt);
                    let label = |c: &str| match c { "" => tr("Standard").into_owned(), "a" => na.clone(), "b" => nb.clone(), "c" => nc.clone().unwrap_or_else(|| "c".into()), "pitch" => tr("Tonhöhe").into_owned(), _ => tr("Pegel").into_owned() };
                    let mut pick = cur.clone();
                    ui.horizontal(|ui| {
                        ui.label(tr("Ziel-Regler"));
                        egui::ComboBox::from_id_salt("tp").selected_text(label(&cur)).show_ui(ui, |ui| { for c in &choices { ui.selectable_value(&mut pick, c.to_string(), label(c)); } });
                    });
                    if pick != cur { self.doc.scene.set_ex(id, "tp", Some(json!(pick))); self.commit(format!("{}: {} {}", name_of(self.doc, id), tr("Ziel-Regler"), label(&pick))); }
                }
            }
            // sidechain trigger (sidechain effect) and ducking
            if p.ty == "sidechain" || se::kind(&p) == se::Kind::Source || se::kind(&p) == se::Kind::Fx {
                let sources: Vec<(PuckId, String)> = self.doc.scene.pucks.iter().filter(|q| q.id != id && se::kind(q) == se::Kind::Source).map(|q| (q.id, se::label_of(q))).collect();
                if p.ty == "sidechain" {
                    let cur = catalog::ex_ref(&p, "sc");
                    let mut pick = cur;
                    ui.horizontal(|ui| {
                        ui.label(tr("Auslöser"));
                        egui::ComboBox::from_id_salt("sc").selected_text(cur.and_then(|c| sources.iter().find(|s| s.0 == c).map(|s| s.1.clone())).unwrap_or_else(|| tr("keiner").into_owned())).show_ui(ui, |ui| {
                            ui.selectable_value(&mut pick, None, tr("keiner"));
                            for (i, n) in &sources { ui.selectable_value(&mut pick, Some(*i), n); }
                        });
                    });
                    if pick != cur { self.doc.scene.set_ex(id, "sc", pick.map(|v| json!(v))); self.commit(format!("{}: {}", name_of(self.doc, id), tr("Auslöser"))); }
                } else if Feature::Duck.allowed(self.level) {
                    let cur = catalog::ex_ref(&p, "dk");
                    let mut pick = cur;
                    ui.horizontal(|ui| {
                        ui.label(tr("Ducking durch"));
                        egui::ComboBox::from_id_salt("dk").selected_text(cur.and_then(|c| sources.iter().find(|s| s.0 == c).map(|s| s.1.clone())).unwrap_or_else(|| tr("keiner").into_owned())).show_ui(ui, |ui| {
                            ui.selectable_value(&mut pick, None, tr("keiner"));
                            for (i, n) in &sources { ui.selectable_value(&mut pick, Some(*i), n); }
                        });
                    });
                    if pick != cur { self.doc.scene.set_ex(id, "dk", pick.map(|v| json!(v))); self.commit(format!("{}: Ducking", name_of(self.doc, id))); }
                    if cur.is_some() {
                        let mut dd = p.ex.get("dd").and_then(|v| v.as_f64()).unwrap_or(0.5) as f32;
                        let t_ = format!("{} %", (dd * 100.0).round()); if knob(ui, &tr("Tiefe"), &mut dd, &t_) { self.doc.scene.set_ex(id, "dd", Some(json!(dd))); self.commit_k(format!("{}: Ducking", name_of(self.doc, id)), format!("dd:{id}")); }
                    }
                }
            }
        }
    }

    // ------------------------------------------------------------ master / table
    fn master_ui(&mut self, ui: &mut Ui) {
        let mut name = self.doc.scene.name.clone();
        ui.horizontal(|ui| { ui.label(tr("Name")); ui.text_edit_singleline(&mut name); });
        if name != self.doc.scene.name { self.doc.scene.name = name.chars().take(60).collect(); self.doc.commit_key(&tr("Tisch umbenannt"), Some("tname")); }
        let mut sw = self.doc.scene.master.c;
        let t_ = format!("{} %", (sw * 100.0).round()); if knob(ui, "Swing", &mut sw, &t_) {
            if let Some(m) = self.doc.scene.master_id() { set_knob(self.doc, m, Param::C, sw); }
            self.doc.commit_key(&tr("Swing"), Some("swing"));
        }
    }
}
