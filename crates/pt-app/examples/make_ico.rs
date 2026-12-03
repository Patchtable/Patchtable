//! Creates `assets/patchtable.ico` (Windows program icon) from the app icon: `cargo run -p pt-app --example make_ico`.
//! The file contains PNG images at 16, 24, 32, 48, 64, 128 and 256 pixels (usual since Windows Vista).
use image::{codecs::png::PngEncoder, ExtendedColorType, ImageEncoder};

fn main() {
    let sizes = [16u32, 24, 32, 48, 64, 128, 256];
    let pngs: Vec<Vec<u8>> = sizes.iter().map(|&n| {
        let mut buf = Vec::new();
        PngEncoder::new(&mut buf).write_image(&pt_app::icon::rgba(n), n, n, ExtendedColorType::Rgba8).expect("PNG");
        buf
    }).collect();
    let mut out = Vec::new();
    out.extend_from_slice(&[0, 0, 1, 0]);
    out.extend_from_slice(&(sizes.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * sizes.len();
    for (n, png) in sizes.iter().zip(&pngs) {
        out.push(if *n >= 256 { 0 } else { *n as u8 });
        out.push(if *n >= 256 { 0 } else { *n as u8 });
        out.extend_from_slice(&[0, 0]);
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&32u16.to_le_bytes());
        out.extend_from_slice(&(png.len() as u32).to_le_bytes());
        out.extend_from_slice(&(offset as u32).to_le_bytes());
        offset += png.len();
    }
    for png in &pngs { out.extend_from_slice(png); }
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/patchtable.ico");
    std::fs::write(&path, &out).expect("ico schreiben");
    println!("{} ({} Bytes)", path.display(), out.len());
}
