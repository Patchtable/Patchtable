//! Toolbar: start/pause, tempo, key, scale, chord progression, undo, cables, bank/mixer, level meter.
use crate::actions::Action;
use crate::app::App;
use crate::i18n::{note_names, tr};
use crate::level::{Feature, Level};
use crate::table::view::set_knob;
use crate::theme::{self as th, Icon};
use egui::{vec2, RichText, Ui};
use pt_core::automation::Param;
use pt_core::music;

pub fn db_of(v: f32) -> f32 { if v <= 1e-5 { -100.0 } else { 20.0 * v.log10() } }

/// fraction (0..1) of a level bar for −60…0 dBFS
pub fn meter_frac(v: f32) -> f32 { ((db_of(v) + 60.0) / 60.0).clamp(0.0, 1.0) }

impl App {
    /// beat pulse 0..1 (jumps to 1 on every beat and decays) for the play button
    pub fn beat_pulse(&self) -> f32 {
        if !self.engine.playing { return 0.0; }
        let bpm = self.doc.scene.bpm().max(30.0) as f64;
        let ph = ((self.now * bpm / 60.0).fract()) as f32;
        (1.0 - ph).powi(3)
    }

    /// toolbar: undo / redo
    fn tb_edit(&mut self, ui: &mut Ui) {
    th::capsule(ui, None, |ui| {
        ui.add_enabled_ui(self.doc.history.can_undo(), |ui| { if th::icon_button(ui, Icon::Undo, &crate::i18n::tr_k("Rückgängig (Strg+Z)", "Rückgängig"), false, None).clicked() { self.queue.push(Action::Undo); } });
        ui.add_enabled_ui(self.doc.history.can_redo(), |ui| { if th::icon_button(ui, Icon::Redo, &crate::i18n::tr_k("Wiederholen (Strg+Y)", "Wiederholen"), false, None).clicked() { self.queue.push(Action::Redo); } });
    });
    }

    /// Toolbar: cable, bank, mixer, show all, side bar
    fn tb_view(&mut self, ui: &mut Ui, compact: bool, lvl: Level, ctx: &egui::Context) {
    th::capsule(ui, None, |ui| {
        if Feature::Cables.allowed(lvl) {
            let on = self.doc.scene.manual_cables;
            let r = if compact { th::icon_button(ui, Icon::Cable, &tr("Kabel-Modus (K)"), on, None) } else { th::icon_text_button(ui, Icon::Cable, &tr("Kabel"), on, None).on_hover_text(tr("Kabel-Modus (K)")) };
            if r.clicked() { self.queue.push(Action::ToggleCables); }
        }
        if Feature::Bank.allowed(lvl) {
            let on = self.settings.bank_open;
            let r = if compact { th::icon_button(ui, Icon::Bank, &tr("Bank"), on, None) } else { th::icon_text_button(ui, Icon::Bank, &tr("Bank"), on, None).on_hover_text("B") };
            if r.clicked() { self.queue.push(Action::ToggleBank); }
        }
        if lvl >= Level::Advanced {
            let on = self.settings.mixer_open;
            let r = if compact { th::icon_button(ui, Icon::Mixer, &tr("Mixer"), on, None) } else { th::icon_text_button(ui, Icon::Mixer, &tr("Mixer"), on, None) };
            if r.clicked() { self.queue.push(Action::ToggleMixer); }
        }
        if th::icon_button(ui, Icon::Fit, &tr("Alles zeigen (0)"), false, None).clicked() { self.queue.push(Action::FitAll); }
        let side_open = !th::is_collapsed(&ctx, "side", ctx.content_rect().width() < 1000.0);
        if th::icon_button(ui, Icon::SidePanel, &tr("Seitenleiste ein-/ausblenden"), side_open, None).clicked() { th::set_collapsed(&ctx, "side", side_open); }
    });
    }

    /// toolbar: overall volume and level
    fn tb_volume(&mut self, ui: &mut Ui, compact: bool, pal: &th::Pal, ctx: &egui::Context) {
    th::capsule(ui, None, |ui| {
        {
            let mut v = self.settings.volume;
            let h = th::target_h(&ctx);
            let r = ui.allocate_ui(vec2(if compact { 92.0 } else { 120.0 }, h), |ui| th::slider_row(ui, &tr("Lautstärke"), 0.0, &mut v, "", pal.accent)).inner;
            if r.changed() {
                self.settings.volume = v.clamp(0.0, 1.0); self.settings_dirty = true;
                self.apply_volume();
            }
            r.on_hover_text(tr("Lautstärke für alle Tische und Szenen"));
        }
        let (l, r) = (self.meters.peak_l, self.meters.peak_r);
        volume_meters(ui, th::target_h(ctx), l, r);
    });
    }

    pub fn ui_transport(&mut self, ui: &mut Ui) {
        let lvl = self.settings.level;
        let ctx = ui.ctx().clone();
        let pal = th::pal(&ctx);
        let compact = ui.available_width() < 1180.0;
        let pulse = self.beat_pulse();
        if self.engine.playing { ctx.request_repaint_after(std::time::Duration::from_millis(33)); }
        let hh = th::target_h(&ctx);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
            // Playback
            th::capsule(ui, Some(pal.accent), |ui| {
                let tip = crate::i18n::tr_k("Start / Pause (Leertaste)", "Start / Pause");
                if th::play_button(ui, self.engine.playing, &tip, pulse).clicked() { self.queue.push(Action::TogglePlay); }
                if th::icon_button(ui, Icon::Rewind, &tr("Zum Anfang (Pos1)"), false, None).clicked() { self.queue.push(Action::Rewind); }
                let rec = self.recording_wav;
                if th::icon_button(ui, Icon::Rec, &tr("WAV-Aufnahme (R)"), rec, Some(pal.danger)).clicked() { self.queue.push(Action::ToggleRecord); }
                // fixed width, so that the bar does not jump at start
                ui.allocate_ui_with_layout(vec2(46.0, hh), egui::Layout::centered_and_justified(egui::Direction::LeftToRight), |ui| {
                    if self.engine.running() || self.pos.playing {
                        ui.label(RichText::new(crate::perf::bar_beat(self.pos.bar, self.pos.step)).font(th::font_bold(16.0)).color(pal.text)).on_hover_text(tr("Takt.Schlag"));
                    }
                });
            });

            // Tempo
            if let Some(mid) = self.doc.scene.master_id() {
                th::capsule(ui, None, |ui| {
                    let mut bpm = self.doc.scene.bpm().round();
                    let r = ui.add(egui::DragValue::new(&mut bpm).range(70.0..=180.0).suffix(" BPM").speed(0.5));
                    if r.changed() {
                        set_knob(&mut self.doc, mid, Param::A, ((bpm - 70.0) / 110.0).clamp(0.0, 1.0));
                        self.doc.commit_key(&format!("{} {} BPM", tr("Tempo"), bpm), Some("tempo"));
                    }
                    if th::icon_button(ui, Icon::Tap, &tr("Tempo tippen (T)"), false, None).clicked() { self.queue.push(Action::TapTempo); }
                });
            }

            // Tonart / Skala / Akkordfolge
            th::capsule(ui, None, |ui| {
                th::paint_icon_inline(ui, Icon::Note, 8.0, pal.muted);
                let names = note_names();
                let mut key = self.doc.scene.key;
                egui::ComboBox::from_id_salt("key").width(44.0).selected_text(names[key.rem_euclid(12) as usize]).show_ui(ui, |ui| {
                    for (i, n) in names.iter().enumerate() { ui.selectable_value(&mut key, i as i32, *n); }
                }).response.on_hover_text(tr("Tonart"));
                if key != self.doc.scene.key { self.doc.scene.key = key; self.doc.commit(&format!("{} {}", tr("Tonart"), names[key as usize])); }
                let mut sc = self.doc.scene.scale.clone();
                egui::ComboBox::from_id_salt("scale").width(if compact { 96.0 } else { 120.0 }).selected_text(tr(music::scale(&sc).name)).show_ui(ui, |ui| {
                    for s in music::SCALES { ui.selectable_value(&mut sc, s.id.to_string(), tr(s.name)); }
                }).response.on_hover_text(tr("Skala"));
                if sc != self.doc.scene.scale { self.doc.scene.scale = sc.clone(); self.doc.commit(&format!("{} {}", tr("Skala"), tr(music::scale(&sc).name))); }
                let mut pr = self.doc.scene.prog.clone();
                let pname = music::PROGRESSIONS.iter().find(|p| p.id == pr).map(|p| p.name).unwrap_or("Aus");
                egui::ComboBox::from_id_salt("prog").width(if compact { 96.0 } else { 120.0 }).selected_text(tr(pname)).show_ui(ui, |ui| {
                    for p in music::PROGRESSIONS { ui.selectable_value(&mut pr, p.id.to_string(), tr(p.name)); }
                }).response.on_hover_text(tr("Akkordfolge"));
                if pr != self.doc.scene.prog {
                    self.doc.scene.prog = pr.clone();
                    if pr == "custom" { self.win.prog = true; }
                    self.doc.commit(&format!("{} {}", tr("Akkordfolge"), tr(music::PROGRESSIONS.iter().find(|p| p.id == pr).map(|p| p.name).unwrap_or(""))));
                }
            });

            // overflow instead of wrapping: what no longer fits moves into the "…" menu (first Edit, then View, then Volume)
            let view_w = if compact { (hh + 4.0) * 5.0 + 16.0 } else { (hh + 4.0) * 2.0 + 3.0 * 92.0 + 16.0 };
            let vol_w = if compact { 92.0 } else { 120.0 } + 54.0 + 26.0;
            let edit_w = hh * 2.0 + 30.0;
            let mut room = ui.available_width() - 44.0; // „…“
            let mut show_edit = true; let mut show_view = true; let mut show_vol = true;
            if room < edit_w + view_w + vol_w + 8.0 { show_edit = false; }
            if room < view_w + vol_w + 8.0 { show_view = false; }
            if room < vol_w + 8.0 { show_vol = false; }
            if show_edit { self.tb_edit(ui); }
            if show_view { self.tb_view(ui, compact, lvl, &ctx); }
            if show_vol { self.tb_volume(ui, compact, &pal, &ctx); }
            room = 0.0; let _ = room;
            if !(show_edit && show_view && show_vol) {
                ui.menu_button(RichText::new("…").font(th::font_bold(18.0)), |ui| {
                    ui.set_min_width(200.0);
                    if !show_edit { self.tb_edit(ui); }
                    if !show_view { self.tb_view(ui, true, lvl, &ctx); }
                    if !show_vol { self.tb_volume(ui, true, &pal, &ctx); }
                }).response.on_hover_text(tr("Weitere Werkzeuge"));
            }
        });
    }

    /// Status bar at the bottom: audio state, load, latency, warnings, zoom level
    pub fn ui_status_bar(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let pal = th::pal(&ctx);
        let wide = ui.available_width() > 900.0;
        let frame = egui::Frame::new().fill(th::mix(pal.panel, pal.bg, 0.5)).inner_margin(egui::Margin::symmetric(12, 3));
        egui::Panel::bottom("status").frame(frame).show_separator_line(false).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 14.0;
                if let Some(err) = self.engine.error.clone().filter(|_| !self.engine.running()) {
                    ui.label(RichText::new(format!("⚠ {}", tr("Kein Audio-Gerät"))).small().color(pal.warn)).on_hover_text(format!("{err}\n{}", tr("Die Anzeige läuft ohne Ton (Einstellungen → Audio).")));
                }
                if wide { fixed_label(ui, &format!("{} {:>3.0} %", tr("CPU"), (self.meters.cpu * 100.0).min(999.0)), &format!("{} 100 %", tr("CPU")), pal.muted); }
                if let Some(ms) = self.engine.latency_ms() {
                    if wide { fixed_label(ui, &format!("{} ≈ {:.0} ms", tr("Latenz"), ms), &format!("{} ≈ 999 ms", tr("Latenz")), if ms > 60.0 { pal.warn } else { pal.muted }).on_hover_text(tr("Grundlatenz der Ausgabe (Puffer). Einstellungen → Audio: kleinerer Puffer = weniger Verzögerung.")); }
                }
                if self.overload.high {
                    ui.label(RichText::new(tr("Last zu hoch")).small().color(pal.danger)).on_hover_text(tr("Die Audio-Ausgabe setzt aus. Größeren Puffer wählen (Einstellungen → Audio), Pucks stumm schalten oder entfernen."));
                } else if let Some(n) = crate::perf::many_pucks(&self.doc.scene) {
                    ui.label(RichText::new(format!("{} ({n})", tr("Viele Pucks"))).small().color(pal.warn)).on_hover_text(tr("Vorwarnung: viele hörbare Pucks können den Rechner auslasten."));
                }
                let pc = self.doc.scene.poly_cycle(self.table.solo);
                if let Some(t) = crate::perf::poly_text(&pc.lens, pc.steps, pc.seconds, wide) {
                    ui.label(RichText::new(format!("⟳ {t}")).small().color(pal.muted)).on_hover_text(format!("{} {:.1} {}", tr("Polyrhythmik: alle Muster beginnen gemeinsam nach"), pc.bars, tr("Takten von vorn")));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let mut l2 = self.settings.level;
                    egui::ComboBox::from_id_salt("level").width(110.0).selected_text(format!("{}: {}", tr("Ansicht"), l2.name())).show_ui(ui, |ui| {
                        for l in Level::ALL { ui.selectable_value(&mut l2, l, l.name()).on_hover_text(l.desc()); }
                    }).response.on_hover_text(tr("Ansicht-Stufe"));
                    if l2 != self.settings.level { self.queue.push(Action::SetLevel(l2)); }
                });
            });
        });
    }
}

/// small label of fixed width (that of the widest sample text), right-aligned: changing digits do not shift
/// the elements behind it.
fn fixed_label(ui: &mut Ui, text: &str, widest: &str, color: egui::Color32) -> egui::Response {
    let font = egui::TextStyle::Small.resolve(ui.style());
    let w = ui.painter().layout_no_wrap(widest.to_owned(), font, color).size().x.ceil() + 2.0;
    let h = ui.spacing().interact_size.y.min(22.0);
    ui.allocate_ui_with_layout(vec2(w, h), egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.add(egui::Label::new(RichText::new(text).small().color(color)).wrap_mode(egui::TextWrapMode::Extend));
    }).response
}

/// level meter (left/right) next to the volume control, vertically in the middle of the row of height `h`
/// (a bare `ui.vertical` hangs it on the top edge of the row; `main_align(Center)` does not centre several meters as a block).
fn volume_meters(ui: &mut Ui, h: f32, l: f32, r: f32) -> egui::Rect {
    const MH: f32 = 7.0;
    const GAP: f32 = 3.0;
    ui.allocate_ui_with_layout(vec2(54.0, h), egui::Layout::top_down(egui::Align::Min), |ui| {
        ui.spacing_mut().item_spacing.y = GAP;
        ui.add_space(((h - (2.0 * MH + GAP)) / 2.0).max(0.0));
        let mut all: Option<egui::Rect> = None;
        for v in [l, r] {
            let rect = ui.allocate_exact_size(vec2(54.0, MH), egui::Sense::hover()).0;
            th::level_meter_at(ui, rect, meter_frac(v), 0.0);
            all = Some(all.map_or(rect, |a| a.union(rect)));
        }
        all.unwrap_or(egui::Rect::NOTHING)
    }).inner
}

#[cfg(test)]
mod tests {
    use super::*;
    /// the level meter next to the volume control sits in the middle of the bar, not at the top edge of the row.
    #[test] fn volume_meter_is_centered_in_the_bar() {
        use egui::{pos2, vec2, Rect, Sense};
        for h in [30.0_f32, 44.0] {
            let ctx = egui::Context::default();
            let mut res: Option<(f32, Rect)> = None;
            let mut fo = ctx.run_ui(egui::RawInput { screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(600.0, 200.0))), ..Default::default() }, |ui| {
                ui.horizontal(|ui| {
                    let top = ui.cursor().min.y;
                    ui.allocate_ui(vec2(120.0, h), |ui| ui.allocate_exact_size(vec2(120.0, h), Sense::hover()));
                    let m = volume_meters(ui, h, 0.3, 0.6);
                    res = Some((top + h / 2.0, m));
                });
            });
            fo.textures_delta.clear();
            let (mid, m) = res.unwrap();
            assert!((m.center().y - mid).abs() < 1.0, "Pegel nicht zentriert bei Höhe {h}: Mitte {} statt {}", m.center().y, mid);
            assert!(m.height() <= h, "Pegel höher als die Zeile");
        }
    }

    #[test] fn meter_scale() {
        assert_eq!(meter_frac(0.0), 0.0);
        assert!((meter_frac(1.0) - 1.0).abs() < 1e-6);
        assert!((meter_frac(0.5) - (60.0 - 6.0206) / 60.0).abs() < 1e-3);
        assert!(db_of(0.1) < -19.9 && db_of(0.1) > -20.1);
    }
}
