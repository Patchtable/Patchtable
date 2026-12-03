//! Puck glyphs (port of `GLYPHS` from js/render.js). All coordinates in units of `s` around the center.
use egui::{epaint::PathShape, pos2, Color32, Painter, Pos2, Shape, Stroke};
use std::f32::consts::{PI, TAU};

pub struct G<'a> {
    pub p: &'a Painter,
    pub c: Pos2,
    pub s: f32,
    pub col: Color32,
    pub alpha: f32,
    pub w: f32,
}

impl G<'_> {
    fn colour(&self) -> Color32 { self.col.gamma_multiply(self.alpha) }
    fn pt(&self, x: f32, y: f32) -> Pos2 { pos2(self.c.x + x * self.s, self.c.y + y * self.s) }
    pub fn poly(&self, pts: &[(f32, f32)]) {
        let v: Vec<Pos2> = pts.iter().map(|(x, y)| self.pt(*x, *y)).collect();
        self.p.add(Shape::Path(PathShape::line(v, Stroke::new(self.w, self.colour()))));
    }
    pub fn curve(&self, n: usize, f: impl Fn(f32) -> (f32, f32)) {
        let v: Vec<Pos2> = (0..=n).map(|i| { let (x, y) = f(i as f32 / n as f32); self.pt(x, y) }).collect();
        self.p.add(Shape::Path(PathShape::line(v, Stroke::new(self.w, self.colour()))));
    }
    pub fn sine(&self, y0: f32, amp: f32, periods: f32, phase: f32) {
        self.curve(28, |t| { let x = -1.0 + t * 2.0; (x, y0 + (x * PI * periods + phase).sin() * amp) });
    }
    pub fn circle(&self, cx: f32, cy: f32, r: f32) { self.p.circle_stroke(self.pt(cx, cy), r * self.s, Stroke::new(self.w, self.colour())); }
    pub fn dot(&self, cx: f32, cy: f32, r: f32) { self.p.circle_filled(self.pt(cx, cy), r * self.s, self.colour()); }
    pub fn rect_fill(&self, x: f32, y: f32, w: f32, h: f32) {
        let a = self.pt(x, y);
        let b = self.pt(x + w, y + h);
        self.p.rect_filled(egui::Rect::from_two_pos(a, b), 0.0, self.colour());
    }
    pub fn ellipse(&self, cx: f32, cy: f32, rx: f32, ry: f32, rot: f32) {
        let (sr, cr) = rot.sin_cos();
        self.curve(32, |t| {
            let a = t * TAU;
            let (ex, ey) = (a.cos() * rx, a.sin() * ry);
            (cx + ex * cr - ey * sr, cy + ex * sr + ey * cr)
        });
    }
    fn with_alpha(&self, k: f32) -> G<'_> { G { p: self.p, c: self.c, s: self.s, col: self.col, alpha: self.alpha * k, w: self.w } }
}

/// Draws the glyph `glyph` at size `s` (screen pixels) around `c`. `time` for animated glyphs, `a`/`b` for fader and LFO.
pub fn draw(p: &Painter, glyph: &str, c: Pos2, s: f32, col: Color32, alpha: f32, w: f32, time: f32, a: f32, b: f32) {
    let g = G { p, c, s, col, alpha, w };
    match glyph {
        "kick" => { g.dot(0.0, 0.0, 0.42); g.circle(0.0, 0.0, 0.95); }
        "snare" => {
            g.ellipse(0.0, -0.3, 1.0, 0.34, 0.0);
            g.poly(&[(-1.0, -0.3), (-1.0, 0.45)]);
            g.curve(20, |t| { let ang = PI - t * PI; (ang.cos(), 0.45 + -(ang.sin() * 0.34) * -1.0) });
            g.poly(&[(1.0, 0.45), (1.0, -0.3)]);
        }
        "hat" => { g.ellipse(0.0, -0.3, 1.0, 0.2, 0.0); g.ellipse(0.0, 0.05, 1.0, 0.2, 0.0); g.poly(&[(0.0, 0.25), (0.0, 1.0)]); }
        "bass" => g.poly(&[(-1.0, 0.6), (0.0, -0.6), (0.0, 0.6), (1.0, -0.6)]),
        "arp" => g.poly(&[(-1.0, 0.7), (-1.0, 0.35), (-0.35, 0.35), (-0.35, -0.05), (0.3, -0.05), (0.3, -0.45), (1.0, -0.45), (1.0, -0.8)]),
        "pad" => { g.sine(-0.45, 0.17, 2.0, 0.0); g.sine(0.0, 0.17, 2.0, 1.0); g.sine(0.45, 0.17, 2.0, 2.0); }
        "filter" => g.poly(&[(-1.0, -0.4), (-0.1, -0.4), (0.2, -0.25), (0.5, 0.2), (1.0, 0.6)]),
        "delay" => { for (x, h) in [(-0.75, 1.1), (0.0, 0.74), (0.75, 0.42)] { g.poly(&[(x, -h / 2.0), (x, h / 2.0)]); } }
        "reverb" => { for (i, r) in [0.3f32, 0.65, 1.0].iter().enumerate() { g.with_alpha(1.0 - i as f32 * 0.25).circle(0.0, 0.0, *r); } }
        "dist" => g.poly(&[(-1.0, 0.55), (-0.55, -0.55), (-0.15, -0.55), (0.15, 0.55), (0.55, 0.55), (0.85, -0.55), (1.0, -0.55)]),
        "bus" => {
            g.poly(&[(0.0, -1.0), (0.0, 1.0)]);
            for i in 0..5 { let y = -1.0 + i as f32 * 0.5; g.poly(&[(-0.62, y), (-0.38, y)]); }
            let ky = (1.0 - 2.0 * a) * 0.78;
            g.rect_fill(-0.62, ky - 0.17, 1.24, 0.34);
        }
        "env" => {
            let mut v = vec![(-1.0, 0.6), (-0.55, -0.7)];
            for i in 1..=18 { let x = -0.55 + (i as f32 / 18.0) * 1.55; v.push((x, -0.7 + 1.3 * (1.0 - (-(i as f32) / 5.0).exp()))); }
            g.poly(&v);
        }
        "random" => { g.poly(&[(-1.0, 0.4), (-0.55, 0.4), (-0.55, -0.35), (-0.1, -0.35), (-0.1, 0.1), (0.35, 0.1), (0.35, -0.6), (0.85, -0.6)]); g.dot(0.75, 0.55, 0.16); }
        "stepcv" => { for (i, h) in [0.3f32, 0.8, -0.2, 0.55, -0.6].iter().enumerate() { let x = -0.9 + i as f32 * 0.4; g.rect_fill(x - 0.12, (-h).min(0.0), 0.24, h.abs() + 0.04); } }
        "follow" => {
            g.curve(32, |t| { let x = -1.0 + t * 1.7; let a = 0.15 + 0.6 * (-((x + 0.1) * 2.2).powi(2)).exp(); (x, (x * 16.0).sin() * a * 0.9) });
            g.poly(&[(0.62, 0.78), (1.0, 0.78)]); g.poly(&[(0.86, 0.64), (1.0, 0.78), (0.86, 0.92)]);
        }
        "gate" => { g.poly(&[(-0.8, 0.8), (-0.8, -0.8)]); g.poly(&[(0.8, 0.8), (0.8, -0.8)]); g.poly(&[(-0.8, -0.25), (0.8, -0.65)]); g.poly(&[(-0.8, 0.2), (0.8, -0.2)]); }
        "touch" => {
            g.poly(&[(-0.9, 0.7), (0.9, 0.7)]);
            g.curve(24, |t| { let x = -0.8 + t * 1.6; (x, 0.55 - 1.1 * (-(x * 2.4).powi(2)).exp()) });
            g.dot(0.0, -0.6, 0.17);
        }
        "reso" => { for (x, h) in [(-0.85, 0.7), (-0.4, 0.45), (0.05, 0.28), (0.5, 0.16), (0.9, 0.08)] { g.poly(&[(x, 0.6), (x, 0.6 - h * 2.2)]); } g.poly(&[(-1.0, 0.6), (1.0, 0.6)]); }
        "ring" => { g.circle(-0.38, 0.0, 0.62); g.circle(0.38, 0.0, 0.62); }
        "lpg" => { g.poly(&[(-1.0, -0.45), (-0.15, -0.45), (0.25, -0.2), (0.6, 0.5), (1.0, 0.75)]); g.poly(&[(0.05, -0.85), (0.05, 0.85)]); }
        "fshift" => {
            for (x, h) in [(-0.8, 0.5), (-0.45, 0.8), (-0.1, 0.35)] { g.poly(&[(x, 0.45), (x, 0.45 - h)]); }
            let g2 = g.with_alpha(0.55);
            for (x, h) in [(0.2, 0.5), (0.55, 0.8), (0.9, 0.35)] { g2.poly(&[(x, 0.45), (x, 0.45 - h)]); }
            g.poly(&[(-0.7, 0.8), (0.8, 0.8)]); g.poly(&[(0.62, 0.66), (0.8, 0.8), (0.62, 0.94)]);
        }
        "tape" => { g.circle(-0.5, -0.1, 0.38); g.circle(0.5, -0.1, 0.38); g.dot(-0.5, -0.1, 0.1); g.dot(0.5, -0.1, 0.1); g.poly(&[(-0.5, 0.28), (-0.3, 0.7), (0.3, 0.7), (0.5, 0.28)]); }
        "shimmer" => {
            let star = |cx: f32, cy: f32, r: f32| g.poly(&[(cx, cy - r), (cx + r * 0.12, cy - r * 0.12), (cx + r, cy), (cx + r * 0.12, cy + r * 0.12), (cx, cy + r), (cx - r * 0.12, cy + r * 0.12), (cx - r, cy), (cx - r * 0.12, cy - r * 0.12), (cx, cy - r)]);
            star(-0.15, 0.05, 0.75); star(0.65, -0.6, 0.35); star(0.7, 0.6, 0.28);
        }
        "formant" => g.curve(40, |t| { let x = -1.0 + t * 2.0; (x, 0.7 - 0.55 * (-((x + 0.6) * 4.0).powi(2)).exp() - 0.95 * (-((x - 0.05) * 4.0).powi(2)).exp() - 0.45 * (-((x - 0.7) * 5.0).powi(2)).exp()) }),
        "perc" => { g.poly(&[(-0.55, -0.6), (0.55, -0.6), (0.8, 0.65), (-0.8, 0.65), (-0.55, -0.6)]); g.poly(&[(-0.2, -0.9), (0.55, -0.3)]); }
        "pluck" => { g.curve(36, |t| { let x = -1.0 + t * 2.0; (x, (x * PI * 4.5).sin() * 0.7 * (-(x + 1.0) * 1.1).exp()) }); g.with_alpha(0.5).poly(&[(-1.0, 0.0), (1.0, 0.0)]); }
        "modal" => { for (x, h) in [(-0.55f32, 0.8f32), (-0.12, 0.58), (0.3, 0.4)] { g.rect_fill(x - 0.14, 0.8 - h * 1.3, 0.28, h * 1.3); } }
        "granular" => { for (x, y, r) in [(-0.7, -0.3, 0.2), (-0.25, 0.4, 0.14), (0.2, -0.45, 0.17), (0.6, 0.1, 0.22), (0.05, 0.05, 0.11), (-0.55, 0.55, 0.1), (0.65, -0.55, 0.12), (0.3, 0.6, 0.09)] { g.dot(x, y, r); } }
        "slicer" => {
            g.curve(36, |t| { let i = t * 36.0; (-0.9 + t * 1.8, (i * 0.9).sin() * (i * 0.23 + 0.6).sin() * 0.45) });
            for x in [-0.45, 0.0, 0.45] { g.poly(&[(x, -0.75), (x, 0.75)]); }
        }
        "wave" => {
            for (k, al) in [(0.0f32, 0.35f32), (0.55, 0.7), (1.0, 1.0)] {
                g.with_alpha(al).curve(40, |t| { let x = -1.0 + t * 2.0; let sn = (x * PI * 1.5).sin(); (x * 0.95, ((1.0 - k) * sn + k * (sn * 4.0).tanh()) * 0.55 - (k - 0.5) * 0.3) });
            }
        }
        "fm" => g.curve(40, |t| { let x = -1.0 + t * 2.0; (x, (x * PI * 1.1 + 2.2 * (x * PI * 4.0).sin()).sin() * 0.6) }),
        "chord" => { for (i, y) in [-0.55f32, 0.0, 0.55].iter().enumerate() { g.dot(-0.25 + i as f32 * 0.25, *y, 0.24); } }
        "crush" => {
            let mut v = vec![];
            for i in 0..8 { let x0 = -1.0 + i as f32 * 0.25; let y = ((i as f32 * 0.8).sin() * 3.0).round() / 3.0 * 0.7; v.push((x0, y)); v.push((x0 + 0.25, y)); }
            g.poly(&v);
        }
        "stutter" => g.poly(&[(-1.0, 0.5), (-1.0, -0.5), (-0.5, -0.5), (-0.5, 0.5), (0.0, 0.5), (0.0, -0.5), (0.5, -0.5), (0.5, 0.5), (1.0, 0.5)]),
        "sidechain" => g.poly(&[(-1.0, -0.55), (-0.6, -0.55), (-0.6, 0.55), (-0.05, -0.55), (0.4, -0.55), (0.4, 0.55), (0.95, -0.55)]),
        "phaser" => { g.sine(0.0, 0.5, 1.5, 0.0); g.with_alpha(0.55).sine(0.0, 0.5, 1.5, 1.6); }
        "chorus" => { for (i, ph) in [0.0f32, 0.7, 1.4].iter().enumerate() { g.with_alpha(if i > 0 { 0.7 } else { 1.0 }).sine(0.0, 0.4, 1.25, *ph); } }
        "tremolo" => g.curve(48, |t| { let x = -1.0 + t * 2.0; (x, (x * PI * 7.0).sin() * (0.12 + 0.6 * (x * PI * 0.95).cos().abs())) }),
        "noise" => g.poly(&[(-1.0, 0.1), (-0.85, -0.5), (-0.7, 0.55), (-0.55, -0.2), (-0.4, 0.35), (-0.25, -0.6), (-0.1, 0.4), (0.05, -0.35), (0.2, 0.6), (0.35, -0.45), (0.5, 0.25), (0.65, -0.55), (0.8, 0.3), (1.0, -0.1)]),
        "flanger" => g.curve(56, |t| { let x = -1.0 + t * 2.0; (x, (((x + 1.0) / 2.0).powf(1.7) * PI * 7.0).sin() * 0.55) }),
        "autofilter" => {
            let pk = (time * 1.6).sin() * 0.4;
            g.curve(40, |t| {
                let x = -1.0 + t * 2.0; let d = x - pk;
                let mut y = 0.1 - 0.55 * (-d * d * 22.0).exp();
                if x > pk { y += ((x - pk) * 1.3).min(1.0) * 0.7; }
                (x, y)
            });
        }
        "pingpong" => { g.poly(&[(-0.9, -0.6), (0.9, -0.2), (-0.9, 0.2), (0.9, 0.6)]); g.dot(-0.9, -0.6, 0.16); g.dot(0.9, 0.6, 0.16); }
        "comp" => { g.poly(&[(-1.0, -0.8), (-0.25, -0.8), (0.15, -0.3), (1.0, -0.3)]); g.poly(&[(-1.0, 0.8), (-0.25, 0.8), (0.15, 0.3), (1.0, 0.3)]); }
        "fat" => {
            for (dx, al) in [(-0.14f32, 0.45f32), (0.0, 1.0), (0.14, 0.45)] {
                g.with_alpha(al).poly(&[(-1.0 + dx, 0.4), (-0.35 + dx, -0.45), (-0.35 + dx, 0.4), (0.3 + dx, -0.45), (0.3 + dx, 0.4), (0.9 + dx, -0.2)]);
            }
        }
        "pitch" => { g.poly(&[(0.0, 0.1), (0.0, -0.75)]); g.poly(&[(-0.4, -0.35), (0.0, -0.8), (0.4, -0.35)]); g.sine(0.5, 0.2, 1.5, 0.0); }
        "lfo" => {
            let rate = pt_core::music::exp_map(a, 0.05, 15.0);
            g.sine(0.0, 0.25 + b * 0.6, 1.5, -time * rate.min(4.0) * TAU * 0.5);
        }
        // new pucks
        "sample" => {
            let hs = [0.25f32, 0.6, 0.9, 0.45, 0.7, 0.35, 0.8, 0.5, 0.3];
            for (i, h) in hs.iter().enumerate() { let x = -0.9 + i as f32 * 0.225; g.poly(&[(x, -h * 0.8), (x, h * 0.8)]); }
        }
        "vst" => {
            g.poly(&[(-0.6, -0.35), (0.6, -0.35), (0.6, 0.65), (-0.6, 0.65), (-0.6, -0.35)]);
            g.poly(&[(-0.3, -0.35), (-0.3, -0.85)]); g.poly(&[(0.3, -0.35), (0.3, -0.85)]);
            g.dot(0.0, 0.15, 0.14);
        }
        "master" => {}
        _ => g.circle(0.0, 0.0, 0.6),
    }
}
