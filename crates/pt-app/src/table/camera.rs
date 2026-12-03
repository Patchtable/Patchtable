//! Camera of the table: world coordinates ↔ screen, zoom around the pointer, "Show all".
use crate::scene_ext::{self as se, ZOOM_MAX, ZOOM_MIN};
use egui::{pos2, vec2, Pos2, Rect, Vec2};
use pt_core::Scene;

/// Camera (center in world coordinates, zoom). Own copyable form of `pt_core::Camera`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera { pub x: f32, pub y: f32, pub z: f32 }
impl Default for Camera { fn default() -> Self { Camera { x: 0.0, y: 0.0, z: 0.9 } } }
impl From<&pt_core::Camera> for Camera { fn from(c: &pt_core::Camera) -> Self { Camera { x: c.x, y: c.y, z: c.z } } }
impl From<Camera> for pt_core::Camera { fn from(c: Camera) -> Self { pt_core::Camera { x: c.x, y: c.y, z: c.z } } }

#[derive(Debug, Clone, Copy)]
pub struct View {
    pub cam: Camera,
    /// drawing area on the screen
    pub rect: Rect,
}

impl View {
    pub fn new(cam: Camera, rect: Rect) -> Self { View { cam, rect } }
    pub fn z(&self) -> f32 { self.cam.z }
    pub fn to_screen(&self, wx: f32, wy: f32) -> Pos2 {
        let c = self.rect.center();
        pos2(c.x + (wx - self.cam.x) * self.cam.z, c.y + (wy - self.cam.y) * self.cam.z)
    }
    pub fn to_world(&self, p: Pos2) -> (f32, f32) {
        let c = self.rect.center();
        ((p.x - c.x) / self.cam.z + self.cam.x, (p.y - c.y) / self.cam.z + self.cam.y)
    }
    /// Visible area in world coordinates
    pub fn world_rect(&self) -> Rect {
        let (x0, y0) = self.to_world(self.rect.min);
        let (x1, y1) = self.to_world(self.rect.max);
        Rect::from_min_max(pos2(x0, y0), pos2(x1, y1))
    }
    pub fn pan_by_screen(&mut self, d: Vec2) {
        self.cam.x -= d.x / self.cam.z;
        self.cam.y -= d.y / self.cam.z;
    }
    /// Zoom around the screen point `at` (factor > 1 = zoom in)
    pub fn zoom_at(&mut self, at: Pos2, factor: f32) {
        let (wx, wy) = self.to_world(at);
        self.cam.z = (self.cam.z * factor).clamp(ZOOM_MIN, ZOOM_MAX);
        let c = self.rect.center();
        self.cam.x = wx - (at.x - c.x) / self.cam.z;
        self.cam.y = wy - (at.y - c.y) / self.cam.z;
    }
    pub fn zoom_center(&mut self, factor: f32) { let c = self.rect.center(); self.zoom_at(c, factor); }
    /// Fit all pucks
    pub fn fit(&mut self, scene: &Scene) {
        if scene.pucks.is_empty() { self.cam = Camera::default(); return; }
        let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for p in &scene.pucks {
            let r = se::radius(p) * 1.9;
            x0 = x0.min(p.x - r); x1 = x1.max(p.x + r); y0 = y0.min(p.y - r); y1 = y1.max(p.y + r);
        }
        self.fit_box(x0, y0, x1, y1);
    }
    pub fn fit_box(&mut self, x0: f32, y0: f32, x1: f32, y1: f32) {
        let w = (x1 - x0).max(10.0);
        let h = (y1 - y0).max(10.0);
        let size = self.rect.size();
        let z = (size.x * 0.92 / w).min(size.y * 0.92 / h).clamp(ZOOM_MIN, 1.4);
        self.cam = Camera { x: (x0 + x1) / 2.0, y: (y0 + y1) / 2.0, z };
    }
    /// Fly to a puck and zoom in
    pub fn focus(&mut self, x: f32, y: f32) {
        self.cam.x = x; self.cam.y = y; self.cam.z = self.cam.z.max(1.6).min(2.2);
    }
}

/// Smooth camera move (for "Show all", F): moves the camera towards the target
#[derive(Debug, Clone, Copy)]
pub struct Tween { pub target: Camera }
impl Tween {
    /// One step; returns true while still moving
    pub fn step(&self, cam: &mut Camera, dt: f32) -> bool {
        let k = 1.0 - (-dt * 9.0).exp();
        cam.x += (self.target.x - cam.x) * k;
        cam.y += (self.target.y - cam.y) * k;
        cam.z *= (self.target.z / cam.z).powf(k);
        let d = (self.target.x - cam.x).abs() + (self.target.y - cam.y).abs() + (self.target.z - cam.z).abs() * 100.0;
        if d < 0.3 { *cam = self.target; false } else { true }
    }
}
pub fn v2(x: f32, y: f32) -> Vec2 { vec2(x, y) }

#[cfg(test)]
mod tests {
    use super::*;
    fn view() -> View { View::new(Camera { x: 10.0, y: -20.0, z: 0.8 }, Rect::from_min_size(pos2(100.0, 50.0), vec2(800.0, 600.0))) }
    #[test] fn roundtrip() {
        let v = view();
        let p = v.to_screen(33.0, 44.0);
        let (x, y) = v.to_world(p);
        assert!((x - 33.0).abs() < 1e-3 && (y - 44.0).abs() < 1e-3);
    }
    #[test] fn center_maps_to_cam() {
        let v = view();
        let (x, y) = v.to_world(v.rect.center());
        assert!((x - 10.0).abs() < 1e-4 && (y + 20.0).abs() < 1e-4);
    }
    #[test] fn zoom_keeps_point_fixed() {
        let mut v = view();
        let at = pos2(300.0, 200.0);
        let before = v.to_world(at);
        v.zoom_at(at, 1.7);
        let after = v.to_world(at);
        assert!((before.0 - after.0).abs() < 1e-3 && (before.1 - after.1).abs() < 1e-3);
    }
    #[test] fn zoom_is_clamped() {
        let mut v = view();
        for _ in 0..50 { v.zoom_center(2.0); }
        assert_eq!(v.cam.z, ZOOM_MAX);
        for _ in 0..80 { v.zoom_center(0.5); }
        assert_eq!(v.cam.z, ZOOM_MIN);
    }
    #[test] fn fit_contains_all() {
        let mut s = Scene::default();
        se::add_puck(&mut s, "kick", 800.0, 300.0);
        se::add_puck(&mut s, "bass", -700.0, -100.0);
        let mut v = view();
        v.fit(&s);
        let wr = v.world_rect();
        for p in &s.pucks { assert!(wr.contains(pos2(p.x, p.y))); }
    }
}
