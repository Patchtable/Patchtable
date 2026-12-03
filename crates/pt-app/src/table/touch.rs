//! Touch gestures on the table (for tablets): pure logic without a UI, so that it can be tested.
//! - One finger on an empty area drags the table; a long press (without slipping away) starts the selection frame.
//! - A long press on the jack of a puck removes its own cables.
//! - Two fingers: pinch zooms, moving moves the table; over a puck: rotating = main control (a), spreading = second control (b).
//! - Swiping: in the bank a quick swipe to the left deletes an entry (`swipe`).
use egui::{Pos2, Vec2};

/// Duration of a long press in seconds
pub const LONG_PRESS_SECS: f64 = 0.55;
/// movement in pixels from which a press counts as dragging
pub const SLOP: f32 = 9.0;

/// watches a pressed finger for "long press"
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LongPress { pub t0: f64, pub p0: Pos2, pub fired: bool, pub slipped: bool }

impl LongPress {
    pub fn new(t0: f64, p0: Pos2) -> Self { LongPress { t0, p0, fired: false, slipped: false } }
    /// progress 0…1 (for display)
    pub fn progress(&self, now: f64, pos: Pos2) -> f32 { if self.fired || self.slipped || self.moved(pos) { 0.0 } else { (((now - self.t0) / LONG_PRESS_SECS) as f32).clamp(0.0, 1.0) } }
    pub fn moved(&self, pos: Pos2) -> bool { pos.distance(self.p0) > SLOP }
    /// returns `true` exactly once when the finger has rested long enough
    pub fn update(&mut self, now: f64, pos: Pos2) -> bool {
        if self.moved(pos) { self.slipped = true; }
        if self.fired || self.slipped { return false; }
        if now - self.t0 >= LONG_PRESS_SECS { self.fired = true; return true; }
        false
    }
}

/// two-finger gesture over a puck: rotating (radians) → change of a, spreading (factor) → change of b
pub fn pinch_to_knobs(rotation: f32, zoom: f32) -> (f32, f32) {
    let da = rotation / std::f32::consts::TAU * 1.5;
    let db = if zoom.is_finite() && zoom > 0.0 { (zoom - 1.0) * 1.2 } else { 0.0 };
    (if da.is_finite() { da } else { 0.0 }, db)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Swipe { Left, Right, Up, Down }

/// detect a swipe: at least `min_dist` pixels in at most `max_secs`, predominantly in one direction
pub fn swipe(delta: Vec2, secs: f64, min_dist: f32, max_secs: f64) -> Option<Swipe> {
    if secs > max_secs || secs < 0.0 { return None; }
    let (ax, ay) = (delta.x.abs(), delta.y.abs());
    if ax.max(ay) < min_dist { return None; }
    if ax >= ay * 1.8 { Some(if delta.x < 0.0 { Swipe::Left } else { Swipe::Right }) }
    else if ay >= ax * 1.8 { Some(if delta.y < 0.0 { Swipe::Up } else { Swipe::Down }) }
    else { None }
}

/// follows a finger in a list (bank): reports a swipe on release
#[derive(Debug, Clone, Copy, Default)]
pub struct SwipeTracker { start: Option<(f64, Pos2)> }
impl SwipeTracker {
    pub fn press(&mut self, t: f64, p: Pos2) { self.start = Some((t, p)); }
    pub fn cancel(&mut self) { self.start = None; }
    pub fn active(&self) -> bool { self.start.is_some() }
    pub fn release(&mut self, t: f64, p: Pos2) -> Option<Swipe> {
        let (t0, p0) = self.start.take()?;
        swipe(p - p0, t - t0, 70.0, 0.7)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{pos2, vec2};

    #[test] fn long_press_fires_once_when_still() {
        let mut l = LongPress::new(1.0, pos2(100.0, 100.0));
        assert!(!l.update(1.2, pos2(101.0, 100.0)));
        assert!(l.update(1.0 + LONG_PRESS_SECS + 0.01, pos2(102.0, 101.0)));
        assert!(!l.update(3.0, pos2(102.0, 101.0)), "nur einmal");
    }
    #[test] fn long_press_cancelled_by_movement() {
        let mut l = LongPress::new(0.0, pos2(0.0, 0.0));
        assert!(!l.update(0.2, pos2(40.0, 0.0)));
        assert!(!l.update(2.0, pos2(0.0, 0.0)), "einmal weggerutscht bleibt weggerutscht");
    }
    #[test] fn long_press_progress() {
        let l = LongPress::new(0.0, pos2(0.0, 0.0));
        assert_eq!(l.progress(0.0, pos2(0.0, 0.0)), 0.0);
        assert!((l.progress(LONG_PRESS_SECS / 2.0, pos2(0.0, 0.0)) - 0.5).abs() < 0.01);
        assert_eq!(l.progress(1.0, pos2(50.0, 0.0)), 0.0);
    }
    #[test] fn pinch_mapping() {
        let (a, b) = pinch_to_knobs(0.0, 1.0);
        assert_eq!((a, b), (0.0, 0.0));
        let (a, b) = pinch_to_knobs(std::f32::consts::TAU / 4.0, 1.1);
        assert!(a > 0.3 && a < 0.4 && b > 0.1 && b < 0.13, "{a} {b}");
        let (a, b) = pinch_to_knobs(f32::NAN, f32::NAN);
        assert_eq!((a, b), (0.0, 0.0));
        assert!(pinch_to_knobs(-1.0, 0.9).0 < 0.0 && pinch_to_knobs(0.0, 0.9).1 < 0.0);
    }
    #[test] fn swipe_directions() {
        assert_eq!(swipe(vec2(-120.0, 10.0), 0.3, 70.0, 0.7), Some(Swipe::Left));
        assert_eq!(swipe(vec2(120.0, -10.0), 0.3, 70.0, 0.7), Some(Swipe::Right));
        assert_eq!(swipe(vec2(5.0, -120.0), 0.3, 70.0, 0.7), Some(Swipe::Up));
        assert_eq!(swipe(vec2(-120.0, 90.0), 0.3, 70.0, 0.7), None, "schräg ist kein Wisch");
        assert_eq!(swipe(vec2(-30.0, 0.0), 0.3, 70.0, 0.7), None, "zu kurz");
        assert_eq!(swipe(vec2(-200.0, 0.0), 1.5, 70.0, 0.7), None, "zu langsam");
    }
    #[test] fn tracker_reports_swipe_on_release() {
        let mut t = SwipeTracker::default();
        t.press(0.0, pos2(200.0, 50.0));
        assert!(t.active());
        assert_eq!(t.release(0.25, pos2(80.0, 55.0)), Some(Swipe::Left));
        assert!(!t.active());
        assert_eq!(t.release(0.3, pos2(0.0, 0.0)), None);
        t.press(0.0, pos2(0.0, 0.0)); t.cancel();
        assert_eq!(t.release(0.1, pos2(300.0, 0.0)), None);
    }
}
