//! Drawing the table (port of js/render.js): background, cables, pucks, step rings, button strips, selection frame.
use super::camera::View;
use super::hit::{self, Chip, HitCtx, Hit, Zone};
use crate::scene_ext::{self as se, Kind, STEP_RING};
use egui::{pos2, vec2, Align2, Color32, FontId, Painter, Pos2, Rect, Shape, Stroke, StrokeKind};
use pt_core::world::{Dest, EdgeKind, Links};
use pt_core::{catalog, PuckId, Scene};
use std::collections::{HashMap, HashSet};
use std::f32::consts::{PI, TAU};

pub const BG0: Color32 = Color32::from_rgb(0x14, 0x19, 0x26);
pub const BG1: Color32 = Color32::from_rgb(0x07, 0x08, 0x0d);

pub struct DrawState<'a> {
    /// step input: this step of this puck gets the next note
    pub rec_mark: Option<(PuckId, usize)>,
    pub scene: &'a Scene,
    pub links: &'a Links,
    pub view: &'a View,
    pub ctx: &'a HitCtx<'a>,
    pub selected: &'a HashSet<PuckId>,
    pub hover: Option<Hit>,
    pub playing: bool,
    pub time: f32,
    pub solo: Option<PuckId>,
    /// glow after a hit (0..1) per puck
    pub flash: &'a HashMap<PuckId, f32>,
    /// cable currently being dragged: (puck, target point in the world)
    pub cable_drag: Option<(PuckId, (f32, f32))>,
    pub marquee: Option<Rect>,
    pub bpm_progress_dots: Option<usize>,
    pub chip_alpha: &'a HashMap<PuckId, f32>,
    pub light: bool,
}

pub fn rgb(c: [u8; 3]) -> Color32 { Color32::from_rgb(c[0], c[1], c[2]) }
pub fn with_a(c: Color32, a: f32) -> Color32 { c.gamma_multiply(a.clamp(0.0, 1.0)) }

/// arc from t0 to t1 (0..1 of the 270° range) around c with radius r
pub fn arc_points(c: Pos2, r: f32, t0: f32, t1: f32) -> Vec<Pos2> {
    let n = (((t1 - t0).abs() * 48.0).ceil() as usize).max(2);
    (0..=n).map(|i| {
        let t = t0 + (t1 - t0) * i as f32 / n as f32;
        let a = se::knob_angle(t);
        pos2(c.x + a.sin() * r, c.y - a.cos() * r)
    }).collect()
}
pub fn knob_pos(c: Pos2, r: f32, t: f32) -> Pos2 { let a = se::knob_angle(t); pos2(c.x + a.sin() * r, c.y - a.cos() * r) }


fn circle_pts(c: Pos2, r: f32) -> Vec<Pos2> { (0..=48).map(|i| { let a = i as f32 / 48.0 * TAU; pos2(c.x + a.cos() * r, c.y + a.sin() * r) }).collect() }

fn hash2(ix: i32, iy: i32, salt: u32) -> u32 {
    let mut h = (ix as u32).wrapping_mul(0x9E37_79B1) ^ (iy as u32).wrapping_mul(0x85EB_CA6B) ^ salt.wrapping_mul(0xC2B2_AE35);
    h ^= h >> 15; h = h.wrapping_mul(0x2C1B_3C6D); h ^= h >> 12; h = h.wrapping_mul(0x297A_2D39); h ^= h >> 15;
    h
}
fn unit(h: u32, shift: u32) -> f32 { ((h >> shift) & 0xff) as f32 / 255.0 }

/// background of the table: base colour, soft glow, star dust in two depth layers (parallax when zooming and moving),
/// fine dot grid. The stars twinkle only while playback runs (otherwise no redraw is needed).
pub fn draw_backdrop(p: &Painter, rect: Rect, view: &View, light: bool) {
    let pal = crate::theme::pal_of(light);
    let reduced = crate::theme::reduced_motion(p.ctx());
    let playing = !reduced && p.ctx().data(|d| d.get_temp::<bool>(egui::Id::new("pt_table_playing"))).unwrap_or(false);
    let time = p.ctx().input(|i| i.time) as f32;
    p.rect_filled(rect, 0.0, pal.bg);
    let z = view.z();
    let ctr = rect.center();
    // glow: moves more slowly than the table (depth)
    let o = view.to_screen(0.0, 0.0);
    let gc = ctr + (o - ctr) * 0.30;
    let rmax = rect.width().max(rect.height()) * 0.72;
    if light {
        crate::theme::glow(p, gc, rmax, 0.0, Color32::from_rgba_unmultiplied(120, 150, 230, 34));
        crate::theme::glow(p, ctr + (o - ctr) * 0.15 + vec2(rect.width() * 0.25, -rect.height() * 0.2), rmax * 0.6, 0.0, Color32::from_rgba_unmultiplied(190, 150, 240, 20));
    } else {
        crate::theme::glow(p, gc, rmax, 0.0, Color32::from_rgba_unmultiplied(40, 62, 120, 62));
        crate::theme::glow(p, ctr + (o - ctr) * 0.15 + vec2(rect.width() * 0.25, -rect.height() * 0.2), rmax * 0.6, 0.0, Color32::from_rgba_unmultiplied(80, 40, 120, 26));
    }
    // star dust: (cell size, zoom exponent, carry-along, size, opacity)
    for (li, (cell, zexp, pan, size, base_a)) in [(150.0f32, 0.55f32, 0.30f32, 1.0f32, 0.55f32), (270.0, 0.35, 0.14, 1.7, 0.42)].into_iter().enumerate() {
        let zl = z.powf(zexp);
        let cx = view.cam.x * pan;
        let cy = view.cam.y * pan;
        let qx0 = cx + (rect.min.x - ctr.x) / zl;
        let qx1 = cx + (rect.max.x - ctr.x) / zl;
        let qy0 = cy + (rect.min.y - ctr.y) / zl;
        let qy1 = cy + (rect.max.y - ctr.y) / zl;
        let (ix0, ix1) = ((qx0 / cell).floor() as i32, (qx1 / cell).ceil() as i32);
        let (iy0, iy1) = ((qy0 / cell).floor() as i32, (qy1 / cell).ceil() as i32);
        if (ix1 - ix0) as i64 * (iy1 - iy0) as i64 > 2500 { continue; }
        for iy in iy0..iy1 {
            for ix in ix0..ix1 {
                let h = hash2(ix, iy, 17 + li as u32 * 101);
                if unit(h, 0) > 0.62 { continue; }
                let qx = (ix as f32 + unit(h, 8)) * cell;
                let qy = (iy as f32 + unit(h, 16)) * cell;
                let sp = pos2(ctr.x + (qx - cx) * zl, ctr.y + (qy - cy) * zl);
                let kind = unit(h, 24);
                let tw = if playing { 0.75 + 0.25 * (time * (0.8 + kind * 1.6) + kind * 40.0).sin() } else { 1.0 };
                let col = if light { Color32::from_rgb(90, 110, 190) } else if kind > 0.85 { Color32::from_rgb(190, 160, 255) } else if kind > 0.6 { Color32::from_rgb(150, 190, 255) } else { Color32::from_rgb(225, 232, 250) };
                let a = base_a * (0.35 + 0.65 * unit(h, 4)) * tw * if light { 0.45 } else { 1.0 };
                let r = size * (0.55 + 0.9 * unit(h, 12)) * zl.powf(0.3);
                p.circle_filled(sp, r, crate::theme::alpha(col, a));
                if kind > 0.93 { crate::theme::glow(p, sp, r * 6.0, 0.1, crate::theme::alpha(col, a * 0.35)); }
            }
        }
    }
    // Raster
    let step = if z < 0.35 { 400.0 } else if z < 0.8 { 200.0 } else { 100.0 };
    let wr = view.world_rect();
    let dotc = if light { Color32::from_rgba_unmultiplied(40, 60, 110, 44) } else { Color32::from_rgba_unmultiplied(170, 185, 225, 34) };
    let x0 = (wr.min.x / step).floor() * step;
    let y0 = (wr.min.y / step).floor() * step;
    let mut x = x0;
    let mut cnt = 0;
    while x <= wr.max.x && cnt < 400 {
        let mut y = y0;
        while y <= wr.max.y {
            p.circle_filled(view.to_screen(x, y), (1.2 * z.sqrt()).clamp(0.8, 2.0), dotc);
            y += step;
        }
        x += step;
        cnt += 1;
    }
}

pub fn draw_rings(p: &Painter, view: &View, mx: f32, my: f32, light: bool) {
    let c = view.to_screen(mx, my);
    for k in 1..=6 {
        let r = k as f32 * 260.0 * view.z();
        if r > 6000.0 { break; }
        let fade = 1.0 - (k as f32 - 1.0) / 8.0;
        let a = ((if light { 20.0 } else { 17.0 }) * fade) as u8;
        let col = if light { Color32::from_rgba_unmultiplied(40, 60, 110, a) } else { Color32::from_rgba_unmultiplied(160, 175, 230, a) };
        p.circle_stroke(c, r, Stroke::new(1.0, col));
    }
}

/// arc with round ends (t0..t1 of the 270° range)
fn arc_round(p: &Painter, c: Pos2, r: f32, t0: f32, t1: f32, w: f32, col: Color32) {
    if (t1 - t0).abs() < 1e-4 { return; }
    let pts = arc_points(c, r, t0, t1);
    let (a, b) = (pts[0], *pts.last().unwrap());
    p.add(Shape::line(pts, Stroke::new(w, col)));
    p.circle_filled(a, w / 2.0, col);
    p.circle_filled(b, w / 2.0, col);
}

/// dashed ring that slowly circles while playback runs
fn dashed_ring(p: &Painter, c: Pos2, r: f32, n: usize, spin: f32, w: f32, col: Color32) {
    for i in 0..n {
        let a0 = spin + i as f32 / n as f32 * TAU;
        let a1 = a0 + TAU / n as f32 * 0.55;
        let pts: Vec<Pos2> = (0..=5).map(|k| { let a = a0 + (a1 - a0) * k as f32 / 5.0; pos2(c.x + a.cos() * r, c.y + a.sin() * r) }).collect();
        p.add(Shape::line(pts, Stroke::new(w, col)));
    }
}

pub fn draw_scene(p: &Painter, st: &DrawState) {
    let view = st.view;
    let z = view.z();
    p.ctx().data_mut(|d| d.insert_temp(egui::Id::new("pt_table_playing"), st.playing));
    if let Some(m) = st.scene.master_puck() { draw_rings(p, view, m.x, m.y, st.light); }
    // range of the chosen puck
    if st.selected.len() == 1 {
        if let Some(sp) = st.selected.iter().next().and_then(|i| st.scene.puck(*i)) {
            if sp.ty != "master" {
                let col = with_a(crate::theme::on_surface(rgb(se::color_of(sp)), st.light), 0.40);
                let c = view.to_screen(sp.x, sp.y);
                let pts = circle_pts(c, se::LINK_RANGE * z);
                p.extend(Shape::dashed_line(&pts, Stroke::new(1.6, col), 7.0, 9.0));
                crate::theme::glow(p, c, se::LINK_RANGE * z, 0.92, with_a(rgb(se::color_of(sp)), if st.light { 0.03 } else { 0.045 }));
            }
        }
    }
    draw_links(p, st);
    draw_cable_drag(p, st);
    let detail = if z < 0.4 { 0 } else if z < 1.6 { 1 } else { 2 };
    let order = hit::draw_order(st.scene, None);
    let clip = p.clip_rect().expand(200.0);
    for id in &order {
        let Some(pk) = st.scene.puck(*id) else { continue };
        let c = view.to_screen(pk.x, pk.y);
        let m = se::radius(pk) * 2.6 * z;
        if !clip.expand(m).contains(c) { continue; }
        draw_puck(p, st, pk, detail);
    }
    if detail >= 1 {
        for id in &order {
            if let (Some(pk), Some(a)) = (st.scene.puck(*id), st.chip_alpha.get(id)) { if *a > 0.02 { draw_chips(p, st, pk, *a); } }
        }
    }
    if let Some(r) = st.marquee {
        let acc = crate::theme::pal_of(st.light).accent;
        p.rect_filled(r, 8.0, crate::theme::alpha(acc, 0.10));
        p.rect_stroke(r, 8.0, Stroke::new(1.5, crate::theme::alpha(acc, 0.85)), StrokeKind::Inside);
    }
}

/// preview of a puck dragged from the bar (see `ghost.rs`): range, planned connections, the puck itself semi-transparent.
/// `touch`: the finger covers the puck, so the name additionally appears as a badge above the range circle.
pub fn draw_ghost(p: &Painter, st: &DrawState, g: &super::ghost::Ghost, touch: bool) {
    let view = st.view;
    let z = view.z();
    let pk = pt_core::Puck::new(PuckId::MAX, &g.ty, g.x, g.y);
    let color = rgb(se::color_of(&pk));
    let lc = crate::theme::on_surface(color, st.light);
    let c = view.to_screen(g.x, g.y);
    // range as for the chosen puck: dashed circle and soft glow
    let pts = circle_pts(c, se::LINK_RANGE * z);
    p.extend(Shape::dashed_line(&pts, Stroke::new(1.8, with_a(lc, 0.62)), 7.0, 9.0));
    crate::theme::glow(p, c, se::LINK_RANGE * z, 0.92, with_a(color, if st.light { 0.05 } else { 0.07 }));
    // pucks that will send to it in future
    for id in &g.feeds {
        let Some(q) = st.scene.puck(*id) else { continue };
        let qc = view.to_screen(q.x, q.y);
        let qcol = with_a(crate::theme::on_surface(rgb(se::color_of(q)), st.light), 0.7);
        p.extend(Shape::dashed_line(&[qc, c], Stroke::new(2.0, qcol), 6.0, 7.0));
        p.circle_stroke(qc, se::radius(q) * z * 1.28, Stroke::new(2.0, qcol));
    }
    // Connection of the new puck
    let tpos = match g.target { Some(Dest::Master) => st.scene.master_puck().map(|m| (m.x, m.y, se::radius(m))), Some(Dest::Puck(i)) => st.scene.puck(i).map(|q| (q.x, q.y, se::radius(q))), None => None };
    if let Some((tx, ty, tr)) = tpos {
        let tc = view.to_screen(tx, ty);
        p.extend(Shape::dashed_line(&[c, tc], Stroke::new(2.4, with_a(lc, 0.85)), 6.0, 6.0));
        p.circle_stroke(tc, tr * z * 1.28, Stroke::new(2.4, with_a(lc, 0.85)));
    }
    // the puck itself, semi-transparent, with control arcs (edge and outer ring) as on the table
    let none_set = HashSet::new();
    let none_map: HashMap<PuckId, f32> = HashMap::new();
    let gs = DrawState {
        scene: st.scene, links: st.links, view: st.view, ctx: st.ctx, selected: &none_set, hover: None, playing: false, time: st.time, solo: None,
        flash: &none_map, cable_drag: None, marquee: None, bpm_progress_dots: None, chip_alpha: &none_map, light: st.light, rec_mark: None,
    };
    let mut gp = p.clone();
    gp.set_opacity(0.82);
    let detail = if z < 0.4 { 0 } else { 1 };
    draw_puck(&gp, &gs, &pk, detail);
    if touch {
        let name = se::label_of(&pk).to_uppercase();
        let fs = (13.0 * z.clamp(0.8, 1.4)).max(11.0);
        let gal = p.layout_no_wrap(name, bold_font(fs), if st.light { Color32::from_rgb(0x15, 0x1a, 0x2b) } else { Color32::WHITE });
        let w = gal.size().x + 22.0;
        let h = gal.size().y + 12.0;
        let anchor = pos2(c.x, c.y - se::radius(&pk) * 1.45 * z - 46.0);
        let r = Rect::from_center_size(anchor, vec2(w, h));
        p.rect_filled(r, h / 2.0, if st.light { Color32::from_rgba_unmultiplied(255, 255, 255, 235) } else { Color32::from_rgba_unmultiplied(8, 10, 16, 225) });
        p.rect_stroke(r, h / 2.0, Stroke::new(1.5, with_a(color, 0.9)), StrokeKind::Inside);
        p.galley(pos2(r.min.x + 11.0, r.min.y + 6.0), gal, Color32::WHITE);
    }
}

fn bez(a: Pos2, b: Pos2, bend: f32) -> Vec<Pos2> {
    let mid = a + (b - a) * 0.5;
    let d = b - a;
    let nrm = vec2(-d.y, d.x).normalized() * (d.length() * bend);
    let ctrl = mid + if nrm.x.is_finite() { nrm } else { vec2(0.0, 0.0) };
    (0..=24).map(|i| { let t = i as f32 / 24.0; let u = 1.0 - t; pos2(u * u * a.x + 2.0 * u * t * ctrl.x + t * t * b.x, u * u * a.y + 2.0 * u * t * ctrl.y + t * t * b.y) }).collect()
}

/// point at fraction t (0..1) of the length of the polyline
fn along(pts: &[Pos2], t: f32) -> Pos2 {
    let f = t.clamp(0.0, 1.0) * (pts.len() - 1) as f32;
    let i = (f as usize).min(pts.len() - 2);
    pts[i] + (pts[i + 1] - pts[i]) * (f - i as f32)
}

/// cable: soft glow underneath, colour gradient from source to target, flowing light dots when there is signal (beat spark follows the hit of the source)
fn draw_links(p: &Painter, st: &DrawState) {
    let z = st.view.z();
    let master = st.scene.master_puck();
    let zk = z.clamp(0.5, 1.6);
    for e in &st.links.edges {
        let Some(from) = st.scene.puck(e.from) else { continue };
        let (to_xy, to_col) = match e.to {
            Dest::Master => (master.map(|m| (m.x, m.y)), Color32::from_rgb(0xdd, 0xe3, 0xf5)),
            Dest::Puck(id) => (st.scene.puck(id).map(|q| (q.x, q.y)), st.scene.puck(id).map(|q| rgb(se::color_of(q))).unwrap_or(Color32::WHITE)),
        };
        let Some((tx, ty)) = to_xy else { continue };
        let a = st.view.to_screen(from.x, from.y);
        let b = st.view.to_screen(tx, ty);
        let col = rgb(se::color_of(from));
        let silenced = st.links.silenced(st.scene, st.solo, e.from);
        let is_mod = e.kind == EdgeKind::Mod;
        let al = if silenced { 0.16 } else if is_mod { 0.60 } else { 0.62 };
        let lcol = |c: Color32| crate::theme::on_surface(c, st.light);
        let w = (if is_mod { 1.8 } else { 3.0 }) * zk + if e.pinned { 0.8 } else { 0.0 };
        let pts = bez(a, b, if is_mod { 0.12 } else { 0.06 });
        let flash = st.flash.get(&e.from).copied().unwrap_or(0.0);
        if is_mod {
            let stroke = Stroke::new(w, with_a(lcol(col), al));
            p.extend(Shape::dashed_line(&pts, stroke, 6.0 * zk, 5.0 * zk));
        } else {
            if !silenced { crate::theme::gradient_path(p, pts.clone(), w * 3.2, with_a(col, 0.07 + 0.10 * flash), with_a(to_col, 0.05 + 0.08 * flash)); }
            crate::theme::gradient_path(p, pts.clone(), w, with_a(lcol(col), al), with_a(lcol(to_col), al * 0.8));
        }
        // flow: light dots run from the source to the target
        if st.playing && !silenced {
            let n = if is_mod { 2 } else { 3 };
            for k in 0..n {
                let t = (st.time * 0.35 + k as f32 / n as f32 + (e.from as f32) * 0.173).fract();
                let q = along(&pts, t);
                p.circle_filled(q, 2.4 * zk, with_a(lcol(col.lerp_to_gamma(to_col, t)), 0.85));
            }
            // spark at the hit of the source: runs to the target in a quarter of a second
            if flash > 0.05 {
                let t = (1.0 - flash).clamp(0.0, 1.0);
                let q = along(&pts, t);
                crate::theme::glow(p, q, 11.0 * zk, 0.2, with_a(col, 0.6 * flash.min(1.0)));
                p.circle_filled(q, 3.2 * zk, with_a(Color32::WHITE, 0.9 * flash.min(1.0)));
            }
        }
    }
}

fn draw_cable_drag(p: &Painter, st: &DrawState) {
    let Some((id, (wx, wy))) = st.cable_drag else { return };
    let Some(pk) = st.scene.puck(id) else { return };
    let (sx, sy) = hit::socket_pos(pk);
    let a = st.view.to_screen(sx, sy);
    let b = st.view.to_screen(wx, wy);
    let col = rgb(se::color_of(pk));
    let pts = bez(a, b, 0.08);
    crate::theme::gradient_path(p, pts.clone(), 9.0, with_a(col, 0.12), with_a(col, 0.12));
    p.extend(Shape::dashed_line(&pts, Stroke::new(2.8, with_a(col, 0.95)), 9.0, 6.0));
    crate::theme::glow(p, b, 16.0, 0.2, with_a(col, 0.5));
    p.circle_filled(b, 4.0, Color32::WHITE);
}

fn label_font(sz: f32) -> FontId { FontId::proportional(sz) }
fn bold_font(sz: f32) -> FontId { crate::theme::font_bold(sz) }

fn draw_puck(p: &Painter, st: &DrawState, pk: &pt_core::Puck, detail: u8) {
    let view = st.view;
    let z = view.z();
    let c = view.to_screen(pk.x, pk.y);
    let r0 = se::radius(pk) * z;
    let color = rgb(se::color_of(pk));
    let kind = se::kind(pk);
    let is_master = pk.ty == "master";
    let sel = st.selected.contains(&pk.id);
    let hov = st.hover.map(|h| h.puck == pk.id).unwrap_or(false);
    let flash = st.flash.get(&pk.id).copied().unwrap_or(0.0);
    let dim = if st.links.silenced(st.scene, st.solo, pk.id) { 0.4 } else { 1.0 };
    let light = st.light;
    let ctx = p.ctx();
    let red = crate::theme::reduced_motion(ctx);
    let anim = |tag: &str, on: bool, t: f32| ctx.animate_bool_with_time(egui::Id::new((tag, pk.id)), on, if red { 0.0 } else { t });
    let hv = anim("pk_hov", hov, 0.16);
    let sv = anim("pk_sel", sel, 0.2);
    // hit: the puck briefly "breathes"
    let r = r0 * (1.0 + 0.045 * flash + 0.02 * hv);
    let lc = crate::theme::on_surface(color, light);

    // glow
    let ga = (0.20 + flash * 0.45 + 0.12 * hv + 0.10 * sv) * dim * if light { 0.55 } else { 1.0 };
    crate::theme::glow(p, c, r * (1.95 + flash * 0.6), 0.34, with_a(color, ga));
    // disc (glass: colour gradient with a highlight)
    let (d0, d1) = if light { (Color32::WHITE, Color32::from_rgb(0xdb, 0xe1, 0xf1)) } else { (Color32::from_rgb(0x26, 0x2d, 0x42), Color32::from_rgb(0x0b, 0x0e, 0x16)) };
    crate::theme::disc(p, c, r, d0, d1, vec2(-r * 0.30, -r * 0.34));
    p.circle_stroke(c, r * 0.74, Stroke::new(1.0, with_a(lc, 0.10 * dim)));
    let rim_w = ((if is_master { 3.6 } else { 3.2 }) + flash * 2.0) * z.clamp(0.4, 1.8);
    let rim = Stroke::new(rim_w, with_a(lc, (0.78 + flash * 0.22) * dim));
    let bypassed = pk.bypass && kind == Kind::Fx;
    p.circle_stroke(c, r, Stroke::new(rim_w + 5.0 * z.clamp(0.5, 1.4), with_a(color, (0.10 + 0.08 * hv) * dim)));
    if bypassed { p.extend(Shape::dashed_line(&circle_pts(c, r), rim, 7.0 * z, 6.0 * z)); } else { p.circle_stroke(c, r, rim); }
    // Glanzkante oben links
    arc_round(p, c, r * 0.9, -0.34, -0.06, 2.0 * z.clamp(0.6, 1.4), Color32::from_white_alpha(if light { 140 } else { 34 }));
    if flash > 0.01 { p.circle_stroke(c, r * (1.05 + (1.0 - flash) * 0.7), Stroke::new(2.0, with_a(color, flash * 0.7))); }
    if sv > 0.01 {
        let spin = if st.playing && !red { st.time * 0.35 } else { 0.0 };
        p.circle_stroke(c, r * 1.1, Stroke::new(7.0, with_a(color, 0.16 * sv)));
        let ring = if light { Color32::from_rgb(0x15, 0x1a, 0x2b) } else { Color32::WHITE };
        dashed_ring(p, c, r * 1.1, 18, spin, 2.2, with_a(ring, 0.85 * sv));
    }

    if detail >= 1 {
        let rim_r = r * 0.86;
        let ring_r = r * 1.45;
        let w1 = 5.0 * z.clamp(0.5, 1.6);
        arc_round(p, c, rim_r, 0.0, 1.0, w1, if light { Color32::from_rgba_unmultiplied(30, 45, 90, 34) } else { Color32::from_rgba_unmultiplied(200, 210, 235, 34) });
        arc_round(p, c, rim_r, 0.0, pk.a.clamp(0.001, 1.0), w1, with_a(lc, 0.96 * dim));
        let hp = knob_pos(c, rim_r, pk.a);
        crate::theme::glow(p, hp, 11.0 * z.clamp(0.6, 1.5), 0.3, with_a(color, (0.25 + 0.3 * hv) * dim));
        p.circle_filled(hp, 5.0 * z.clamp(0.5, 1.6), if light { Color32::from_rgb(0x15, 0x1a, 0x2b) } else { Color32::WHITE });
        let ringhot = matches!(st.hover, Some(Hit { puck, zone: Zone::Ring }) if puck == pk.id);
        let w2 = (if ringhot { 7.0 } else { 4.5 }) * z.clamp(0.5, 1.6);
        arc_round(p, c, ring_r, 0.0, 1.0, w2, if light { Color32::from_rgba_unmultiplied(30, 45, 90, 24) } else { Color32::from_rgba_unmultiplied(200, 210, 235, 24) });
        arc_round(p, c, ring_r, 0.0, pk.b.clamp(0.001, 1.0), w2, with_a(lc, 0.62 * dim));
        p.circle_filled(knob_pos(c, ring_r, pk.b), 4.6 * z.clamp(0.5, 1.6), with_a(lc, 0.98));
    }

    // Ausgangsbuchse
    if st.scene.manual_cables && detail >= 1 && se::has_socket(pk) {
        let (sx, sy) = hit::socket_pos(pk);
        let sc = view.to_screen(sx, sy);
        let sr = r0 * 0.2;
        let hot = matches!(st.hover, Some(Hit { puck, zone: Zone::Socket }) if puck == pk.id) || st.cable_drag.map(|d| d.0 == pk.id).unwrap_or(false);
        let bgc = if light { Color32::WHITE } else { Color32::from_rgb(0x0d, 0x10, 0x18) };
        if hot { crate::theme::glow(p, sc, sr * 3.0, 0.3, with_a(color, 0.5)); }
        p.circle_filled(sc, sr, if hot { with_a(color, 0.95) } else { bgc });
        p.circle_stroke(sc, sr, Stroke::new(2.5, with_a(lc, if hot { 1.0 } else { 0.85 })));
        let tri = vec![pos2(sc.x - sr * 0.45, sc.y - sr * 0.3), pos2(sc.x + sr * 0.45, sc.y - sr * 0.3), pos2(sc.x, sc.y + sr * 0.45)];
        p.add(Shape::convex_polygon(tri, if hot { bgc } else { lc }, Stroke::NONE));
    }

    // Inhalt
    let inner = with_a(lc, dim);
    let txt_main = if light { Color32::from_rgb(0x15, 0x1a, 0x2b) } else { Color32::WHITE };
    if is_master {
        // oscilloscope ring (without audio: a calm circle line)
        let n = 96;
        let pts: Vec<Pos2> = (0..=n).map(|i| {
            let th = i as f32 / n as f32 * TAU;
            let v = if st.playing { (th * 5.0 + st.time * 3.0).sin() * 0.06 + (th * 11.0 - st.time * 5.0).sin() * 0.03 } else { 0.0 };
            let rr = r * 0.5 + v * r;
            pos2(c.x + th.cos() * rr, c.y + th.sin() * rr)
        }).collect();
        p.add(Shape::line(pts, Stroke::new(1.9 * z.clamp(0.6, 1.4), with_a(txt_main, 0.85))));
        if detail >= 1 {
            p.text(c + vec2(0.0, -2.0 * z), Align2::CENTER_CENTER, format!("{}", se::bpm_of(st.scene).round() as i32), bold_font((18.0 * z).clamp(8.0, 42.0)), txt_main);
            p.text(c + vec2(0.0, 13.0 * z), Align2::CENTER_CENTER, "BPM", label_font((8.0 * z).clamp(6.0, 20.0)), with_a(txt_main, 0.6));
            let deg = pt_core::music::prog_degrees(&st.scene.prog, st.scene.prog_deg.as_deref()).len();
            if deg > 1 {
                let cur = st.bpm_progress_dots.unwrap_or(0) % deg;
                for i in 0..deg {
                    let lit = st.playing && i == cur;
                    p.circle_filled(pos2(c.x + (i as f32 - (deg as f32 - 1.0) / 2.0) * 9.0 * z, c.y + 25.0 * z), (if lit { 2.9 } else { 2.1 }) * z, if lit { txt_main } else { with_a(txt_main, 0.28) });
                }
            }
        }
    } else if detail >= 1 {
        let glyph = catalog::info(&pk.ty).and_then(|i| i.glyph.clone()).unwrap_or_else(|| pk.ty.clone());
        crate::glyphs::draw(p, &glyph, c + vec2(0.0, -r * 0.12), r * 0.34, lc, dim, 2.6 * z.clamp(0.5, 1.6), st.time, pk.a, pk.b);
        let name = se::label_of(pk).to_uppercase();
        let mut fs = (10.0 * z).clamp(6.0, 25.0);
        let est = name.chars().count() as f32 * fs * 0.66;
        let room = r * 1.6;
        if name.chars().count() > 8 && est > room { fs = (fs * room / est).max(6.0); }
        p.text(c + vec2(0.0, r * 0.52), Align2::CENTER_CENTER, name, bold_font(fs), inner);
    } else {
        p.circle_filled(c, r * 0.34, inner);
    }

    if bypassed && detail >= 1 { p.text(c + vec2(0.0, -r * 0.62), Align2::CENTER_CENTER, "BYPASS", bold_font((9.5 * z).clamp(6.0, 22.0)), with_a(txt_main, 0.75)); }
    if st.solo == Some(pk.id) && detail >= 1 { p.text(c + vec2(0.0, -r * 0.62), Align2::CENTER_CENTER, "SOLO", bold_font((9.5 * z).clamp(6.0, 22.0)), lc); }
    if pk.mute {
        let s = Stroke::new(4.5 * z.clamp(0.5, 1.5), Color32::from_rgba_unmultiplied(255, 107, 107, 230));
        let (a, b) = (c + vec2(-r * 0.62, r * 0.62), c + vec2(r * 0.62, -r * 0.62));
        p.line_segment([a, b], s);
        p.circle_filled(a, s.width / 2.0, s.color);
        p.circle_filled(b, s.width / 2.0, s.color);
    }

    // missing file (sample or plugin): warning triangle at the top right of the puck
    if detail >= 1 && crate::missing::is_marked(pk.id) {
        let (m, s) = (c + vec2(r * 0.80, -r * 0.80), (r * 0.26).clamp(5.0, 15.0));
        let tri = vec![m + vec2(0.0, -s), m + vec2(s * 0.95, s * 0.7), m + vec2(-s * 0.95, s * 0.7)];
        p.add(egui::Shape::convex_polygon(tri, Color32::from_rgb(0xff, 0xb0, 0x40), Stroke::new(1.0, Color32::from_rgb(0x30, 0x20, 0x08))));
        p.text(m + vec2(0.0, s * 0.18), Align2::CENTER_CENTER, "!", bold_font((s * 1.1).max(7.0)), Color32::from_rgb(0x20, 0x14, 0x04));
    }

    // Step-Ring
    let show_steps = se::has_pattern(&pk.ty) && hit::steps_visible(pk, st.ctx);
    if show_steps {
        if let Some(pat) = se::active_pattern(pk) {
            draw_steps(p, st, pk, &pat, c, r0, lc);
        }
    }

    // values (in a soft badge, so that they stay legible on any background)
    if detail >= 2 || (detail >= 1 && (sel || hov)) {
        let yb = r0 * (if show_steps { 2.55 } else { 1.95 }) + if show_steps && se::pat_len(pk) > 32 { 20.0 * z } else { 0.0 };
        let (na, nb, nc) = crate::table::fmt::names(&pk.ty);
        let fs = (12.0 * z).clamp(8.0, 20.0);
        let lh = fs * 1.38;
        let mut lines: Vec<(String, Color32)> = vec![];
        let main = if light { Color32::from_rgb(0x15, 0x1a, 0x2b) } else { Color32::from_white_alpha(238) };
        let soft = if light { Color32::from_rgb(0x3a, 0x44, 0x66) } else { Color32::from_white_alpha(176) };
        lines.push((format!("{}: {}", na, crate::table::fmt::fmt(pk, 'a')), main));
        lines.push((format!("{}: {}", nb, crate::table::fmt::fmt(pk, 'b')), soft));
        if let Some(nc) = nc {
            let label = if crate::variants::c_selects(&pk.ty) { crate::i18n::tr("Klangvariante").into_owned() } else { nc };
            let val = match crate::variants::c_selects(&pk.ty) { true => crate::variants::current_name(pk, &pk.ty, pk.c).map(|s| crate::i18n::tr(s).into_owned()).unwrap_or_default(), false => crate::table::fmt::fmt(pk, 'c') };
            lines.push((format!("{}: {}", label, val), soft));
        }
        if se::uses_sample(&pk.ty) {
            let nm = pk.sample.as_deref().map(|s| sample_name(st.scene, s)).unwrap_or_else(|| "–".into());
            lines.push((format!("♪ {}", nm), lc));
        }
        let own: Vec<String> = [(pk.steps.is_some(), "eigenes Muster"), (pk.notes.is_some(), "eigene Noten")].iter().filter(|x| x.0).map(|x| crate::i18n::tr(x.1).into_owned()).collect();
        if !own.is_empty() && show_steps { lines.push((own.join(" · "), lc)); }
        let galleys: Vec<_> = lines.iter().map(|(t, col)| p.layout_no_wrap(t.clone(), label_font(fs), *col)).collect();
        let w = galleys.iter().map(|g| g.size().x).fold(0.0f32, f32::max);
        let hgt = lh * galleys.len() as f32;
        let pad = fs * 0.55;
        let bg = Rect::from_min_size(pos2(c.x - w / 2.0 - pad * 1.3, c.y + yb - pad * 0.5), vec2(w + pad * 2.6, hgt + pad));
        p.rect_filled(bg, bg.height().min(fs * 1.6) / 2.0, if light { Color32::from_rgba_unmultiplied(255, 255, 255, 190) } else { Color32::from_rgba_unmultiplied(8, 10, 16, 175) });
        let mut y = c.y + yb;
        for ((_, col), g) in lines.iter().zip(galleys) { let gw = g.size().x; p.galley(pos2(c.x - gw / 2.0, y), g, *col); y += lh; }
    }
}

pub fn sample_name(scene: &Scene, r: &str) -> String {
    if let Some(id) = r.strip_prefix("builtin:") { return id.to_string(); }
    scene.samples.get(r).map(|s| s.name.clone()).unwrap_or_else(|| r.to_string())
}

fn draw_steps(p: &Painter, st: &DrawState, pk: &pt_core::Puck, pat: &[bool], c: Pos2, r: f32, color: Color32) {
    let z = st.view.z();
    let rr = r * STEP_RING;
    p.circle_stroke(c, rr, Stroke::new(1.0, if st.light { Color32::from_rgba_unmultiplied(30, 45, 90, 30) } else { Color32::from_rgba_unmultiplied(200, 210, 235, 22) }));
    let sv = hit::step_view(pk, st.ctx);
    let n = pat.len();
    let slots = sv.slots;
    let play_i: Option<usize> = if st.playing { st.ctx.playing_step.map(|g| g.rem_euclid(n as i64) as usize) } else { None };
    let dot_s = if slots > 24 { 0.8 } else { 1.0 } * z.clamp(0.5, 1.5);
    let hs = match st.hover { Some(Hit { puck, zone: Zone::Step(i) }) if puck == pk.id => Some(i), _ => None };
    if sv.bars > 1 {
        let play_bar = play_i.map(|i| i / 16);
        for k in 0..sv.bars {
            let (tx, ty, tw, th) = hit::bar_tab(pk, k, sv.bars);
            let cc = st.view.to_screen(tx, ty);
            let rect = Rect::from_center_size(cc, vec2(tw * z, th * z));
            let cur = k == sv.bar;
            p.rect_filled(rect, 3.0 * z, if cur { with_a(color, if sv.follow { 0.55 } else { 0.9 }) } else { Color32::from_rgba_unmultiplied(200, 210, 235, 36) });
            if Some(k) == play_bar { p.rect_stroke(rect, 3.0 * z, Stroke::new(1.2, Color32::WHITE), StrokeKind::Outside); }
            if matches!(st.hover, Some(Hit { puck, zone: Zone::Bar(b) }) if puck == pk.id && b == k) { p.rect_stroke(rect, 3.0 * z, Stroke::new(1.0, Color32::from_white_alpha(204)), StrokeKind::Outside); }
            p.text(cc, Align2::CENTER_CENTER, format!("{}", k + 1), label_font((8.0 * z).clamp(6.0, 16.0)), if cur { Color32::from_rgb(0x0b, 0x0e, 0x16) } else { Color32::from_white_alpha(190) });
        }
    }
    for j in 0..slots {
        let i = sv.off + j;
        if i >= n { break; }
        let th = j as f32 / slots as f32 * TAU;
        let u = vec2(th.sin(), -th.cos());
        let pos = c + u * rr;
        let on = pat[i];
        let head = play_i == Some(i);
        let pr = if on { pt_core::catalog::prob_at(pk, i) } else { 100 };
        let rat = if on { pt_core::catalog::rat_at(pk, i) } else { 1 };
        let col = if on { with_a(color, (if head { 1.0 } else { 0.85 }) * if pr < 100 { 0.3 + 0.7 * pr as f32 / 100.0 } else { 1.0 }) }
                  else if st.light { Color32::from_rgba_unmultiplied(30, 45, 90, if i.is_multiple_of(4) { 110 } else { 64 }) } else if i.is_multiple_of(4) { Color32::from_rgba_unmultiplied(200, 210, 235, 87) } else { Color32::from_rgba_unmultiplied(200, 210, 235, 51) };
        let dr = (if on { 5.6 } else { 3.8 }) * dot_s;
        if on && slots <= 32 { crate::theme::glow(p, pos, dr * if head { 4.2 } else { 2.6 }, 0.3, with_a(color, if head { 0.55 } else { 0.18 })); }
        p.circle_filled(pos, dr, col);
        if pr < 100 {
            let a0 = -PI / 2.0;
            let pts: Vec<Pos2> = (0..=16).map(|k| { let a = a0 + TAU * (pr as f32 / 100.0) * k as f32 / 16.0; pos + vec2(a.cos(), a.sin()) * (dr + 1.6 * dot_s) }).collect();
            p.add(Shape::line(pts, Stroke::new(1.3, with_a(color, 0.95))));
        }
        if rat > 1 {
            for k in 0..rat { p.circle_filled(c + u * (rr - (9.5 + k as f32 * 3.6) * z), 1.35 * z.clamp(0.6, 1.4), with_a(color, 0.9)); }
        }
        if Some(i) == hs { p.circle_stroke(pos, 9.5 * dot_s, Stroke::new(1.6, Color32::from_white_alpha(230))); }
        else if head { p.circle_stroke(pos, 8.0 * dot_s, Stroke::new(1.6, Color32::WHITE)); }
        if st.rec_mark == Some((pk.id, i)) {
            let red = Color32::from_rgb(0xff, 0x4d, 0x4d);
            p.circle_stroke(pos, 11.5 * dot_s, Stroke::new(2.0, red));
            p.circle_filled(c + u * (rr + 17.0 * z), 3.2 * z.clamp(0.6, 1.4), red);
        }
    }
}

fn draw_chips(p: &Painter, st: &DrawState, pk: &pt_core::Puck, alpha: f32) {
    let view = st.view;
    let bar = hit::chip_bar(st.scene, pk, st.ctx);
    let rect = Rect::from_min_max(view.to_screen(bar.x0, bar.y0), view.to_screen(bar.x1, bar.y1));
    let pal = crate::theme::pal_of(st.light);
    p.add(egui::epaint::Shadow { offset: [0, 4], blur: 12, spread: 0, color: Color32::from_black_alpha((70.0 * alpha) as u8) }.as_shape(rect, rect.height() / 2.0));
    p.rect_filled(rect, rect.height() / 2.0, crate::theme::alpha(pal.panel, 0.96 * alpha));
    p.rect_stroke(rect, rect.height() / 2.0, Stroke::new(1.0, crate::theme::alpha(pal.line_strong, alpha)), StrokeKind::Inside);
    for (chip, cx, cy, bw, bh) in &bar.items {
        let c = view.to_screen(*cx, *cy);
        let rad = (bw.min(*bh) * view.z() * 0.42).max(6.0);
        let hot = matches!(st.hover, Some(Hit { puck, zone: Zone::Chip(k) }) if puck == pk.id && k == *chip);
        let (txt, on, col) = match chip {
            Chip::Solo => ("S", st.solo == Some(pk.id), Color32::from_rgb(0xff, 0xd1, 0x66)),
            Chip::Mute => ("M", pk.mute, Color32::from_rgb(0xff, 0x6b, 0x6b)),
            Chip::Bypass => ("B", pk.bypass, Color32::from_rgb(0x7f, 0xe0, 0xff)),
            Chip::Delete => ("✕", false, Color32::from_rgb(0xff, 0x8c, 0x8c)),
        };
        let ccol = crate::theme::on_surface(col, st.light);
        if hot { crate::theme::glow(p, c, rad * 2.4, 0.3, with_a(col, 0.35 * alpha)); }
        p.circle_filled(c, rad, if on { with_a(col, 0.95 * alpha) } else if hot { with_a(ccol, 0.28 * alpha) } else { with_a(ccol, 0.12 * alpha) });
        p.text(c, Align2::CENTER_CENTER, txt, bold_font(rad * 1.1), if on { Color32::from_rgb(0x0b, 0x0e, 0x16) } else { with_a(ccol, alpha) });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn arc_points_start_end() {
        let c = pos2(100.0, 100.0);
        let pts = arc_points(c, 50.0, 0.0, 1.0);
        let a = pts[0]; let b = *pts.last().unwrap();
        // −135° and +135° from "top": bottom left and bottom right respectively
        assert!(a.x < c.x && a.y > c.y);
        assert!(b.x > c.x && b.y > c.y);
        let mid = knob_pos(c, 50.0, 0.5);
        assert!((mid.x - 100.0).abs() < 0.01 && (mid.y - 50.0).abs() < 0.01);
    }
    #[test] fn bezier_connects_endpoints() {
        let pts = bez(pos2(0.0, 0.0), pos2(100.0, 0.0), 0.1);
        assert_eq!(pts[0], pos2(0.0, 0.0));
        assert!((pts.last().unwrap().x - 100.0).abs() < 0.01);
    }
    /// timing: 30 pucks, the whole frame build-up (layout, drawing, tessellation). Clearly slower in a debug build (without optimisation) than
    /// in release; the limit catches only gross regressions. The goal "frame < 8 ms" applies to `--release` (see README).
    #[test] fn frame_time_with_30_pucks() {
        use crate::table::view::{show, TableEnv, TableState};
        let mut doc = crate::doc::Doc::new(pt_core::Scene::default());
        let types = ["kick", "snare", "hat", "bass", "arp", "pad", "filter", "delay", "reverb", "chorus"];
        for i in 0..30 { let _ = se::add_puck(&mut doc.scene, types[i % types.len()], (i % 6) as f32 * 190.0 - 500.0, (i / 6) as f32 * 190.0 - 400.0); }
        let mut st = TableState::default();
        st.fit_pending = true;
        let ctx = egui::Context::default();
        let mut best = f64::MAX;
        let mut sum = 0.0;
        let n = 12;
        for k in 0..n {
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 800.0))), time: Some(1.0 + k as f64 * 0.016), ..Default::default() };
            let t0 = std::time::Instant::now();
            let fo = ctx.run_ui(raw, |ui| {
                let mut env = TableEnv { doc: &mut doc, playing: true, play_step: Some(k as i64 % 16), time: k as f32 * 0.016, dt: 0.016, coarse: false, light: false, can_edit: true, prog_bar: 0, rec_mark: None, a11y: None };
                let _ = show(ui, &mut st, &mut env);
            });
            let _ = ctx.tessellate(fo.shapes.clone(), fo.pixels_per_point);
            let ms = t0.elapsed().as_secs_f64() * 1000.0;
            if k > 1 { best = best.min(ms); sum += ms; }
            fo.drop_without_applying_deltas();
        }
        eprintln!("Bildaufbau mit 30 Pucks: bestes {best:.1} ms, Mittel {:.1} ms (Debug-Bau)", sum / (n - 2) as f64);
        assert!(best < 60.0, "Bildaufbau viel zu langsam: {best} ms");
    }
}
