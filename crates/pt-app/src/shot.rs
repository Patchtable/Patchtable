//! Screenshot of the table: crop, downscale, PNG (preview image for files and publishing).
use egui::{ColorImage, Rect};

/// Crop a rectangle (in points) from a full-screen screenshot, downscale to at most `max_w` pixels wide, encode as PNG.
pub fn crop_png(img: &ColorImage, rect: Rect, ppp: f32, max_w: u32) -> Option<Vec<u8>> {
    let [w, h] = img.size();
    if w == 0 || h == 0 { return None; }
    let x0 = ((rect.min.x * ppp).round().max(0.0) as usize).min(w.saturating_sub(1));
    let y0 = ((rect.min.y * ppp).round().max(0.0) as usize).min(h.saturating_sub(1));
    let x1 = ((rect.max.x * ppp).round().max(0.0) as usize).clamp(x0 + 1, w);
    let y1 = ((rect.max.y * ppp).round().max(0.0) as usize).clamp(y0 + 1, h);
    let (cw, ch) = (x1 - x0, y1 - y0);
    let mut buf = image::RgbaImage::new(cw as u32, ch as u32);
    for y in 0..ch {
        for x in 0..cw {
            let c = img.pixels()[(y0 + y) * w + (x0 + x)];
            buf.put_pixel(x as u32, y as u32, image::Rgba([c.r(), c.g(), c.b(), 255]));
        }
    }
    let out = if cw as u32 > max_w {
        let nh = ((ch as f32) * (max_w as f32) / (cw as f32)).round().max(1.0) as u32;
        image::imageops::resize(&buf, max_w, nh, image::imageops::FilterType::Triangle)
    } else { buf };
    let mut png = Vec::new();
    image::DynamicImage::ImageRgba8(out).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).ok()?;
    Some(png)
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{pos2, Color32};
    #[test] fn crops_and_scales() {
        let img = ColorImage::new([200, 100], vec![Color32::from_rgb(10, 20, 30); 200 * 100]);
        let png = crop_png(&img, Rect::from_min_max(pos2(0.0, 0.0), pos2(100.0, 50.0)), 2.0, 80).unwrap();
        assert_eq!(&png[1..4], b"PNG");
        let d = image::load_from_memory(&png).unwrap();
        assert_eq!(d.width(), 80);
        assert_eq!(d.height(), 40);
    }
    #[test] fn empty_image_is_none() {
        let img = ColorImage::new([0, 0], vec![]);
        assert!(crop_png(&img, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), 1.0, 10).is_none());
    }
}
