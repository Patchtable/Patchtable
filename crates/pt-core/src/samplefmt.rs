//! Small audio formats that pt-core handles itself: WAV (PCM 8/16/24/32 bit, float 32/64), µ-law (as in samples.js:
//! companding with µ = 255, one byte per sample, value range 0…255 ↔ −1…+1) and PCM conversion for the `.ptbl`.
//! Everything else (MP3, OGG, FLAC, Opus …) is handled by `pt-audio::sampler` via the hook `legacy::SampleHook`.
use crate::model::SampleData;

/// Maximum duration of a sample in seconds (as MAX_SECONDS in samples.js)
pub const MAX_SECONDS: usize = 60;
/// Maximum number of channels
pub const MAX_CHANNELS: u8 = 8;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum WavError {
    #[error("keine WAV-Datei")]
    NotWav,
    #[error("WAV-Datei abgeschnitten oder beschädigt")]
    Truncated,
    #[error("WAV-Format wird nicht unterstützt ({0})")]
    Unsupported(String),
}

/// µ-law (µ = 255) → floating point. `u8` 0…255 corresponds to −1…+1 on the companded axis (as `muDecode` in samples.js).
pub fn mulaw_decode(bytes: &[u8]) -> Vec<f32> {
    bytes.iter().map(|&b| {
        let y = (b as f32 / 255.0) * 2.0 - 1.0;
        y.signum() * ((1.0 + 255.0f32).powf(y.abs()) - 1.0) / 255.0
    }).collect()
}
/// Floating point → µ-law (counterpart, mainly for tests and export)
pub fn mulaw_encode(f: &[f32]) -> Vec<u8> {
    let k = (1.0f32 + 255.0).ln();
    f.iter().map(|&x| {
        let x = x.clamp(-1.0, 1.0);
        let y = x.signum() * (1.0 + 255.0 * x.abs()).ln() / k;
        (((y + 1.0) / 2.0) * 255.0).round() as u8
    }).collect()
}

fn rd_u16(b: &[u8], o: usize) -> Option<u16> { b.get(o..o + 2).map(|s| u16::from_le_bytes([s[0], s[1]])) }
fn rd_u32(b: &[u8], o: usize) -> Option<u32> { b.get(o..o + 4).map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]])) }

/// Maximum number of decoded values of a WAV (all channels): 64 Mi values = 256 MiB as f32
pub const MAX_WAV_VALUES: usize = 64 << 20;

/// Decode WAV. More than `MAX_SECONDS` is truncated, more than 8 channels is rejected.
pub fn decode_wav(bytes: &[u8], name: &str) -> Result<SampleData, WavError> {
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" { return Err(WavError::NotWav); }
    let (mut fmt, mut data): (Option<(u16, u16, u32, u16)>, Option<&[u8]>) = (None, None);
    let mut o = 12usize;
    // `saturating_sub` instead of `o + 8`: on 32-bit targets the sum would overflow with a bogus chunk size (E-11)
    while bytes.len().saturating_sub(o) >= 8 {
        let id = &bytes[o..o + 4];
        let size = rd_u32(bytes, o + 4).ok_or(WavError::Truncated)? as usize;
        let body = o + 8;
        let end = body.saturating_add(size).min(bytes.len()); // truncated last chunk: as much as is there
        if id == b"fmt " {
            if end - body < 16 { return Err(WavError::Truncated); }
            let mut tag = rd_u16(bytes, body).unwrap();
            let ch = rd_u16(bytes, body + 2).unwrap();
            let sr = rd_u32(bytes, body + 4).unwrap();
            let bits = rd_u16(bytes, body + 14).unwrap();
            if tag == 0xFFFE && end - body >= 26 { tag = rd_u16(bytes, body + 24).unwrap(); } // WAVE_FORMAT_EXTENSIBLE
            fmt = Some((tag, ch, sr, bits));
        } else if id == b"data" {
            data = Some(&bytes[body..end]);
            break;
        }
        o = body.saturating_add(size).saturating_add(size & 1);
    }
    let (tag, ch, sr, bits) = fmt.ok_or(WavError::Truncated)?;
    let data = data.ok_or(WavError::Truncated)?;
    if ch == 0 || ch > MAX_CHANNELS as u16 { return Err(WavError::Unsupported(format!("{ch} Kanäle"))); }
    if !(1000..=768_000).contains(&sr) { return Err(WavError::Unsupported(format!("{sr} Hz"))); }
    let bps = (bits / 8) as usize;
    // Limit the number of values (E-11): 768 kHz × 8 channels × 60 s would be 1.4 GiB as f32 from 351 MiB of input
    let max_frames = (MAX_SECONDS * sr as usize).min(MAX_WAV_VALUES / ch as usize);
    // known formats only; check before allocating the buffer so an unknown format never ties up memory
    if !matches!((tag, bits), (1, 8) | (1, 16) | (1, 24) | (1, 32) | (3, 32) | (3, 64) | (7, 8)) { return Err(WavError::Unsupported(format!("Format {tag}, {bits} Bit"))); }
    let frames = (data.len() / (bps.max(1) * ch as usize)).min(max_frames);
    let n = frames * ch as usize;
    let mut out = Vec::with_capacity(n);
    match (tag, bits) {
        (1, 8) => out.extend(data[..n].iter().map(|&b| (b as f32 - 128.0) / 128.0)),
        (1, 16) => out.extend(data[..n * 2].chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0)),
        (1, 24) => out.extend(data[..n * 3].chunks_exact(3).map(|c| (((c[0] as i32) << 8 | (c[1] as i32) << 16 | (c[2] as i32) << 24) >> 8) as f32 / 8_388_608.0)),
        (1, 32) => out.extend(data[..n * 4].chunks_exact(4).map(|c| i32::from_le_bytes([c[0], c[1], c[2], c[3]]) as f32 / 2_147_483_648.0)),
        (3, 32) => out.extend(data[..n * 4].chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))),
        (3, 64) => out.extend(data[..n * 8].chunks_exact(8).map(|c| f64::from_le_bytes([c[0], c[1], c[2], c[3], c[4], c[5], c[6], c[7]]) as f32)),
        (7, 8) => out.extend(mulaw_g711(&data[..n])),
        _ => return Err(WavError::Unsupported(format!("Format {tag}, {bits} Bit"))),
    }
    for v in out.iter_mut() { if !v.is_finite() { *v = 0.0; } else { *v = v.clamp(-1.0, 1.0); } }
    Ok(SampleData { name: name.chars().take(40).collect(), sample_rate: sr, channels: ch as u8, data: out })
}
/// G.711 µ-law (WAV format 7), not to be confused with the companding of `mulaw_decode`
fn mulaw_g711(b: &[u8]) -> impl Iterator<Item = f32> + '_ {
    b.iter().map(|&u| {
        let u = !u;
        let t = (((u & 0x0f) as i32) << 3) + 0x84;
        let t = t << ((u & 0x70) >> 4);
        (if u & 0x80 != 0 { 0x84 - t } else { t - 0x84 }) as f32 / 32768.0
    })
}
/// Float samples as 16-bit WAV (for checking and for exports)
pub fn encode_wav16(s: &SampleData) -> Vec<u8> {
    let n = s.data.len();
    let mut v = Vec::with_capacity(44 + n * 2);
    v.extend_from_slice(b"RIFF"); v.extend_from_slice(&((36 + n * 2) as u32).to_le_bytes()); v.extend_from_slice(b"WAVEfmt ");
    v.extend_from_slice(&16u32.to_le_bytes()); v.extend_from_slice(&1u16.to_le_bytes()); v.extend_from_slice(&(s.channels as u16).to_le_bytes());
    v.extend_from_slice(&s.sample_rate.to_le_bytes()); v.extend_from_slice(&(s.sample_rate * s.channels as u32 * 2).to_le_bytes());
    v.extend_from_slice(&(s.channels as u16 * 2).to_le_bytes()); v.extend_from_slice(&16u16.to_le_bytes());
    v.extend_from_slice(b"data"); v.extend_from_slice(&((n * 2) as u32).to_le_bytes());
    for &x in &s.data { v.extend_from_slice(&((x.clamp(-1.0, 1.0) * 32767.0).round() as i16).to_le_bytes()); }
    v
}

/// Float → 16-bit PCM (little endian)
pub fn f32_to_i16le(d: &[f32]) -> Vec<u8> {
    let mut v = Vec::with_capacity(d.len() * 2);
    for &x in d { v.extend_from_slice(&((x.clamp(-1.0, 1.0) * 32767.0).round() as i16).to_le_bytes()); }
    v
}
pub fn i16le_to_f32(b: &[u8]) -> Vec<f32> { b.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0).collect() }
pub fn f32_to_f32le(d: &[f32]) -> Vec<u8> { d.iter().flat_map(|x| x.to_le_bytes()).collect() }
pub fn f32le_to_f32(b: &[u8]) -> Vec<f32> { b.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect() }

/// Opus packets of the HTML version: length prefix per packet (1 byte; from 255 → 255 + 2 bytes little endian), concatenated.
/// `None` for corrupt data (length 0, beyond the end, or more than 100 000 packets).
pub fn split_opus_frames(bytes: &[u8]) -> Option<Vec<&[u8]>> {
    let (mut o, mut out) = (0usize, Vec::new());
    while o < bytes.len() && out.len() < 100_000 {
        let mut n = bytes[o] as usize; o += 1;
        if n == 255 {
            if o + 2 > bytes.len() { return None; }
            n = bytes[o] as usize | (bytes[o + 1] as usize) << 8; o += 2;
        }
        if n == 0 || o + n > bytes.len() { return None; }
        out.push(&bytes[o..o + n]);
        o += n;
    }
    if o < bytes.len() || out.is_empty() { None } else { Some(out) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wav(tag: u16, bits: u16, ch: u16, sr: u32, payload: &[u8]) -> Vec<u8> {
        let mut v = b"RIFF".to_vec();
        v.extend_from_slice(&((36 + payload.len()) as u32).to_le_bytes());
        v.extend_from_slice(b"WAVEfmt ");
        v.extend_from_slice(&16u32.to_le_bytes());
        v.extend_from_slice(&tag.to_le_bytes()); v.extend_from_slice(&ch.to_le_bytes()); v.extend_from_slice(&sr.to_le_bytes());
        v.extend_from_slice(&(sr * ch as u32 * bits as u32 / 8).to_le_bytes()); v.extend_from_slice(&(ch * bits / 8).to_le_bytes()); v.extend_from_slice(&bits.to_le_bytes());
        v.extend_from_slice(b"data"); v.extend_from_slice(&(payload.len() as u32).to_le_bytes()); v.extend_from_slice(payload);
        v
    }
    #[test]
    fn mulaw_rundlauf() {
        let x: Vec<f32> = (0..200).map(|i| ((i as f32) / 100.0 - 1.0) * 0.9).collect();
        let y = mulaw_decode(&mulaw_encode(&x));
        for (a, b) in x.iter().zip(&y) { assert!((a - b).abs() < 0.04 + a.abs() * 0.05, "{a} {b}"); }
        // Edge values
        let e = mulaw_decode(&[0, 255]);
        assert!((e[0] + 1.0).abs() < 1e-5 && (e[1] - 1.0).abs() < 1e-5);
        // 127/128 lie around zero
        assert!(mulaw_decode(&[127])[0].abs() < 0.01);
    }
    #[test]
    fn wav_formate() {
        let w = wav(1, 16, 1, 44100, &[0, 0, 0xff, 0x7f, 0x00, 0x80]);
        let s = decode_wav(&w, "x").unwrap();
        assert_eq!((s.sample_rate, s.channels, s.data.len()), (44100, 1, 3));
        assert!((s.data[1] - 32767.0 / 32768.0).abs() < 1e-6 && s.data[2] == -1.0);
        let w = wav(1, 8, 2, 22050, &[128, 255, 0, 128]);
        let s = decode_wav(&w, "x").unwrap();
        assert_eq!(s.channels, 2); assert_eq!(s.data.len(), 4); assert_eq!(s.data[0], 0.0);
        let w = wav(1, 24, 1, 48000, &[0, 0, 0x40, 0, 0, 0xc0]);
        let s = decode_wav(&w, "x").unwrap();
        assert!((s.data[0] - 0.5).abs() < 1e-6 && (s.data[1] + 0.5).abs() < 1e-6);
        let w = wav(3, 32, 1, 48000, &0.25f32.to_le_bytes());
        assert_eq!(decode_wav(&w, "x").unwrap().data, vec![0.25]);
        let w = wav(1, 32, 1, 48000, &i32::MIN.to_le_bytes());
        assert_eq!(decode_wav(&w, "x").unwrap().data, vec![-1.0]);
    }
    #[test]
    fn wav_fehler() {
        assert_eq!(decode_wav(b"nope", "x"), Err(WavError::NotWav));
        assert!(matches!(decode_wav(&wav(2, 4, 1, 8000, &[0; 4]), "x"), Err(WavError::Unsupported(_))));
        assert!(matches!(decode_wav(&wav(1, 16, 0, 8000, &[0; 4]), "x"), Err(WavError::Unsupported(_))));
        assert!(matches!(decode_wav(&wav(1, 16, 1, 5, &[0; 4]), "x"), Err(WavError::Unsupported(_))));
        let w = wav(1, 16, 1, 8000, &[1, 0, 2, 0]);
        assert!(decode_wav(&w[..30], "x").is_err());
        // truncated data chunk: as much as is there
        let s = decode_wav(&w[..w.len() - 1], "x").unwrap();
        assert_eq!(s.data.len(), 1);
    }
    #[test]
    fn wav_rundlauf_und_laenge() {
        let s = SampleData { name: "t".into(), sample_rate: 8000, channels: 1, data: (0..100).map(|i| (i as f32 / 50.0 - 1.0) * 0.5).collect() };
        let back = decode_wav(&encode_wav16(&s), "t").unwrap();
        assert_eq!(back.data.len(), 100);
        for (a, b) in s.data.iter().zip(&back.data) { assert!((a - b).abs() < 1e-4); }
        // 61 s is limited to 60 s
        let big = wav(1, 8, 1, 1000, &vec![128u8; 61_000]);
        assert_eq!(decode_wav(&big, "x").unwrap().data.len(), 60_000);
    }
    #[test]
    fn pcm_helfer() {
        let d = vec![0.0, 0.5, -0.5, 1.0, -1.0];
        let b = f32_to_i16le(&d);
        let r = i16le_to_f32(&b);
        for (a, c) in d.iter().zip(&r) { assert!((a - c).abs() < 1e-4); }
        assert_eq!(f32le_to_f32(&f32_to_f32le(&d)), d);
    }
    #[test]
    fn opus_rahmen() {
        let mut b = vec![3, 1, 2, 3];
        b.extend_from_slice(&[255, 0, 1]); // Length 256
        b.extend(std::iter::repeat(7u8).take(256));
        let f = split_opus_frames(&b).unwrap();
        assert_eq!(f.len(), 2); assert_eq!(f[0], &[1, 2, 3]); assert_eq!(f[1].len(), 256);
        assert!(split_opus_frames(&[5, 1, 2]).is_none());
        assert!(split_opus_frames(&[0]).is_none());
        assert!(split_opus_frames(&[]).is_none());
        assert!(split_opus_frames(&[255, 1]).is_none());
    }

    /// E-11: bogus chunk sizes, unknown formats and huge value counts
    #[test]
    fn wav_chunk_groessen_und_formate_sind_sicher() {
        // Chunk size u32::MAX before the fmt chunk: no overflow, no panic
        let mut v = b"RIFF\0\0\0\0WAVEjunk".to_vec();
        v.extend_from_slice(&u32::MAX.to_le_bytes());
        v.extend_from_slice(&[0u8; 40]);
        assert!(decode_wav(&v, "x").is_err());
        // 4 bit: unknown format is rejected before a buffer is created
        let w = wav(1, 4, 1, 48000, &[0u8; 1000]);
        assert!(matches!(decode_wav(&w, "x"), Err(WavError::Unsupported(_))));
        // 768 kHz, 8 channels, 8 bit: at most MAX_WAV_VALUES values (here only those actually present)
        let w = wav(1, 8, 8, 768_000, &vec![128u8; 64 * 1024]);
        let s = decode_wav(&w, "x").unwrap();
        assert!(s.data.len() <= MAX_WAV_VALUES && s.data.len() == 64 * 1024);
        // Truncated files of any length: never panic
        let full = wav(1, 16, 2, 44100, &[1u8; 64]);
        for cut in 0..full.len() { let _ = decode_wav(&full[..cut], "x"); }
    }
}
