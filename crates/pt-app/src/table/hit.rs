//! Hit zones on the table (port of `hitZone`/`hitTest`/`chipBar`/`stepView` from js/world.js). Pure logic, without egui drawing.
use crate::scene_ext::{self as se, Kind, STEP_RING};
use pt_core::{Puck, PuckId, Scene};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Chip { Solo, Mute, Bypass, Delete }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zone {
    Body,
    /// Rim = main control
    Rim,
    /// outer ring = secondary control
    Ring,
    /// Output jack (cable mode)
    Socket,
    /// Point of the step ring (absolute step)
    Step(usize),
    /// bar tab below the ring
    Bar(usize),
    Chip(Chip),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hit { pub puck: PuckId, pub zone: Zone }

#[derive(Debug, Clone, Copy)]
pub struct Zones { pub body: f32, pub rim: f32, pub ring: f32, pub step_w: f32, pub step_r: f32, pub sock: f32 }

pub struct HitCtx<'a> {
    pub z: f32,
    pub coarse: bool,
    pub selected: Option<PuckId>,
    /// single selection present? (only then do pucks show their step ring on selection)
    pub playing_step: Option<i64>,
    pub view_bar: &'a HashMap<PuckId, usize>,
    /// puck whose button bar is currently visible
    pub chips_for: Option<PuckId>,
    /// drawing order, topmost last (master first); empty = scene order
    pub front: Option<PuckId>,
}

pub fn zones(p: &Puck, c: &HitCtx) -> Zones {
    if !c.coarse { return Zones { body: 0.68, rim: 1.12, ring: 1.78, step_w: 0.45, step_r: 0.36, sock: 0.3 }; }
    let px = se::radius(p) * c.z;
    let body = (22.0 / px).max(0.68);
    let rim = body + (30.0 / px).max(0.44);
    Zones { body, rim, ring: rim + (30.0 / px).max(0.66), step_w: (16.0 / px).max(0.45), step_r: (20.0 / px).max(0.36), sock: (24.0 / px).max(0.3) }
}

pub fn steps_visible(p: &Puck, c: &HitCtx) -> bool {
    se::has_pattern(&p.ty) && c.z >= 0.4 && (c.z >= 1.6 || c.selected == Some(p.id))
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StepView { pub off: usize, pub slots: usize, pub bars: usize, pub bar: usize, pub total: usize, pub follow: bool }
pub fn step_view(p: &Puck, c: &HitCtx) -> StepView {
    let total = se::pat_len(p);
    if total <= 32 { return StepView { off: 0, slots: total, bars: 1, bar: 0, total, follow: false }; }
    let bars = total.div_ceil(16);
    let fixed = c.view_bar.get(&p.id).copied();
    let bar = match fixed {
        Some(b) => b,
        None => c.playing_step.map(|g| ((g.rem_euclid(total as i64)) / 16) as usize).unwrap_or(0),
    }.min(bars - 1);
    StepView { off: bar * 16, slots: 16, bars, bar, total, follow: fixed.is_none() }
}
pub fn bar_tab(p: &Puck, k: usize, bars: usize) -> (f32, f32, f32, f32) {
    let r = se::radius(p);
    (p.x + (k as f32 - (bars as f32 - 1.0) / 2.0) * 22.0, p.y + STEP_RING * r + 17.0, 18.0, 11.0)
}
/// world position of the step dot with slot `idx` in a ring with `n` slots
pub fn step_pos(p: &Puck, idx: usize, n: usize) -> (f32, f32) {
    let ang = idx as f32 / n as f32 * std::f32::consts::TAU;
    let r = se::radius(p);
    (p.x + ang.sin() * STEP_RING * r, p.y - ang.cos() * STEP_RING * r)
}
pub fn socket_pos(p: &Puck) -> (f32, f32) { (p.x, p.y + se::radius(p) * 1.5) }

/// the button bar (pill) above the puck
#[derive(Debug, Clone)]
pub struct ChipBar { pub x0: f32, pub y0: f32, pub x1: f32, pub y1: f32, pub bottom: bool, pub s: f32, pub items: Vec<(Chip, f32, f32, f32, f32)> }

pub fn chip_kinds(p: &Puck) -> Vec<Chip> {
    let k = se::kind(p);
    let mut v = vec![];
    if k == Kind::Source { v.push(Chip::Solo); }
    if matches!(k, Kind::Source | Kind::Fx | Kind::Bus | Kind::Master) { v.push(Chip::Mute); }
    if k == Kind::Fx { v.push(Chip::Bypass); }
    if k != Kind::Master { v.push(Chip::Delete); }
    v
}

pub fn chip_bar(scene: &Scene, p: &Puck, c: &HitCtx) -> ChipBar {
    let z = c.z;
    let s = 1.0 / z;
    let r = se::radius(p);
    let kinds = chip_kinds(p);
    let bh_px = if c.coarse { 32.0 } else { (r * z * 0.55).clamp(18.0, 26.0) };
    let bh = bh_px * s;
    let bw = bh_px * if c.coarse { 1.15 } else { 1.2 } * s;
    let pad = 3.0 * s;
    let w = kinds.len() as f32 * bw + pad * 2.0;
    let h = bh + pad * 2.0;
    let steps = steps_visible(p, c);
    let top = p.y - (if steps { STEP_RING * r + 14.0 * s } else { 1.45 * r + 11.0 * s }) - h / 2.0;
    let info = pt_core::catalog::info(&p.ty);
    let mut lines = 2 + info.map(|i| i.c.is_some() as i32).unwrap_or(0) + se::uses_sample(&p.ty) as i32;
    if steps && (p.steps.is_some() || p.notes.is_some()) { lines += 1; }
    let tabs = if steps && se::pat_len(p) > 32 { 20.0 } else { 0.0 };
    let bottom = p.y + r * (if steps { 2.55 } else { 1.95 }) + tabs + 16.0 * (lines as f32 - 1.0) + 20.0 + 6.0 * s + h / 2.0;
    let hits = |cy: f32| scene.pucks.iter().any(|q| {
        if q.id == p.id { return false; }
        let dx = ((q.x - p.x).abs() - w / 2.0).max(0.0);
        let dy = ((q.y - cy).abs() - h / 2.0).max(0.0);
        dx.hypot(dy) < se::radius(q) * 1.15
    });
    let bottom_pos = hits(top) && !hits(bottom);
    let cy = if bottom_pos { bottom } else { top };
    let items = kinds.iter().enumerate().map(|(i, k)| (*k, p.x - w / 2.0 + pad + bw / 2.0 + i as f32 * bw, cy, bw, bh)).collect();
    ChipBar { x0: p.x - w / 2.0, x1: p.x + w / 2.0, y0: cy - h / 2.0, y1: cy + h / 2.0, bottom: bottom_pos, s, items }
}

/// hit without buttons: body, edge, jack, steps, outer ring. `order` = puck ids from bottom to top.
pub fn hit_zone(scene: &Scene, order: &[PuckId], wx: f32, wy: f32, c: &HitCtx) -> Option<Hit> {
    let passes: [u8; 4] = if c.coarse { [1, 0, 2, 3] } else { [0, 1, 2, 3] };
    for pass in passes {
        for id in order.iter().rev() {
            let Some(p) = scene.puck(*id) else { continue };
            let r = se::radius(p);
            let zn = zones(p, c);
            let dd = ((wx - p.x).powi(2) + (wy - p.y).powi(2)).sqrt() / r;
            match pass {
                0 => {
                    if dd < zn.body { return Some(Hit { puck: p.id, zone: Zone::Body }); }
                    if dd < zn.rim { return Some(Hit { puck: p.id, zone: Zone::Rim }); }
                }
                1 => {
                    if scene.manual_cables && se::has_socket(p) {
                        let (sx, sy) = socket_pos(p);
                        if ((wx - sx).powi(2) + (wy - sy).powi(2)).sqrt() < r * zn.sock { return Some(Hit { puck: p.id, zone: Zone::Socket }); }
                    }
                }
                2 => {
                    if steps_visible(p, c) {
                        let sv = step_view(p, c);
                        if sv.bars > 1 {
                            for k in 0..sv.bars {
                                let (tx, ty, tw, th) = bar_tab(p, k, sv.bars);
                                if (wx - tx).abs() < tw / 2.0 + 2.0 && (wy - ty).abs() < th / 2.0 + 2.0 { return Some(Hit { puck: p.id, zone: Zone::Bar(k) }); }
                            }
                        }
                        if (dd - STEP_RING).abs() < zn.step_w {
                            let th = (wx - p.x).atan2(-(wy - p.y));
                            let n = sv.slots as i64;
                            let idx = (((th / std::f32::consts::TAU * n as f32).round() as i64 % n) + n) % n;
                            let (sx, sy) = step_pos(p, idx as usize, sv.slots);
                            let lim = (r * zn.step_r).min(std::f32::consts::TAU * STEP_RING * r / n as f32 * 0.5);
                            if sv.off + (idx as usize) < sv.total && ((wx - sx).powi(2) + (wy - sy).powi(2)).sqrt() < lim {
                                return Some(Hit { puck: p.id, zone: Zone::Step(sv.off + idx as usize) });
                            }
                        }
                    }
                }
                _ => { if dd < zn.ring { return Some(Hit { puck: p.id, zone: Zone::Ring }); } }
            }
        }
    }
    None
}

/// with buttons: the visible bar lies above everything
pub fn hit_test(scene: &Scene, order: &[PuckId], wx: f32, wy: f32, c: &HitCtx) -> Option<Hit> {
    if let Some(id) = c.chips_for {
        if let Some(p) = scene.puck(id) {
            let b = chip_bar(scene, p, c);
            if wx >= b.x0 && wx <= b.x1 && wy >= b.y0 && wy <= b.y1 {
                let best = b.items.iter().min_by(|a, b2| (wx - a.1).abs().partial_cmp(&(wx - b2.1).abs()).unwrap())?;
                return Some(Hit { puck: id, zone: Zone::Chip(best.0) });
            }
        }
    }
    hit_zone(scene, order, wx, wy, c)
}

/// drawing order: master first, then the others in scene order, `front` last
pub fn draw_order(scene: &Scene, front: Option<PuckId>) -> Vec<PuckId> {
    let mut v: Vec<PuckId> = scene.pucks.iter().filter(|p| p.ty == "master").map(|p| p.id).collect();
    v.extend(scene.pucks.iter().filter(|p| p.ty != "master").map(|p| p.id));
    if let Some(f) = front {
        if let Some(i) = v.iter().position(|x| *x == f) { let x = v.remove(i); v.push(x); }
    }
    v
}

/// pucks whose circle touches the rectangle (world); the master counts only if its center is inside the frame
pub fn pucks_in_rect(scene: &Scene, x0: f32, y0: f32, x1: f32, y1: f32) -> Vec<PuckId> {
    let (x0, x1) = (x0.min(x1), x0.max(x1));
    let (y0, y1) = (y0.min(y1), y0.max(y1));
    scene.pucks.iter().filter(|p| {
        if se::is_master(p) { return p.x >= x0 && p.x <= x1 && p.y >= y0 && p.y <= y1; }
        let cx = p.x.clamp(x0, x1);
        let cy = p.y.clamp(y0, y1);
        ((p.x - cx).powi(2) + (p.y - cy).powi(2)).sqrt() <= se::radius(p)
    }).map(|p| p.id).collect()
}

/// nearest free spot without overlap near (x, y)
pub fn free_spot(scene: &Scene, x: f32, y: f32) -> (f32, f32) {
    let ok = |px: f32, py: f32| scene.pucks.iter().all(|q| ((q.x - px).powi(2) + (q.y - py).powi(2)).sqrt() > se::radius(q) + se::R + 10.0);
    if ok(x, y) { return (x, y); }
    for ring in 1..40 {
        let rr = ring as f32 * 60.0;
        let n = (ring * 6).max(6);
        for i in 0..n {
            let a = i as f32 / n as f32 * std::f32::consts::TAU;
            let (px, py) = (x + a.cos() * rr, y + a.sin() * rr);
            if ok(px, py) { return (px, py); }
        }
    }
    (x, y)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene_ext::add_puck;
    fn ctx<'a>(vb: &'a HashMap<PuckId, usize>, sel: Option<PuckId>, z: f32) -> HitCtx<'a> {
        HitCtx { z, coarse: false, selected: sel, playing_step: None, view_bar: vb, chips_for: None, front: None }
    }
    fn setup() -> (Scene, PuckId) {
        let mut s = Scene::default();
        let k = add_puck(&mut s, "kick", 300.0, 0.0).unwrap();
        (s, k)
    }
    #[test] fn body_rim_ring() {
        let (s, k) = setup();
        let vb = HashMap::new();
        let c = ctx(&vb, None, 1.0);
        let order = draw_order(&s, None);
        assert_eq!(hit_zone(&s, &order, 300.0, 0.0, &c), Some(Hit { puck: k, zone: Zone::Body }));
        assert_eq!(hit_zone(&s, &order, 300.0 + 46.0 * 0.9, 0.0, &c).unwrap().zone, Zone::Rim);
        assert_eq!(hit_zone(&s, &order, 300.0 + 46.0 * 1.5, 0.0, &c).unwrap().zone, Zone::Ring);
        assert_eq!(hit_zone(&s, &order, 300.0 + 46.0 * 2.0, 0.0, &c), None);
    }
    #[test] fn step_points_only_when_visible() {
        let (s, k) = setup();
        let vb = HashMap::new();
        let order = draw_order(&s, None);
        // Step 0 is at the top (angle 0)
        let (sx, sy) = step_hit_pos(&s, k);
        assert_eq!(hit_zone(&s, &order, sx, sy, &ctx(&vb, None, 1.0)), None);
        let h = hit_zone(&s, &order, sx, sy, &ctx(&vb, Some(k), 1.0)).unwrap();
        assert_eq!(h, Hit { puck: k, zone: Zone::Step(0) });
        // zoomed far in, no selection is needed
        assert!(matches!(hit_zone(&s, &order, sx, sy, &ctx(&vb, None, 2.0)).unwrap().zone, Zone::Step(0)));
    }
    fn step_hit_pos(s: &Scene, k: PuckId) -> (f32, f32) { let p = s.puck(k).unwrap(); step_pos(p, 0, 16) }
    #[test] fn socket_only_in_manual() {
        let (mut s, k) = setup();
        let vb = HashMap::new();
        let c = ctx(&vb, None, 1.0);
        let (sx, sy) = socket_pos(s.puck(k).unwrap());
        let order = draw_order(&s, None);
        assert_ne!(hit_zone(&s, &order, sx, sy, &c).map(|h| h.zone), Some(Zone::Socket));
        s.manual_cables = true;
        assert_eq!(hit_zone(&s, &order, sx, sy, &c).unwrap().zone, Zone::Socket);
    }
    #[test] fn multi_bar_view() {
        let (mut s, k) = setup();
        s.puck_mut(k).unwrap().len = 64;
        let vb = HashMap::new();
        let mut c = ctx(&vb, Some(k), 1.0);
        c.playing_step = Some(37);
        let sv = step_view(s.puck(k).unwrap(), &c);
        assert_eq!((sv.bars, sv.bar, sv.off, sv.slots, sv.total), (4, 2, 32, 16, 64));
        let mut vb2 = HashMap::new(); vb2.insert(k, 0usize);
        let c2 = ctx(&vb2, Some(k), 1.0);
        assert_eq!(step_view(s.puck(k).unwrap(), &c2).bar, 0);
    }
    #[test] fn topmost_puck_wins() {
        let mut s = Scene::default();
        let a = add_puck(&mut s, "kick", 300.0, 0.0).unwrap();
        let b = add_puck(&mut s, "snare", 320.0, 0.0).unwrap();
        let vb = HashMap::new();
        let c = ctx(&vb, None, 1.0);
        assert_eq!(hit_zone(&s, &draw_order(&s, None), 310.0, 0.0, &c).unwrap().puck, b);
        assert_eq!(hit_zone(&s, &draw_order(&s, Some(a)), 310.0, 0.0, &c).unwrap().puck, a);
    }
    #[test] fn chips_hit_first() {
        let (s, k) = setup();
        let vb = HashMap::new();
        let mut c = ctx(&vb, None, 1.0);
        c.chips_for = Some(k);
        let p = s.puck(k).unwrap();
        let bar = chip_bar(&s, p, &c);
        let it = bar.items.last().unwrap();
        let h = hit_test(&s, &draw_order(&s, None), it.1, it.2, &c).unwrap();
        assert_eq!(h.zone, Zone::Chip(Chip::Delete));
        assert_eq!(bar.items.len(), 3); // Solo, Mute, Delete
    }
    #[test] fn box_select() {
        let (mut s, k) = setup();
        let m = se::master_id(&s).unwrap();
        // the frame touches the edge of the kick but does not include the center of the master
        let ids = pucks_in_rect(&s, 250.0, -20.0, 270.0, 20.0);
        assert_eq!(ids, vec![k]);
        let ids = pucks_in_rect(&s, -10.0, -10.0, 10.0, 10.0);
        assert_eq!(ids, vec![m]);
        let ids = pucks_in_rect(&s, 40.0, -10.0, 60.0, 10.0);
        assert!(ids.is_empty(), "Master zählt nur mit Mitte");
        s.puck_mut(k).unwrap().x = 1000.0;
    }
    #[test] fn free_spot_avoids_overlap() {
        let (s, _) = setup();
        let (x, y) = free_spot(&s, 300.0, 0.0);
        assert!(((x - 300.0).powi(2) + y.powi(2)).sqrt() > 50.0);
    }
}
