//! Panels: puck bar, transport, inspector, bank, mixer, scenes, motion, MIDI, history, lessons.
pub mod palette;
pub mod transport;
pub mod inspector;
pub mod side;
pub mod lessons_panel;

use crate::i18n::tr;
use egui::{Color32, RichText, Ui};

/// Header row of a collapsible section (Enter/Space expand it, as in the HTML)
pub fn section<R>(ui: &mut Ui, title: &str, open: bool, add: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    use crate::theme as th;
    let ctx = ui.ctx().clone();
    // the "collapsed" state lives in the window data (name = title); default from `open`
    let name = format!("sec:{title}");
    let folded = th::is_collapsed(&ctx, &name, !open);
    let t = tr(title);
    let top = ui.cursor().min.y;
    th::section_header(ui, &t, None);
    let mut rect = egui::Rect::from_min_max(egui::pos2(ui.min_rect().left(), top), egui::pos2(ui.max_rect().right(), ui.cursor().min.y));
    rect.max.y = rect.max.y.max(top + th::target_h(&ctx));
    let resp = ui.interact(rect, ui.id().with(("sec", title)), egui::Sense::click());
    let p = th::pal(&ctx);
    th::paint_icon(ui.painter(), if folded { th::Icon::ChevR } else { th::Icon::ChevD }, egui::pos2(rect.right() - 12.0, top + 8.0), 4.5, if resp.hovered() || resp.has_focus() { p.text } else { p.muted });
    if resp.has_focus() { ui.painter().rect_stroke(rect.shrink(1.0), egui::CornerRadius::same(6), egui::Stroke::new(1.5, p.accent), egui::StrokeKind::Inside); }
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, !folded, &*t));
    if resp.clicked() { th::toggle_collapsed(&ctx, &name, !open); ctx.request_repaint(); }
    if folded { return None; }
    Some(add(ui))
}

/// Control 0..1 with display text (pill slider in the accent colour, see `theme::slider_row`). Returns `true` if the value changed.
pub fn knob(ui: &mut Ui, label: &str, v: &mut f32, text: &str) -> bool {
    let acc = crate::theme::accent(ui.ctx());
    let lw = if crate::theme::is_touch(ui.ctx()) { 124.0 } else { 104.0 };
    crate::theme::slider_row(ui, &tr(label), lw, v, text, acc).changed()
}

/// Control with its own range
pub fn range_knob(ui: &mut Ui, label: &str, v: &mut f32, lo: f32, hi: f32, text: &str) -> bool {
    let acc = crate::theme::accent(ui.ctx());
    let lw = if crate::theme::is_touch(ui.ctx()) { 124.0 } else { 104.0 };
    let mut t = ((*v - lo) / (hi - lo).max(1e-6)).clamp(0.0, 1.0);
    let ch = crate::theme::slider_row(ui, &tr(label), lw, &mut t, text, acc).changed();
    if ch { *v = lo + t * (hi - lo); }
    ch
}

pub fn dim(ui: &mut Ui, text: &str) { ui.label(RichText::new(text).color(Color32::from_gray(150)).small()); }

pub fn hint(ui: &mut Ui, text: &str) -> egui::Response { ui.label(RichText::new(tr(text)).color(Color32::from_gray(160))) }
