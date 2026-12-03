//! Import (and optionally export) of the JSON scenes of the HTML version (scene format v1–v4, see PLAN.md there, "Scene format").
//!
//! Port of `World.makeFromData`/`fillData`/`wireCables` and of `unpack` in `scenes.js`, `automation.js`, `midi.js`: every field
//! is checked and limited as in the JS (the scenes come from files and pasted links of the old HTML version). Whatever is unusable
//! is dropped and listed in the [`ImportReport`].
//! Deliberate deviations from the JS:
//! Abweichungen vom JS (bewusst):
//! * The master is a puck in `Scene::pucks` (ID 1); the imported pucks get the IDs 2, 3, … in list order.
//!   Cable targets, scenes, motions and MIDI assignments point to IDs (the JSON has positions in `pucks`).
//! * References `ex.sc`/`ex.dk` without a matching entry in `exr` are dropped (the old numbers would point to wrong pucks).
//! * The inspector state (`open`) is not taken over.
//! * Custom samples: the reference `{kind:'user', id}` becomes the key in `Scene::samples`; if the content is missing, the puck
//!   falls back to `builtin:clap` (name in the report). Built-in: `builtin:<id>`.
//!
//! Decoding of embedded samples: µ-law (`m:'u'`) and original WAV files (`m:'f'`) are handled by pt-core itself
//! ([`BuiltinHook`]); other file formats (MP3, OGG, FLAC …) and Opus (`m:'o'`) go through the hook [`SampleHook`], which
//! `pt-audio::sampler` can provide (`import_value_with(.., &hook)`).
use crate::automation::{self, AutoLane, Param};
use crate::catalog::{self, Kind};
use crate::midimap::{MidiAction, MidiActBinding, MidiKnob, MsgKind, MAX_ACTS, MAX_MAPS};
use crate::model::*;
use crate::music;
use crate::samplefmt;
use crate::scenes::{self, SceneBank, SceneRow, SceneSlot, Song};
use base64::Engine as _;
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet};

/// largest accepted input (like MAX_IMPORT in extras.js)
pub const MAX_IMPORT: usize = 80 * 1024 * 1024;
/// maximum unpacked size of a link (protection against "zip bombs", like MAX_UNPACKED). Links carry only table data, no samples.
pub const MAX_UNPACKED: usize = 8 * 1024 * 1024;
/// maximum number of JSON values (commas + colons) in an input. Every value costs ≥ 32 bytes as a `serde_json::Value`:
/// without a limit 8 MB of `0,0,0,…` would grow to over 128 MB, a 25 KB link to 400 MB (E-05).
pub const MAX_JSON_TOKENS: usize = 2_000_000;
/// rough check against memory amplification when reading JSON (call before `serde_json::from_*`)
pub fn json_token_budget_ok(b: &[u8]) -> bool {
    b.iter().filter(|&&c| c == b',' || c == b':').take(MAX_JSON_TOKENS + 1).count() <= MAX_JSON_TOKENS
}
pub const MAX_PUCKS: usize = 2000;
pub const MAX_EMBEDDED_SAMPLES: usize = 32;
const FILE_BYTES: usize = 40 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LegacyError {
    #[error("Ungültiges JSON: {0}")]
    Json(String),
    #[error("Ungültige Szene")]
    NotAScene,
    #[error("Das ist eine Bank-Datei, keine Szene")]
    BankFile,
    #[error("Datei ist zu groß")]
    TooLarge,
    #[error("Link ist ungültig oder zu groß")]
    BadLink,
    #[error("Unbekanntes Link-Format")]
    UnknownLinkFormat,
    #[error("Link ist beschädigt oder unvollständig")]
    CorruptLink,
    #[error("Dieser Tisch lässt sich nicht teilen: {0}")]
    NotShareable(String),
}

/// what was dropped or replaced during the import
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ImportReport {
    /// scene version of the file (0 = not given)
    pub version: u32,
    /// pucks with an unknown type (without the samplers)
    pub unknown_types: Vec<String>,
    /// pucks of the former type "sampler" (no longer exists in the HTML version)
    pub dropped_samplers: usize,
    /// slaves beyond the eight keys
    pub skipped_slaves: usize,
    /// custom samples whose content is missing or could not be decoded (display name)
    pub missing_samples: Vec<String>,
    pub warnings: Vec<String>,
    /// the file had no camera: the UI should fit the table
    pub needs_fit: bool,
}
impl ImportReport {
    pub fn is_clean(&self) -> bool {
        self.unknown_types.is_empty() && self.dropped_samplers == 0 && self.skipped_slaves == 0 && self.missing_samples.is_empty() && self.warnings.is_empty()
    }
}

/// hook for decoding embedded samples. `pt-audio::sampler` can fill it with real decoders (symphonia, Opus).
pub trait SampleHook {
    /// original file (`m:'f'`): WAV, MP3, OGG, FLAC … → samples. `None` = not readable.
    fn decode_file(&self, name: &str, bytes: &[u8]) -> Option<SampleData>;
    /// Opus (`m:'o'`, 24 kHz mono): `packets` are the framed packets (see `samplefmt::split_opus_frames`), `len` = length in
    /// samples, `skip` = pre-roll in samples to subtract. `None` = not decodable.
    fn decode_opus(&self, name: &str, packets: &[u8], sample_rate: u32, len: usize, skip: usize) -> Option<SampleData>;
}
/// default hook: WAV only; Opus and other formats are missing (→ `missing_samples`)
pub struct BuiltinHook;
impl SampleHook for BuiltinHook {
    fn decode_file(&self, name: &str, bytes: &[u8]) -> Option<SampleData> { samplefmt::decode_wav(bytes, name).ok() }
    fn decode_opus(&self, _: &str, _: &[u8], _: u32, _: usize, _: usize) -> Option<SampleData> { None }
}

// ------------------------------------------------------------------------------------------------ JS-Zahlenhelfer
/// `+v` from JavaScript, finite numbers only
fn js_num(v: &Value) -> Option<f64> {
    let f = match v {
        Value::Number(n) => n.as_f64()?,
        Value::String(s) => { let t = s.trim(); if t.is_empty() { 0.0 } else { t.parse::<f64>().ok()? } }
        Value::Bool(b) => if *b { 1.0 } else { 0.0 },
        _ => return None,
    };
    f.is_finite().then_some(f)
}
fn num_opt(v: Option<&Value>) -> Option<f64> { v.filter(|v| !v.is_null()).and_then(js_num) }
/// `Number.isInteger`
fn js_int(v: &Value) -> Option<i64> {
    match v { Value::Number(n) => n.as_i64().or_else(|| n.as_f64().filter(|f| f.is_finite() && f.fract() == 0.0 && f.abs() < 9e15).map(|f| f as i64)), _ => None }
}
fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_none_or(|f| f != 0.0 && !f.is_nan()),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}
fn num01(v: Option<&Value>) -> Option<f32> { num_opt(v).map(|f| f.clamp(0.0, 1.0) as f32) }
fn jround(f: f64) -> i64 { catalog::js_round(f) }
fn bits(s: &str) -> Vec<bool> { s.chars().map(|c| c == '1').collect() }

// ------------------------------------------------------------------------------------------------ Einstieg
/// read the JSON text of an HTML scene (only WAV and µ-law of embedded samples)
pub fn import_str(text: &str) -> Result<(Scene, ImportReport), LegacyError> { import_str_with(text, &BuiltinHook) }
pub fn import_str_with(text: &str, hook: &dyn SampleHook) -> Result<(Scene, ImportReport), LegacyError> {
    if text.len() > MAX_IMPORT || !json_token_budget_ok(text.as_bytes()) { return Err(LegacyError::TooLarge); }
    let v: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| LegacyError::Json(e.to_string()))?;
    import_value_with(&v, hook)
}
pub fn import_value(v: &Value) -> Result<(Scene, ImportReport), LegacyError> { import_value_with(v, &BuiltinHook) }

/// build a scene from a `serialize()` object (also in a recording wrapper `{patchtable:'recording', scene}`)
pub fn import_value_with(d: &Value, hook: &dyn SampleHook) -> Result<(Scene, ImportReport), LegacyError> {
    let d = unwrap_envelope(d)?;
    let pucks = d.get("pucks").and_then(|p| p.as_array()).ok_or(LegacyError::NotAScene)?;
    let mut rep = ImportReport { version: num_opt(d.get("v")).map_or(0, |v| v.max(0.0) as u32), ..Default::default() };
    let version = rep.version;
    let mut s = Scene::default();
    s.name = "Importierter Tisch".into();

    // Allgemeines
    if let Some(n) = d.get("notes").and_then(|n| n.as_str()) {
        let n: String = n.chars().take(4000).collect();
        if !n.is_empty() { s.notes = Some(n); }
    }
    s.manual_cables = d.get("cables").and_then(|c| c.as_str()) == Some("manual");
    s.key = (num_opt(d.get("key")).unwrap_or(0.0).trunc() as i64).clamp(0, 11) as i32;
    s.scale = match d.get("scale").and_then(|v| v.as_str()) { Some(sc) if music::SCALES.iter().any(|x| x.id == sc) => sc.to_string(), _ => "minPent".into() };
    s.prog_deg = match d.get("progDeg").and_then(|v| v.as_array()) {
        Some(a) if !a.is_empty() && a.iter().all(|x| js_num(x).is_some()) =>
            Some(a.iter().take(8).map(|x| jround(js_num(x).unwrap()).clamp(0, 6) as u8).collect()),
        _ => None,
    };
    s.prog = match d.get("prog").and_then(|v| v.as_str()) { Some(p) if music::PROGRESSIONS.iter().any(|x| x.id == p) => p.to_string(), _ => "off".into() };
    s.groove = d.get("groove").and_then(|g| g.as_object()).and_then(|g| {
        let id = g.get("id")?.as_str()?;
        if id == "off" || !music::GROOVES.iter().any(|x| x.id == id) { return None; }
        let amt = num_opt(g.get("amt")).map_or(1.0, |a| a.clamp(0.0, 1.0)) as f32;
        Some((id.to_string(), amt))
    });
    if let Some(m) = d.get("master").and_then(|m| m.as_object()) {
        let g = |k: &str| num_opt(m.get(k)).map_or(0.0, |v| v.clamp(0.0, 1.0)) as f32;
        s.master = Master { a: g("a"), b: g("b"), c: g("c") };
    }
    match d.get("cam").and_then(|c| c.as_object()) {
        Some(c) => {
            s.cam = Camera {
                x: num_opt(c.get("x")).unwrap_or(0.0).clamp(-200000.0, 200000.0) as f32,
                y: num_opt(c.get("y")).unwrap_or(0.0).clamp(-200000.0, 200000.0) as f32,
                z: { let z = num_opt(c.get("z")).unwrap_or(0.0); (if z == 0.0 { 0.9 } else { z }).clamp(0.15, 6.0) as f32 },
            };
        }
        None => { rep.needs_fit = true; s.cam = Camera { x: 0.0, y: 0.0, z: 0.9 }; }
    }

    // embedded samples before the pucks (the pucks check their references against them)
    let embedded = decode_embedded(d.get("samples"), hook, &mut rep);
    let embedded_keys: BTreeSet<String> = embedded.ok.keys().cloned().collect();

    // Pucks
    let mut created: Vec<Option<PuckId>> = vec![None; pucks.len().min(MAX_PUCKS)];
    for (qi, q) in pucks.iter().take(MAX_PUCKS).enumerate() {
        match make_from_data(&mut s, q, version, &mut rep, &embedded_keys, &embedded.failed) {
            Made::Ok(id) => created[qi] = Some(id),
            Made::Skip => {}
        }
    }
    if pucks.len() > MAX_PUCKS { rep.warnings.push(format!("Mehr als {MAX_PUCKS} Pucks: die übrigen entfallen")); }
    wire_cables(&mut s, pucks, &created);
    s.samples = embedded.ok;

    // Szenen, Bewegungen, MIDI
    s.scenes = unpack_scenes(d.get("scenes"), &s, &created);
    s.auto = unpack_auto(d.get("auto"), &s, &created);
    s.midi = unpack_midi(d.get("midi"), &s, &created);
    s.credit = clean_credit(d.get("credit"));
    s.sync_master();
    s.fix_next_id();
    Ok((s, rep))
}

fn unwrap_envelope(d: &Value) -> Result<&Value, LegacyError> {
    let o = d.as_object().ok_or(LegacyError::NotAScene)?;
    if o.get("patchtable").and_then(|v| v.as_str()) == Some("bank") || o.get("sonaflux").and_then(|v| v.as_str()) == Some("bank") { return Err(LegacyError::BankFile); }
    if o.get("patchtable").and_then(|v| v.as_str()) == Some("recording") {
        if let Some(sc) = o.get("scene") { if sc.is_object() { return Ok(sc); } }
    }
    Ok(d)
}

// ------------------------------------------------------------------------------------------------ Links (#s=z.… / j.…)
fn b64url() -> base64::engine::GeneralPurpose {
    base64::engine::GeneralPurpose::new(&base64::alphabet::URL_SAFE, base64::engine::GeneralPurposeConfig::new()
        .with_decode_padding_mode(base64::engine::DecodePaddingMode::Indifferent))
}
fn b64std() -> base64::engine::GeneralPurpose {
    base64::engine::GeneralPurpose::new(&base64::alphabet::STANDARD, base64::engine::GeneralPurposeConfig::new()
        .with_decode_padding_mode(base64::engine::DecodePaddingMode::Indifferent))
}
/// read a scene link of the HTML version: `…#s=z.<deflate-raw, base64url>` or `j.<JSON, base64url>`; also the bare part `z.…`
pub fn import_link(link: &str, hook: &dyn SampleHook) -> Result<(Scene, ImportReport), LegacyError> {
    let body = match link.find("#s=") { Some(i) => &link[i + 3..], None => link.trim_start_matches('#').trim_start_matches("s=") };
    let body = body.trim();
    let dot = body.find('.').ok_or(LegacyError::BadLink)?;
    let (kind, data) = (&body[..dot], &body[dot + 1..]);
    if data.is_empty() || data.len() > 600_000 { return Err(LegacyError::BadLink); }
    if kind != "z" && kind != "j" { return Err(LegacyError::UnknownLinkFormat); }
    let bytes = b64url().decode(data).map_err(|_| LegacyError::CorruptLink)?;
    let raw = if kind == "z" {
        use std::io::Read;
        let mut out = Vec::new();
        let mut dec = flate2::read::DeflateDecoder::new(&bytes[..]).take(MAX_UNPACKED as u64 + 1);
        dec.read_to_end(&mut out).map_err(|_| LegacyError::CorruptLink)?;
        if out.len() > MAX_UNPACKED { return Err(LegacyError::TooLarge); }
        out
    } else { bytes };
    if !json_token_budget_ok(&raw) { return Err(LegacyError::TooLarge); }
    let v: Value = serde_json::from_slice(&raw).map_err(|_| LegacyError::CorruptLink)?;
    import_value_with(&v, hook)
}
/// recognises JSON text or a link and reads both
pub fn import_bytes(bytes: &[u8], hook: &dyn SampleHook) -> Result<(Scene, ImportReport), LegacyError> {
    if bytes.len() > MAX_IMPORT { return Err(LegacyError::TooLarge); }
    let text = std::str::from_utf8(bytes).map_err(|_| LegacyError::NotAScene)?;
    let t = text.trim_start_matches('\u{feff}').trim();
    if t.starts_with('{') { import_str_with(t, hook) } else { import_link(t, hook) }
}
/// read the file of an HTML scene (.json); the file name (without extension) becomes the table name
pub fn import_file(path: &std::path::Path, hook: &dyn SampleHook) -> Result<(Scene, ImportReport), LegacyError> {
    let meta = std::fs::metadata(path).map_err(|e| LegacyError::Json(e.to_string()))?;
    if meta.len() as usize > MAX_IMPORT { return Err(LegacyError::TooLarge); }
    let bytes = std::fs::read(path).map_err(|e| LegacyError::Json(e.to_string()))?;
    let (mut s, r) = import_bytes(&bytes, hook)?;
    if let Some(stem) = path.file_stem().and_then(|x| x.to_str()) { if !stem.is_empty() { s.name = stem.chars().take(80).collect(); } }
    Ok((s, r))
}

// ------------------------------------------------------------------------------------------------ puck
enum Made { Ok(PuckId), Skip }

/// returns the sample reference and, if the data of a custom sample is missing, its name (for choosing a replacement file)
fn sanitize_sample(v: Option<&Value>, ty: &str, embedded: &BTreeSet<String>, failed: &BTreeMap<String, String>, rep: &mut ImportReport) -> (String, Option<String>) {
    let default = catalog::default_sample(ty).unwrap_or("builtin:clap").to_string();
    let Some(r) = v.and_then(|v| v.as_object()) else { return (default, None) };
    let kind = r.get("kind").and_then(|k| k.as_str());
    let id = r.get("id").and_then(|k| k.as_str());
    match (kind, id) {
        (Some("builtin"), Some(id)) if catalog::BUILTIN_SAMPLES.contains(&id) => (format!("builtin:{id}"), None),
        (Some("user"), Some(id)) if valid_sample_id(id) => {
            if embedded.contains(id) { (id.to_string(), None) } else {
                let name = r.get("name").and_then(|n| n.as_str()).map(|n| n.chars().take(40).collect::<String>())
                    .or_else(|| failed.get(id).cloned()).unwrap_or_else(|| "Eigenes Sample".into());
                if !rep.missing_samples.contains(&name) { rep.missing_samples.push(name.clone()); }
                ("builtin:clap".to_string(), Some(name))
            }
        }
        _ => ("builtin:clap".to_string(), None),
    }
}
fn valid_sample_id(id: &str) -> bool { (6..=32).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit()) }

/// create a puck from scene data (`makeFromData` + `fillData`)
fn make_from_data(s: &mut Scene, q: &Value, version: u32, rep: &mut ImportReport, embedded: &BTreeSet<String>, failed: &BTreeMap<String, String>) -> Made {
    let Some(qo) = q.as_object() else { return Made::Skip };
    let Some(ty) = qo.get("type").and_then(|t| t.as_str()) else { return Made::Skip };
    if ty == "sampler" { rep.dropped_samplers += 1; return Made::Skip; }
    let Some(info) = catalog::info(ty) else { if !rep.unknown_types.iter().any(|t| t == ty) { rep.unknown_types.push(ty.to_string()); } return Made::Skip };
    if info.kind == "master" { return Made::Skip; }
    // third control: older scenes did not know it yet → default value
    let legacy_c = info.fresh.is_some_and(|f| f > 0) && !(version >= info.fresh.unwrap_or(0));
    let mut qc = if legacy_c { None } else { num01(qo.get("c")) };
    if ty == "dist" && !(version >= 4) { if let Some(c) = qc { qc = Some(((((c * 3.0).floor()).min(2.0)) + 0.5) / 4.0); } }
    // sound variants (sources A): perc now has 9 instead of 5 instruments, for noise c was the length and is now the variant
    let mut noise_len: Option<f32> = None;
    if ty == "perc" { if let Some(c) = qc { qc = Some(perc_c(c)); } }
    if ty == "noise" { if let Some(c) = qc { noise_len = Some(c); qc = Some(NOISE_VARIANT_C); } }
    // effects: the filter type has new zones (6 instead of 3 zones)
    if ty == "filter" { if let Some(c) = qc { qc = Some(filter_c(c)); } }
    let comp_old = ty == "comp";
    // sources B: waveform for bass/arp, material for modal now have more variants
    if let (Some(c), Some(t)) = (qc, OLD_C_TABLES.iter().find(|t| t.0 == ty)) { qc = Some(old_c(c, t.1)); }
    let x = num_opt(qo.get("x")).unwrap_or(0.0).clamp(-100000.0, 100000.0) as f32;
    let y = num_opt(qo.get("y")).unwrap_or(0.0).clamp(-100000.0, 100000.0) as f32;
    let level = num_opt(qo.get("level")).map_or(0.8, |l| l.clamp(0.0, 1.2)) as f32;
    // Slave key
    let mut slot = None;
    if ty == "bus" {
        let want = qo.get("slot").and_then(js_int).and_then(|v| u8::try_from(v).ok());
        slot = match want { Some(k) if slot_free(s, k) => Some(k), _ => free_slot(s) };
        if slot.is_none() { rep.skipped_slaves += 1; return Made::Skip; }
    }
    let id = s.add_puck(ty, x, y);
    let p = s.puck_mut(id).unwrap();
    if let Some(a) = num01(qo.get("a")) { p.a = a; }
    if let Some(b) = num01(qo.get("b")) { p.b = b; }
    if let Some(c) = qc { p.c = c; }
    p.level = level;
    p.slot = slot;
    // fillData
    p.mute = truthy(qo.get("mute"));
    if info.kind == "fx" {
        if qo.get("bypass").is_none() { p.bypass = p.mute; p.mute = false; } else { p.bypass = truthy(qo.get("bypass")); }
    }
    let mut sample_ref = None;
    if catalog::uses_sample(ty) {
        sample_ref = Some(qo.get("sample"));
    }
    if ty == "granular" {
        if let Some(g) = qo.get("gr").and_then(|g| g.as_array()) {
            let pitch = g.first().and_then(js_num).map(|v| v as f32).unwrap_or(f32::NAN);
            let spread = g.get(1).and_then(js_num).map(|v| v as f32).unwrap_or(f32::NAN);
            let mut tmp = Puck::new(0, "granular", 0.0, 0.0);
            tmp.gr = Some((pitch, spread));
            p.gr = Some(catalog::gran_of(&tmp));
        }
    }
    let has_pat = catalog::has_pattern(ty);
    if has_pat {
        if let Some(l) = num_opt(qo.get("len")) { if (2.0..=64.0).contains(&l) && l != 16.0 { p.len = jround(l) as u8; } }
    }
    let plen = catalog::pat_len(p);
    if has_pat {
        if let Some(st) = qo.get("steps").and_then(|v| v.as_str()) {
            if st.chars().count() == plen && st.chars().all(|c| c == '0' || c == '1') { p.steps = Some(bits(st)); }
        }
    }
    if let Some(nc) = catalog::note_cfg(ty) {
        if let Some(a) = qo.get("notes").and_then(|v| v.as_array()) {
            if a.len() == plen {
                p.notes = Some(a.iter().map(|n| if n.is_null() { None } else { js_num(n).map(|f| (jround(f).clamp(nc.min as i64, nc.max as i64)) as i32) }).collect());
            }
        }
    }
    if catalog::follows_prog(ty) { p.noprog = qo.get("noprog") == Some(&Value::Bool(true)); }
    if let Some(ex) = qo.get("ex").and_then(|e| e.as_object()) {
        let m: BTreeMap<String, Value> = ex.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        p.ex = catalog::clean_ex(&m);
    }
    if has_pat { if let Some(sw) = num_opt(qo.get("swing")) { p.swing = Some(sw.clamp(0.0, 1.0) as f32); } }
    let fx = catalog::step_fx(ty);
    if let Some(f) = fx {
        if f.hold {
            if let Some(a) = qo.get("hold").and_then(|v| v.as_array()) {
                if a.len() == plen {
                    let h: Vec<u8> = a.iter().map(|x| js_num(x).map_or(1, |f| jround(f).clamp(1, catalog::HOLD_MAX as i64) as u8)).collect();
                    p.hold = if h.iter().all(|&x| x == 1) { None } else { Some(h) };
                }
            }
        }
        for (key, ok) in [("slide", f.slide), ("acc", f.acc)] {
            if !ok { continue; }
            if let Some(st) = qo.get(key).and_then(|v| v.as_str()) {
                if st.chars().count() == plen && st.chars().all(|c| c == '0' || c == '1') && st.contains('1') {
                    if key == "slide" { p.slide = Some(bits(st)); } else { p.acc = Some(bits(st)); }
                }
            }
        }
    }
    if has_pat {
        if let Some(a) = qo.get("prob").and_then(|v| v.as_array()) {
            if a.len() == plen {
                let pr: Vec<u8> = a.iter().map(|x| js_num(x).map_or(100, |f| jround(f).clamp(0, 100) as u8)).collect();
                if pr.iter().any(|&x| x < 100) { p.prob = Some(pr); }
            }
        }
        if let Some(st) = qo.get("rat").and_then(|v| v.as_str()) {
            if st.chars().count() == plen && st.chars().all(|c| ('1'..='4').contains(&c)) && st.chars().any(|c| ('2'..='9').contains(&c)) {
                p.rat = Some(st.chars().map(|c| c.to_digit(10).unwrap() as u8).collect());
            }
        }
        if let Some(a) = qo.get("shf").and_then(|v| v.as_array()) {
            if a.len() == plen {
                let sh: Vec<i8> = a.iter().map(|x| js_num(x).map_or(0, |f| jround(f).clamp(-(catalog::SHIFT_MAX as i64), catalog::SHIFT_MAX as i64) as i8)).collect();
                if sh.iter().any(|&x| x != 0) { p.shf = Some(sh); }
            }
        }
    }
    if catalog::env_has(ty) {
        if let Some(a) = qo.get("env").and_then(|v| v.as_array()) {
            if a.len() == 4 && a.iter().all(|x| js_num(x).is_some()) {
                let v: Vec<f32> = a.iter().map(|x| js_num(x).unwrap().clamp(0.0, 1.0) as f32).collect();
                p.env = Some(Env { a: v[0], d: v[1], s: v[2], r: v[3] });
            }
        }
    }
    // compressor: the HTML version had no auto make-up (make-up = c · 12 dB): ex.auto = 0 keeps the sound the same
    if comp_old && !p.ex.contains_key("auto") { p.ex.insert("auto".into(), Value::Bool(false)); }
    if let Some(l) = noise_len {
        // set the length only if the file has no `ex.len` of its own
        if !p.ex.contains_key("len") { p.ex.insert("len".into(), serde_json::json!(r(l, 4))); }
    }
    let sample = sample_ref.map(|r| (r, p.ty.clone()));
    // sample reference only after borrowing p
    if let Some((r, ty)) = sample {
        let (v, missing) = sanitize_sample(r, &ty, embedded, failed, rep);
        let q = s.puck_mut(id).unwrap();
        q.sample = Some(v);
        q.missing = missing;
    }
    Made::Ok(id)
}

/// old choice through c (bands of equal width) → centre of the target variant in the new sound model (see STATUS.md, "Sources B").
/// bass: saw, square, triangle, sine · arp: square, saw, triangle, sine · modal: marimba, bell, glass, tube
const OLD_C_TABLES: [(&str, [f32; 4]); 3] = [
    ("bass", [0.1875, 0.3125, 0.1875, 0.0625]),
    ("arp", [0.1875, 0.3125, 0.6875, 0.8125]),
    ("modal", [0.0625, 0.3125, 0.4375, 0.5625]),
];
fn old_c(c: f32, table: [f32; 4]) -> f32 { table[((c as f64 * 4.0).floor().max(0.0) as usize).min(3)] }
/// reverse direction for the export: new variant (of 8) → old entry (0–3)
fn old_index(ty: &str, variant: usize) -> usize {
    match ty {
        "bass" => match variant { 0 => 3, 2 => 1, _ => 0 },
        "arp" => match variant { 2 | 3 => 1, 4 | 5 => 2, 6 => 3, _ => 0 },
        _ => match variant { 2 | 5 | 6 => 1, 3 => 2, 4 => 3, _ => 0 },
    }
}
/// filter: old type control (low · high · band, a third each) → new zones (boundaries 0.18/0.34/0.50/0.67/0.84):
/// low-pass stays (at most 0.17), high-pass → 0.25 (SVF high), band-pass → 0.42 (SVF band)
fn filter_c(c: f32) -> f32 { match ((c as f64 * 3.0).floor().max(0.0) as usize).min(2) { 0 => c.min(0.17), 1 => 0.25, _ => 0.42 } }
/// the other way round for the export: new zone (0–5) → old type (low, high, band, each the centre of the third)
fn filter_c_back(c: f32) -> f32 {
    let zone = [0.18f32, 0.34, 0.50, 0.67, 0.84].iter().filter(|&&b| c >= b).count();
    match zone % 3 { 0 => 0.17, 1 => 0.5, _ => 0.83 }
}
/// noise: default variant (band-pass hit, as in the HTML version) – the band at the centre of variant 1 of 9
const NOISE_VARIANT_C: f32 = 0.2;
/// perc: old control c (5 instruments) → centre of the band of the same instrument with 9 instruments
fn perc_c(c: f32) -> f32 { (((c as f64 * 5.0).floor().max(0.0)).min(4.0) as f32 + 0.5) / 9.0 }
/// the other way round for the export: perc instrument (0–4 stay, higher → clave) → centre of the old band
fn perc_c_back(c: f32) -> f32 { ((c as f64 * 9.0).floor().max(0.0).min(4.0) as f32 + 0.5) / 5.0 }

fn slot_free(s: &Scene, k: u8) -> bool { catalog::BUS_KEYS.contains(&k) && !s.pucks.iter().any(|p| p.ty == "bus" && p.slot == Some(k)) }
fn free_slot(s: &Scene) -> Option<u8> { catalog::BUS_KEYS.iter().copied().find(|&k| slot_free(s, k)) }

/// set own cables (`wireCables`): targets are positions in `datas` ('m' = master, 'n' = none)
fn wire_cables(s: &mut Scene, datas: &[Value], created: &[Option<PuckId>]) {
    for (qi, id) in created.iter().enumerate() {
        let Some(id) = *id else { continue };
        let d = &datas[qi];
        let to = d.get("to");
        let at = |v: &Value| -> Option<PuckId> { js_int(v).and_then(|i| usize::try_from(i).ok()).and_then(|i| created.get(i).copied().flatten()).filter(|&t| t != id) };
        // redirect references in ex (sc, dk) to the new pucks; without an entry in exr they are dropped
        let exr = d.get("exr").and_then(|e| e.as_object());
        let mut ex_fix: Option<BTreeMap<String, Value>> = None;
        if let Some(p) = s.puck(id) {
            if catalog::EX_REFS.iter().any(|k| p.ex.contains_key(*k)) {
                let mut ex = p.ex.clone();
                for k in catalog::EX_REFS {
                    if !ex.contains_key(k) { continue; }
                    match exr.and_then(|e| e.get(k)).and_then(&at) { Some(t) => { ex.insert(k.to_string(), json!(t)); } None => { ex.remove(k); } }
                }
                ex_fix = Some(catalog::clean_ex(&ex));
            }
        }
        let p = s.puck_mut(id).unwrap();
        if let Some(e) = ex_fix { p.ex = e; }
        match to {
            Some(Value::String(t)) if t == "m" => p.to = Target::Master,
            Some(Value::String(t)) if t == "n" => p.to = Target::None,
            Some(v) => { if let Some(t) = at(v) { p.to = Target::Puck(t); } }
            None => {}
        }
        if let Some(also) = d.get("also").and_then(|a| a.as_array()) {
            let mut list: Vec<Target> = Vec::new();
            for t in also.iter().take(catalog::MAX_EXTRA_CABLES) {
                let tg = match t { Value::String(m) if m == "m" => Some(Target::Master), v => at(v).map(Target::Puck) };
                if let Some(tg) = tg { if tg != p.to && !list.contains(&tg) { list.push(tg); } }
            }
            p.also = list;
        }
    }
}

// ------------------------------------------------------------------------------------------------ Eingebettete Samples
struct Embedded { ok: BTreeMap<String, SampleData>, failed: BTreeMap<String, String> }

fn decode_embedded(v: Option<&Value>, hook: &dyn SampleHook, rep: &mut ImportReport) -> Embedded {
    let mut out = Embedded { ok: BTreeMap::new(), failed: BTreeMap::new() };
    let Some(m) = v.and_then(|v| v.as_object()) else { return out };
    let mut total = 0usize;
    for (id, e) in m.iter().take(MAX_EMBEDDED_SAMPLES) {
        let name: String = e.get("n").and_then(|n| n.as_str()).unwrap_or("Sample").chars().take(40).collect();
        if !valid_sample_id(id) { continue; }
        let Some(b) = e.get("b").and_then(|b| b.as_str()) else { continue };
        if b.len() as f64 > FILE_BYTES as f64 * 1.4 { rep.warnings.push(format!("Sample „{name}“ ist zu groß")); out.failed.insert(id.clone(), name); continue; }
        let Ok(bytes) = b64std().decode(b) else { out.failed.insert(id.clone(), name); continue };
        total += bytes.len();
        if total > FILE_BYTES { rep.warnings.push("Eingebettete Samples überschreiten die Höchstgröße".into()); out.failed.insert(id.clone(), name); continue; }
        let sr_field = e.get("sr").and_then(js_num);
        let dec: Option<SampleData> = match e.get("m").and_then(|m| m.as_str()) {
            Some("u") => {
                let sr = (sr_field.map(|v| v as i64).filter(|&v| v != 0).unwrap_or(16000)).clamp(8000, 48000) as u32;
                let mut d = samplefmt::mulaw_decode(&bytes);
                d.truncate(samplefmt::MAX_SECONDS * sr as usize);
                Some(SampleData { name: name.clone(), sample_rate: sr, channels: 1, data: d })
            }
            Some("o") => {
                let len = e.get("len").and_then(js_num).map_or(0, |v| v.max(0.0) as usize).min(samplefmt::MAX_SECONDS * 24000);
                let skip = e.get("sk").and_then(js_num).map_or(0, |v| v.clamp(0.0, 4800.0) as usize);
                hook.decode_opus(&name, &bytes, 24000, len, skip)
            }
            _ => hook.decode_file(&name, &bytes),
        };
        match dec {
            Some(mut d) if !d.data.is_empty() && d.channels >= 1 => {
                d.name = name;
                d.data.truncate(samplefmt::MAX_SECONDS * d.sample_rate as usize * d.channels as usize);
                out.ok.insert(id.clone(), d);
            }
            _ => { out.failed.insert(id.clone(), name); }
        }
    }
    out
}

// ------------------------------------------------------------------------------------------------ Szenen, Bewegungen, MIDI
fn id_at(created: &[Option<PuckId>], v: &Value) -> Option<PuckId> {
    js_int(v).and_then(|i| usize::try_from(i).ok()).and_then(|i| created.get(i).copied().flatten())
}
fn num_range(v: Option<&Value>, lo: f64, hi: f64, d: f64) -> f32 { num_opt(v).map_or(d, |x| x.clamp(lo, hi)) as f32 }

/// control c of a scene row: for the drum sources the meaning has changed (see `make_from_data`)
fn row_c(ty: &str, c: f32) -> f32 {
    match ty {
        "kick" | "snare" | "hat" => catalog::info(ty).and_then(|i| i.def_c).unwrap_or(0.0),
        "perc" => perc_c(c),
        "noise" => NOISE_VARIANT_C,
        "filter" => filter_c(c),
        "bass" | "arp" | "modal" => old_c(c, OLD_C_TABLES.iter().find(|t| t.0 == ty).unwrap().1),
        _ => c,
    }
}

fn unpack_scenes(d: Option<&Value>, s: &Scene, created: &[Option<PuckId>]) -> SceneBank {
    let mut bank = SceneBank::default();
    let Some(arr) = d.and_then(|d| d.as_array()) else { return bank };
    for (i, sl) in arr.iter().take(scenes::SLOTS).enumerate() {
        let Some(o) = sl.as_object() else { continue };
        let name: String = o.get("n").and_then(|n| n.as_str()).unwrap_or("").chars().take(scenes::NAME_MAX).collect();
        let mut master = [0.4f32, 0.8, 0.0];
        if let Some(m) = o.get("m").and_then(|m| m.as_array()) {
            master = [num_range(m.first(), 0.0, 1.0, 0.4), num_range(m.get(1), 0.0, 1.0, 0.8), num_range(m.get(2), 0.0, 1.0, 0.0)];
        }
        let mut rows = Vec::new();
        if let Some(p) = o.get("p").and_then(|p| p.as_array()) {
            for e in p.iter().take(scenes::MAX_ROWS) {
                let Some(e) = e.as_array() else { continue };
                let Some(id) = e.first().and_then(|v| id_at(created, v)) else { continue };
                let Some(pk) = s.puck(id) else { continue };
                let steps = e.get(6).and_then(|v| v.as_str()).filter(|st| (2..=64).contains(&st.len()) && st.bytes().all(|b| b == b'0' || b == b'1')).map(bits);
                let mut mute = truthy(e.get(5));
                let mut bypass = None;
                if catalog::kind(&pk.ty) == Some(Kind::Fx) {
                    // scenes without a bypass field (e[7]) are older: there "mute" was the bypass for effects
                    if e.len() < 8 { bypass = Some(mute); mute = false; } else { bypass = Some(truthy(e.get(7))); }
                }
                rows.push(SceneRow {
                    puck: id, a: num_range(e.get(1), 0.0, 1.0, 0.5), b: num_range(e.get(2), 0.0, 1.0, 0.5), c: row_c(&pk.ty, num_range(e.get(3), 0.0, 1.0, 0.5)),
                    level: num_range(e.get(4), 0.0, 1.2, 0.8), mute, steps, bypass,
                });
            }
        }
        bank.slots[i] = Some(SceneSlot { name, master, rows });
    }
    // ninth entry: the song
    if let Some(Value::Object(o)) = arr.get(scenes::SLOTS) {
        if let Some(song) = o.get("song").and_then(|s| s.as_array()) {
            let steps: Vec<(i64, i64)> = song.iter().filter_map(|e| { let e = e.as_array()?; Some((js_int(e.first()?)?, num_opt(e.get(1)).map_or(4, |b| b as i64))) }).collect();
            let looped = !matches!(o.get("loop"), Some(Value::Number(n)) if n.as_f64() == Some(0.0)) && o.get("loop") != Some(&Value::Bool(false));
            bank.song = Song::clean(&steps, looped);
        }
    }
    bank
}

fn unpack_auto(d: Option<&Value>, s: &Scene, created: &[Option<PuckId>]) -> automation::AutoLanes {
    let mut lanes = automation::AutoLanes::default();
    let Some(arr) = d.and_then(|d| d.as_array()) else { return lanes };
    for e in arr.iter().take(automation::MAX_LANES) {
        let Some(o) = e.as_object() else { continue };
        let Some(k) = o.get("k").and_then(|k| k.as_str()).and_then(Param::from_key) else { continue };
        let Some(bars) = o.get("b").and_then(js_int).and_then(|b| u8::try_from(b).ok()).filter(|b| automation::BARS.contains(b)) else { continue };
        let Some(pts) = o.get("d").and_then(|d| d.as_array()) else { continue };
        let pid = match o.get("p") { Some(Value::String(m)) if m == "m" => s.master_id(), Some(v) => id_at(created, v), None => None };
        let Some(pid) = pid else { continue };
        let Some(pk) = s.puck(pid) else { continue };
        if !automation::keys_of(&pk.ty).contains(&k) { continue; }
        let dim = if k == Param::Xy { 2 } else { 1 };
        let raw: Vec<(f32, f32, Option<f32>)> = pts.iter().take(automation::MAX_PTS).filter_map(|q| {
            let q = q.as_array()?;
            if q.len() < 1 + dim { return None; }
            let t = js_num(&q[0]);
            let v = js_num(&q[1]);
            let y = if dim == 2 { js_num(&q[2]) } else { None };
            // points with unusable values are dropped (time outside is checked in `clean`)
            Some((t.map_or(f32::NAN, |t| t as f32), v.map_or(f32::NAN, |v| v as f32), y.map(|y| y as f32)))
        }).collect();
        let on = o.get("on").and_then(js_num) != Some(0.0);
        let mut raw = raw;
        if k == Param::C {
            match pk.ty.as_str() {
                // formerly length, now sound variant: the motion no longer makes sense
                "noise" | "kick" | "snare" | "hat" => continue,
                "perc" => for q in raw.iter_mut() { if q.1.is_finite() { q.1 = perc_c(q.1.clamp(0.0, 1.0)); } },
                "filter" | "bass" | "arp" | "modal" => for q in raw.iter_mut() { if q.1.is_finite() { q.1 = row_c(&pk.ty, q.1.clamp(0.0, 1.0)); } },
                _ => {}
            }
        }
        if let Some(l) = AutoLane::clean(pid, k, bars, on, &raw) { lanes.0.push(l); }
    }
    lanes
}

fn parse_action(name: &str) -> Option<MidiAction> {
    Some(match name { "mute" => MidiAction::Mute, "solo" => MidiAction::Solo, _ => return None })
}
fn unpack_midi(d: Option<&Value>, s: &Scene, created: &[Option<PuckId>]) -> crate::midimap::MidiMap {
    let mut m = crate::midimap::MidiMap::default();
    let Some(arr) = d.and_then(|d| d.as_array()) else { return m };
    for e in arr.iter().take(MAX_MAPS + MAX_ACTS) {
        let Some(o) = e.as_object() else { continue };
        let pid = match o.get("p") { Some(Value::String(x)) if x == "m" => s.master_id(), Some(v) => id_at(created, v), None => None };
        if let Some(act) = o.get("act").and_then(|a| a.as_str()) {
            // key actions with a fixed puck (older versions skip these entries)
            let (Some(pid), Some(action)) = (pid, parse_action(act)) else { continue };
            let kind = match o.get("t").and_then(|t| t.as_str()) { Some("n") => MsgKind::Note, Some("c") => MsgKind::Cc, _ => continue };
            let (Some(ch), Some(key)) = (o.get("ch").and_then(js_int), o.get("key").and_then(js_int)) else { continue };
            let (Ok(ch), Ok(key)) = (u8::try_from(ch), u8::try_from(key)) else { continue };
            let b = MidiActBinding { kind, ch, key, action, puck: Some(pid) };
            if b.valid() && m.acts.len() < MAX_ACTS { m.acts.push(b); }
            continue;
        }
        if m.knobs.len() >= MAX_MAPS { continue; }
        let Some(k) = o.get("k").and_then(|k| k.as_str()).and_then(Param::from_key).filter(|k| *k != Param::Xy) else { continue };
        let (Some(cc), Some(ch)) = (o.get("cc").and_then(js_int), o.get("ch").and_then(js_int)) else { continue };
        if !(0..=119).contains(&cc) || !(0..=15).contains(&ch) { continue; }
        let Some(pid) = pid else { continue };
        let Some(pk) = s.puck(pid) else { continue };
        if !automation::keys_of(&pk.ty).contains(&k) { continue; }
        if k == Param::C && matches!(pk.ty.as_str(), "noise" | "kick" | "snare" | "hat") { continue; }
        m.knobs.push(MidiKnob { ch: ch as u8, cc: cc as u8, puck: pid, k });
    }
    m
}

fn clean_credit(v: Option<&Value>) -> Option<Value> {
    let o = v?.as_object()?;
    let mut out = Map::new();
    for k in ["title", "by", "pid", "handle", "lic", "from"] {
        if let Some(Value::String(s)) = o.get(k) {
            let s: String = s.chars().filter(|c| !c.is_control()).take(120).collect();
            if !s.is_empty() { out.insert(k.into(), Value::String(s)); }
        }
    }
    if out.is_empty() { None } else { Some(Value::Object(out)) }
}

// ================================================================================================ Export (JSON v4)
fn r(v: f32, digits: i32) -> f64 { let m = 10f64.powi(digits); ((v as f64) * m).round() / m }
fn bitstr(v: &[bool]) -> String { v.iter().map(|b| if *b { '1' } else { '0' }).collect() }

/// scene in JSON format v4 of the HTML version (so that the website can keep reading old previews).
/// tables with sample/VST pucks or custom samples cannot be shared: `Err(NotShareable)` (see [`Scene::shareable`]).
/// pucks are a list without the master; cable targets, scenes, motions and MIDI name positions in this list.
pub fn export_v4(scene: &Scene) -> Result<Value, LegacyError> {
    if let Err(b) = scene.shareable() {
        return Err(LegacyError::NotShareable(b.iter().map(|x| x.to_string()).collect::<Vec<_>>().join("; ")));
    }
    Ok(export_v4_unchecked(scene))
}
/// like [`export_v4`], but sample/VST pucks are removed beforehand ([`Scene::strip_unshareable`]); returns: value and number of removed pucks
pub fn export_v4_stripped(scene: &Scene) -> (Value, usize) {
    let (s, n) = scene.strip_unshareable();
    (export_v4_unchecked(&s), n)
}
fn export_v4_unchecked(scene: &Scene) -> Value {
    let list: Vec<&Puck> = scene.pucks.iter().filter(|p| p.ty != "master" && catalog::is_known(&p.ty)).collect();
    let index: BTreeMap<PuckId, usize> = list.iter().enumerate().map(|(i, p)| (p.id, i)).collect();
    let mut d = Map::new();
    d.insert("v".into(), json!(4));
    if scene.manual_cables { d.insert("cables".into(), json!("manual")); }
    d.insert("key".into(), json!(scene.key));
    d.insert("scale".into(), json!(scene.scale));
    d.insert("prog".into(), json!(scene.prog));
    if let Some((id, amt)) = &scene.groove { d.insert("groove".into(), json!({"id": id, "amt": r(*amt, 3)})); }
    if let Some(deg) = &scene.prog_deg { d.insert("progDeg".into(), json!(deg)); }
    d.insert("master".into(), json!({"a": scene.master.a, "b": scene.master.b, "c": r(scene.master.c, 4)}));
    d.insert("cam".into(), json!({"x": scene.cam.x, "y": scene.cam.y, "z": scene.cam.z}));
    if let Some(n) = scene.notes.as_ref().filter(|n| !n.is_empty()) { d.insert("notes".into(), json!(n)); }
    d.insert("pucks".into(), Value::Array(list.iter().map(|p| pack_one(p, &index)).collect()));
    // Szenen
    if !scene.scenes.is_empty() {
        let mut out: Vec<Value> = scene.scenes.slots.iter().map(|sl| match sl {
            None => Value::Null,
            Some(sl) => {
                let rows: Vec<Value> = sl.rows.iter().filter_map(|r_| {
                    let i = *index.get(&r_.puck)?;
                    let c = scene.puck(r_.puck).map_or(r_.c, |q| export_c(q, r_.c));
                    let mut row = vec![json!(i), json!(r_.a), json!(r_.b), json!(c), json!(r_.level), json!(r_.mute as u8),
                        r_.steps.as_ref().map_or(Value::Null, |s| json!(bitstr(s)))];
                    if let Some(b) = r_.bypass { row.push(json!(b as u8)); }
                    Some(Value::Array(row))
                }).collect();
                json!({"n": sl.name, "m": sl.master, "p": rows})
            }
        }).collect();
        if !scene.scenes.song.steps.is_empty() {
            out.push(json!({"song": scene.scenes.song.steps.iter().map(|s| json!([s.slot, s.bars])).collect::<Vec<_>>(), "loop": scene.scenes.song.looped as u8}));
        }
        d.insert("scenes".into(), Value::Array(out));
    }
    // Bewegungen
    let master_id = scene.master_id();
    let lanes: Vec<Value> = scene.auto.iter().filter_map(|l| {
        if l.k == Param::C && scene.puck(l.puck).is_some_and(|q| matches!(q.ty.as_str(), "noise" | "kick" | "snare" | "hat")) { return None; }
        let p = if Some(l.puck) == master_id { json!("m") } else { json!(*index.get(&l.puck)?) };
        let pts: Vec<Value> = l.pts.iter().map(|q| if l.k == Param::Xy { json!([q.t, q.v, q.y.unwrap_or(0.0)]) } else { json!([q.t, q.v]) }).collect();
        let mut e = Map::new();
        e.insert("p".into(), p); e.insert("k".into(), json!(l.k.key())); e.insert("b".into(), json!(l.bars));
        if !l.on { e.insert("on".into(), json!(0)); }
        e.insert("d".into(), Value::Array(pts));
        Some(Value::Object(e))
    }).collect();
    if !lanes.is_empty() { d.insert("auto".into(), Value::Array(lanes)); }
    // MIDI
    let mut mid: Vec<Value> = Vec::new();
    for m in &scene.midi.knobs {
        let p = if Some(m.puck) == master_id { json!("m") } else { match index.get(&m.puck) { Some(i) => json!(i), None => continue } };
        if m.k == Param::C && scene.puck(m.puck).is_some_and(|q| matches!(q.ty.as_str(), "noise" | "kick" | "snare" | "hat")) { continue; }
        mid.push(json!({"p": p, "k": m.k.key(), "cc": m.cc, "ch": m.ch}));
    }
    for a in &scene.midi.acts {
        let name = match a.action { MidiAction::Mute => "mute", MidiAction::Solo => "solo", _ => continue };
        let Some(pid) = a.puck else { continue };
        let p = if Some(pid) == master_id { json!("m") } else { match index.get(&pid) { Some(i) => json!(i), None => continue } };
        mid.push(json!({"act": name, "p": p, "t": if a.kind == MsgKind::Note { "n" } else { "c" }, "key": a.key, "ch": a.ch}));
    }
    if !mid.is_empty() { d.insert("midi".into(), Value::Array(mid)); }
    if let Some(c) = &scene.credit { d.insert("credit".into(), c.clone()); }
    Value::Object(d)
}

/// control c for the HTML version: perc knows only five instruments there, for noise c is the length (`ex.len`); the new
/// sound variants of kick, snare and hat do not exist there (the value is ignored on reading anyway)
fn export_c(p: &Puck, c: f32) -> f32 {
    match p.ty.as_str() {
        "perc" => { let mut q = p.clone(); q.c = c; perc_c_back((catalog::variant_of(&q, 9) as f32 + 0.5) / 9.0) }
        "filter" => filter_c_back(c),
        "noise" => p.ex.get("len").and_then(|v| v.as_f64()).map_or(NOISE_VARIANT_C, |v| v as f32),
        "bass" | "arp" | "modal" => { let mut q = p.clone(); q.c = c; (old_index(&p.ty, catalog::variant_of(&q, 8)) as f32 + 0.5) / 4.0 }
        _ => c,
    }
}
fn pack_target(t: &Target, index: &BTreeMap<PuckId, usize>) -> Option<Value> {
    match t { Target::Master => Some(json!("m")), Target::None => Some(json!("n")), Target::Puck(id) => index.get(id).map(|i| json!(i)), Target::Auto => None }
}
fn pack_one(p: &Puck, index: &BTreeMap<PuckId, usize>) -> Value {
    let mut o = Map::new();
    if let Some(t) = pack_target(&p.to, index) { o.insert("to".into(), t); }
    let also: Vec<Value> = p.also.iter().filter_map(|t| if matches!(t, Target::Master | Target::Puck(_)) { pack_target(t, index) } else { None }).collect();
    if !also.is_empty() { o.insert("also".into(), Value::Array(also)); }
    o.insert("type".into(), json!(p.ty));
    o.insert("x".into(), json!(p.x.round())); o.insert("y".into(), json!(p.y.round()));
    o.insert("a".into(), json!(r(p.a, 4))); o.insert("b".into(), json!(r(p.b, 4))); o.insert("c".into(), json!(r(export_c(p, p.c), 4)));
    o.insert("level".into(), json!(r(p.level, 3))); o.insert("mute".into(), json!(p.mute));
    if catalog::is_fx(&p.ty) { o.insert("bypass".into(), json!(p.bypass)); }
    if p.ty == "bus" { if let Some(s) = p.slot { o.insert("slot".into(), json!(s)); } }
    if p.len != 16 { o.insert("len".into(), json!(p.len)); }
    o.insert("steps".into(), p.steps.as_ref().map_or(Value::Null, |s| json!(bitstr(s))));
    if let Some(n) = &p.notes { o.insert("notes".into(), json!(n)); }
    if let Some(s) = p.swing { o.insert("swing".into(), json!(r(s, 3))); }
    if p.noprog { o.insert("noprog".into(), json!(true)); }
    if !p.ex.is_empty() {
        o.insert("ex".into(), json!(p.ex));
        let mut exr = Map::new();
        for k in catalog::EX_REFS { if let Some(t) = catalog::ex_ref(p, k) { exr.insert(k.into(), json!(index.get(&t).map_or(-1, |i| *i as i64))); } }
        if !exr.is_empty() { o.insert("exr".into(), Value::Object(exr)); }
    }
    if let Some(h) = &p.hold { o.insert("hold".into(), json!(h)); }
    if let Some(s) = &p.slide { o.insert("slide".into(), json!(bitstr(s))); }
    if let Some(s) = &p.acc { o.insert("acc".into(), json!(bitstr(s))); }
    if let Some(s) = &p.prob { o.insert("prob".into(), json!(s)); }
    if let Some(s) = &p.rat { o.insert("rat".into(), json!(s.iter().map(|x| x.to_string()).collect::<String>())); }
    if let Some(s) = &p.shf { o.insert("shf".into(), json!(s)); }
    if let Some(e) = &p.env { o.insert("env".into(), json!([r(e.a, 4), r(e.d, 4), r(e.s, 4), r(e.r, 4)])); }
    if let Some(sr) = &p.sample {
        match sr.strip_prefix("builtin:") {
            Some(id) => { o.insert("sample".into(), json!({"kind": "builtin", "id": id})); }
            None => { o.insert("sample".into(), json!({"kind": "user", "id": sr})); }
        }
    }
    if let Some((pitch, spread)) = p.gr { o.insert("gr".into(), json!([pitch, r(spread, 3)])); }
    Value::Object(o)
}

#[cfg(test)]
mod tests;
