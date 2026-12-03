//! Motions (automation tracks): recorded control movements as loops (port of js/automation.js).
//! A track belongs to a control (`Param`) of a puck, is 1/2/4/8 bars long (time in steps, 16 per bar)
//! and has at most 240 points; linearly interpolated; at most 32 tracks per table.
use crate::catalog;
use crate::model::{PuckId, Scene};
use serde::{Deserialize, Serialize};

pub const MAX_LANES: usize = 32;
pub const MAX_PTS: usize = 240;
pub const BARS: [u8; 4] = [1, 2, 4, 8];

/// control that a track turns
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Param { A, B, C, Level, Xy }

impl Param {
    /// upper limit of the value (level up to 1.2)
    pub fn hi(self) -> f32 { if self == Param::Level { 1.2 } else { 1.0 } }
    /// smallest change that counts as a movement (table units for the position)
    pub fn eps(self) -> f32 { match self { Param::Level => 0.006, Param::Xy => 1.2, _ => 0.004 } }
    /// this coarsely the recorded curve may be simplified
    pub fn fine(self) -> f32 { match self { Param::Level => 0.015, Param::Xy => 3.0, _ => 0.012 } }
    pub fn from_key(k: &str) -> Option<Param> {
        Some(match k { "a" => Param::A, "b" => Param::B, "c" => Param::C, "level" => Param::Level, "xy" => Param::Xy, _ => return None })
    }
    pub fn key(self) -> &'static str { match self { Param::A => "a", Param::B => "b", Param::C => "c", Param::Level => "level", Param::Xy => "xy" } }
}

/// which controls of a puck type can be recorded (`keysOf`)
pub fn keys_of(ty: &str) -> Vec<Param> {
    if !catalog::is_known(ty) { return vec![]; }
    let mut ks = vec![Param::A, Param::B];
    if catalog::has_c(ty) { ks.push(Param::C); }
    if catalog::is_source(ty) { ks.push(Param::Level); }
    if ty != "master" { ks.push(Param::Xy); }
    ks
}

/// point of a track: time `t` in steps since the loop start, value `v` (for `Xy`: x), `y` only for `Xy`
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AutoPoint {
    pub t: f32,
    pub v: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y: Option<f32>,
}
impl AutoPoint {
    pub fn new(t: f32, v: f32) -> Self { AutoPoint { t, v, y: None } }
    pub fn xy(t: f32, x: f32, y: f32) -> Self { AutoPoint { t, v: x, y: Some(y) } }
}

/// value of a track: a control or a position
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AutoValue { One(f32), Pos(f32, f32) }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AutoLane {
    pub puck: PuckId,
    pub k: Param,
    /// length in bars (1, 2, 4, 8)
    pub bars: u8,
    #[serde(default = "yes")]
    pub on: bool,
    /// start of the loop in the step counter; default 0
    #[serde(default)]
    pub org: f32,
    pub pts: Vec<AutoPoint>,
}
fn yes() -> bool { true }

impl AutoLane {
    /// length of the loop in steps
    pub fn len_steps(&self) -> f32 { self.bars as f32 * 16.0 }
    /// value at position `ph` (steps since the loop start), linear between the points
    pub fn sample(&self, ph: f32) -> Option<AutoValue> {
        let pts = &self.pts;
        let n = pts.len();
        if n == 0 { return None; }
        let val = |p: &AutoPoint| if self.k == Param::Xy { AutoValue::Pos(p.v, p.y.unwrap_or(0.0)) } else { AutoValue::One(p.v) };
        if ph <= pts[0].t { return Some(val(&pts[0])); }
        if ph >= pts[n - 1].t { return Some(val(&pts[n - 1])); }
        let (mut lo, mut hi) = (0usize, n - 1);
        while hi - lo > 1 { let mid = (lo + hi) / 2; if pts[mid].t <= ph { lo = mid; } else { hi = mid; } }
        let (a, b) = (&pts[lo], &pts[hi]);
        let f = if b.t == a.t { 0.0 } else { (ph - a.t) / (b.t - a.t) };
        Some(if self.k == Param::Xy {
            AutoValue::Pos(a.v + (b.v - a.v) * f, a.y.unwrap_or(0.0) + (b.y.unwrap_or(0.0) - a.y.unwrap_or(0.0)) * f)
        } else { AutoValue::One(a.v + (b.v - a.v) * f) })
    }
    /// value at the running step position `pos` (loop in a circle, from `org`)
    pub fn value_at(&self, pos: f64) -> Option<AutoValue> {
        let len = self.len_steps() as f64;
        let ph = ((pos - self.org as f64) % len + len) % len;
        self.sample(ph as f32)
    }
    /// Has anything changed in the track at all?
    pub fn moves(&self) -> bool {
        let (mut lo, mut hi, mut lo2, mut hi2) = (f32::INFINITY, f32::NEG_INFINITY, f32::INFINITY, f32::NEG_INFINITY);
        for q in &self.pts {
            lo = lo.min(q.v); hi = hi.max(q.v);
            if let Some(y) = q.y { lo2 = lo2.min(y); hi2 = hi2.max(y); }
        }
        hi - lo > self.k.eps() || (self.k == Param::Xy && hi2 - lo2 > self.k.eps())
    }
    /// check and limit a track from raw points (`cleanLane`): `None` if nothing usable is left
    pub fn clean(puck: PuckId, k: Param, bars: u8, on: bool, raw: &[(f32, f32, Option<f32>)]) -> Option<AutoLane> {
        if !BARS.contains(&bars) { return None; }
        let len = bars as f32 * 16.0;
        let hi = k.hi();
        let mut pts: Vec<AutoPoint> = Vec::new();
        for &(t, v, y) in raw.iter().take(MAX_PTS) {
            if !t.is_finite() || t < 0.0 || t > len || !v.is_finite() { continue; }
            if pts.last().is_some_and(|l| t < l.t) { continue; }
            if k == Param::Xy {
                let Some(y) = y.filter(|y| y.is_finite()) else { continue };
                pts.push(AutoPoint::xy(t, v.clamp(-100000.0, 100000.0), y.clamp(-100000.0, 100000.0)));
            } else {
                pts.push(AutoPoint::new(t, v.clamp(0.0, hi)));
            }
        }
        if pts.len() < 2 { return None; }
        Some(AutoLane { puck, k, bars, on, org: 0.0, pts })
    }
}

/// All lanes of a table
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct AutoLanes(pub Vec<AutoLane>);

/// which controls of a puck are currently driven by a track?
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Driven { pub a: bool, pub b: bool, pub c: bool, pub level: bool, pub x: bool, pub y: bool }
impl Driven {
    pub fn any(&self) -> bool { self.a || self.b || self.c || self.level || self.x || self.y }
}

impl std::ops::Deref for AutoLanes { type Target = Vec<AutoLane>; fn deref(&self) -> &Vec<AutoLane> { &self.0 } }
impl std::ops::DerefMut for AutoLanes { fn deref_mut(&mut self) -> &mut Vec<AutoLane> { &mut self.0 } }

impl AutoLanes {
    /// append a new track (an existing track of the same control is replaced; at most 32)
    pub fn add(&mut self, lane: AutoLane) {
        self.0.retain(|l| !(l.puck == lane.puck && l.k == lane.k));
        self.0.push(lane);
        if self.0.len() > MAX_LANES { let n = self.0.len() - MAX_LANES; self.0.drain(0..n); }
    }
    /// controls of this puck that a (switched-on) track turns
    pub fn driven(&self, id: PuckId) -> Driven {
        let mut d = Driven::default();
        for l in self.0.iter().filter(|l| l.puck == id && l.on) {
            match l.k { Param::A => d.a = true, Param::B => d.b = true, Param::C => d.c = true, Param::Level => d.level = true, Param::Xy => { d.x = true; d.y = true; } }
        }
        d
    }
    /// remove tracks on pucks that no longer exist (or controls that the type does not know)
    pub fn prune(&mut self, scene: &Scene) {
        self.0.retain(|l| scene.puck(l.puck).is_some_and(|p| keys_of(&p.ty).contains(&l.k)));
    }
    /// apply all tracks to the step position `pos` and write them into the table
    pub fn apply(&self, scene: &mut Scene, pos: f64) {
        for l in self.0.iter().filter(|l| l.on) {
            if let Some(v) = l.value_at(pos) { write(scene, l.puck, l.k, v); }
        }
    }
}

/// write a control value into the table (for the master also into `Scene::master`)
pub fn write(scene: &mut Scene, id: PuckId, k: Param, v: AutoValue) {
    let is_master = scene.puck(id).is_some_and(|p| p.ty == "master");
    if let Some(p) = scene.puck_mut(id) {
        match (k, v) {
            (Param::A, AutoValue::One(x)) => p.a = x,
            (Param::B, AutoValue::One(x)) => p.b = x,
            (Param::C, AutoValue::One(x)) => p.c = x,
            (Param::Level, AutoValue::One(x)) => p.level = x,
            (Param::Xy, AutoValue::Pos(x, y)) => { p.x = x; p.y = y; }
            _ => {}
        }
    }
    if is_master {
        if let (Some(p), true) = (scene.puck(id).cloned(), true) { scene.master.a = p.a; scene.master.b = p.b; scene.master.c = p.c; }
    }
}
/// read a control value (`None` for an unsuitable combination)
pub fn read(scene: &Scene, id: PuckId, k: Param) -> Option<AutoValue> {
    let p = scene.puck(id)?;
    Some(match k { Param::A => AutoValue::One(p.a), Param::B => AutoValue::One(p.b), Param::C => AutoValue::One(p.c), Param::Level => AutoValue::One(p.level), Param::Xy => AutoValue::Pos(p.x, p.y) })
}

/// thin out points (Ramer-Douglas-Peucker over the vertical distance per value); `eps` = tolerance (default `Param::fine`)
pub fn simplify(pts: &[AutoPoint], k: Param, eps: Option<f32>) -> Vec<AutoPoint> {
    let n = pts.len();
    if n < 3 { return pts.iter().take(MAX_PTS).copied().collect(); }
    let eps = eps.unwrap_or(k.fine());
    let mut keep = vec![false; n];
    keep[0] = true; keep[n - 1] = true;
    let mut stack = vec![(0usize, n - 1)];
    while let Some((s, e)) = stack.pop() {
        let (mut worst, mut wi) = (-1.0f32, 0usize);
        for i in s + 1..e {
            let f = if pts[e].t == pts[s].t { 0.0 } else { (pts[i].t - pts[s].t) / (pts[e].t - pts[s].t) };
            let mut d = (pts[i].v - (pts[s].v + (pts[e].v - pts[s].v) * f)).abs();
            if k == Param::Xy {
                let (ys, ye, yi) = (pts[s].y.unwrap_or(0.0), pts[e].y.unwrap_or(0.0), pts[i].y.unwrap_or(0.0));
                d = d.max((yi - (ys + (ye - ys) * f)).abs());
            }
            if d > worst { worst = d; wi = i; }
        }
        if worst > eps && wi > 0 { keep[wi] = true; stack.push((s, wi)); stack.push((wi, e)); }
    }
    pts.iter().zip(keep).filter(|(_, k)| *k).map(|(p, _)| *p).take(MAX_PTS).collect()
}
/// snap times to a grid (in steps, e.g. 0.25, 1, 4)
pub fn quantize(pts: &mut [AutoPoint], grid: f32) {
    if grid <= 0.0 { return; }
    for p in pts.iter_mut() { p.t = (p.t / grid).round() * grid; }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lane(k: Param, bars: u8, pts: &[(f32, f32)]) -> AutoLane {
        AutoLane::clean(2, k, bars, true, &pts.iter().map(|&(t, v)| (t, v, None)).collect::<Vec<_>>()).unwrap()
    }
    #[test]
    fn interpolation_und_schleife() {
        let l = lane(Param::A, 1, &[(0.0, 0.0), (8.0, 1.0), (16.0, 0.0)]);
        assert_eq!(l.sample(4.0), Some(AutoValue::One(0.5)));
        assert_eq!(l.sample(8.0), Some(AutoValue::One(1.0)));
        assert_eq!(l.sample(-3.0), Some(AutoValue::One(0.0)));
        assert_eq!(l.sample(99.0), Some(AutoValue::One(0.0)));
        // Schleife: Position 20 = Phase 4
        assert_eq!(l.value_at(20.0), Some(AutoValue::One(0.5)));
        assert_eq!(l.value_at(-12.0), Some(AutoValue::One(0.5)));
    }
    #[test]
    fn bereinigung() {
        assert!(AutoLane::clean(1, Param::A, 3, true, &[(0.0, 0.0, None), (1.0, 1.0, None)]).is_none()); // 3 bars do not exist
        assert!(AutoLane::clean(1, Param::A, 1, true, &[(0.0, 0.0, None)]).is_none()); // too few points
        let l = AutoLane::clean(1, Param::Level, 1, true, &[(0.0, 5.0, None), (20.0, 0.5, None), (4.0, 0.2, None), (3.0, f32::NAN, None), (8.0, 0.7, None)]).unwrap();
        // 20 > length discarded, NaN discarded, value limited to 1.2
        assert_eq!(l.pts.len(), 3);
        assert_eq!(l.pts[0].v, 1.2);
        // falling times are discarded
        let l = AutoLane::clean(1, Param::A, 2, true, &[(0.0, 0.1, None), (10.0, 0.2, None), (5.0, 0.3, None), (12.0, 0.4, None)]).unwrap();
        assert_eq!(l.pts.len(), 3);
        // xy needs both values
        assert!(AutoLane::clean(1, Param::Xy, 1, true, &[(0.0, 1.0, None), (1.0, 2.0, None)]).is_none());
        let l = AutoLane::clean(1, Param::Xy, 1, true, &[(0.0, 1e9, Some(2.0)), (1.0, 2.0, Some(-1e9))]).unwrap();
        assert_eq!(l.pts[0].v, 100000.0);
        assert_eq!(l.pts[1].y, Some(-100000.0));
        let many: Vec<_> = (0..500).map(|i| (i as f32 * 0.1, 0.5, None)).collect();
        assert_eq!(AutoLane::clean(1, Param::A, 8, true, &many).unwrap().pts.len(), MAX_PTS);
    }
    #[test]
    fn bewegung_erkannt() {
        assert!(!lane(Param::A, 1, &[(0.0, 0.5), (4.0, 0.501)]).moves());
        assert!(lane(Param::A, 1, &[(0.0, 0.5), (4.0, 0.6)]).moves());
    }
    #[test]
    fn vereinfachen() {
        let pts: Vec<_> = (0..=100).map(|i| AutoPoint::new(i as f32 * 0.16, i as f32 / 100.0)).collect();
        let s = simplify(&pts, Param::A, None);
        assert_eq!(s.len(), 2); // Gerade bleibt Gerade
        let tri: Vec<_> = (0..=64).map(|i| AutoPoint::new(i as f32, if i < 32 { i as f32 / 32.0 } else { (64 - i) as f32 / 32.0 })).collect();
        let s = simplify(&tri, Param::A, None);
        assert_eq!(s.len(), 3);
    }
    #[test]
    fn tasten_und_driven() {
        assert_eq!(keys_of("master"), vec![Param::A, Param::B, Param::C]);
        assert_eq!(keys_of("kick"), vec![Param::A, Param::B, Param::C, Param::Level, Param::Xy]); // c = Klangvariante
        assert_eq!(keys_of("reverb"), vec![Param::A, Param::B, Param::Xy]);
        assert_eq!(keys_of("bass"), vec![Param::A, Param::B, Param::C, Param::Level, Param::Xy]);
        assert!(keys_of("nix").is_empty());
        let mut ls = AutoLanes::default();
        ls.add(lane(Param::B, 2, &[(0.0, 0.0), (8.0, 1.0)]));
        ls.add(lane(Param::B, 4, &[(0.0, 0.0), (8.0, 1.0)])); // ersetzt
        assert_eq!(ls.len(), 1);
        assert_eq!(ls[0].bars, 4);
        assert!(ls.driven(2).b && !ls.driven(2).a && !ls.driven(3).any());
        for i in 0..40 { let mut l = lane(Param::A, 1, &[(0.0, 0.0), (8.0, 1.0)]); l.puck = 100 + i; ls.add(l); }
        assert_eq!(ls.len(), MAX_LANES);
    }
    #[test]
    fn auf_tisch_anwenden() {
        let mut s = Scene::default();
        let k = s.add_puck("kick", 0.0, 0.0);
        let mut l = lane(Param::A, 1, &[(0.0, 0.0), (16.0, 1.0)]);
        l.puck = k;
        let mut ls = AutoLanes::default(); ls.add(l);
        ls.apply(&mut s, 8.0);
        assert!((s.puck(k).unwrap().a - 0.5).abs() < 1e-6);
        let m = s.master_id().unwrap();
        let mut ml = lane(Param::A, 1, &[(0.0, 0.2), (16.0, 0.2)]); ml.puck = m;
        ls.add(ml);
        ls.apply(&mut s, 3.0);
        assert!((s.master.a - 0.2).abs() < 1e-6);
        ls.prune(&s);
        assert_eq!(ls.len(), 2);
        s.pucks.retain(|p| p.id != k);
        ls.prune(&s);
        assert_eq!(ls.len(), 1);
    }
    #[test]
    fn serde_rundlauf() {
        let mut ls = AutoLanes::default();
        ls.add(lane(Param::Level, 2, &[(0.0, 0.1), (8.0, 0.9)]));
        let j = serde_json::to_string(&ls).unwrap();
        assert!(j.contains("\"level\""));
        let b: AutoLanes = serde_json::from_str(&j).unwrap();
        assert_eq!(ls, b);
    }
}
