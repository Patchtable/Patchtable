//! Scene in recordings: the WAV file carries the table at the start of the recording as its own block `sona` after the audio data
//! (JSON `{ "patchtable": "recording", "v": 1, "created", "seconds", "bpm", "changed", "scene" }`, scene in format v4 of the HTML version).
//! Players and DAWs skip the block. The name `sona` stays for compatibility with the HTML version.
use pt_core::{legacy, Scene};
use serde_json::{json, Value};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;

pub const CHUNK: &[u8; 4] = b"sona";

/// content of the block; `None` if the table is not shareable (sampler/VST) – then the recording stays without a scene
pub fn payload(scene: &Scene, created: &str, seconds: f32) -> Option<Vec<u8>> {
    let v4 = legacy::export_v4(scene).ok()?;
    let d = json!({ "patchtable": "recording", "v": 1, "created": created, "seconds": ((seconds as f64) * 10.0).round() / 10.0, "bpm": scene.bpm().round(), "changed": false, "scene": v4 });
    serde_json::to_vec(&d).ok()
}

/// append the block to a finished WAV file and update the RIFF length.
pub fn append_chunk(path: &Path, data: &[u8]) -> std::io::Result<()> {
    let mut f = std::fs::OpenOptions::new().read(true).write(true).open(path)?;
    let mut head = [0u8; 12];
    f.read_exact(&mut head)?;
    if &head[0..4] != b"RIFF" || &head[8..12] != b"WAVE" { return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "keine WAV-Datei")); }
    let len = f.seek(SeekFrom::End(0))?;
    let pad = len % 2; // previous block has an odd length → padding byte
    if pad == 1 { f.write_all(&[0])?; }
    f.write_all(CHUNK)?;
    f.write_all(&(data.len() as u32).to_le_bytes())?;
    f.write_all(data)?;
    if data.len() % 2 == 1 { f.write_all(&[0])?; }
    let end = f.seek(SeekFrom::End(0))?;
    f.seek(SeekFrom::Start(4))?;
    f.write_all(&((end - 8).min(u32::MAX as u64) as u32).to_le_bytes())?;
    Ok(())
}

/// fetch the block `sona` from WAV bytes
pub fn extract_chunk(b: &[u8]) -> Option<&[u8]> {
    if b.len() < 12 || &b[0..4] != b"RIFF" || &b[8..12] != b"WAVE" { return None; }
    let mut p = 12usize;
    // `saturating_sub`: no overflow of the sum on 32-bit targets (E-11)
    while b.len().saturating_sub(p) >= 8 {
        let size = u32::from_le_bytes([b[p + 4], b[p + 5], b[p + 6], b[p + 7]]) as usize;
        let body = p + 8;
        let end = body.checked_add(size)?;
        if &b[p..p + 4] == CHUNK { return b.get(body..end.min(b.len())); }
        p = end.checked_add(size % 2)?;
    }
    None
}

/// at most this many blocks are searched after the table block
const MAX_CHUNKS: usize = 4096;
/// largest table scene in a recording (like an unpacked link)
const MAX_SCENE_BYTES: usize = legacy::MAX_UNPACKED;

/// Does the file have a table block? Reads only the block headers, never the audio data.
pub fn file_has_scene(path: &Path) -> bool {
    let Ok(mut f) = std::fs::File::open(path) else { return false };
    let mut head = [0u8; 12];
    if f.read_exact(&mut head).is_err() || &head[0..4] != b"RIFF" || &head[8..12] != b"WAVE" { return false; }
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    let mut p = 12u64;
    // maximum number of blocks (E-11): a WAV with millions of empty 8-byte blocks would freeze the interface (called every 500 ms) for minutes
    for _ in 0..MAX_CHUNKS {
        if len.saturating_sub(p) < 8 { return false; }
        let mut h = [0u8; 8];
        if f.seek(SeekFrom::Start(p)).is_err() || f.read_exact(&mut h).is_err() { return false; }
        if &h[0..4] == CHUNK { return true; }
        let size = u32::from_le_bytes([h[4], h[5], h[6], h[7]]) as u64;
        p = p.saturating_add(8 + size + size % 2);
    }
    false
}

/// read the table from a recording (envelope `{ patchtable: "recording", scene }`)
pub fn scene_from_wav(b: &[u8]) -> Result<Scene, String> {
    let c = extract_chunk(b).ok_or_else(|| "Die Aufnahme enthält keine Szene".to_string())?;
    if c.len() > MAX_SCENE_BYTES || !legacy::json_token_budget_ok(c) { return Err("Die Szene in der Aufnahme ist zu groß".to_string()); }
    let v: Value = serde_json::from_slice(c).map_err(|_| "Die Szene in der Aufnahme ist beschädigt".to_string())?;
    legacy::import_value(&v).map(|(s, _)| s).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene_ext::add_puck;
    fn tmp(n: &str) -> std::path::PathBuf { let d = std::env::temp_dir().join(format!("pt-wav-{}-{}", n, std::process::id())); let _ = std::fs::create_dir_all(&d); d.join("a.wav") }
    fn tiny_wav(frames: usize) -> Vec<u8> {
        let mut v = b"RIFF".to_vec();
        v.extend(((36 + frames * 8) as u32).to_le_bytes());
        v.extend(b"WAVEfmt ");
        v.extend(16u32.to_le_bytes()); v.extend(3u16.to_le_bytes()); v.extend(2u16.to_le_bytes());
        v.extend(48000u32.to_le_bytes()); v.extend((48000u32 * 8).to_le_bytes()); v.extend(8u16.to_le_bytes()); v.extend(32u16.to_le_bytes());
        v.extend(b"data"); v.extend(((frames * 8) as u32).to_le_bytes());
        v.extend(std::iter::repeat(0u8).take(frames * 8));
        v
    }
    #[test] fn szene_reist_in_der_aufnahme_mit() {
        let mut s = Scene::default();
        add_puck(&mut s, "kick", 120.0, 0.0);
        add_puck(&mut s, "bass", -120.0, 40.0);
        let p = tmp("rt");
        std::fs::write(&p, tiny_wav(100)).unwrap();
        let pl = payload(&s, "2026-11-22T10:00:00Z", 12.34).unwrap();
        append_chunk(&p, &pl).unwrap();
        let b = std::fs::read(&p).unwrap();
        // RIFF length is correct, the audio part stays untouched
        assert_eq!(u32::from_le_bytes([b[4], b[5], b[6], b[7]]) as usize, b.len() - 8);
        let back = scene_from_wav(&b).unwrap();
        assert_eq!(back.pucks.len(), 3);
        assert!(back.pucks.iter().any(|q| q.ty == "bass"));
        let j: Value = serde_json::from_slice(extract_chunk(&b).unwrap()).unwrap();
        assert_eq!(j["patchtable"], "recording");
        assert_eq!(j["seconds"], 12.3);
    }
    #[test] fn ohne_block_und_fremde_dateien() {
        assert!(scene_from_wav(&tiny_wav(4)).is_err());
        assert!(extract_chunk(b"kein wav").is_none());
        let p = tmp("bad");
        std::fs::write(&p, b"nope nope nope nope").unwrap();
        assert!(append_chunk(&p, b"{}").is_err());
    }
    #[test] fn nicht_teilbare_tische_bekommen_keinen_block() {
        let mut s = Scene::default();
        add_puck(&mut s, "sample", 0.0, 100.0);
        assert!(payload(&s, "x", 1.0).is_none());
    }
    #[test] fn kopfsuche_ohne_audiodaten() {
        let p = tmp("scan");
        std::fs::write(&p, tiny_wav(50)).unwrap();
        assert!(!file_has_scene(&p));
        append_chunk(&p, b"{}").unwrap();
        assert!(file_has_scene(&p));
        assert!(!file_has_scene(&p.with_extension("nix")));
    }
    #[test] fn ungerade_laenge_mit_fuellbyte() {
        let p = tmp("odd");
        std::fs::write(&p, tiny_wav(1)).unwrap();
        append_chunk(&p, b"{\"a\":1}").unwrap();
        let b = std::fs::read(&p).unwrap();
        assert_eq!(b.len() % 2, 0);
        assert_eq!(extract_chunk(&b).unwrap(), b"{\"a\":1}");
    }

    /// E-11: millions of empty blocks must not keep the check busy for minutes; invented sizes do not overflow
    #[test]
    fn viele_leere_bloecke_und_erfundene_groessen_sind_harmlos() {
        let mut v = b"RIFF\0\0\0\0WAVE".to_vec();
        for _ in 0..200_000 { v.extend_from_slice(b"junk"); v.extend_from_slice(&0u32.to_le_bytes()); }
        let f = tmp("many"); std::fs::write(&f, &v).unwrap();
        let t = std::time::Instant::now();
        assert!(!file_has_scene(&f));
        assert!(t.elapsed() < std::time::Duration::from_secs(2), "{:?}", t.elapsed());
        assert!(extract_chunk(&v).is_none());
        let mut w = b"RIFF\0\0\0\0WAVEjunk".to_vec();
        w.extend_from_slice(&u32::MAX.to_le_bytes());
        w.extend_from_slice(&[0u8; 16]);
        assert!(extract_chunk(&w).is_none());
        std::fs::write(&f, &w).unwrap();
        assert!(!file_has_scene(&f));
    }
    #[test]
    fn zu_grosse_oder_aufgeblasene_szene_wird_abgelehnt() {
        let mk = |body: &[u8]| { let mut v = b"RIFF\0\0\0\0WAVEsona".to_vec(); v.extend_from_slice(&(body.len() as u32).to_le_bytes()); v.extend_from_slice(body); v };
        let mut j = String::from("{\"a\":[");
        j.push_str(&"0,".repeat(legacy::MAX_JSON_TOKENS + 5));
        j.push_str("0]}");
        assert!(scene_from_wav(&mk(j.as_bytes())).unwrap_err().contains("zu groß"));
        assert!(scene_from_wav(&mk(&vec![b' '; legacy::MAX_UNPACKED + 1])).unwrap_err().contains("zu groß"));
    }
}
