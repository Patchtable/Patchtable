//! Puck bar: sources, sound, space, modulation – create pucks by dragging onto the table (or click).
use crate::app::App;
use crate::i18n::tr;
use crate::level::{type_level, Level};
use crate::scene_ext as se;
use crate::table::draw::rgb;
use crate::table::view::PaletteDrag;
use crate::theme::{self as th, Icon};
use egui::{pos2, vec2, Color32, CornerRadius, RichText, Sense, Stroke, StrokeKind, Ui};
use pt_core::catalog;

pub const TABS: [(&str, &str); 4] = [("source", "Quellen"), ("tone", "Klang"), ("space", "Raum"), ("mod", "Modulation")];

/// types of a tab (filtered by level), in groups
pub fn tab_groups(tab: &str, level: Level) -> Vec<Vec<&'static str>> {
    catalog::PALETTE_TABS.iter().find(|(t, _)| *t == tab).map(|(_, gs)| {
        gs.iter().map(|g| g.iter().copied().filter(|ty| type_level(ty) <= level).collect::<Vec<_>>()).filter(|g: &Vec<&str>| !g.is_empty()).collect()
    }).unwrap_or_default()
}

/// radius of the mini pucks of the bar depending on touch and window height
pub fn puck_r(ctx: &egui::Context) -> f32 {
    let h = ctx.content_rect().height();
    if th::is_touch(ctx) { if h < 700.0 { 23.0 } else { 27.0 } } else if h < 680.0 { 20.0 } else { 24.0 }
}
/// outer height of the puck bar (expanded): frame + tab row + pucks with names
pub fn dock_height(ctx: &egui::Context) -> f32 { 14.0 + th::target_h(ctx) + 10.0 + 2.0 * puck_r(ctx) + 28.0 + 4.0 }
pub fn dock_collapsed(ctx: &egui::Context) -> f32 { 14.0 + th::target_h(ctx) + 4.0 }

/// result of the header of the puck bar
#[derive(Default)]
pub struct PaletteHead { pub tab_changed: bool, pub toggle: bool, pub tabs_rect: Option<egui::Rect>, pub toggle_rect: Option<egui::Rect> }

/// header of the puck bar: tabs on the left, expand/collapse button **fixed on the right**. The button gets its place first; the tabs
/// take the rest and scroll horizontally if it is not enough (narrow windows, phone). The hint text appears only if it has room next to
/// the tabs – nothing lies on top of anything else.
pub fn palette_header(ui: &mut Ui, tabs: &[(String, String)], cur: &mut String, open: bool) -> PaletteHead {
    let ctx = ui.ctx().clone();
    let pal = th::pal(&ctx);
    let mut out = PaletteHead::default();
    let wid = egui::Id::new("pt_palette_tabs_w");
    let tabs_w: f32 = ctx.data(|d| d.get_temp(wid)).unwrap_or(0.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let (ic, tip) = if open { (Icon::ChevD, tr("Puck-Leiste einklappen")) } else { (Icon::ChevU, tr("Puck-Leiste ausklappen")) };
            let r = th::icon_button(ui, ic, &tip, false, None);
            out.toggle_rect = Some(r.rect);
            if r.clicked() { out.toggle = true; }
            if open {
                let hint = tr("Auf den Tisch ziehen oder anklicken");
                let hw = ui.painter().layout_no_wrap(hint.to_string(), egui::TextStyle::Small.resolve(ui.style()), pal.muted).size().x;
                if ui.available_width() > tabs_w + hw + 20.0 { ui.label(RichText::new(hint).small().color(pal.muted)); }
            }
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                let sa = egui::ScrollArea::horizontal().id_salt("palette_tabs").auto_shrink([true, false])
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(ui, |ui| { th::tab_bar(ui, tabs, cur, None) });
                out.tab_changed = sa.inner;
                out.tabs_rect = Some(sa.inner_rect);
                ctx.data_mut(|d| d.insert_temp(wid, sa.content_size.x));
            });
        });
    });
    out
}

impl App {
    /// tabs and (expanded) the pucks. `open` = the bar is expanded.
    pub fn ui_palette(&mut self, ui: &mut Ui, open: bool) {
        let level = self.settings.level;
        let ctx = ui.ctx().clone();
        let pal = th::pal(&ctx);
        let tabs: Vec<(String, String)> = TABS.iter().filter(|(id, _)| !tab_groups(id, level).is_empty()).map(|(id, name)| (id.to_string(), tr(name).into_owned())).collect();
        let mut cur = self.settings.palette_tab.clone();
        let head = palette_header(ui, &tabs, &mut cur, open);
        if head.tab_changed { self.settings.palette_tab = cur; self.settings_dirty = true; }
        if head.toggle { th::set_collapsed(&ctx, "palette", open); }
        if !open { return; }
        ui.add_space(2.0);
        let tab = if tab_groups(&self.settings.palette_tab, level).is_empty() { "source".to_string() } else { self.settings.palette_tab.clone() };
        let groups = tab_groups(&tab, level);
        // scrolling: arrows at the edge (also for touch), mouse wheel, edge fade shows that there is more
        let sid = egui::Id::new("pt_palette_scroll");
        let pid = egui::Id::new("pt_palette_pending");
        let (off, maxoff): (f32, f32) = ctx.data(|d| d.get_temp(sid)).unwrap_or((0.0, 0.0));
        let mut pending: Option<f32> = ctx.data_mut(|d| d.remove_temp(pid));
        let hover_dock = ui.rect_contains_pointer(ui.max_rect());
        let wheel = if hover_dock { ctx.input(|i| if i.smooth_scroll_delta.x.abs() > 0.0 { i.smooth_scroll_delta.x } else { i.smooth_scroll_delta.y }) } else { 0.0 };
        if wheel != 0.0 && maxoff > 1.0 { pending = Some((off - wheel).clamp(0.0, maxoff)); }
        let arrows = maxoff > 1.0;
        let mut area = egui::ScrollArea::horizontal().id_salt("palette_scroll").auto_shrink([false, false]).scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden);
        if let Some(o) = pending { area = area.horizontal_scroll_offset(o); }
        let mut out = None;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let bw = th::target_h(&ctx) * 0.8 + 8.0;
            if arrows && ui.add_enabled_ui(off > 1.0, |ui| th::icon_button_sized(ui, Icon::ChevL, &tr("Nach links"), false, None, 0.8)).inner.clicked() { ctx.data_mut(|d| d.insert_temp(pid, (off - 320.0).clamp(0.0, maxoff))); ctx.request_repaint(); }
            let w = (ui.available_width() - if arrows { bw } else { 0.0 }).max(50.0);
            ui.allocate_ui(egui::vec2(w, ui.available_height()), |ui| {
                out = Some(area.show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        for (gi, g) in groups.iter().enumerate() {
                            if gi > 0 {
                                let (r, _) = ui.allocate_exact_size(egui::vec2(12.0, 40.0), Sense::hover());
                                ui.painter().line_segment([r.center_top() + egui::vec2(0.0, 2.0), r.center_bottom() - egui::vec2(0.0, 2.0)], Stroke::new(1.0, pal.line));
                            }
                            for ty in g { self.palette_button(ui, ty); }
                        }
                    });
                }));
            });
            if arrows && ui.add_enabled_ui(off < maxoff - 1.0, |ui| th::icon_button_sized(ui, Icon::ChevR, &tr("Nach rechts"), false, None, 0.8)).inner.clicked() { ctx.data_mut(|d| d.insert_temp(pid, (off + 320.0).clamp(0.0, maxoff))); ctx.request_repaint(); }
        });
        if let Some(o) = &out {
            let (noff, nmax) = (o.state.offset().x, (o.content_size.x - o.inner_rect.width()).max(0.0));
            if (noff - off).abs() > 0.5 || (nmax - maxoff).abs() > 0.5 { ctx.data_mut(|d| d.insert_temp(sid, (noff, nmax))); ctx.request_repaint(); }
            let r = o.inner_rect;
            let bg = pal.panel;
            if noff > 1.0 { th::h_gradient(ui.painter(), egui::Rect::from_min_size(r.min, egui::vec2(28.0, r.height())), bg, th::alpha(bg, 0.0)); }
            if noff < nmax - 1.0 { th::h_gradient(ui.painter(), egui::Rect::from_min_size(egui::pos2(r.max.x - 28.0, r.min.y), egui::vec2(28.0, r.height())), th::alpha(bg, 0.0), bg); }
        }
    }

    fn palette_button(&mut self, ui: &mut Ui, ty: &'static str) {
        let info = catalog::info(ty);
        let col = rgb(info.map(|i| se::parse_hex(&i.color).unwrap_or([200, 200, 220])).unwrap_or([200, 200, 220]));
        let ctx = ui.ctx().clone();
        let pal = th::pal(&ctx);
        let r0 = puck_r(&ctx);
        let size = vec2(r0 * 2.0 + 26.0, r0 * 2.0 + 28.0);
        let (rect, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
        let name = info.map(|i| i.label.clone()).unwrap_or_else(|| ty.to_string());
        let resp = if let Some(i) = info { resp.on_hover_text(format!("{} – {}", i.label, tr(i.hint.as_deref().unwrap_or("")))) } else { resp };
        let hot = resp.hovered() || resp.dragged() || resp.has_focus();
        let h = th::hover_anim(ui, resp.id, hot);
        let press = ctx.animate_bool_with_time(resp.id.with("pp"), resp.is_pointer_button_down_on(), 0.08);
        let r = r0 * (1.0 + 0.09 * h - 0.07 * press);
        let c = pos2(rect.center().x, rect.min.y + r0 + 4.0 - 2.0 * h);
        let p = ui.painter();
        let tcol = th::on_surface(col, !pal.dark);
        th::glow(p, c, r * 1.75, 0.45, th::alpha(col, 0.10 + 0.24 * h));
        let (d0, d1) = if pal.dark { (Color32::from_rgb(0x22, 0x28, 0x3a), Color32::from_rgb(0x0d, 0x10, 0x18)) } else { (Color32::WHITE, Color32::from_rgb(0xdd, 0xe3, 0xf2)) };
        th::disc(p, c, r, d0, d1, vec2(-r * 0.3, -r * 0.35));
        p.circle_stroke(c, r - 1.0, Stroke::new(2.4 + 0.8 * h, th::alpha(tcol, 0.65 + 0.3 * h)));
        // small arc as on the table puck
        th::arc_line(p, c, r * 1.17, th::dial_angle(0.0), th::dial_angle(0.62), 2.6, th::alpha(tcol, 0.55));
        let glyph = info.and_then(|i| i.glyph.clone()).unwrap_or_else(|| ty.to_string());
        crate::glyphs::draw(p, &glyph, c, r * 0.36, tcol, 1.0, 1.9, ui.input(|i| i.time) as f32, 0.5, 0.5);
        let g = p.layout_no_wrap(name.to_uppercase(), th::font_bold(10.5), tcol);
        let gw = g.size().x;
        let sc = if gw > size.x - 4.0 { (size.x - 4.0) / gw } else { 1.0 };
        let g = if sc < 1.0 { p.layout_no_wrap(name.to_uppercase(), th::font_bold(10.5 * sc), tcol) } else { g };
        p.galley(pos2(rect.center().x - g.size().x / 2.0, rect.max.y - g.size().y - 2.0), g, tcol);
        if resp.has_focus() { p.rect_stroke(rect.shrink(1.0), CornerRadius::same(14), Stroke::new(2.0, Color32::WHITE), StrokeKind::Inside); }
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &name));
        if resp.drag_started() { egui::DragAndDrop::set_payload(ui.ctx(), PaletteDrag(ty.to_string())); }
        if resp.clicked() { self.queue.push(crate::actions::Action::AddPuck(ty.to_string())); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn beginner_sees_fewer_types() {
        let n = |l| TABS.iter().map(|(t, _)| tab_groups(t, l).iter().map(|g| g.len()).sum::<usize>()).sum::<usize>();
        assert!(n(Level::Beginner) < n(Level::Expert));
        assert!(n(Level::Beginner) >= 8);
        assert_eq!(n(Level::Expert), 48);
    }
    #[test] fn groups_are_not_empty() {
        for (t, _) in TABS { for g in tab_groups(t, Level::Expert) { assert!(!g.is_empty()); } }
    }
    /// header at narrow and wide windows: the expand/collapse button never lies over the tabs and never outside the screen
    #[test] fn header_toggle_never_overlaps_tabs() {
        for (w, open, touch) in [(360.0, true, true), (360.0, false, true), (480.0, true, true), (600.0, true, true), (900.0, true, true), (1280.0, true, false), (1280.0, false, false)] {
            let ctx = egui::Context::default();
            let tabs: Vec<(String, String)> = TABS.iter().map(|(i, n)| (i.to_string(), n.to_string())).collect();
            let mut cur = "source".to_string();
            let mut last = PaletteHead::default();
            for k in 0..4 {
                let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(pos2(0.0, 0.0), vec2(w, 400.0))), time: Some(1.0 + k as f64 * 0.05), ..Default::default() };
                let fo = ctx.run_ui(raw, |ui| {
                    th::begin_frame(ui.ctx(), false, touch, None);
                    egui::Panel::bottom("p").exact_size(80.0).show(ui, |ui| { last = palette_header(ui, &tabs, &mut cur, open); });
                });
                fo.drop_without_applying_deltas();
            }
            let (t, b) = (last.tabs_rect.unwrap(), last.toggle_rect.unwrap());
            assert!(!t.intersects(b), "Breite {w} offen={open}: Knopf {b:?} überlappt die Reiter {t:?}");
            assert!(b.max.x <= w + 0.5 && b.min.x >= 0.0, "Breite {w}: Knopf außerhalb des Bildschirms {b:?}");
            assert!(t.max.x <= b.min.x + 0.5, "Breite {w}: Reiter ragen über den Knopf {t:?} / {b:?}");
        }
    }
}
