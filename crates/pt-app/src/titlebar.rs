//! Own window bar: Patchtable draws its window frame itself (instead of the system frame). The menu bar is
//! also the title bar – dragging moves the window, double click maximises –, to the right of "?" sit the buttons
//! minimise, maximise/restore and close. Without the system frame the app must also start resizing at the edges
//! itself (`resize_edges`). Android has no windows; there everything stays as it was.
//! If you prefer the frame of the operating system: Settings › Interface › "Use the operating system frame".
use crate::actions::Action;
use crate::i18n::tr;
use crate::settings::Settings;
use crate::theme as th;
use egui::{pos2, vec2, Color32, Context, CursorIcon, Rect, Sense, Shape, Stroke, StrokeKind, Ui, ViewportCommand};
use egui::viewport::ResizeDirection;

/// Does Patchtable draw the window frame itself? (Not on Android, not when the system frame is chosen.)
pub fn custom_frame(s: &Settings) -> bool { cfg!(not(target_os = "android")) && !s.system_frame }

/// Window state of this frame: (maximised, fullscreen)
fn state(ctx: &Context) -> (bool, bool) { ctx.input(|i| { let v = i.viewport(); (v.maximized.unwrap_or(false), v.fullscreen.unwrap_or(false)) }) }

/// Empty area of the menu bar = handle for moving. Call before the menus so that their buttons lie on top.
pub fn drag_region(ui: &mut Ui, rect: Rect) {
    let r = ui.interact(rect, ui.id().with("titlebar-drag"), Sense::click_and_drag());
    let (maxi, full) = state(ui.ctx());
    if full { return; }
    if r.double_clicked() { ui.ctx().send_viewport_cmd(ViewportCommand::Maximized(!maxi)); }
    else if r.drag_started_by(egui::PointerButton::Primary) { ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag); }
}

#[derive(Clone, Copy, PartialEq)]
enum Glyph { Min, Max, Restore, Close }

fn caption_button(ui: &mut Ui, g: Glyph, tip: &str) -> egui::Response {
    let p = th::pal(ui.ctx());
    let (r, resp) = ui.allocate_exact_size(vec2(38.0, 22.0), Sense::click());
    let close = g == Glyph::Close;
    let hot = resp.hovered() || resp.has_focus();
    if hot {
        let fill = if close { p.danger } else { p.raise_hover };
        ui.painter().rect_filled(r, 6.0, fill);
    }
    let ink = if close && hot { Color32::WHITE } else if hot { p.text } else { p.muted };
    let st = Stroke::new(1.4, ink);
    let c = r.center();
    let h = 4.5;
    let pt = ui.painter();
    match g {
        Glyph::Min => { pt.line_segment([pos2(c.x - h, c.y + 2.0), pos2(c.x + h, c.y + 2.0)], st); }
        Glyph::Max => { pt.rect_stroke(Rect::from_center_size(c, vec2(h * 2.0, h * 2.0)), 1.5, st, StrokeKind::Middle); }
        Glyph::Restore => {
            // two offset squares: the rear one as an angle, the front one complete
            let s = h * 2.0 - 2.0;
            let front = Rect::from_min_size(pos2(c.x - h, c.y - h + 2.0), vec2(s, s));
            pt.rect_stroke(front, 1.5, st, StrokeKind::Middle);
            pt.add(Shape::line(vec![pos2(front.min.x + 2.0, front.min.y - 1.5), pos2(front.max.x + 1.5, front.min.y - 1.5), pos2(front.max.x + 1.5, front.max.y - 2.0)], st));
        }
        Glyph::Close => {
            pt.line_segment([pos2(c.x - h, c.y - h), pos2(c.x + h, c.y + h)], st);
            pt.line_segment([pos2(c.x - h, c.y + h), pos2(c.x + h, c.y - h)], st);
        }
    }
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, tip));
    resp.on_hover_text(tip)
}

/// The three window buttons, from right to left in a `right_to_left` layout: close, maximise, minimise.
/// Close goes through the action "Quit" (asks about unsaved changes).
pub fn window_buttons(ui: &mut Ui, q: &mut Vec<Action>) {
    let ctx = ui.ctx().clone();
    let (maxi, full) = state(&ctx);
    if caption_button(ui, Glyph::Close, &tr("Schließen")).clicked() { q.push(Action::Quit); }
    let (g, tip) = if full { (Glyph::Restore, tr("Vollbild beenden")) } else if maxi { (Glyph::Restore, tr("Wiederherstellen")) } else { (Glyph::Max, tr("Maximieren")) };
    if caption_button(ui, g, &tip).clicked() { if full { q.push(Action::Fullscreen); } else { ctx.send_viewport_cmd(ViewportCommand::Maximized(!maxi)); } }
    if caption_button(ui, Glyph::Min, &tr("Minimieren")).clicked() { ctx.send_viewport_cmd(ViewportCommand::Minimized(true)); }
    ui.add_space(8.0);
}

/// Which edge/corner is under the pointer? `edge` = edge width, `corner` = edge length of the corner zones.
fn edge_at(r: Rect, p: egui::Pos2, edge: f32, corner: f32) -> Option<ResizeDirection> {
    if !r.contains(p) { return None; }
    let l = p.x - r.min.x < edge; let rt = r.max.x - p.x < edge;
    let t = p.y - r.min.y < edge; let b = r.max.y - p.y < edge;
    let lc = p.x - r.min.x < corner; let rc = r.max.x - p.x < corner;
    let tc = p.y - r.min.y < corner; let bc = r.max.y - p.y < corner;
    use ResizeDirection::*;
    match (l, rt, t, b) {
        (true, _, _, _) if tc => Some(NorthWest),
        (true, _, _, _) if bc => Some(SouthWest),
        (_, true, _, _) if tc => Some(NorthEast),
        (_, true, _, _) if bc => Some(SouthEast),
        (_, _, true, _) if lc => Some(NorthWest),
        (_, _, true, _) if rc => Some(NorthEast),
        (_, _, _, true) if lc => Some(SouthWest),
        (_, _, _, true) if rc => Some(SouthEast),
        (true, ..) => Some(West),
        (_, true, ..) => Some(East),
        (_, _, true, _) => Some(North),
        (_, _, _, true) => Some(South),
        _ => None,
    }
}

fn cursor_for(d: ResizeDirection) -> CursorIcon {
    use ResizeDirection::*;
    match d { North | South => CursorIcon::ResizeVertical, East | West => CursorIcon::ResizeHorizontal, NorthWest | SouthEast => CursorIcon::ResizeNwSe, NorthEast | SouthWest => CursorIcon::ResizeNeSw }
}

/// Call at the end of a frame: fine border around the window, resizing at edges and corners (only in the normal window,
/// not maximised and not in full screen).
pub fn frame_chrome(ctx: &Context) {
    let (maxi, full) = state(ctx);
    if full { return; }
    let rect = ctx.content_rect();
    if !maxi {
        let p = th::pal(ctx);
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("window-outline")));
        painter.rect_stroke(rect.shrink(0.5), 0.0, Stroke::new(1.0, p.line_strong), StrokeKind::Inside);
    }
    if maxi { return; }
    let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) else { return };
    if let Some(d) = edge_at(rect, pos, 5.0, 12.0) {
        ctx.set_cursor_icon(cursor_for(d));
        if ctx.input(|i| i.pointer.primary_pressed()) { ctx.send_viewport_cmd(ViewportCommand::BeginResize(d)); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ResizeDirection::*;
    #[test]
    fn edges_and_corners() {
        let r = Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0));
        assert_eq!(edge_at(r, pos2(400.0, 300.0), 5.0, 12.0), None);
        assert_eq!(edge_at(r, pos2(2.0, 300.0), 5.0, 12.0), Some(West));
        assert_eq!(edge_at(r, pos2(798.0, 300.0), 5.0, 12.0), Some(East));
        assert_eq!(edge_at(r, pos2(400.0, 1.0), 5.0, 12.0), Some(North));
        assert_eq!(edge_at(r, pos2(400.0, 599.0), 5.0, 12.0), Some(South));
        assert_eq!(edge_at(r, pos2(2.0, 3.0), 5.0, 12.0), Some(NorthWest));
        assert_eq!(edge_at(r, pos2(797.0, 2.0), 5.0, 12.0), Some(NorthEast));
        assert_eq!(edge_at(r, pos2(3.0, 596.0), 5.0, 12.0), Some(SouthWest));
        assert_eq!(edge_at(r, pos2(796.0, 598.0), 5.0, 12.0), Some(SouthEast));
        // at the edge, but near the corner on the other axis → corner
        assert_eq!(edge_at(r, pos2(8.0, 1.0), 5.0, 12.0), Some(NorthWest));
        assert_eq!(edge_at(r, pos2(20.0, 1.0), 5.0, 12.0), Some(North));
    }
    #[test]
    fn android_has_no_custom_frame() {
        let mut s = Settings::default();
        s.system_frame = true;
        assert!(!custom_frame(&s));
        s.system_frame = false;
        assert_eq!(custom_frame(&s), cfg!(not(target_os = "android")));
    }
}
