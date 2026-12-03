//! Preview while dragging a puck from the bar onto the table ("ghost puck").
//!
//! As long as the pointer is over the table with a puck from the bar, the table shows the puck as it will look after release:
//! same size, control arcs and **range** (the dashed circle `LINK_RANGE`, within which a puck finds its nearest
//! effect or slave and modulators their target). Plus the connection it would get and the pucks that
//! would choose it as their next effect. The location is the same as when dropping (`placement`), so nothing moves on release.
use super::camera::View;
use super::hit;
use crate::scene_ext::{self as se, MAX_PUCKS};
use egui::Pos2;
use pt_core::catalog::{self, Kind};
use pt_core::world::{compute_links, Dest, Links};
use pt_core::{PuckId, Scene};

/// preview of a puck from the bar
#[derive(Debug, Clone, PartialEq)]
pub struct Ghost {
    /// puck type
    pub ty: String,
    /// world position where the puck lands on release
    pub x: f32,
    pub y: f32,
    /// radius of the puck in world units (as for the placed puck)
    pub radius: f32,
    /// where the puck sends its signal or what it modulates (`None`: nothing)
    pub target: Option<Dest>,
    /// pucks that would send their signal to this puck in future (it is closer than their current target)
    pub feeds: Vec<PuckId>,
}

/// location where a puck dragged from the bar lands (avoids occupied spots). Preview and dropping call the same code.
pub fn placement(scene: &Scene, wx: f32, wy: f32) -> (f32, f32) { hit::free_spot(scene, wx, wy) }

/// Can this type still be added? (maximum count, free slave key)
pub fn can_add(scene: &Scene, ty: &str) -> bool {
    ty != "master" && catalog::is_known(ty) && scene.pucks.len() < MAX_PUCKS && (ty != "bus" || scene.free_slot().is_some())
}

/// wiring a new puck of this type would get at this spot – computed with the real `compute_links` on a slim
/// copy (pucks only), so that preview and result cannot drift apart (also with feedback and fixed cables).
/// Returns the target of the new puck (effect/slave/master, or for modulators the modulated puck) and the pucks that then
/// switch over to it (`links`: the current wiring).
pub fn preview(scene: &Scene, links: &Links, ty: &str, x: f32, y: f32) -> (Option<Dest>, Vec<PuckId>) {
    let mut t = Scene { pucks: scene.pucks.clone(), next_id: scene.next_id, manual_cables: scene.manual_cables, ..Scene::default() };
    let Some(id) = se::add_puck(&mut t, ty, x, y) else { return (None, Vec::new()) };
    let after = compute_links(&t);
    let target = match catalog::kind(ty) {
        Some(Kind::Mod) => after.modulation.get(&id).copied().flatten().map(Dest::Puck),
        _ => after.audio.get(&id).copied(),
    };
    let mut feeds: Vec<PuckId> = after.audio.iter()
        .filter(|(pid, d)| **pid != id && **d == Dest::Puck(id) && links.audio.get(pid) != Some(&Dest::Puck(id)))
        .map(|(pid, _)| *pid).collect();
    feeds.sort_unstable();
    (target, feeds)
}

/// preview for the pointer position `pointer` (screen) or `None`: pointer not over the table, editing locked,
/// type not addable.
pub fn ghost_at(scene: &Scene, links: &Links, view: &View, pointer: Option<Pos2>, ty: &str, can_edit: bool) -> Option<Ghost> {
    let pp = pointer?;
    if !can_edit || !view.rect.contains(pp) || !can_add(scene, ty) { return None; }
    let (wx, wy) = view.to_world(pp);
    let (x, y) = placement(scene, wx, wy);
    let (target, feeds) = preview(scene, links, ty, x, y);
    Some(Ghost { ty: ty.to_string(), x, y, radius: pt_core::world::radius_of(ty), target, feeds })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::table::camera::Camera;
    use pt_core::Target;
    use egui::{pos2, vec2, Rect};

    fn view(z: f32) -> View { View::new(Camera { x: 0.0, y: 0.0, z }, Rect::from_min_size(pos2(100.0, 50.0), vec2(800.0, 600.0))) }
    const TYPES: &[&str] = &["kick", "snare", "bass", "pad", "arp", "reverb", "delay", "filter", "lfo", "bus", "chord", "sample"];

    /// size and location of the preview == size and location of the puck placed later, at different zoom
    #[test] fn ghost_matches_placed_puck_at_every_zoom() {
        for z in [0.4_f32, 0.75, 1.0, 1.6, 2.5] {
            let v = view(z);
            for ty in TYPES {
                for off in [vec2(0.0, 0.0), vec2(137.0, -61.0), vec2(-300.0, 220.0)] {
                    let mut s = Scene::default();
                    let pp = v.rect.center() + off;
                    let g = ghost_at(&s, &Links::default(), &v, Some(pp), ty, true).unwrap_or_else(|| panic!("{ty}: keine Vorschau"));
                    let (px, py) = placement(&s, v.to_world(pp).0, v.to_world(pp).1);
                    let id = se::add_puck(&mut s, ty, px, py).unwrap();
                    let p = s.puck(id).unwrap();
                    assert_eq!((g.x, g.y), (p.x, p.y), "{ty} z={z}: Ort");
                    assert_eq!(g.radius, se::radius(p), "{ty} z={z}: Radius");
                    // screen center of the preview lies where the puck is drawn afterwards
                    let sp = v.to_screen(g.x, g.y);
                    if (px, py) == v.to_world(pp) { assert!((sp - pp).length() < 0.01, "{ty} z={z}: Bildschirmort {sp:?} statt {pp:?}"); }
                    else { assert!(((sp - pp).length() / z) > se::R * 0.5, "{ty} z={z}: wurde ohne Grund verschoben"); }
                }
            }
        }
    }
    /// occupied spot: preview and dropping avoid it in the same way
    #[test] fn blocked_spot_moves_ghost_like_the_drop() {
        let v = view(1.0);
        let mut s = Scene::default();
        let w = v.to_world(v.rect.center());
        se::add_puck(&mut s, "kick", w.0, w.1).unwrap();
        let g = ghost_at(&s, &Links::default(), &v, Some(v.rect.center()), "snare", true).unwrap();
        assert!(((g.x - w.0).powi(2) + (g.y - w.1).powi(2)).sqrt() > 2.0 * se::R, "überlappt den Puck darunter");
        let (fx, fy) = placement(&s, w.0, w.1);
        assert_eq!((g.x, g.y), (fx, fy));
    }
    #[test] fn no_ghost_outside_table_or_when_not_allowed() {
        let v = view(1.0);
        let s = Scene::default();
        let l = Links::default();
        assert!(ghost_at(&s, &l, &v, Some(pos2(20.0, 20.0)), "kick", true).is_none(), "links/oben außerhalb");
        assert!(ghost_at(&s, &l, &v, Some(pos2(950.0, 300.0)), "kick", true).is_none(), "rechts außerhalb");
        assert!(ghost_at(&s, &l, &v, None, "kick", true).is_none(), "kein Zeiger");
        assert!(ghost_at(&s, &l, &v, Some(v.rect.center()), "kick", false).is_none(), "Bearbeiten gesperrt");
        assert!(ghost_at(&s, &l, &v, Some(v.rect.center()), "master", true).is_none(), "Master lässt sich nicht ziehen");
        assert!(ghost_at(&s, &l, &v, Some(v.rect.center()), "gibt-es-nicht", true).is_none());
        assert!(ghost_at(&s, &l, &v, Some(v.rect.center()), "kick", true).is_some());
    }
    #[test] fn no_ghost_when_the_limit_is_reached() {
        let v = view(1.0);
        let mut s = Scene::default();
        let mut i = 0;
        while s.pucks.len() < MAX_PUCKS { se::add_puck(&mut s, "hat", (i % 16) as f32 * 120.0, (i / 16) as f32 * 120.0).unwrap(); i += 1; }
        assert!(ghost_at(&s, &Links::default(), &v, Some(v.rect.center()), "kick", true).is_none());
    }
    #[test] fn bus_needs_a_free_slot() {
        let mut s = Scene::default();
        let mut n = 0;
        while se::add_puck(&mut s, "bus", n as f32 * 300.0, 700.0).is_some() { n += 1; }
        assert!(n >= 1);
        assert!(!can_add(&s, "bus"));
        assert!(can_add(&s, "kick"));
    }

    /// The preview matches the real wiring: target of the new puck and the pucks that switch over to it
    #[test] fn preview_agrees_with_compute_links() {
        let mut base = Scene::default();
        let r1 = se::add_puck(&mut base, "reverb", 220.0, 0.0).unwrap();
        let d1 = se::add_puck(&mut base, "delay", -180.0, 140.0).unwrap();
        let k = se::add_puck(&mut base, "kick", 120.0, 120.0).unwrap();
        let sn = se::add_puck(&mut base, "snare", -300.0, 20.0).unwrap();
        let far = se::add_puck(&mut base, "bass", 900.0, 900.0).unwrap();
        let pinned = se::add_puck(&mut base, "hat", 60.0, -60.0).unwrap();
        base.puck_mut(pinned).unwrap().to = Target::Master;
        let _ = (r1, d1, k, sn, far);
        let links = compute_links(&base);
        let spots = [(0.0, 0.0), (150.0, 60.0), (-150.0, 80.0), (-420.0, 10.0), (800.0, 800.0), (900.0, 900.0), (300.0, -200.0), (0.0, 400.0)];
        for ty in TYPES {
            for &(x, y) in &spots {
                let mut s = base.clone();
                let mut manual = s.clone(); manual.manual_cables = true;
                for sc in [&mut s, &mut manual] {
                    let (target, feeds) = preview(sc, &compute_links(sc), ty, x, y);
                    let id = se::add_puck(sc, ty, x, y).unwrap();
                    let real = compute_links(sc);
                    let real_target = match catalog::kind(ty) {
                        Some(Kind::Mod) => real.modulation.get(&id).copied().flatten().map(Dest::Puck),
                        _ => real.audio.get(&id).copied(),
                    };
                    assert_eq!(target, real_target, "{ty} bei ({x},{y}) manuell={}: Ziel", sc.manual_cables);
                    // pucks that now run differently than before are exactly the preview
                    let before = compute_links(&base);
                    let mut changed: Vec<PuckId> = base.pucks.iter().filter(|p| p.ty != "master" && !matches!(catalog::kind(&p.ty), Some(Kind::Mod)))
                        .filter(|p| real.audio.get(&p.id).copied() == Some(Dest::Puck(id)) && before.audio.get(&p.id).copied() != Some(Dest::Puck(id))).map(|p| p.id).collect();
                    changed.sort_unstable();
                    assert_eq!(feeds, changed, "{ty} bei ({x},{y}) manuell={}: Pucks, die auf ihn umschwenken", sc.manual_cables);
                }
            }
        }
        let _ = (&links, base);
    }
    #[test] fn feeds_ignore_pinned_and_out_of_range_pucks() {
        let mut s = Scene::default();
        let a = se::add_puck(&mut s, "kick", 100.0, 0.0).unwrap();
        let b = se::add_puck(&mut s, "snare", 100.0, 20.0).unwrap();
        let c = se::add_puck(&mut s, "hat", 2000.0, 0.0).unwrap();
        s.puck_mut(b).unwrap().to = Target::Master;
        let l = compute_links(&s);
        let (t, f) = preview(&s, &l, "reverb", 0.0, 0.0);
        assert_eq!(t, Some(Dest::Master));
        assert_eq!(f, vec![a], "fest verkabelter ({b}) und weit entfernter ({c}) Puck bleiben draußen");
    }
}
