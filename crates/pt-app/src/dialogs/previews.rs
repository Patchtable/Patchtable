//! Mini preview of the templates in the welcome window (drawn, no image files) and the column count for tiles.
use crate::theme as th;

/// width of a template tile in the gallery
pub const CARD_W: f32 = 200.0;
use egui::{pos2, vec2, Color32, Stroke, Ui};
use std::collections::HashMap;

/// mini map of a template: dots (0..1) with colour and size, plus cables
#[derive(Clone, Default)]
pub struct TplPreview {
    pub dots: Vec<(f32, f32, [u8; 3], f32)>,
    pub lines: Vec<(usize, usize)>,
}

/// number of columns for tiles of width `w` (at least one)
pub fn columns(avail: f32, w: f32, gap: f32) -> usize { (((avail + gap) / (w + gap)).floor() as usize).max(1) }

/// compute the mini map of a template (pucks as dots in catalog colour, cables by proximity)
pub fn template_preview(id: &str) -> TplPreview {
    let Some(sc) = pt_core::templates::build(id) else { return TplPreview::default() };
    let pk: Vec<&pt_core::Puck> = sc.pucks.iter().filter(|p| p.ty != "master").collect();
    let master = sc.master_puck();
    let all: Vec<&pt_core::Puck> = pk.iter().copied().chain(master).collect();
    if all.is_empty() { return TplPreview::default(); }
    let (mut x0, mut x1, mut y0, mut y1) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
    for p in &all { x0 = x0.min(p.x); x1 = x1.max(p.x); y0 = y0.min(p.y); y1 = y1.max(p.y); }
    let (w, h) = ((x1 - x0).max(1.0), (y1 - y0).max(1.0));
    let s = w.max(h * 16.0 / 9.0);
    let (ox, oy) = ((s - w) / 2.0, (s * 9.0 / 16.0 - h) / 2.0);
    let idx: HashMap<u32, usize> = all.iter().enumerate().map(|(i, p)| (p.id, i)).collect();
    let dots = all.iter().map(|p| {
        let col = pt_core::catalog::info(&p.ty).and_then(|i| crate::scene_ext::parse_hex(&i.color)).unwrap_or([200, 200, 220]);
        ((p.x - x0 + ox) / s, (p.y - y0 + oy) / (s * 9.0 / 16.0), col, if p.ty == "master" { 1.3 } else { 1.0 })
    }).collect();
    let links = crate::table::links::compute(&sc);
    let mut lines = vec![];
    for (from, to) in &links.audio {
        let (Some(&a), b) = (idx.get(from), match to { pt_core::world::Dest::Puck(id) => idx.get(id).copied(), pt_core::world::Dest::Master => master.and_then(|m| idx.get(&m.id).copied()) }) else { continue };
        if let Some(b) = b { lines.push((a, b)); }
    }
    TplPreview { dots, lines }
}

/// draws the mini map into `rect`
pub fn draw_template_preview(ui: &Ui, rect: egui::Rect, tp: &TplPreview) {
    let p = th::pal(ui.ctx());
    let pt = ui.painter().with_clip_rect(rect);
    th::v_gradient(&pt, rect, th::mix(p.well, p.panel, 0.2), p.well);
    let inner = rect.shrink2(vec2(14.0, 10.0));
    let at = |x: f32, y: f32| pos2(inner.min.x + x * inner.width(), inner.min.y + y * inner.height());
    for &(a, b) in &tp.lines {
        let (da, db) = (&tp.dots[a], &tp.dots[b]);
        pt.line_segment([at(da.0, da.1), at(db.0, db.1)], Stroke::new(1.2, th::alpha(p.muted, 0.45)));
    }
    for d in &tp.dots {
        let c = Color32::from_rgb(d.2[0], d.2[1], d.2[2]);
        let pos = at(d.0, d.1);
        th::glow(&pt, pos, 11.0 * d.3, 0.3, th::alpha(c, 0.30));
        pt.circle_filled(pos, 4.8 * d.3, c);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn column_count() {
        assert_eq!(columns(100.0, 200.0, 10.0), 1);
        assert_eq!(columns(640.0, 200.0, 12.0), 3);
        assert_eq!(columns(420.0, 200.0, 12.0), 2);
    }
    #[test] fn every_template_has_a_preview() {
        for t in pt_core::templates::gallery() {
            let p = template_preview(&t.id);
            assert!(!p.dots.is_empty(), "{}", t.id);
            assert!(p.dots.iter().all(|d| (0.0..=1.0).contains(&d.0) && (0.0..=1.0).contains(&d.1)), "{} liegt außerhalb", t.id);
        }
    }
}
