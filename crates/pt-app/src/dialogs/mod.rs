//! Windows and dialogs: settings, help, command palette, gallery, export, restore, licences …
pub mod extra;
pub mod help;
pub mod missing;
pub mod network;
pub mod previews;
pub mod settings;
pub mod updates;

use crate::actions::{self, Action};
#[cfg(target_os = "android")]
use crate::android::rfd; // Android: replacement for the file dialogs (see android.rs)
use crate::adapters::{self, ExportKind, ExportOpts};
use crate::app::App;
use crate::i18n::tr;
use crate::level::Feature;
use crate::jobs::JobResult;
use crate::state::Pending;
use egui::{Color32, Context, RichText, Ui};
use pt_core::music;

pub struct DialogState {
    pub export_kind: ExportKind,
    pub export_opts: ExportOpts,
    pub export_msg: Option<String>,
    pub export_busy: bool,
    pub palette_query: String,
    pub palette_sel: usize,
    pub settings_tab: usize,
    pub help_topic: usize,
    /// Lizenzfenster: 0 = Patchtable, 1 = Fremdkomponenten
    pub license_tab: usize,
    /// Missing files of the loaded table (see `crate::missing`)
    pub missing: Vec<pt_core::missing::MissingFile>,
    /// revision of the table (`Doc::rev`) at which the list was last reconciled
    pub missing_rev: u64,
    pub devices: Option<Vec<pt_audio::device::DeviceInfo>>,
    pub prog_buf: Vec<u8>,
    pub recover_points: Vec<crate::recovery::Point>,
    pub tex: std::collections::HashMap<String, egui::TextureHandle>,
    pub idea_text: String,
    /// command palette: put the text cursor at the end (after a prefilled search)
    pub palette_cursor_end: bool,
}
impl Default for DialogState {
    fn default() -> Self {
        DialogState {
            export_kind: ExportKind::Wav, export_opts: ExportOpts::default(), export_msg: None, export_busy: false, palette_query: String::new(), palette_sel: 0,
            settings_tab: 0, help_topic: 0, license_tab: 0, missing: vec![], missing_rev: 0, devices: None, prog_buf: vec![], recover_points: vec![], tex: Default::default(), idea_text: String::new(), palette_cursor_end: false,
        }
    }
}

fn window<'a>(title: &str) -> egui::Window<'a> { egui::Window::new(RichText::new(tr(title)).strong()).collapsible(false).resizable(true).default_pos(egui::pos2(260.0, 90.0)) }

impl App {
    /// Esc closes the topmost open dialog window (order: settings and confirmations first, help last). `true` if one was closed.
    pub fn close_top_dialog(&mut self) -> bool {
        let w = &mut self.win;
        for f in [&mut w.settings, &mut w.export, &mut w.report, &mut w.idea_seed, &mut w.recover,
            &mut w.notes, &mut w.groove, &mut w.prog, &mut w.key, &mut w.curve, &mut w.gallery, &mut w.achievements, &mut w.shortcuts, &mut w.licenses, &mut w.missing, &mut w.about, &mut w.help] {
            if *f { *f = false; return true; }
        }
        if w.welcome { w.welcome = false; self.settings.welcome_seen = true; self.settings_dirty = true; return true; }
        false
    }

    /// Draw all open windows
    pub fn ui_windows(&mut self, ctx: &Context) {
        if self.apply_pending_appearance { self.apply_pending_appearance = false; self.apply_appearance(ctx); }
        // notice bars sit below the windows (an open window covers them instead of being covered by them)
        self.ui_notice_bars(ctx);
        self.win_welcome(ctx);
        self.win_level_hint(ctx);
        self.win_gallery(ctx);
        self.win_palette(ctx);
        self.win_key(ctx);
        self.win_prog(ctx);
        self.win_groove(ctx);
        self.win_notes(ctx);
        self.win_idea_seed(ctx);
        self.win_report(ctx);
        self.win_recover(ctx);
        self.win_export(ctx);
        self.win_achievements(ctx);
        self.win_stage(ctx);
        self.win_curve(ctx);
        self.win_pending(ctx);
        self.win_settings(ctx);
        self.win_help(ctx);
        self.win_shortcuts(ctx);
        self.win_about(ctx);
        self.win_licenses(ctx);
        self.win_missing(ctx);
        self.win_tour(ctx);
    }

    fn win_welcome(&mut self, ctx: &Context) {
        if !self.win.welcome { return; }
        let mut open = true;
        let mut act: Option<Action> = None;
        window("Willkommen bei Patchtable").open(&mut open).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).default_width(540.0).default_height(520.0).show(ctx, |ui| {
            egui::ScrollArea::vertical().auto_shrink([false, true]).max_height((ctx.content_rect().height() - 90.0).max(240.0)).show(ui, |ui| {
                ui.add(egui::Label::new(tr("Patchtable ist ein Klangtisch: Du legst Pucks auf den Tisch, sie verbinden sich selbst und klingen sofort.")).wrap());
                dim_label(ui, &tr("Alles läuft offline auf diesem Computer, ohne Telemetrie."));
                ui.add_space(6.0);
                crate::beta::notice_box(ui, false);
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(tr("Sprache"));
                    let mut lang = self.settings.language.clone();
                    egui::ComboBox::from_id_salt("wlang").selected_text(lang_name(&lang)).show_ui(ui, |ui| {
                        ui.selectable_value(&mut lang, "auto".to_string(), tr("Automatisch"));
                        for l in crate::i18n::LANGS { ui.selectable_value(&mut lang, l.code.to_string(), l.name); }
                    });
                    if lang != self.settings.language { self.settings.language = lang; self.settings_dirty = true; self.apply_pending_appearance = true; }
                    ui.label(tr("Ansicht"));
                    let mut l2 = self.settings.level;
                    egui::ComboBox::from_id_salt("wlevel").selected_text(l2.name()).show_ui(ui, |ui| { for l in crate::level::Level::ALL { ui.selectable_value(&mut l2, l, l.name()).on_hover_text(l.desc()); } });
                    if l2 != self.settings.level { act = Some(Action::SetLevel(l2)); }
                });
                dim_label(ui, &self.settings.level.desc());
                ui.separator();
                ui.label(RichText::new(tr("Los geht’s")).strong());
                ui.horizontal_wrapped(|ui| {
                    if ui.button(tr("Leerer Tisch")).clicked() { self.win.welcome = false; }
                    if ui.button(tr("Idee (Zufallstisch)")).on_hover_text(tr("Baut einen kleinen, stimmigen Tisch in der gewählten Tonart")).clicked() { act = Some(Action::Idea); self.win.welcome = false; }
                    if ui.button(tr("Rundgang starten")).clicked() { act = Some(Action::Tour); self.win.welcome = false; }
                    if ui.button(tr("Lektionen")).clicked() { act = Some(Action::Lessons); self.win.welcome = false; }
                });
                ui.add_space(4.0);
                ui.label(RichText::new(tr("Vorlagen")).strong());
                ui.horizontal_wrapped(|ui| {
                    // the first six templates of the chosen view level (so beginners see beginner templates)
                    for t in adapters::templates().into_iter().filter(|t| t.id != pt_core::templates::EMPTY && t.level == self.settings.level).take(6) {
                        if ui.button(tr(&t.name)).on_hover_text(tr(&t.info)).clicked() { act = Some(Action::Template(t.id.clone())); self.win.welcome = false; }
                    }
                    if ui.button(tr("Alle Vorlagen …")).clicked() { act = Some(Action::Gallery); self.win.welcome = false; }
                });
                let recent: Vec<String> = self.settings.recent.iter().filter(|p| std::path::Path::new(p).exists()).take(5).cloned().collect();
                if !recent.is_empty() {
                    ui.add_space(4.0);
                    ui.label(RichText::new(tr("Zuletzt geöffnet")).strong());
                    for p in recent {
                        let name = std::path::Path::new(&p).file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or(p.clone());
                        if ui.add(egui::Button::new(name).frame(false)).on_hover_text(&p).clicked() { act = Some(Action::OpenPath(p.into())); self.win.welcome = false; }
                    }
                }
            });
        });
        if !open { self.win.welcome = false; }
        if !self.win.welcome { self.settings.welcome_seen = true; self.settings_dirty = true; }
        if let Some(a) = act { self.queue.push(a); }
    }

    /// notice bar "This scene uses features from … – switch view?" (port of `checkScene` in js/level.js)
    fn win_level_hint(&mut self, ctx: &Context) {
        let Some(need) = self.level_hint else { return };
        if need <= self.settings.level { self.level_hint = None; return; }
        let mut act: Option<Action> = None;
        let mut close = false;
        let avail = if self.table.rect.width() > 100.0 { self.table.rect } else { ctx.content_rect() };
        egui::Area::new(egui::Id::new("level_hint")).pivot(egui::Align2::CENTER_TOP).fixed_pos(egui::pos2(avail.center().x, avail.top() + 10.0)).order(egui::Order::Foreground).show(ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.set_max_width((ctx.content_rect().width() - 40.0).clamp(240.0, 640.0));
                ui.horizontal_wrapped(|ui| {
                    ui.label(crate::i18n::trf("Diese Szene nutzt Funktionen ab „{name}“ – Ansicht umstellen?", &[("name", &need.name())]));
                    if ui.button(tr("Umstellen")).clicked() { act = Some(Action::SetLevel(need)); close = true; }
                    if ui.button("✕").on_hover_text(tr("Schließen")).clicked() { close = true; }
                });
            });
        });
        if close { self.level_hint = None; }
        if let Some(a) = act { self.queue.push(a); }
    }

    fn win_gallery(&mut self, ctx: &Context) {
        if !self.win.gallery { return; }
        let mut open = true;
        let mut pick: Option<String> = None;
        let cw = previews::CARD_W;
        let width = (previews::columns(ctx.content_rect().width() - 80.0, cw + 30.0, 12.0).min(3) as f32) * (cw + 42.0) + 52.0;
        let height = (ctx.content_rect().height() - 80.0).clamp(300.0, 560.0);
        window("Vorlagen-Galerie").open(&mut open).default_size([width, height]).show(ctx, |ui| {
            dim_label(ui, &tr("Eine Vorlage ersetzt den aktuellen Tisch (ungespeicherte Änderungen werden vorher abgefragt)."));
            let pal = crate::theme::pal(ctx);
            let mut built = 0;
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                let all = adapters::templates();
                let cols = previews::columns(ui.available_width(), cw + 30.0, 12.0);
                // grouped by level (beginner · advanced · expert); within a level in the order of the data
                for level in crate::level::Level::ALL {
                    let items: Vec<&adapters::Template> = all.iter().filter(|t| t.level == level).collect();
                    if items.is_empty() { continue; }
                    ui.add_space(6.0);
                    ui.label(RichText::new(format!("{} ({})", level.name(), items.len())).font(crate::theme::font_bold(16.0)).color(pal.text));
                    dim_label(ui, &tr(gallery_level_hint(level)));
                    ui.add_space(4.0);
                    for row in items.chunks(cols) {
                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing.x = 12.0;
                            for t in row {
                                // all cards the same size: fixed preview, one-line heading, description limited to three lines
                                crate::theme::card(ui, None, |ui| ui.vertical(|ui| {
                                    ui.set_width(cw);
                                    ui.spacing_mut().item_spacing.y = 6.0;
                                    let (rect, _) = ui.allocate_exact_size(egui::vec2(cw, (cw * 9.0 / 16.0).round()), egui::Sense::hover());
                                    if t.id == pt_core::templates::EMPTY {
                                        previews::draw_template_preview(ui, rect, &previews::TplPreview { dots: vec![(0.5, 0.5, [190, 190, 210], 1.3)], lines: vec![] });
                                    } else {
                                        if !self.tpl_previews.contains_key(&t.id) && built < 2 { built += 1; let p = previews::template_preview(&t.id); self.tpl_previews.insert(t.id.clone(), p); }
                                        match self.tpl_previews.get(&t.id) { Some(tp) => previews::draw_template_preview(ui, rect, tp), None => { ui.painter().rect_filled(rect, 0.0, pal.well); ctx.request_repaint(); } }
                                    }
                                    ui.add(egui::Label::new(RichText::new(tr(&t.name)).font(crate::theme::font_bold(14.5)).color(pal.text)).truncate());
                                    gallery_info(ui, &tr(&t.info), pal.muted, cw);
                                    if crate::theme::pill_button(ui, &tr("Laden"), true, None).clicked() { pick = Some(t.id.clone()); }
                                }));
                            }
                        });
                        ui.add_space(8.0);
                    }
                }
            });
        });
        if !open { self.win.gallery = false; }
        if let Some(id) = pick { self.win.gallery = false; self.queue.push(Action::Template(id)); }
    }

    fn win_palette(&mut self, ctx: &Context) {
        if !self.win.palette { return; }
        let mut cmds: Vec<actions::Command> = actions::commands();
        cmds.extend(actions::scene_commands(&self.doc.scene, self.settings.level));
        let cmds: Vec<actions::Command> = cmds.into_iter().filter(|c| c.min <= self.settings.level).collect();
        let q = self.dlg.palette_query.clone();
        let hits: Vec<&actions::Command> = cmds.iter().filter(|c| actions::matches_query(&c.title, &q)).take(14).collect();
        let (up, down, enter, esc) = ctx.input(|i| (i.key_pressed(egui::Key::ArrowUp), i.key_pressed(egui::Key::ArrowDown), i.key_pressed(egui::Key::Enter), i.key_pressed(egui::Key::Escape)));
        if down { self.dlg.palette_sel += 1; }
        if up && self.dlg.palette_sel > 0 { self.dlg.palette_sel -= 1; }
        if !hits.is_empty() { self.dlg.palette_sel = self.dlg.palette_sel.min(hits.len() - 1); }
        let mut run: Option<Action> = None;
        egui::Area::new(egui::Id::new("palette_area")).anchor(egui::Align2::CENTER_TOP, [0.0, 80.0]).order(egui::Order::Foreground).show(ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.set_width(520.0);
                let r = ui.add(egui::TextEdit::singleline(&mut self.dlg.palette_query).hint_text(tr("Befehl suchen …")).desired_width(f32::INFINITY));
                r.request_focus();
                if self.dlg.palette_cursor_end {
                    self.dlg.palette_cursor_end = false;
                    if let Some(mut st) = egui::TextEdit::load_state(ui.ctx(), r.id) {
                        st.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(self.dlg.palette_query.chars().count()))));
                        st.store(ui.ctx(), r.id);
                    }
                }
                if r.changed() { self.dlg.palette_sel = 0; }
                ui.separator();
                for (i, c) in hits.iter().enumerate() {
                    let r = ui.selectable_label(i == self.dlg.palette_sel, &c.title);
                    if r.clicked() { run = Some(c.action.clone()); }
                }
                if hits.is_empty() { ui.label(tr("Nichts gefunden")); }
            });
        });
        if enter { if let Some(c) = hits.get(self.dlg.palette_sel) { run = Some(c.action.clone()); } }
        if esc { self.win.palette = false; }
        if let Some(a) = run { self.win.palette = false; self.queue.push(a); }
    }

    fn win_key(&mut self, ctx: &Context) {
        if !self.win.key { return; }
        let mut open = true;
        window("Tonart und Skala").open(&mut open).show(ctx, |ui| {
            let names = crate::i18n::note_names();
            let mut key = self.doc.scene.key;
            ui.horizontal_wrapped(|ui| { for (i, n) in names.iter().enumerate() { if ui.selectable_label(key == i as i32, *n).clicked() { key = i as i32; } } });
            if key != self.doc.scene.key { self.doc.scene.key = key; self.doc.commit(&format!("{} {}", tr("Tonart"), names[key as usize])); }
            ui.separator();
            let mut sc = self.doc.scene.scale.clone();
            for s in music::SCALES { ui.radio_value(&mut sc, s.id.to_string(), tr(s.name)); }
            if sc != self.doc.scene.scale { self.doc.scene.scale = sc.clone(); self.doc.commit(&format!("{} {}", tr("Skala"), tr(music::scale(&sc).name))); }
        });
        if !open { self.win.key = false; }
    }

    fn win_prog(&mut self, ctx: &Context) {
        if !self.win.prog { return; }
        let mut open = true;
        window("Akkordfolge").open(&mut open).show(ctx, |ui| {
            let mut pr = self.doc.scene.prog.clone();
            for p in music::PROGRESSIONS { ui.radio_value(&mut pr, p.id.to_string(), tr(p.name)); }
            if pr != self.doc.scene.prog { self.doc.scene.prog = pr.clone(); self.doc.commit(&tr("Akkordfolge")); }
            if self.doc.scene.prog == "custom" {
                ui.separator();
                ui.label(tr("Eigene Folge (ein Akkord pro Takt, Stufen I–VII):"));
                let mut deg = self.doc.scene.prog_deg.clone().unwrap_or_else(|| vec![0, 3, 4, 0]);
                let mut changed = false;
                ui.horizontal_wrapped(|ui| {
                    let mut remove = None;
                    for (i, d) in deg.iter_mut().enumerate() {
                        egui::ComboBox::from_id_salt(("deg", i)).width(50.0).selected_text(music::ROMAN[(*d as usize).min(6)]).show_ui(ui, |ui| { for k in 0..7u8 { if ui.selectable_value(d, k, music::ROMAN[k as usize]).changed() { changed = true; } } });
                        if ui.small_button("✕").clicked() { remove = Some(i); }
                    }
                    if let Some(i) = remove { if deg.len() > 1 { deg.remove(i); changed = true; } }
                    if deg.len() < 8 && ui.button("+").clicked() { deg.push(0); changed = true; }
                });
                if changed { self.doc.scene.prog_deg = Some(deg); self.doc.commit_key(&tr("Eigene Akkordfolge"), Some("progdeg")); }
            }
            self.dlg.prog_buf.clear();
        });
        if !open { self.win.prog = false; }
    }

    fn win_groove(&mut self, ctx: &Context) {
        if !self.win.groove { return; }
        let mut open = true;
        window("Groove").open(&mut open).show(ctx, |ui| {
            dim_label(ui, &tr("Verschiebt Schläge minimal – für Swing, Shuffle oder menschliches Spiel."));
            let cur = self.doc.scene.groove.clone();
            let mut id = cur.as_ref().map(|g| g.0.clone()).unwrap_or_default();
            let mut amt = cur.as_ref().map(|g| g.1).unwrap_or(0.5);
            ui.radio_value(&mut id, String::new(), tr("Aus"));
            for g in music::GROOVES { ui.radio_value(&mut id, g.id.to_string(), tr(g.name)); }
            ui.add_enabled(!id.is_empty(), egui::Slider::new(&mut amt, 0.0..=1.0).text(tr("Stärke")));
            let new = if id.is_empty() { None } else { Some((id, amt)) };
            if new != cur { self.doc.scene.groove = new; self.doc.commit_key(&tr("Groove"), Some("groove")); }
        });
        if !open { self.win.groove = false; }
    }

    fn win_notes(&mut self, ctx: &Context) {
        if !self.win.notes { return; }
        let mut open = true;
        window("Notizen zum Tisch").open(&mut open).default_size([380.0, 260.0]).show(ctx, |ui| {
            let mut t = self.doc.scene.notes.clone().unwrap_or_default();
            if ui.add(egui::TextEdit::multiline(&mut t).desired_width(f32::INFINITY).desired_rows(10).hint_text(tr("Gedanken, Ideen, Hinweise …"))).changed() {
                self.doc.scene.notes = if t.is_empty() { None } else { Some(t.chars().take(4000).collect()) };
                self.doc.commit_key(&tr("Notiz"), Some("notes"));
            }
        });
        if !open { self.win.notes = false; }
    }

    fn win_recover(&mut self, ctx: &Context) {
        if !self.win.recover { return; }
        if self.dlg.recover_points.is_empty() { self.dlg.recover_points = self.recovery.points(); }
        let mut open = true;
        let mut load: Option<std::path::PathBuf> = None;
        window("Wiederherstellungspunkte").open(&mut open).default_width(420.0).show(ctx, |ui| {
            dim_label(ui, &tr("Automatisch angelegte Stände dieser und früherer Sitzungen. Der Tisch wird als neues, ungespeichertes Dokument geöffnet."));
            if self.dlg.recover_points.is_empty() { ui.label(tr("Noch keine Punkte vorhanden.")); }
            egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                for p in &self.dlg.recover_points {
                    ui.horizontal(|ui| {
                        let ago = p.modified.elapsed().map(|d| d.as_secs()).unwrap_or(0);
                        ui.label(format!("{}  ({})", p.name, ago_text(ago)));
                        if ui.button(tr("Öffnen")).clicked() { load = Some(p.path.clone()); }
                    });
                }
            });
        });
        if !open { self.win.recover = false; self.dlg.recover_points.clear(); }
        if let Some(p) = load {
            match adapters::load_scene(&p) { Ok(l) => { self.new_doc(l.scene, None); self.table.fit_pending = l.needs_fit; self.doc.dirty = true; self.ok(tr("Stand wiederhergestellt")); self.win.recover = false; } Err(e) => self.error(format!("{}: {}", tr("Öffnen fehlgeschlagen"), e)) }
        }
    }

    fn win_export(&mut self, ctx: &Context) {
        if !self.win.export { return; }
        let mut open = true;
        let mut go = false;
        let lvl = self.settings.level;
        window("Exportieren").open(&mut open).default_width(380.0).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.dlg.export_kind, ExportKind::Wav, "WAV");
                ui.selectable_value(&mut self.dlg.export_kind, ExportKind::Loop, tr("Loop"));
                if Feature::Stems.allowed(lvl) { ui.selectable_value(&mut self.dlg.export_kind, ExportKind::Stems, "Stems"); }
                if Feature::Smf.allowed(lvl) { ui.selectable_value(&mut self.dlg.export_kind, ExportKind::Midi, "MIDI"); }
            });
            ui.separator();
            let o = &mut self.dlg.export_opts;
            if self.dlg.export_kind != ExportKind::Midi {
                ui.add(egui::Slider::new(&mut o.bars, 1..=64).text(tr("Takte")));
                if self.dlg.export_kind != ExportKind::Loop { ui.add(egui::Slider::new(&mut o.tail_secs, 0.0..=12.0).text(tr("Nachklang (s)"))); }
                ui.horizontal(|ui| {
                    ui.label(tr("Bit-Tiefe"));
                    for b in [16u16, 24, 32] { ui.selectable_value(&mut o.bit_depth, b, if b == 32 { "32 float".to_string() } else { format!("{b}") }); }
                });
                ui.horizontal(|ui| { ui.label(tr("Abtastrate")); for r in [44100u32, 48000, 96000] { ui.selectable_value(&mut o.sample_rate, r, format!("{r}")); } });
                if self.dlg.export_kind != ExportKind::Stems { ui.checkbox(&mut o.normalize, tr("Auf −1 dBFS normalisieren")); }
            }
            if self.dlg.export_kind == ExportKind::Wav { ui.checkbox(&mut o.seamless, tr("Nahtloser Loop (Nachklang an den Anfang falten)")); }
            if self.dlg.export_kind == ExportKind::Stems {
                ui.checkbox(&mut o.seamless, tr("Nahtloser Loop (Nachklang an den Anfang falten)"));
                ui.checkbox(&mut o.per_group, tr("Pro Gruppe statt pro Puck"));
                ui.checkbox(&mut o.zip, tr("Als ZIP packen"));
                ui.checkbox(&mut o.include_mix, tr("Gesamtmischung dazu"));
                ui.checkbox(&mut o.multichannel, tr("Zusätzlich Mehrkanal-WAV (Stereopaare)"));
                ui.checkbox(&mut o.returns, tr("Effekt-Returns mitschreiben")).on_hover_text(tr("Die Quellen werden trocken geschrieben, dazu je Effekt ein Return-Stem (nur der Effektanteil). Quellen und Returns ergeben zusammen die Gesamtmischung. Dauert länger: ein Durchlauf je Effekt."));
                ui.horizontal(|ui| {
                    ui.label(tr("Pegel angleichen"));
                    ui.selectable_value(&mut o.stem_level, crate::adapters::StemLevel::None, tr("Aus"));
                    ui.selectable_value(&mut o.stem_level, crate::adapters::StemLevel::Peak, tr("Spitze −1 dBFS"));
                    ui.selectable_value(&mut o.stem_level, crate::adapters::StemLevel::Lufs, tr("Lautheit −23 LUFS"));
                });
            }
            if self.dlg.export_kind == ExportKind::Midi {
                ui.add(egui::Slider::new(&mut o.bars, 1..=64).text(tr("Takte")));
                ui.label(tr("Die Muster als Standard-MIDI-Datei."));
            }
            ui.separator();
            if let Some(m) = &self.dlg.export_msg { ui.label(m); }
            ui.horizontal(|ui| {
                if ui.add_enabled(!self.dlg.export_busy, egui::Button::new(tr("Exportieren …"))).clicked() { go = true; }
                if self.dlg.export_busy { ui.spinner(); ui.label(tr("Rendert …")); }
            });
        });
        if !open { self.win.export = false; }
        if go { self.start_export(); }
    }

    fn start_export(&mut self) {
        let kind = self.dlg.export_kind;
        let dir = self.settings.paths.exports_dir();
        let _ = std::fs::create_dir_all(&dir);
        let base = crate::app::sanitize_name(&self.doc.scene.name);
        let path = match kind {
            ExportKind::Stems => rfd::FileDialog::new().set_directory(&dir).set_title(tr("Ordner für die Stems")).pick_folder(),
            ExportKind::Midi => rfd::FileDialog::new().set_directory(&dir).set_file_name(format!("{base}.mid")).add_filter("MIDI", &["mid"]).save_file(),
            _ => rfd::FileDialog::new().set_directory(&dir).set_file_name(format!("{base}.wav")).add_filter("WAV", &["wav"]).save_file(),
        };
        let Some(path) = path else { return };
        let scene = self.doc.scene.clone();
        let o = self.dlg.export_opts.clone();
        self.dlg.export_busy = true;
        self.dlg.export_msg = None;
        self.jobs.spawn(move || JobResult::Export(adapters::export(kind, &scene, &path, &o).map(|s| format!("{} → {}", s, path.display())).map_err(|e| e.to_string())));
    }

    fn win_achievements(&mut self, ctx: &Context) {
        if !self.win.achievements { return; }
        use crate::achievements as ach;
        let mut open = true;
        window("Abzeichen").open(&mut open).default_width(460.0).default_height(560.0).show(ctx, |ui| {
            let have = |id: &str| self.settings.achievements.iter().any(|a| a == id);
            let total = ach::DEFS.len();
            let n = ach::DEFS.iter().filter(|d| have(d.0)).count();
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("★ {n} / {total}")).strong().size(18.0));
                ui.add(egui::ProgressBar::new(n as f32 / total.max(1) as f32).desired_width(ui.available_width()).show_percentage());
            });
            let secs = ach::stat(&self.settings.stats, "play_s");
            dim_label(ui, &format!("{}: {} h {:02} min  ·  {}: {}  ·  {}: {}", tr("Spielzeit"), secs / 3600, secs / 60 % 60, tr("Tage"), ach::stat(&self.settings.stats, "days"), tr("Verschiedene Puck-Typen"), ach::stat(&self.settings.stats, "types")));
            ui.separator();
            egui::ScrollArea::vertical().auto_shrink([false, false]).max_height(ui.available_height() - 60.0).show(ui, |ui| {
                for g in ach::GROUPS {
                    let list: Vec<_> = ach::DEFS.iter().filter(|d| d.1 == *g).collect();
                    let got = list.iter().filter(|d| have(d.0)).count();
                    egui::CollapsingHeader::new(RichText::new(format!("{}  ({}/{})", tr(g), got, list.len())).strong()).id_salt(("ach", *g)).default_open(got > 0 && got < list.len()).show(ui, |ui| {
                        for d in list {
                            let on = have(d.0);
                            let hidden = d.4 && !on;
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(if on { "★" } else { "☆" }).size(16.0).color(if on { Color32::from_rgb(255, 205, 80) } else { Color32::from_gray(110) }));
                                ui.vertical(|ui| {
                                    ui.label(RichText::new(if hidden { "???".to_string() } else { tr(d.2).into_owned() }).strong().color(if on { Color32::WHITE } else { Color32::from_gray(140) }));
                                    ui.label(RichText::new(if hidden { tr("Geheimes Abzeichen") } else { tr(d.3) }).small().color(Color32::from_gray(150)));
                                });
                            });
                            ui.add_space(2.0);
                        }
                    });
                }
            });
            let done = self.progress.done.len();
            ui.separator();
            ui.label(format!("{}: {}", tr("Abgeschlossene Lektionen"), done));
            dim_label(ui, &tr("Abzeichen und Lektionsfortschritt liegen nur auf diesem Computer."));
        });
        if !open { self.win.achievements = false; }
    }

    /// stage view: large channel strips for playing
    fn win_stage(&mut self, ctx: &Context) {
        if !self.win.stage { return; }
        let mut act: Vec<Action> = vec![];
        egui::Area::new(egui::Id::new("stage")).fixed_pos(egui::pos2(0.0, 0.0)).order(egui::Order::Foreground).show(ctx, |ui| {
            let r = ctx.content_rect();
            ui.painter().rect_filled(r, 0.0, Color32::from_rgba_unmultiplied(6, 8, 14, 245));
            ui.scope_builder(egui::UiBuilder::new().max_rect(r.shrink(20.0)), |ui| {
                ui.horizontal(|ui| {
                    ui.heading(self.doc.scene.name.clone());
                    if ui.button(if self.engine.playing { "▮▮" } else { "▶" }).clicked() { act.push(Action::TogglePlay); }
                    ui.label(format!("{:.0} BPM", self.doc.scene.bpm()));
                    ui.label(format!("{} {}", tr("Takt"), self.pos.bar + 1));
                    if ui.button(crate::i18n::tr_k("Schließen (Esc)", "Schließen")).clicked() { act.push(Action::Stage); }
                });
                ui.separator();
                ui.horizontal(|ui| {
                    for i in 0..8usize {
                        let used = self.doc.scene.scenes.slots.get(i).map(|s| s.is_some()).unwrap_or(false);
                        if ui.add_enabled(used, egui::Button::new(RichText::new(format!("{}  {}", i + 1, crate::scene_ext::scene_label(&self.doc.scene.scenes, i))).size(16.0)).min_size(egui::vec2(110.0, 40.0))).clicked() { act.push(Action::SceneRecall(i as u8)); }
                    }
                });
                ui.add_space(12.0);
                ui.horizontal_top(|ui| {
                    let ids = self.doc.scene.channels();
                    for id in ids {
                        let Some(p) = self.doc.scene.puck(id) else { continue };
                        let col = crate::table::draw::rgb(crate::scene_ext::color_of(p));
                        let (name, mut lvl, muted) = (crate::scene_ext::label_of(p), p.level, p.mute);
                        ui.vertical(|ui| {
                            ui.set_width(84.0);
                            ui.label(RichText::new(name).color(col).strong());
                            if ui.add(egui::Slider::new(&mut lvl, 0.0..=1.2).vertical().show_value(false)).changed() { crate::table::view::set_knob(&mut self.doc, id, pt_core::automation::Param::Level, lvl); self.doc.commit_key(&tr("Pegel"), Some(&format!("stage{id}"))); }
                            if ui.add(egui::Button::new(if muted { tr("stumm") } else { tr("laut") }).fill(if muted { Color32::from_rgb(110, 40, 40) } else { Color32::from_rgb(30, 60, 45) }).min_size(egui::vec2(72.0, 34.0))).clicked() { self.doc.scene.toggle_mute(id); self.doc.commit(&tr("Stumm geschaltet")); }
                        });
                    }
                });
            });
        });
        self.queue.extend(act);
    }

    fn win_curve(&mut self, ctx: &Context) {
        if !self.win.curve { return; }
        let Some(i) = self.side.lane_sel.filter(|i| *i < self.doc.scene.auto.len()) else { self.win.curve = false; return };
        let mut open = true;
        window("Kurve").open(&mut open).default_width(420.0).show(ctx, |ui| {
            let mut lane = self.doc.scene.auto[i].clone();
            let t = format!("{} · {}", self.doc.scene.puck(lane.puck).map(crate::scene_ext::label_of).unwrap_or_default(), crate::panels::side::param_name(lane.k));
            ui.label(RichText::new(t).strong());
            if crate::panels::side::lane_editor(ui, &mut lane, self.pos.step as f32) { self.doc.scene.auto[i] = lane; self.doc.commit_key(&tr("Kurve bearbeitet"), Some(&format!("curve{i}"))); }
        });
        if !open { self.win.curve = false; }
    }

    /// confirmations
    fn win_pending(&mut self, ctx: &Context) {
        let Some(p) = self.pending.clone() else { return };
        let mut decision: Option<bool> = None;
        let mut save_first = false;
        let (title, text) = match &p {
            Pending::DiscardThen(_) => ("Ungespeicherte Änderungen", tr("Der Tisch hat Änderungen, die noch nicht gespeichert sind.").into_owned()),
            Pending::RestoreSession => ("Letzte Sitzung wiederherstellen?", tr("Patchtable wurde zuletzt nicht sauber beendet. Der letzte Stand liegt noch vor.").into_owned()),
        };
        window(title).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
            ui.label(text);
            ui.horizontal(|ui| match &p {
                Pending::DiscardThen(_) => {
                    if ui.button(tr("Speichern")).clicked() { save_first = true; decision = Some(true); }
                    if ui.button(tr("Verwerfen")).clicked() { decision = Some(true); }
                    if ui.button(tr("Abbrechen")).clicked() { decision = Some(false); }
                }
                Pending::RestoreSession => {
                    if ui.button(tr("Wiederherstellen")).clicked() { decision = Some(true); }
                    if ui.button(tr("Verwerfen")).clicked() { decision = Some(false); }
                }
            });
        });
        let Some(yes) = decision else { return };
        self.pending = None;
        match p {
            Pending::DiscardThen(a) => if yes {
                if save_first && !self.save() { return; }
                self.doc.dirty = false;
                if a == Action::Quit { self.quit_ok = true; }
                self.queue.push(a);
            },
            Pending::RestoreSession => {
                if yes { if let Some(s) = self.recovery.load_latest() { self.new_doc(s, None); self.doc.dirty = true; self.ok(tr("Letzte Sitzung wiederhergestellt")); } }
                else { self.recovery.end_session(); self.recovery.begin_session(); }
            }
        }
    }
}

/// short sentence under the level heading of the template gallery
fn gallery_level_hint(level: crate::level::Level) -> &'static str {
    use crate::level::Level::*;
    match level {
        Beginner => "Nur die Einsteiger-Pucks: kurz, übersichtlich und mit Szenen zum Ausprobieren.",
        Advanced => "Ganze Stile mit Klangvarianten, Gruppen, Effektketten und Bewegung.",
        Expert => "Eurorack-Module, Modulatoren mit Ziel, Ducking, Polyrhythmen und von Hand verkabelte Tische.",
    }
}

/// maximum number of lines a gallery card description takes (longer texts end with "…"; the full text is in the tooltip)
pub const GALLERY_INFO_ROWS: usize = 3;

/// description of a gallery card in a field of fixed height, so that all cards are the same size
fn gallery_info(ui: &mut Ui, text: &str, color: Color32, width: f32) -> egui::Response {
    let h = (ui.text_style_height(&egui::TextStyle::Small) * GALLERY_INFO_ROWS as f32).ceil() + 4.0;
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, h), egui::Sense::hover());
    let mut job = egui::text::LayoutJob::simple(text.to_string(), egui::TextStyle::Small.resolve(ui.style()), color, width);
    job.wrap.max_rows = GALLERY_INFO_ROWS;
    job.wrap.overflow_character = Some('…');
    let galley = ui.painter().layout_job(job);
    ui.painter().with_clip_rect(rect).galley(rect.min, galley, color);
    resp.on_hover_text(text)
}

pub fn dim_label(ui: &mut Ui, t: &str) { ui.label(RichText::new(t).small().color(Color32::from_gray(150))); }

pub fn lang_name(code: &str) -> String {
    if code == "auto" || code.is_empty() { return tr("Automatisch").into_owned(); }
    crate::i18n::LANGS.iter().find(|l| l.code == code).map(|l| l.name.to_string()).unwrap_or_else(|| code.to_string())
}

pub fn ago_text(secs: u64) -> String {
    if secs < 90 { format!("{} s", secs) } else if secs < 5400 { format!("{} min", secs / 60) } else if secs < 172800 { format!("{} h", secs / 3600) } else { format!("{} d", secs / 86400) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn ago() { assert_eq!(ago_text(30), "30 s"); assert_eq!(ago_text(600), "10 min"); assert_eq!(ago_text(7200), "2 h"); assert_eq!(ago_text(400000), "4 d"); }
    /// template gallery: the description field has the same height for short and very long texts – so all cards are the same size
    #[test] fn gallery_info_has_fixed_height() {
        let ctx = egui::Context::default();
        let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(800.0, 600.0))), time: Some(1.0), ..Default::default() };
        let mut h: Vec<f32> = Vec::new();
        let fo = ctx.run_ui(raw, |ui| {
            let lang = "Ein sehr langer Text, der viele Zeilen füllen würde und deshalb gekürzt werden muss. ".repeat(10);
            for t in ["Kurz.", "", lang.as_str()] { h.push(gallery_info(ui, t, Color32::WHITE, 220.0).rect.height()); }
        });
        fo.drop_without_applying_deltas();
        assert_eq!(h.len(), 3);
        assert!(h[0] > 10.0 && h.iter().all(|x| (x - h[0]).abs() < 0.01), "{h:?}");
    }
    /// every level of the gallery has a notice, and all names, descriptions and notices are translated into English
    #[test] fn gallery_texts_are_translated() {
        use crate::level::Level;
        let mut hints: Vec<&str> = Level::ALL.iter().map(|l| gallery_level_hint(*l)).collect();
        for h in &hints { assert!(!h.is_empty()); assert!(crate::i18n::catalog_entry("en", h).is_some(), "EN fehlt: {h}"); }
        hints.sort(); hints.dedup();
        assert_eq!(hints.len(), 3, "je Stufe ein eigener Hinweis");
        for t in adapters::templates() {
            assert!(crate::i18n::catalog_entry("en", &t.name).is_some(), "EN-Name fehlt: {}", t.name);
            assert!(crate::i18n::catalog_entry("en", &t.info).is_some(), "EN-Beschreibung fehlt: {}", t.id);
        }
    }
}
