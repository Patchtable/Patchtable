//! The `.ptbl` file format (formerly `.ptable`, still read) (MIME `application/x-patchtable`): a table with scenes, motions, MIDI assignment and
//! embedded samples in one file.
//!
//! Layout (everything little endian):
//!
//! ```text
//! Header  "PTBL" · version u16 · flags u16 (0) · number of sections u32
//! Section  identifier [u8;4] · length u32 · CRC-32 u32 (over identifier + content) · content
//!   MODL  model: JSON of the `Scene` (without samples), zlib-packed                 (required, exactly once)
//!   META  JSON: name, author, tags, created/changed (Unix seconds), created by      (optional)
//!   THMB  preview image (PNG, raw bytes)                                            (optional)
//!   SMPL  an embedded sample: key · name · sample rate · channels · format (0 = f32, 1 = i16) · PCM
//! ```
//!
//! Rules: unknown sections are skipped (forward compatibility, the checksum is then not required either);
//! a newer format version is rejected; the number of sections in the header also detects truncated files at a
//! section boundary. A defective META or THMB section costs only this additional information (notice), a defective MODL or
//! SMPL section is an error. After reading, [`Scene::sanitize`] runs: files come from outside.
//!
//! Sharing is a different matter: `.ptbl` stores samples and VST state completely (locally), the check
//! [`Scene::shareable`] applies only when sharing as JSON v4.
use crate::legacy::{self, SampleHook};
use crate::model::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Write};

pub const MAGIC: &[u8; 4] = b"PTBL";
pub const FORMAT_VERSION: u16 = 1;
/// Endung neuer Tischdateien
pub const EXTENSION: &str = "ptbl";
/// old extension (until the switch to `.ptbl`): still read, never written again
pub const LEGACY_EXTENSION: &str = "ptable";
pub const MIME: &str = "application/x-patchtable";
/// largest readable file (E-06: 1 GiB could be inflated to ~3 GiB of memory with i16 samples)
pub const MAX_FILE: usize = 256 << 20;
/// all embedded samples together, in values (f32): 64 Mi values = 256 MiB in memory
pub const MAX_SAMPLE_VALUES: usize = 64 << 20;
/// largest edge length of a preview image in pixels (E-13: decompression bombs)
pub const MAX_THUMB_SIDE: u32 = 4096;
/// largest unpacked model (protection against zip bombs)
pub const MAX_MODEL: usize = 64 << 20;
pub const MAX_THUMB: usize = 2 << 20;
pub const MAX_SAMPLES: usize = 64;
const HEADER: usize = 12;
const PNG_SIG: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FormatError {
    #[error("Das ist keine Patchtable-Datei (falsche Kennung)")]
    BadMagic,
    #[error("Die Datei ist abgeschnitten oder unvollständig")]
    Truncated,
    #[error("Die Datei stammt aus einer neueren Version von Patchtable (Format {0})")]
    NewerVersion(u16),
    #[error("Prüfsumme des Abschnitts {0} stimmt nicht – die Datei ist beschädigt")]
    BadCrc(String),
    #[error("Die Datei enthält keinen Tisch")]
    MissingModel,
    #[error("Der Tisch in der Datei ist unlesbar: {0}")]
    Model(String),
    #[error("Beschädigter Abschnitt {0}: {1}")]
    BadChunk(String, String),
    #[error("Die Datei ist zu groß")]
    TooLarge,
    #[error("Das Vorschaubild ist kein PNG oder zu groß")]
    BadThumbnail,
    #[error("Ein-/Ausgabefehler: {0}")]
    Io(String),
    #[error("{0}")]
    Legacy(String),
}
impl From<std::io::Error> for FormatError { fn from(e: std::io::Error) -> Self { FormatError::Io(e.to_string()) } }

/// additional information about the file (readable without loading the table, e.g. for lists in the library window)
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Meta {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub tags: Vec<String>,
    /// Unix-Sekunden, 0 = unbekannt
    #[serde(default)]
    pub created: u64,
    #[serde(default)]
    pub modified: u64,
    /// erzeugendes Programm, z. B. "Patchtable 0.1"
    #[serde(default)]
    pub app: String,
}
impl Meta {
    fn clean(&mut self) {
        // remove control characters and bidi overrides (U+202A–202E, U+2066–2069): otherwise titles in lists could be faked (E-16)
        let cut = |s: &str, n: usize| -> String { s.chars().filter(|c| !c.is_control() && !matches!(*c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')).take(n).collect::<String>().trim().to_string() };
        self.name = cut(&self.name, 80);
        self.author = cut(&self.author, 80);
        self.app = cut(&self.app, 40);
        self.tags = self.tags.iter().map(|t| cut(t, 32)).filter(|t| !t.is_empty()).take(16).collect();
    }
}

/// how samples are stored
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SampleFormat {
    /// 32-bit floating point (lossless, twice as large)
    #[default]
    F32,
    /// 16-bit PCM (half the size, quantisation ≈ −96 dB)
    I16,
}

#[derive(Debug, Clone, Default)]
pub struct SaveOptions {
    pub meta: Meta,
    /// preview image as PNG
    pub thumbnail: Option<Vec<u8>>,
    pub sample_format: SampleFormat,
}
impl SaveOptions {
    /// meta with the name of the table and the current time (only for files on disk; `save_bytes` stays deterministic)
    pub fn now_for(scene: &Scene) -> Self {
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        SaveOptions { meta: Meta { name: scene.name.clone(), created: t, modified: t, app: format!("Patchtable {}", env!("CARGO_PKG_VERSION")), ..Default::default() }, ..Default::default() }
    }
}

/// Result of loading
#[derive(Debug, Clone)]
pub struct Loaded {
    pub scene: Scene,
    pub meta: Meta,
    /// PNG-Bytes
    pub thumbnail: Option<Vec<u8>>,
    /// notices (German): ignored sections, repairs by `sanitize`, import report for HTML scenes
    pub warnings: Vec<String>,
    /// format version of the file (0 = HTML scene in JSON format)
    pub file_version: u16,
}

// ================================================================================================ Schreiben
fn push_chunk(out: &mut Vec<u8>, tag: &[u8; 4], payload: &[u8]) {
    out.extend_from_slice(tag);
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    let mut h = crc32fast::Hasher::new();
    h.update(tag);
    h.update(payload);
    out.extend_from_slice(&h.finalize().to_le_bytes());
    out.extend_from_slice(payload);
}

/// copy of the table without samples (they are in sections of their own), with tidied references
fn model_copy(s: &Scene) -> Scene {
    let mut c = Scene {
        version: s.version, name: s.name.clone(), notes: s.notes.clone(), key: s.key, scale: s.scale.clone(), prog: s.prog.clone(),
        prog_deg: s.prog_deg.clone(), groove: s.groove.clone(), manual_cables: s.manual_cables, master: s.master.clone(), cam: s.cam.clone(),
        pucks: s.pucks.clone(), scenes: s.scenes.clone(), auto: s.auto.clone(), midi: s.midi.clone(), credit: s.credit.clone(),
        samples: BTreeMap::new(), next_id: s.next_id,
    };
    c.prune_refs();
    c
}

/// at most `max` bytes, never in the middle of a UTF-8 character (otherwise the own file could no longer be loaded, E-16)
fn truncate_utf8(s: &str, max: usize) -> &[u8] {
    let mut n = s.len().min(max);
    while !s.is_char_boundary(n) { n -= 1; }
    &s.as_bytes()[..n]
}

fn encode_sample(key: &str, s: &SampleData, fmt: SampleFormat) -> Vec<u8> {
    let kb = truncate_utf8(key, 255);
    let nb = truncate_utf8(&s.name, 255);
    let mut v = Vec::with_capacity(16 + kb.len() + nb.len() + s.data.len() * 4);
    v.push(kb.len() as u8);
    v.extend_from_slice(kb);
    v.extend_from_slice(&(nb.len() as u16).to_le_bytes());
    v.extend_from_slice(nb);
    v.extend_from_slice(&s.sample_rate.to_le_bytes());
    v.push(s.channels);
    match fmt {
        SampleFormat::F32 => { v.push(0); for x in &s.data { v.extend_from_slice(&x.to_le_bytes()); } }
        SampleFormat::I16 => { v.push(1); for x in &s.data { v.extend_from_slice(&((x.clamp(-1.0, 1.0) * 32767.0).round() as i16).to_le_bytes()); } }
    }
    v
}

/// table as `.ptbl` bytes. Samples not used by pucks are not saved; scenes, motions and
/// MIDI assignments lose references to deleted pucks.
pub fn save_bytes(scene: &Scene, opts: &SaveOptions) -> Result<Vec<u8>, FormatError> {
    let model = model_copy(scene);
    let json = serde_json::to_vec(&model).map_err(|e| FormatError::Model(e.to_string()))?;
    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::new(6));
    z.write_all(&json)?;
    let packed = z.finish()?;

    let mut meta = opts.meta.clone();
    if meta.name.is_empty() { meta.name = scene.name.clone(); }
    meta.clean();
    let meta_json = serde_json::to_vec(&meta).map_err(|e| FormatError::Model(e.to_string()))?;

    if let Some(t) = &opts.thumbnail { if !thumb_ok(t) { return Err(FormatError::BadThumbnail); } }

    let used: BTreeSet<&str> = scene.pucks.iter().filter_map(|p| p.sample.as_deref()).collect();
    let samples: Vec<(&String, &SampleData)> = scene.samples.iter().filter(|(k, _)| used.contains(k.as_str())).take(MAX_SAMPLES).collect();

    let count = 2 + opts.thumbnail.is_some() as usize + samples.len();
    let mut out = Vec::with_capacity(HEADER + packed.len() + 64);
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&FORMAT_VERSION.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&(count as u32).to_le_bytes());
    push_chunk(&mut out, b"META", &meta_json);
    push_chunk(&mut out, b"MODL", &packed);
    if let Some(t) = &opts.thumbnail { push_chunk(&mut out, b"THMB", t); }
    for (k, s) in samples { push_chunk(&mut out, b"SMPL", &encode_sample(k, s, opts.sample_format)); }
    if out.len() > MAX_FILE { return Err(FormatError::TooLarge); }
    Ok(out)
}

/// writes the file safely: first to a side file, then rename (an interruption leaves the old file intact)
pub fn save_file(path: &std::path::Path, scene: &Scene, opts: &SaveOptions) -> Result<(), FormatError> {
    let bytes = save_bytes(scene, opts)?;
    write_atomic(path, &bytes)?;
    Ok(())
}

/// writes `bytes` to `path`: first to a newly created side file (`create_new` = `O_EXCL`, follows no previously planted
/// symlink, E-16), force it to disk, then rename. An interruption leaves the old file intact.
pub fn write_atomic(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    let dir = path.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(std::path::Path::new("."));
    let stem = path.file_name().and_then(|n| n.to_str()).unwrap_or("table");
    for n in 0..100u32 {
        let tmp = dir.join(format!(".{stem}.{}.{n}.tmp", std::process::id()));
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&tmp) {
            Ok(mut f) => {
                let r = f.write_all(bytes).and_then(|_| f.sync_all());
                drop(f);
                return match r.and_then(|_| std::fs::rename(&tmp, path)) { Ok(()) => Ok(()), Err(e) => { let _ = std::fs::remove_file(&tmp); Err(e) } };
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(std::io::Error::new(std::io::ErrorKind::AlreadyExists, "keine freie Nebendatei gefunden"))
}

// ================================================================================================ Lesen
struct Chunk<'a> { tag: [u8; 4], payload: &'a [u8], crc_ok: bool }

fn tag_name(t: &[u8; 4]) -> String { t.iter().map(|&b| if (0x20..0x7f).contains(&b) { b as char } else { '?' }).collect() }

fn rd_u32(b: &[u8], o: usize) -> Option<u32> { b.get(o..o + 4).map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]])) }

/// split header and sections (without interpreting the contents)
fn split(bytes: &[u8]) -> Result<(u16, Vec<Chunk<'_>>), FormatError> {
    if bytes.len() > MAX_FILE { return Err(FormatError::TooLarge); }
    if bytes.len() < 4 || &bytes[..4] != MAGIC { return Err(FormatError::BadMagic); }
    if bytes.len() < HEADER { return Err(FormatError::Truncated); }
    let version = u16::from_le_bytes([bytes[4], bytes[5]]);
    if version == 0 { return Err(FormatError::BadMagic); }
    if version > FORMAT_VERSION { return Err(FormatError::NewerVersion(version)); }
    let count = rd_u32(bytes, 8).ok_or(FormatError::Truncated)? as usize;
    // every section needs at least 12 bytes of header: reject nonsensical numbers immediately
    if count > (bytes.len() - HEADER) / 12 { return Err(FormatError::Truncated); }
    let mut o = HEADER;
    let mut out = Vec::with_capacity(count.min(4096));
    for _ in 0..count {
        let tag: [u8; 4] = bytes.get(o..o + 4).ok_or(FormatError::Truncated)?.try_into().unwrap();
        let len = rd_u32(bytes, o + 4).ok_or(FormatError::Truncated)? as usize;
        let crc = rd_u32(bytes, o + 8).ok_or(FormatError::Truncated)?;
        let start = o + 12;
        let end = start.checked_add(len).ok_or(FormatError::Truncated)?;
        let payload = bytes.get(start..end).ok_or(FormatError::Truncated)?;
        let mut h = crc32fast::Hasher::new();
        h.update(&tag);
        h.update(payload);
        out.push(Chunk { tag, payload, crc_ok: h.finalize() == crc });
        o = end;
    }
    Ok((version, out))
}

/// Does this look like a usable PNG? Signature, size and the dimensions named in the header (IHDR) (no decompression bomb)
pub fn thumb_ok(b: &[u8]) -> bool {
    if b.len() < 24 || b.len() > MAX_THUMB || b[..8] != PNG_SIG || &b[12..16] != b"IHDR" { return false; }
    let (w, h) = (u32::from_be_bytes([b[16], b[17], b[18], b[19]]), u32::from_be_bytes([b[20], b[21], b[22], b[23]]));
    (1..=MAX_THUMB_SIDE).contains(&w) && (1..=MAX_THUMB_SIDE).contains(&h)
}

fn decode_sample(p: &[u8]) -> Result<(String, SampleData), String> {
    let mut o = 0usize;
    let kl = *p.get(o).ok_or("zu kurz")? as usize; o += 1;
    let key = std::str::from_utf8(p.get(o..o + kl).ok_or("zu kurz")?).map_err(|_| "Schlüssel ist kein Text")?.to_string(); o += kl;
    let nl = u16::from_le_bytes(p.get(o..o + 2).ok_or("zu kurz")?.try_into().unwrap()) as usize; o += 2;
    let name = String::from_utf8_lossy(p.get(o..o + nl).ok_or("zu kurz")?).to_string(); o += nl;
    let rate = rd_u32(p, o).ok_or("zu kurz")?; o += 4;
    let channels = *p.get(o).ok_or("zu kurz")?; o += 1;
    let fmt = *p.get(o).ok_or("zu kurz")?; o += 1;
    // keys are names, never paths: no separator, no control character (E-16; currently not used as a file name anywhere)
    if key.is_empty() || key.chars().any(|c| c.is_control() || matches!(c, '/' | '\\' | ':')) { return Err("ungültiger Schlüssel".into()); }
    if !(1..=8).contains(&channels) { return Err(format!("{channels} Kanäle")); }
    if !(1000..=384_000).contains(&rate) { return Err(format!("Abtastrate {rate}")); }
    let raw = &p[o..];
    // limit the length before converting: i16 → f32 doubles the memory (E-06); as with WAV/legacy at most `MAX_SECONDS`
    let n_vals = match fmt { 0 => raw.len() / 4, 1 => raw.len() / 2, _ => 0 };
    if n_vals > crate::samplefmt::MAX_SECONDS.saturating_mul(rate as usize).saturating_mul(channels as usize) { return Err("Sample ist länger als erlaubt".into()); }
    let data: Vec<f32> = match fmt {
        0 => { if !raw.len().is_multiple_of(4) { return Err("Länge passt nicht zu f32".into()); } raw.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect() }
        1 => { if !raw.len().is_multiple_of(2) { return Err("Länge passt nicht zu i16".into()); } raw.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32767.0).collect() }
        x => return Err(format!("unbekanntes Format {x}")),
    };
    if !data.len().is_multiple_of(channels as usize) { return Err("Länge passt nicht zur Kanalzahl".into()); }
    let data: Vec<f32> = data.into_iter().map(|x| if x.is_finite() { x.clamp(-1.0, 1.0) } else { 0.0 }).collect();
    Ok((key, SampleData { name, sample_rate: rate, channels, data }))
}

/// read only meta and preview image (fast, without unpacking the model) – for file lists
pub fn peek(bytes: &[u8]) -> Result<(Meta, Option<Vec<u8>>), FormatError> {
    let (_, chunks) = split(bytes)?;
    let mut meta = None;
    let mut thumb = None;
    for c in &chunks {
        if !c.crc_ok { continue; }
        match &c.tag {
            b"META" => { meta = serde_json::from_slice::<Meta>(c.payload).ok(); }
            b"THMB" if thumb_ok(c.payload) => { thumb = Some(c.payload.to_vec()); }
            _ => {}
        }
    }
    let mut m = meta.unwrap_or_default();
    m.clean();
    Ok((m, thumb))
}

/// read `.ptbl` from bytes
pub fn load_bytes(bytes: &[u8]) -> Result<Loaded, FormatError> {
    let (version, chunks) = split(bytes)?;
    let mut warnings: Vec<String> = Vec::new();
    let mut model: Option<Scene> = None;
    let mut meta = Meta::default();
    let mut thumbnail = None;
    let mut samples: BTreeMap<String, SampleData> = BTreeMap::new();
    let mut total_values = 0usize;
    for c in &chunks {
        match &c.tag {
            b"MODL" => {
                if !c.crc_ok { return Err(FormatError::BadCrc("MODL".into())); }
                if model.is_some() { return Err(FormatError::BadChunk("MODL".into(), "doppelt".into())); }
                let mut json = Vec::new();
                flate2::read::ZlibDecoder::new(c.payload).take(MAX_MODEL as u64 + 1).read_to_end(&mut json)
                    .map_err(|e| FormatError::Model(format!("Entpacken fehlgeschlagen: {e}")))?;
                if json.len() > MAX_MODEL || !legacy::json_token_budget_ok(&json) { return Err(FormatError::TooLarge); }
                model = Some(serde_json::from_slice(&json).map_err(|e| FormatError::Model(e.to_string()))?);
            }
            b"META" => {
                if !c.crc_ok { warnings.push("Die Zusatzangaben (META) sind beschädigt und wurden ignoriert".into()); continue; }
                match serde_json::from_slice::<Meta>(c.payload) { Ok(m) => meta = m, Err(_) => warnings.push("Die Zusatzangaben (META) sind unlesbar und wurden ignoriert".into()) }
            }
            b"THMB" => {
                if !c.crc_ok || !thumb_ok(c.payload) {
                    warnings.push("Das Vorschaubild ist beschädigt und wurde ignoriert".into());
                } else { thumbnail = Some(c.payload.to_vec()); }
            }
            b"SMPL" => {
                if !c.crc_ok { return Err(FormatError::BadCrc("SMPL".into())); }
                if samples.len() >= MAX_SAMPLES { warnings.push("Mehr als 64 eingebettete Samples: die übrigen wurden ignoriert".into()); continue; }
                let (k, s) = decode_sample(c.payload).map_err(|e| FormatError::BadChunk("SMPL".into(), e))?;
                total_values = total_values.saturating_add(s.data.len());
                if total_values > MAX_SAMPLE_VALUES { return Err(FormatError::TooLarge); }
                samples.insert(k, s);
            }
            other => warnings.push(format!("Unbekannter Abschnitt {} übersprungen", tag_name(other))),
        }
    }
    let mut scene = model.ok_or(FormatError::MissingModel)?;
    scene.samples = samples;
    let fixed = scene.sanitize();
    warnings.extend(fixed);
    meta.clean();
    if meta.name.is_empty() { meta.name = scene.name.clone(); }
    Ok(Loaded { scene, meta, thumbnail, warnings, file_version: version })
}

pub fn load_file(path: &std::path::Path) -> Result<Loaded, FormatError> {
    load_bytes(&read_limited(path)?)
}

/// read a file, but never more than `MAX_FILE` (+1) bytes: no check-then-read (TOCTOU) and no memory hogging by huge files
fn read_limited(path: &std::path::Path) -> Result<Vec<u8>, FormatError> {
    let f = std::fs::File::open(path)?;
    let mut bytes = Vec::new();
    f.take(MAX_FILE as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > MAX_FILE { return Err(FormatError::TooLarge); }
    Ok(bytes)
}

/// detects the file type by its content: `.ptbl` or a JSON scene/a link of the HTML version (import via [`legacy`]).
/// For HTML scenes the file name is not used; the caller can set `Loaded::scene.name`.
pub fn load_any(bytes: &[u8], hook: &dyn SampleHook) -> Result<Loaded, FormatError> {
    if bytes.len() >= 4 && &bytes[..4] == MAGIC { return load_bytes(bytes); }
    let (mut scene, rep) = legacy::import_bytes(bytes, hook).map_err(|e| FormatError::Legacy(e.to_string()))?;
    let mut warnings = Vec::new();
    if !rep.unknown_types.is_empty() { warnings.push(format!("Unbekannte Puck-Typen übersprungen: {}", rep.unknown_types.join(", "))); }
    if rep.dropped_samplers > 0 { warnings.push(format!("{} Sampler-Pucks der alten Version entfallen", rep.dropped_samplers)); }
    if rep.skipped_slaves > 0 { warnings.push(format!("{} Slaves über acht hinaus entfallen", rep.skipped_slaves)); }
    for m in &rep.missing_samples { warnings.push(format!("Sample „{m}“ fehlt in der Datei und wurde durch ein eingebautes ersetzt")); }
    warnings.extend(rep.warnings.iter().cloned());
    warnings.extend(scene.sanitize());
    let meta = Meta { name: scene.name.clone(), ..Default::default() };
    Ok(Loaded { scene, meta, thumbnail: None, warnings, file_version: 0 })
}
pub fn load_any_file(path: &std::path::Path, hook: &dyn SampleHook) -> Result<Loaded, FormatError> {
    let bytes = read_limited(path)?;
    let mut l = load_any(&bytes, hook)?;
    if l.file_version == 0 {
        if let Some(stem) = path.file_stem().and_then(|x| x.to_str()) { if !stem.is_empty() { l.scene.name = stem.chars().take(80).collect(); l.meta.name = l.scene.name.clone(); } }
    }
    Ok(l)
}

/// Does the file (by its extension) belong to Patchtable?
pub fn is_ptable_path(path: &std::path::Path) -> bool { has_table_extension(path) }
/// extension `.ptbl` or the old `.ptable` (case-insensitive)?
pub fn has_table_extension(path: &std::path::Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case(EXTENSION) || e.eq_ignore_ascii_case(LEGACY_EXTENSION))
}
/// Does the beginning look like a `.ptbl` file?
pub fn is_ptable(bytes: &[u8]) -> bool { bytes.len() >= 4 && &bytes[..4] == MAGIC }

#[cfg(test)]
mod tests;
