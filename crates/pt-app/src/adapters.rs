//! Thin adapters to the crates built in parallel (pt-audio engine, pt-core file/import logic, pt-net).
//! Everything that depends on `pt_core::format`, `pt_core::legacy`, `pt_core::templates`, `pt_audio::export` and `pt-net` is here –
//! the UI calls only these functions.
use pt_audio::device::{AudioDevice, AudioSettings, EngineHandle, Meters, Position};
use pt_core::{PuckId, Scene};
use std::path::Path;

// ------------------------------------------------------------------ Engine
/// owns device and handle; all calls are without effect as long as no sound is running (no device, error on start).
#[derive(Default)]
pub struct Engine {
    device: Option<AudioDevice>,
    handle: Option<EngineHandle>,
    pub error: Option<String>,
    pub playing: bool,
    last_pos: Position,
}
/// messages from pt-audio (German) in the language of the UI; unknown ones stay as they are.
/// The chain ("context: cause") is translated part by part.
pub fn localize_audio_error(msg: &str) -> String { localize_with(msg, |p| crate::i18n::tr(p).into_owned()) }
fn localize_with(msg: &str, tr: impl Fn(&str) -> String) -> String { msg.split(": ").map(tr).collect::<Vec<_>>().join(": ") }

impl Engine {
    pub fn start(&mut self, settings: &AudioSettings, scene: &Scene) {
        self.stop();
        match AudioDevice::start(settings) {
            Ok((d, h)) => {
                h.set_scene(scene.clone());
                self.device = Some(d);
                self.handle = Some(h);
                self.error = None;
            }
            Err(e) => { self.error = Some(localize_audio_error(&e.to_string())); }
        }
    }
    pub fn stop(&mut self) { self.handle = None; self.device = None; self.playing = false; }
    /// Android: pause the output stream when the app is paused (onPause), start it again on resume; otherwise unused
    pub fn set_suspended(&self, on: bool) { if let Some(d) = &self.device { if on { d.pause() } else { d.resume() } } }
    pub fn running(&self) -> bool { self.handle.is_some() }
    pub fn sample_rate(&self) -> Option<u32> { self.device.as_ref().map(|d| d.sample_rate()) }
    /// base latency of the output in ms (buffer / sample rate); `None` if the device does not report the buffer size
    pub fn latency_ms(&self) -> Option<f32> { let d = self.device.as_ref()?; Some(d.buffer_frames()? as f32 / d.sample_rate().max(1) as f32 * 1000.0) }
    pub fn handle(&self) -> Option<&EngineHandle> { self.handle.as_ref() }
    pub fn set_scene(&self, s: &Scene) { if let Some(h) = &self.handle { h.set_scene(s.clone()); } }
    pub fn set_param(&self, id: PuckId, key: &str, v: f32) { if let Some(h) = &self.handle { h.set_param(id, key, v); } }
    pub fn set_playing(&mut self, on: bool) { self.playing = on; if let Some(h) = &self.handle { h.set_playing(on); } }
    pub fn rewind(&self) { if let Some(h) = &self.handle { h.rewind(); } }
    pub fn set_tempo(&self, bpm: f32) { if let Some(h) = &self.handle { h.set_tempo_bpm(bpm); } }
    pub fn set_master_volume(&self, v: f32) { if let Some(h) = &self.handle { h.set_master_volume(v); } }
    pub fn note_on(&self, puck: PuckId, note: u8, vel: f32) { if let Some(h) = &self.handle { h.note_on(puck, note, vel); } }
    pub fn note_off(&self, puck: PuckId, note: u8) { if let Some(h) = &self.handle { h.note_off(puck, note); } }
    pub fn meters(&self) -> Meters { self.handle.as_ref().map(|h| h.meters()).unwrap_or_default() }
    pub fn position(&mut self) -> Position {
        if let Some(h) = &self.handle { self.last_pos = h.position(); }
        self.last_pos
    }
    pub fn start_recording(&self, p: std::path::PathBuf) { if let Some(h) = &self.handle { h.start_recording(p); } }
    pub fn stop_recording(&self) { if let Some(h) = &self.handle { h.stop_recording(); } }
    /// regularly (≈1×/s): if the device is gone, pt-audio switches to the default device. Returns: message for the user
    pub fn tick(&mut self) -> Option<String> {
        let d = self.device.as_mut()?;
        let msg = d.tick();
        if msg.is_some() { self.error = None; }
        msg
    }
    /// events of the engine (bar, scene recall, song, error, recording)
    pub fn poll_events(&self) -> Vec<pt_audio::engine::EngineEvent> { self.handle.as_ref().map(|h| h.poll_events()).unwrap_or_default() }
    /// solo: `None` cancels it. The engine decides what is still audible (cable, sidechain)
    pub fn set_solo(&self, solo: Option<PuckId>) {
        let Some(h) = &self.handle else { return };
        h.clear_solo();
        if let Some(id) = solo { h.set_solo(id, true); }
    }
    pub fn set_fade(&self, bars: u32) { if let Some(h) = &self.handle { h.set_fade(bars, pt_core::scenes::Curve::Smooth); } }
    pub fn set_song(&self, on: bool) { if let Some(h) = &self.handle { h.set_song_mode(on); } }
    pub fn set_limiter(&self, on: bool) { if let Some(h) = &self.handle { h.set_limiter(on); } }
    /// recall a scene slot (the crossfade runs in the engine); success = slot occupied
    pub fn recall(&self, slot: usize, at_bar: bool) -> bool { self.handle.as_ref().is_some_and(|h| h.recall_scene(slot as u8, at_bar)) }
    /// scene as the engine knows it (after a recall already in the target state)
    pub fn scene(&self) -> Option<Scene> { self.handle.as_ref().map(|h| h.scene()) }
}

// ------------------------------------------------------------------ file (.ptbl) → pt_core::format
/// hook that reads embedded audio files of old scenes with the decoders of pt-audio
struct AudioHook;
impl pt_core::legacy::SampleHook for AudioHook {
    fn decode_file(&self, name: &str, bytes: &[u8]) -> Option<pt_core::SampleData> {
        let ext = std::path::Path::new(name).extension().and_then(|e| e.to_str()).map(|s| s.to_lowercase());
        pt_audio::sampler::decode_bytes(bytes.to_vec(), ext.as_deref()).ok().map(|p| p.to_sample_data(name))
    }
    fn decode_opus(&self, name: &str, packets: &[u8], sample_rate: u32, len: usize, skip: usize) -> Option<pt_core::SampleData> {
        decode_opus_packets(name, packets, sample_rate, len, skip)
    }
}

/// read Opus packets of the HTML version (`m:'o'`, mono, 24 kHz, length prefix per packet) with the pure Rust decoder `opus-decoder`
/// (no C library). `skip` = pre-roll in samples, `len` = length in samples (0 = all). `None` for damaged data.
pub fn decode_opus_packets(name: &str, packets: &[u8], sample_rate: u32, len: usize, skip: usize) -> Option<pt_core::SampleData> {
    let frames = pt_core::samplefmt::split_opus_frames(packets)?;
    let mut dec = opus_decoder::OpusDecoder::new(sample_rate, 1).ok()?;
    let mut buf = vec![0f32; dec.max_frame_size_per_channel().max(5760)];
    let mut out: Vec<f32> = Vec::new();
    let cap = pt_core::samplefmt::MAX_SECONDS * sample_rate as usize + skip;
    for f in frames {
        let n = dec.decode_float(f, &mut buf, false).ok()?;
        out.extend(buf[..n.min(buf.len())].iter().map(|x| if x.is_finite() { x.clamp(-1.0, 1.0) } else { 0.0 }));
        if out.len() >= cap { break; }
    }
    let skip = skip.min(out.len());
    out.drain(..skip);
    if len > 0 { out.truncate(len); }
    (!out.is_empty()).then(|| pt_core::SampleData { name: name.into(), sample_rate, channels: 1, data: out })
}

/// result of loading. `needs_fit`: the file brought no camera (old HTML scene) – the UI fits the table.
pub struct Loaded { pub scene: Scene, pub preview: Option<Vec<u8>>, pub legacy_notes: Vec<String>, pub needs_fit: bool }

fn from_fmt(l: pt_core::format::Loaded) -> Loaded { Loaded { scene: l.scene, preview: l.thumbnail, legacy_notes: l.warnings, needs_fit: false } }

/// import report of the HTML version → German notices and `needs_fit` (one place for file, text, link)
fn from_legacy(mut scene: Scene, rep: pt_core::legacy::ImportReport) -> Loaded {
    let mut notes = vec![];
    if rep.dropped_samplers > 0 { notes.push(format!("{} Sampler-Pucks der alten Version entfallen", rep.dropped_samplers)); }
    if rep.skipped_slaves > 0 { notes.push(format!("{} Slaves über acht entfallen", rep.skipped_slaves)); }
    if !rep.unknown_types.is_empty() { notes.push(format!("Unbekannte Typen: {}", rep.unknown_types.join(", "))); }
    if !rep.missing_samples.is_empty() { notes.push(format!("Samples fehlen oder sind nicht lesbar (durch eingebaute ersetzt): {}", rep.missing_samples.join(", "))); }
    notes.extend(rep.warnings.iter().cloned());
    notes.extend(scene.sanitize());
    Loaded { scene, preview: None, legacy_notes: notes, needs_fit: rep.needs_fit }
}

pub fn scene_to_bytes(scene: &Scene, preview_png: Option<&[u8]>) -> anyhow::Result<Vec<u8>> {
    let mut o = pt_core::format::SaveOptions::now_for(scene);
    o.thumbnail = preview_png.filter(|p| pt_core::format::thumb_ok(p)).map(|p| p.to_vec()); // an unusable preview (no PNG, too large) is dropped, saving still succeeds
    pt_core::format::save_bytes(scene, &o).map_err(|e| anyhow::anyhow!("{e}"))
}

/// `.ptbl` (or old `.ptable`) or JSON scene of the HTML version from bytes
pub fn scene_from_bytes(b: &[u8]) -> anyhow::Result<Loaded> {
    // pure JSON in the Rust model (old recovery files, tests)
    if !pt_core::format::is_ptable(b) {
        if let Ok(v) = serde_json::from_slice::<serde_json::Value>(b) {
            if v.get("version").and_then(|x| x.as_u64()).unwrap_or(0) >= 100 {
                if let Ok(mut s) = serde_json::from_value::<Scene>(v) { s.sync_master(); s.fix_next_id(); let w = s.sanitize(); return Ok(Loaded { scene: s, preview: None, legacy_notes: w, needs_fit: false }); }
            }
        }
    }
    if pt_core::format::is_ptable(b) { return pt_core::format::load_bytes(b).map(from_fmt).map_err(|e| anyhow::anyhow!("{e}")); }
    // HTML scene (JSON): evaluate the import report so that the camera can be fitted
    let (scene, rep) = pt_core::legacy::import_bytes(b, &AudioHook).map_err(|e| anyhow::anyhow!("{e}"))?;
    Ok(from_legacy(scene, rep))
}

/// read a JSON scene of the HTML version (format v1–v4) (`pt_core::legacy`)
pub fn import_legacy_value(v: &serde_json::Value) -> anyhow::Result<Loaded> {
    let (scene, rep) = pt_core::legacy::import_value_with(v, &AudioHook).map_err(|e| anyhow::anyhow!("{e}"))?;
    Ok(from_legacy(scene, rep))
}

pub fn save_scene(path: &Path, scene: &Scene, preview_png: Option<&[u8]>, backup: bool) -> anyhow::Result<()> {
    if let Some(d) = path.parent() { std::fs::create_dir_all(d)?; }
    if backup && path.exists() { let _ = std::fs::copy(path, path.with_extension("ptbl.bak")); }
    let bytes = scene_to_bytes(scene, preview_png)?;
    pt_core::format::write_atomic(path, &bytes)?; // new side file (O_EXCL), no previously planted symlink is followed
    Ok(())
}
pub fn load_scene(path: &Path) -> anyhow::Result<Loaded> {
    // never read more than the limit (+1): no check-then-read, no memory hogging by growing files
    let bytes = { use std::io::Read; let mut b = Vec::new(); std::fs::File::open(path)?.take(512 * 1024 * 1024 + 1).read_to_end(&mut b)?; b };
    anyhow::ensure!(bytes.len() <= 512 * 1024 * 1024, "Datei zu groß");
    // WAV recording with an embedded table (block `sona`)
    let mut l = if bytes.len() > 12 && &bytes[0..4] == b"RIFF" { Loaded { scene: crate::wav_scene::scene_from_wav(&bytes).map_err(|e| anyhow::anyhow!("{e}"))?, preview: None, legacy_notes: vec![], needs_fit: false } } else { scene_from_bytes(&bytes)? };
    // HTML scenes carry no name: use the file name
    if l.scene.version < 100 || l.scene.name.is_empty() { if let Some(st) = path.file_stem().and_then(|s| s.to_str()) { l.scene.name = st.chars().take(80).collect(); } }
    Ok(l)
}

// ------------------------------------------------------------------ Vorlagen → pt_core::templates
/// a template of the gallery; `level` is the view level from which it fits without switching (beginner · advanced · expert)
pub struct Template { pub id: String, pub name: String, pub info: String, pub level: crate::level::Level }
pub fn templates() -> Vec<Template> {
    let mut v = vec![Template { id: pt_core::templates::EMPTY.to_string(), name: "Leerer Tisch".into(), info: "Nur der Master".into(), level: crate::level::Level::Beginner }];
    v.extend(pt_core::templates::gallery().into_iter().map(|t| Template { level: crate::level::Level::from_code(&t.level), id: t.id, name: t.name, info: t.info }));
    v
}
pub fn template(id: &str) -> Scene { pt_core::templates::build(id).unwrap_or_default() }

// ------------------------------------------------------------------ VST
/// take the state of the running plugins into a copy of the table (for saving). Plugins that are not running keep their state.
pub fn with_vst_state(scene: &Scene) -> Scene {
    let mut s = scene.clone();
    for p in s.pucks.iter_mut().filter(|p| p.ty == "vst") {
        if let Some(base) = p.vst.clone() {
            if let Ok(st) = pt_vst::snapshot_state(p.id, &base) { p.vst = Some(st); }
        }
    }
    s
}
/// set up the trust boundary for plugin paths from scenes (E-01): own search folders from the settings plus all plugins that
/// the user chose themselves earlier (saved plugin list). Callable several times (after the paths change).
pub fn sync_vst_trust(paths: &crate::settings::Paths) {
    pt_vst::trust::set_search_roots(&paths.vst_search_paths());
    let cached = crate::panels::inspector::vst_editor::load_cache();
    pt_vst::trust::trust_scanned(cached.iter().map(|i| i.path.as_path()));
}
/// at program start: register VST hosting with the engine
pub fn register_vst() {
    pt_vst::register();
    // load plugins in the UI thread (default; otherwise some editors hang), not in the loader thread
    pt_audio::voices::vst::use_main_thread_loading(true);
}

// ------------------------------------------------------------------ Export → pt_audio::export
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportKind { Wav, Stems, Loop, Midi }
/// level matching of the stems: none, to peak −1 dBFS or to loudness −23 LUFS
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StemLevel { None, #[default] Peak, Lufs }
impl StemLevel {
    pub fn to_engine(self) -> pt_audio::export::Level { match self { StemLevel::None => pt_audio::export::Level::None, StemLevel::Peak => pt_audio::export::Level::Peak(-1.0), StemLevel::Lufs => pt_audio::export::Level::Lufs(-23.0) } }
}
#[derive(Debug, Clone)]
pub struct ExportOpts {
    pub bars: u32, pub tail_secs: f32, pub normalize: bool, pub bit_depth: u16, pub sample_rate: u32, pub per_group: bool, pub zip: bool,
    /// Stems: Pegelangleich
    pub stem_level: StemLevel,
    /// stems: additionally a multichannel WAV (stereo pairs)
    pub multichannel: bool,
    /// Stems: Gesamtmischung dazu
    pub include_mix: bool,
    /// stems: also write effect returns (sources dry, one return stem per effect)
    pub returns: bool,
    /// fold the tail back to the start (seamless loop)
    pub seamless: bool,
}
impl Default for ExportOpts { fn default() -> Self { ExportOpts { bars: 8, tail_secs: 4.0, normalize: true, bit_depth: 24, sample_rate: 48000, per_group: false, zip: false, stem_level: StemLevel::Peak, multichannel: false, include_mix: true, returns: false, seamless: false } } }

fn wav_opts(o: &ExportOpts) -> pt_audio::export::WavOptions {
    use pt_audio::export::{WavFormat, WavOptions};
    WavOptions { format: match o.bit_depth { 16 => WavFormat::Pcm16, 32 => WavFormat::Float32, _ => WavFormat::Pcm24 }, ..WavOptions::default() }
}
fn render_opts(o: &ExportOpts) -> pt_audio::export::RenderOptions {
    pt_audio::export::RenderOptions { sample_rate: o.sample_rate, bars: o.bars.clamp(1, 256), tail_secs: o.tail_secs.clamp(0.0, 30.0), fold_tail: o.seamless, ..Default::default() }
}
/// stem settings from the dialog (without the reverb/compressor share of the master, so that the stems add up)
pub fn stem_options(o: &ExportOpts) -> pt_audio::export::StemOptions {
    use pt_audio::export as ex;
    ex::StemOptions { render: ex::RenderOptions { master_comp: false, limiter: false, ..render_opts(o) }, mode: if o.per_group { ex::StemMode::PerGroup } else { ex::StemMode::PerPuck }, wav: wav_opts(o), level: o.stem_level.to_engine(), multichannel: o.multichannel, include_mix: o.include_mix, zip: o.zip }
}
/// offline export. `path` is a folder for stems, otherwise a file. Returns a short description of the result.
pub fn export(kind: ExportKind, scene: &Scene, path: &Path, o: &ExportOpts) -> anyhow::Result<String> {
    use pt_audio::export as ex;
    match kind {
        ExportKind::Wav => {
            let mut r = ex::render_scene(scene, &render_opts(o));
            if o.normalize { ex::normalize_peak(&mut r.l, &mut r.r, -1.0); }
            ex::write_wav(path, &r.l, &r.r, r.sample_rate, &wav_opts(o))?;
            Ok(format!("{:.1} s · {:.1} LUFS", r.seconds(), r.lufs()))
        }
        ExportKind::Loop => {
            let r = ex::export_loop(scene, &render_opts(o), &wav_opts(o), path)?;
            Ok(format!("{} Takte · {:.1} s", r.bars, r.seconds()))
        }
        ExportKind::Stems => {
            let so = stem_options(o);
            std::fs::create_dir_all(path)?;
            let r = if o.returns { ex::export_stems_returns(scene, &so, path)? } else { ex::export_stems(scene, &so, path)? };
            Ok(format!("{} Dateien", r.files.len()))
        }
        ExportKind::Midi => {
            let mo = pt_audio::midi::MidiExportOptions { bars: Some(o.bars.clamp(1, 256)), ..Default::default() };
            pt_audio::midi::write_smf(scene, &mo, path)?;
            Ok(format!("{} Takte", mo.bars.unwrap_or(0)))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene_ext::add_puck;
    /// framed Opus packets (length prefix): n CELT fullband packets of 20 ms, mono (TOC 0xF8), payload from a counter
    fn celt_frames(n: usize) -> Vec<u8> {
        let mut o = vec![];
        let mut x = 12345u32;
        for _ in 0..n {
            o.push(40u8);
            o.push(0xF8);
            for _ in 0..39 { x = x.wrapping_mul(1664525).wrapping_add(1013904223); o.push((x >> 24) as u8); }
        }
        o
    }
    #[test] fn opus_packets_decode_without_c_library() {
        let d = decode_opus_packets("t", &celt_frames(5), 24000, 0, 0).expect("dekodiert");
        assert_eq!((d.sample_rate, d.channels), (24000, 1));
        assert_eq!(d.data.len(), 5 * 480, "20 ms bei 24 kHz je Paket");
        assert!(d.data.iter().all(|x| x.is_finite() && x.abs() <= 1.0));
        let t = decode_opus_packets("t", &celt_frames(5), 24000, 1000, 100).unwrap();
        assert_eq!(t.data.len(), 1000);
        assert_eq!(&t.data[..], &d.data[100..1100], "Vorlauf wird abgezogen");
    }
    #[test] fn old_scene_with_opus_sample_imports_with_audio() {
        use base64::Engine;
        let b = base64::engine::general_purpose::STANDARD.encode(celt_frames(6));
        let v = serde_json::json!({"v": 4, "pucks": [{"type": "sample", "sample": {"kind": "user", "id": "opusopus12"}}],
            "samples": {"opusopus12": {"n": "Alt", "m": "o", "sr": 24000, "len": 2000, "sk": 80, "b": b}}});
        let l = import_legacy_value(&v).unwrap();
        assert!(l.legacy_notes.iter().all(|n| !n.contains("fehlen")), "{:?}", l.legacy_notes);
        assert_eq!(l.scene.samples["opusopus12"].data.len(), 2000);
        // damaged Opus data: notice "Samples missing" instead of silent loss
        let bad = serde_json::json!({"v": 4, "pucks": [{"type": "sample", "sample": {"kind": "user", "id": "opusopus12"}}],
            "samples": {"opusopus12": {"n": "Kaputt", "m": "o", "sr": 24000, "len": 100, "b": base64::engine::general_purpose::STANDARD.encode([1u8, 2, 3])}}});
        assert!(import_legacy_value(&bad).unwrap().legacy_notes.iter().any(|n| n.contains("Kaputt")));
    }
    #[test] fn needs_fit_only_for_html_scenes_without_camera() {
        let v = serde_json::json!({"v": 4, "pucks": [{"type": "kick", "x": 100, "y": 0}]});
        assert!(import_legacy_value(&v).unwrap().needs_fit);
        let with_cam = serde_json::json!({"v": 4, "cam": {"x": 10, "y": 20, "z": 1.5}, "pucks": [{"type": "kick", "x": 100, "y": 0}]});
        let l = import_legacy_value(&with_cam).unwrap();
        assert!(!l.needs_fit);
        assert!((l.scene.cam.z - 1.5).abs() < 1e-4);
        let b = scene_to_bytes(&Scene::default(), None).unwrap();
        assert!(!scene_from_bytes(&b).unwrap().needs_fit);
        assert!(scene_from_bytes(serde_json::to_vec(&v).unwrap().as_slice()).unwrap().needs_fit);
    }
    #[test] fn opus_garbage_gives_none() {
        assert!(decode_opus_packets("t", &[], 24000, 0, 0).is_none());
        assert!(decode_opus_packets("t", &[9, 1, 2], 24000, 0, 0).is_none());
    }
    #[test] fn stem_options_follow_dialog() {
        let o = ExportOpts { stem_level: StemLevel::Lufs, multichannel: true, include_mix: false, seamless: true, zip: true, per_group: true, ..Default::default() };
        let s = stem_options(&o);
        assert!(matches!(s.level, pt_audio::export::Level::Lufs(l) if (l + 23.0).abs() < 1e-3));
        assert!(s.multichannel && !s.include_mix && s.zip);
        assert_eq!(s.mode, pt_audio::export::StemMode::PerGroup);
        assert!(!s.render.master_comp && s.render.fold_tail);
        assert!(matches!(ExportOpts::default().stem_level.to_engine(), pt_audio::export::Level::Peak(_)));
    }
    #[test] fn container_roundtrip() {
        let mut s = Scene::default();
        add_puck(&mut s, "kick", 100.0, 0.0);
        s.name = "Prüfung äöü".into();
        // PNG header with valid dimensions 8 × 8 (`format::thumb_ok` checks nothing more)
        let png = [0x89u8, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 13, b'I', b'H', b'D', b'R', 0, 0, 0, 8, 0, 0, 0, 8, 8, 6, 0, 0, 0];
        let b = scene_to_bytes(&s, Some(&png)).unwrap();
        assert!(pt_core::format::is_ptable(&b));
        let l = scene_from_bytes(&b).unwrap();
        assert_eq!(l.scene.name, "Prüfung äöü");
        assert_eq!(l.scene.pucks.len(), 2);
        assert_eq!(l.preview.as_deref(), Some(&png[..]));
    }
    #[test] fn detects_corruption() {
        let s = Scene::default();
        let mut b = scene_to_bytes(&s, None).unwrap();
        let n = b.len();
        b[n - 6] ^= 0xff;
        assert!(scene_from_bytes(&b).is_err());
        assert!(scene_from_bytes(b"muell").is_err());
        assert!(scene_from_bytes(&b[..10]).is_err());
    }
    #[test] fn plain_json_scene_loads() {
        let s = Scene::default();
        let j = serde_json::to_vec(&s).unwrap();
        assert!(scene_from_bytes(&j).is_ok());
    }
    #[test] fn save_and_load_file() {
        let d = std::env::temp_dir().join(format!("pt-app-save-{}", std::process::id()));
        let p = d.join("a.ptbl");
        let s = template("techno");
        save_scene(&p, &s, None, true).unwrap();
        save_scene(&p, &s, None, true).unwrap();
        assert!(p.with_extension("ptbl.bak").exists());
        assert_eq!(load_scene(&p).unwrap().scene.pucks.len(), s.pucks.len());
        let _ = std::fs::remove_dir_all(d);
    }
    #[test] fn templates_valid() {
        let t = templates();
        assert_eq!(t.len(), 26, "25 Vorlagen und der leere Tisch");
        for x in &t { let s = template(&x.id); assert!(s.master_puck().is_some(), "{}", x.id); }
    }
    #[test] fn templates_are_grouped_by_level() {
        use crate::level::Level;
        let t = templates();
        // the empty table comes first and belongs to the beginners
        assert_eq!(t[0].id, pt_core::templates::EMPTY);
        assert_eq!(t[0].level, Level::Beginner);
        // the order is sorted by level, every level is occupied
        assert!(t.windows(2).all(|w| w[0].level <= w[1].level));
        for l in Level::ALL { assert!(t.iter().filter(|x| x.level == l).count() >= 7, "{l:?}"); }
        // names and descriptions are set for every template and unique
        let mut names: Vec<&str> = t.iter().map(|x| x.name.as_str()).collect();
        names.sort(); names.dedup();
        assert_eq!(names.len(), t.len());
        assert!(t.iter().all(|x| !x.info.is_empty()));
    }
    #[test] fn wav_export_writes_a_file() {
        let d = std::env::temp_dir().join(format!("pt-app-exp-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("x.wav");
        let s = template("techno");
        let o = ExportOpts { bars: 1, tail_secs: 0.2, sample_rate: 22050, ..Default::default() };
        export(ExportKind::Wav, &s, &p, &o).unwrap();
        assert!(std::fs::metadata(&p).unwrap().len() > 1000);
        let m = d.join("x.mid");
        export(ExportKind::Midi, &s, &m, &o).unwrap();
        assert_eq!(&std::fs::read(&m).unwrap()[..4], b"MThd");
        let _ = std::fs::remove_dir_all(d);
    }
}

#[cfg(test)]
mod audio_error_tests {
    use super::*;
    #[test] fn audio_error_chain_is_translated_per_part() {
        let fake = |p: &str| if p == "Stream lässt sich nicht öffnen" { "The audio stream cannot be opened".to_string() } else { p.to_string() };
        assert_eq!(localize_with("Stream lässt sich nicht öffnen: boom: zwei", fake), "The audio stream cannot be opened: boom: zwei");
        assert_eq!(localize_with("Unbekannt", fake), "Unbekannt");
    }
}
