//! Window and taskbar icon: redraws `assets/icon.svg` (512 × 512) without an SVG library.
//! The shapes there are a few circles, lines and an arc; foreground and gradient are constants here.
//! The result is RGBA pixels (not premultiplied) for `ViewportBuilder::with_icon` (`egui::IconData`).

type Rgba = [f32; 4];

fn hex(c: u32, a: f32) -> Rgba { [((c >> 16) & 255) as f32 / 255.0, ((c >> 8) & 255) as f32 / 255.0, (c & 255) as f32 / 255.0, a] }

/// Lay `top` over `bottom` (non-premultiplied values, result likewise)
fn over(bottom: Rgba, top: Rgba) -> Rgba {
    let a = top[3] + bottom[3] * (1.0 - top[3]);
    if a <= 0.0 { return [0.0; 4]; }
    let mix = |t: f32, b: f32| (t * top[3] + b * bottom[3] * (1.0 - top[3])) / a;
    [mix(top[0], bottom[0]), mix(top[1], bottom[1]), mix(top[2], bottom[2]), a]
}

/// Distance of a point from the segment
fn seg_dist(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let t = (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / (dx * dx + dy * dy).max(1e-6)).clamp(0.0, 1.0);
    ((p.0 - a.0 - t * dx).powi(2) + (p.1 - a.1 - t * dy).powi(2)).sqrt()
}

/// Color of a point (coordinates on the 512 grid) with hard edges; the smoothing comes from oversampling
fn sample(x: f32, y: f32) -> Rgba {
    // Rounded square (rx 112)
    let (qx, qy) = ((x - 256.0).abs() - (256.0 - 112.0), (y - 256.0).abs() - (256.0 - 112.0));
    let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - 112.0;
    if outside > 0.0 { return [0.0; 4]; }
    // Radial gradient (center 50 %/42 %, radius 75 %)
    let r = (((x - 256.0).powi(2) + (y - 215.04).powi(2)).sqrt() / (0.75 * 512.0)).clamp(0.0, 1.0);
    let (c0, c1) = (hex(0x1b2033, 1.0), hex(0x07080d, 1.0));
    let mut col = [c0[0] + (c1[0] - c0[0]) * r, c0[1] + (c1[1] - c0[1]) * r, c0[2] + (c1[2] - c0[2]) * r, 1.0];
    let c = (256.0, 256.0);
    let p = (x, y);
    // Connections (width 6)
    for end in [(136.0, 150.0), (382.0, 170.0), (150.0, 378.0), (376.0, 366.0)] {
        if seg_dist(p, c, end) <= 3.0 { col = over(col, hex(0x8d97b3, 0.45)); }
    }
    // Pucks: fill and ring (width 12 around the radius)
    for ((cx, cy), rad, ring) in [((136.0, 150.0), 46.0, 0xff4d6d), ((382.0, 170.0), 42.0, 0x38bdf8), ((150.0, 378.0), 42.0, 0x4ade80), ((376.0, 366.0), 46.0, 0x9d4edd)] {
        let d = ((x - cx).powi(2) + (y - cy).powi(2)).sqrt();
        if d <= rad + 6.0 { col = hex(0x0b0d14, 1.0); }
        if (d - rad).abs() <= 6.0 { col = hex(ring, 1.0); }
    }
    // Center puck
    let d = ((x - c.0).powi(2) + (y - c.1).powi(2)).sqrt();
    if d <= 93.0 { col = hex(0x0b0d14, 1.0); }
    if (d - 86.0).abs() <= 7.0 { col = hex(0xf1f3f5, 1.0); }
    // Blue arc from the top (256|170) to the right (342|256) with round ends, width 14
    let ang = (y - c.1).atan2(x - c.0); // −π/2 … 0 is the arc
    let on_arc = if (-std::f32::consts::FRAC_PI_2..=0.0).contains(&ang) { (d - 86.0).abs() <= 7.0 } else { false };
    if on_arc || seg_dist(p, (256.0, 170.0), (256.0, 170.0)) <= 7.0 || seg_dist(p, (342.0, 256.0), (342.0, 256.0)) <= 7.0 { col = hex(0x4d7cff, 1.0); }
    if d <= 26.0 { col = hex(0xf1f3f5, 1.0); }
    col
}

/// RGBA pixels (not premultiplied) of the icon at `size` × `size`
pub fn rgba(size: u32) -> Vec<u8> {
    const SS: u32 = 3;
    let k = 512.0 / size as f32;
    let mut out = Vec::with_capacity((size * size * 4) as usize);
    for py in 0..size {
        for px in 0..size {
            // Averaging premultiplied, so that edges do not get dark fringes
            let (mut r, mut g, mut b, mut a) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
            for sy in 0..SS { for sx in 0..SS {
                let s = sample((px as f32 + (sx as f32 + 0.5) / SS as f32) * k, (py as f32 + (sy as f32 + 0.5) / SS as f32) * k);
                r += s[0] * s[3]; g += s[1] * s[3]; b += s[2] * s[3]; a += s[3];
            } }
            let n = (SS * SS) as f32;
            let (cr, cg, cb) = if a > 0.0 { (r / a, g / a, b / a) } else { (0.0, 0.0, 0.0) };
            out.extend_from_slice(&[(cr * 255.0).round() as u8, (cg * 255.0).round() as u8, (cb * 255.0).round() as u8, (a / n * 255.0).round() as u8]);
        }
    }
    out
}

/// Icon for eframe
pub fn icon_data() -> egui::IconData { egui::IconData { rgba: rgba(256), width: 256, height: 256 } }

#[cfg(test)]
mod tests {
    use super::*;
    fn px(v: &[u8], size: u32, x: u32, y: u32) -> [u8; 4] { let i = ((y * size + x) * 4) as usize; [v[i], v[i + 1], v[i + 2], v[i + 3]] }
    #[test] fn size_and_corners() {
        let v = rgba(64);
        assert_eq!(v.len(), 64 * 64 * 4);
        assert_eq!(px(&v, 64, 0, 0)[3], 0, "Ecke ist durchsichtig");
        assert_eq!(px(&v, 64, 32, 5)[3], 255, "Rand oben Mitte ist gefüllt");
    }
    #[test] fn center_dot_is_white_and_arc_is_blue() {
        let v = rgba(128);
        let m = px(&v, 128, 64, 64);
        assert!(m[0] > 230 && m[1] > 230 && m[2] > 230, "{m:?}");
        // Arc at 45° top right: (256 + 86·cos45, 256 − 86·sin45) / 4
        let (x, y) = ((256.0 + 86.0 * std::f32::consts::FRAC_1_SQRT_2) / 4.0, (256.0 - 86.0 * std::f32::consts::FRAC_1_SQRT_2) / 4.0);
        let a = px(&v, 128, x as u32, y as u32);
        assert!(a[2] > a[0] + 80, "blau: {a:?}");
    }
    #[test] fn puck_ring_colors() {
        let v = rgba(128);
        let r = px(&v, 128, (136.0 / 4.0) as u32, ((150.0 - 46.0) / 4.0) as u32); // red puck at the top
        assert!(r[0] > 200 && r[1] < 120, "{r:?}");
    }
}

#[cfg(test)]
mod dump {
    /// Manual check: `PT_ICON_OUT=/tmp/icon.png cargo test -p pt-app icon_dump -- --ignored`
    #[test] #[ignore] fn icon_dump() {
        if let Ok(p) = std::env::var("PT_ICON_OUT") {
            image::save_buffer(p, &super::rgba(256), 256, 256, image::ColorType::Rgba8).unwrap();
        }
    }
}
