//! Export: offline render (deterministic, bit-identical), WAV (16/24 bit with dither, 32 bit float, multichannel,
//! loop markers), stems per puck/group (also as multichannel WAV or ZIP), level adjustment (peak/LUFS), loop export
//! with the tail folded back and recording from live operation (ring → writer thread).
//!
//! The render uses the same `Synth` as the live output: the same scene + the same seed → the same bits, no matter how large the
//! buffers are or how often it is rendered.
pub mod loudness;
pub use loudness::{integrated_lufs, Loudness};

use crate::engine::{Factories, Shared, Synth, BLOCK};
use anyhow::{anyhow, bail, Context, Result};
use pt_core::catalog::{self, Kind};
use pt_core::{PuckId, Scene};
use std::collections::BTreeSet;
use std::io::{BufWriter, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

// ====================================================================================================== Render
#[derive(Debug, Clone)]
pub struct RenderOptions {
    pub sample_rate: u32,
    /// length in bars
    pub bars: u32,
    /// tail after the end (reverb/delay ring out)
    pub tail_secs: f32,
    /// fold the tail back to the start (seamless loop); otherwise it stays at the end
    pub fold_tail: bool,
    /// compressor and limiter of the master (as live)
    pub master_comp: bool,
    pub limiter: bool,
    pub seed: u32,
}
impl Default for RenderOptions {
    fn default() -> Self { RenderOptions { sample_rate: 48000, bars: 8, tail_secs: 4.0, fold_tail: false, master_comp: true, limiter: true, seed: crate::engine::SEED } }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Rendered {
    pub l: Vec<f32>,
    pub r: Vec<f32>,
    pub sample_rate: u32,
    /// length of the musical bars in frames (without the tail)
    pub loop_frames: usize,
    pub bars: u32,
    pub bpm: f32,
}
impl Rendered {
    pub fn frames(&self) -> usize { self.l.len() }
    pub fn seconds(&self) -> f64 { self.l.len() as f64 / self.sample_rate.max(1) as f64 }
    pub fn peak(&self) -> f32 { crate::dsp::peak_of(&self.l).max(crate::dsp::peak_of(&self.r)) }
    pub fn lufs(&self) -> f32 { integrated_lufs(&self.l, &self.r, self.sample_rate as f32) }
}

/// Render a scene offline
pub fn render_scene(scene: &Scene, o: &RenderOptions) -> Rendered { render_with(scene, o, Factories::default(), None) }

/// like `render_scene`; `only` = only these sources play (the others keep running as "ghosts", so that ducking, sidechain and
/// modulators see the same triggers), `factories` for tests with own voices.
pub fn render_with(scene: &Scene, o: &RenderOptions, f: Factories, only: Option<&BTreeSet<PuckId>>) -> Rendered {
    let sr = o.sample_rate.max(8000) as f32;
    let (mut syn, sh) = Synth::standalone_with(sr, f);
    syn.set_parallel(true);
    syn.set_seed(o.seed);
    sh.set_limiter(o.limiter);
    sh.set_master_comp(o.master_comp);
    syn.set_scene(scene);
    if let Some(only) = only {
        for id in syn.ids() {
            if scene.puck(id).is_some_and(|p| catalog::kind(&p.ty) == Some(Kind::Source)) && !only.contains(&id) { syn.set_ghost(id, true); }
        }
    }
    syn.set_playing(true);
    let end_gs = o.bars as i64 * 16;
    let (mut l, mut r): (Vec<f32>, Vec<f32>) = (Vec::new(), Vec::new());
    let mut buf = vec![0.0f32; 4096];
    let mut buf2 = vec![0.0f32; 4096];
    let mut bpm = 120.0;
    // in blocks until shortly before the end, then to the exact end of the last bar
    let end_frame = loop {
        if let Some(fr) = syn.step_frame(end_gs) { break fr as usize; }
        let n = BLOCK * 4;
        syn.process(&mut buf[..n], &mut buf2[..n]);
        l.extend_from_slice(&buf[..n]); r.extend_from_slice(&buf2[..n]);
        bpm = syn.position().bpm;
        if l.len() > (sr as usize) * 3600 { break l.len(); } // safeguard against endless loops
    };
    if end_frame > l.len() {
        let rest = end_frame - l.len();
        let mut tl = vec![0.0f32; rest]; let mut tr = vec![0.0f32; rest];
        syn.process(&mut tl, &mut tr);
        l.extend_from_slice(&tl); r.extend_from_slice(&tr);
    }
    let loop_frames = end_frame.min(l.len());
    l.truncate(loop_frames.max(1)); r.truncate(loop_frames.max(1));
    // tail: stop the sequencer, let voices and effects ring out
    let tail = (o.tail_secs.max(0.0) * sr) as usize;
    if tail > 0 {
        syn.hold_sequencer();
        let mut tl = vec![0.0f32; tail]; let mut tr = vec![0.0f32; tail];
        syn.process(&mut tl, &mut tr);
        if o.fold_tail {
            for i in 0..tail { let k = i % loop_frames.max(1); l[k] += tl[i]; r[k] += tr[i]; }
        } else { l.extend_from_slice(&tl); r.extend_from_slice(&tr); }
    }
    // latency of the limiter: the start of the signal lies later by the latency → do not cut it off here (bit identity counts)
    Rendered { l, r, sample_rate: sr as u32, loop_frames, bars: o.bars, bpm }
}

/// Spitzenpegel in dBFS
pub fn peak_db(l: &[f32], r: &[f32]) -> f32 { 20.0 * crate::dsp::peak_of(l).max(crate::dsp::peak_of(r)).max(1e-10).log10() }
/// bring to peak level `target_db`; returns the gain in dB
pub fn normalize_peak(l: &mut [f32], r: &mut [f32], target_db: f32) -> f32 {
    let g = target_db - peak_db(l, r);
    if !g.is_finite() || peak_db(l, r) < -150.0 { return 0.0; }
    let k = 10f32.powf(g / 20.0);
    for v in l.iter_mut().chain(r.iter_mut()) { *v *= k; }
    g
}
/// bring to integrated loudness `target` LUFS (without limiting!); returns the gain in dB
pub fn normalize_lufs(l: &mut [f32], r: &mut [f32], sr: f32, target: f32) -> f32 {
    let cur = integrated_lufs(l, r, sr);
    if !cur.is_finite() { return 0.0; }
    let g = target - cur;
    let k = 10f32.powf(g / 20.0);
    for v in l.iter_mut().chain(r.iter_mut()) { *v *= k; }
    g
}

// ====================================================================================================== WAV
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WavFormat { Pcm16, Pcm24, Float32 }
impl WavFormat { pub fn bits(self) -> u16 { match self { WavFormat::Pcm16 => 16, WavFormat::Pcm24 => 24, WavFormat::Float32 => 32 } } }

#[derive(Debug, Clone)]
pub struct WavOptions {
    pub format: WavFormat,
    /// TPDF dither (only at 16/24 bit), fixed seed → reproducible
    pub dither: bool,
    /// loop (start, end in frames) as a `smpl` chunk
    pub loop_points: Option<(u32, u32)>,
    /// tempo and bars as an `acid` chunk (loop libraries read it)
    pub tempo: Option<(f32, u32)>,
}
impl Default for WavOptions { fn default() -> Self { WavOptions { format: WavFormat::Pcm24, dither: true, loop_points: None, tempo: None } } }

struct Lcg(u32);
impl Lcg { fn next(&mut self) -> f32 { self.0 = self.0.wrapping_mul(1664525).wrapping_add(1013904223); (self.0 >> 8) as f32 / 16777216.0 } }

fn put_u16(v: &mut Vec<u8>, x: u16) { v.extend_from_slice(&x.to_le_bytes()); }
fn put_u32(v: &mut Vec<u8>, x: u32) { v.extend_from_slice(&x.to_le_bytes()); }
fn chunk(out: &mut Vec<u8>, id: &[u8; 4], body: &[u8]) {
    out.extend_from_slice(id); put_u32(out, body.len() as u32); out.extend_from_slice(body);
    if body.len() % 2 == 1 { out.push(0); }
}

/// any number of channels (all of equal length) as WAV bytes
pub fn encode_wav_multi(chans: &[&[f32]], sr: u32, o: &WavOptions) -> Vec<u8> {
    let nch = chans.len().max(1);
    let frames = chans.first().map_or(0, |c| c.len());
    let bits = o.format.bits();
    let bytes = (bits / 8) as usize;
    let mut data = Vec::with_capacity(frames * nch * bytes);
    let mut dith: Vec<(Lcg, Lcg)> = (0..nch).map(|c| (Lcg(0x1234_5678 ^ (c as u32).wrapping_mul(0x9E37_79B9)), Lcg(0x8765_4321 ^ (c as u32).wrapping_mul(0x85EB_CA6B)))).collect();
    for i in 0..frames {
        for c in 0..nch {
            let x = chans.get(c).and_then(|ch| ch.get(i)).copied().unwrap_or(0.0);
            let x = if x.is_finite() { x } else { 0.0 };
            match o.format {
                WavFormat::Float32 => data.extend_from_slice(&x.to_le_bytes()),
                _ => {
                    let max = if bits == 16 { 32767.0 } else { 8388607.0 };
                    let d = if o.dither { (dith[c].0.next() - dith[c].1.next()) as f64 } else { 0.0 };
                    let v = ((x.clamp(-1.0, 1.0) as f64) * max + d).round().clamp(-max - 1.0, max) as i32;
                    if bits == 16 { data.extend_from_slice(&(v as i16).to_le_bytes()); }
                    else { data.extend_from_slice(&v.to_le_bytes()[..3]); }
                }
            }
        }
    }
    let mut fmt = Vec::new();
    let ext = nch > 2;
    put_u16(&mut fmt, if ext { 0xFFFE } else if o.format == WavFormat::Float32 { 3 } else { 1 });
    put_u16(&mut fmt, nch as u16); put_u32(&mut fmt, sr); put_u32(&mut fmt, sr * nch as u32 * bytes as u32);
    put_u16(&mut fmt, (nch * bytes) as u16); put_u16(&mut fmt, bits);
    if ext {
        put_u16(&mut fmt, 22); put_u16(&mut fmt, bits);
        let mask: u32 = if nch >= 32 { u32::MAX } else { (1u32 << nch) - 1 }; // "direct" channels, order like the files
        put_u32(&mut fmt, mask);
        put_u16(&mut fmt, if o.format == WavFormat::Float32 { 3 } else { 1 });
        fmt.extend_from_slice(&[0x00, 0x00, 0x00, 0x00, 0x10, 0x00, 0x80, 0x00, 0x00, 0xAA, 0x00, 0x38, 0x9B, 0x71]);
    }
    let mut body = Vec::new();
    body.extend_from_slice(b"WAVE");
    chunk(&mut body, b"fmt ", &fmt);
    if let Some((bpm, bars)) = o.tempo {
        let mut a = Vec::new();
        put_u32(&mut a, 0x01); // "one shot" off, loop file
        put_u16(&mut a, 60); put_u16(&mut a, 0x8000); put_u32(&mut a, 0);
        put_u32(&mut a, bars * 4); // beats
        put_u16(&mut a, 4); put_u16(&mut a, 4); a.extend_from_slice(&bpm.to_le_bytes());
        chunk(&mut body, b"acid", &a);
    }
    chunk(&mut body, b"data", &data);
    if let Some((s, e)) = o.loop_points {
        let mut m = Vec::new();
        for v in [0u32, 0, (1.0e9 / sr as f64) as u32, 60, 0, 0, 0, 1, 0] { put_u32(&mut m, v); }
        for v in [0u32, 0, s, e.saturating_sub(1), 0, 0] { put_u32(&mut m, v); }
        chunk(&mut body, b"smpl", &m);
    }
    let mut out = Vec::with_capacity(body.len() + 8);
    out.extend_from_slice(b"RIFF"); put_u32(&mut out, body.len() as u32); out.extend_from_slice(&body);
    out
}
pub fn encode_wav(l: &[f32], r: &[f32], sr: u32, o: &WavOptions) -> Vec<u8> { encode_wav_multi(&[l, r], sr, o) }
pub fn write_wav(path: &Path, l: &[f32], r: &[f32], sr: u32, o: &WavOptions) -> Result<()> {
    std::fs::write(path, encode_wav(l, r, sr, o)).with_context(|| format!("WAV nicht schreibbar: {}", path.display()))
}

/// WAV file that was read
#[derive(Debug, Clone, PartialEq)]
pub struct Wav { pub sample_rate: u32, pub channels: Vec<Vec<f32>>, pub bits: u16, pub float: bool, pub loop_points: Option<(u32, u32)>, pub tempo: Option<f32> }

/// read WAV (PCM 8/16/24/32, float 32/64, also EXTENSIBLE) – for tests and re-import
pub fn read_wav(b: &[u8]) -> Result<Wav> {
    if b.len() < 12 || &b[0..4] != b"RIFF" || &b[8..12] != b"WAVE" { bail!("keine WAV-Datei"); }
    let u16_at = |i: usize| u16::from_le_bytes([b[i], b[i + 1]]);
    let u32_at = |i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
    let (mut p, mut fmt, mut data) = (12usize, None, None);
    let (mut lp, mut tempo) = (None, None);
    while p + 8 <= b.len() {
        let id = &b[p..p + 4];
        let len = u32_at(p + 4) as usize;
        let body = p + 8;
        let end = (body + len).min(b.len());
        match id {
            b"fmt " if end - body >= 16 => {
                let mut tag = u16_at(body);
                if tag == 0xFFFE && end - body >= 26 { tag = u16_at(body + 24); }
                fmt = Some((tag, u16_at(body + 2) as usize, u32_at(body + 4), u16_at(body + 14)));
            }
            b"data" => data = Some((body, end)),
            b"smpl" if end - body >= 60 => lp = Some((u32_at(body + 44), u32_at(body + 48) + 1)),
            b"acid" if end - body >= 24 => tempo = Some(f32::from_le_bytes([b[body + 20], b[body + 21], b[body + 22], b[body + 23]])),
            _ => {}
        }
        p = body + len + (len % 2);
    }
    let (tag, nch, sr, bits) = fmt.ok_or_else(|| anyhow!("fmt-Chunk fehlt"))?;
    let (d0, d1) = data.ok_or_else(|| anyhow!("data-Chunk fehlt"))?;
    if nch == 0 { bail!("0 Kanäle"); }
    let bytes = (bits / 8) as usize;
    let frames = (d1 - d0) / (bytes * nch).max(1);
    let mut ch = vec![Vec::with_capacity(frames); nch];
    for i in 0..frames {
        for c in 0..nch {
            let o = d0 + (i * nch + c) * bytes;
            let v = match (tag, bits) {
                (1, 8) => (b[o] as f32 - 128.0) / 128.0,
                (1, 16) => i16::from_le_bytes([b[o], b[o + 1]]) as f32 / 32768.0,
                (1, 24) => (i32::from_le_bytes([0, b[o], b[o + 1], b[o + 2]]) >> 8) as f32 / 8388608.0,
                (1, 32) => i32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]) as f32 / 2147483648.0,
                (3, 32) => f32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]),
                (3, 64) => f64::from_le_bytes(b[o..o + 8].try_into().unwrap()) as f32,
                _ => bail!("Format {tag}/{bits} Bit nicht unterstützt"),
            };
            ch[c].push(v);
        }
    }
    Ok(Wav { sample_rate: sr, channels: ch, bits, float: tag == 3, loop_points: lp, tempo })
}

// ====================================================================================================== Stems & Loop
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StemMode { PerPuck, PerGroup }
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Level { None, Peak(f32), Lufs(f32) }

#[derive(Debug, Clone)]
pub struct StemOptions {
    pub render: RenderOptions,
    pub mode: StemMode,
    pub wav: WavOptions,
    /// level adjustment: determined from the overall mix, applied equally to all stems (the sum stays the sum)
    pub level: Level,
    /// additionally a multichannel WAV with all stems (stereo pairs one after another)
    pub multichannel: bool,
    /// add the overall mix as "mix.wav"
    pub include_mix: bool,
    pub zip: bool,
}
impl Default for StemOptions {
    fn default() -> Self {
        StemOptions { render: RenderOptions { master_comp: false, limiter: false, fold_tail: false, ..Default::default() }, mode: StemMode::PerPuck, wav: WavOptions::default(), level: Level::None, multichannel: false, include_mix: true, zip: false }
    }
}

fn safe(s: &str) -> String { s.chars().map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect() }
fn label_of(scene: &Scene, id: PuckId) -> String {
    let p = scene.puck(id);
    let name = p.and_then(|p| p.ex.get("name")).and_then(|v| v.as_str()).map(|s| s.to_string()).or_else(|| p.map(|p| p.ty.clone())).unwrap_or_default();
    format!("{}-{}", safe(&name), id)
}

/// Which stems exist? (name, sources)
pub fn stem_plan(scene: &Scene, mode: StemMode) -> Vec<(String, BTreeSet<PuckId>)> {
    let srcs: Vec<PuckId> = scene.pucks.iter().filter(|p| catalog::kind(&p.ty) == Some(Kind::Source) && !p.mute).map(|p| p.id).collect();
    match mode {
        StemMode::PerPuck => srcs.iter().map(|id| (label_of(scene, *id), BTreeSet::from([*id]))).collect(),
        StemMode::PerGroup => {
            let mut g: std::collections::BTreeMap<i64, BTreeSet<PuckId>> = Default::default();
            for id in srcs {
                let k = scene.puck(id).and_then(|p| p.ex.get("grp")).and_then(|v| v.as_i64()).unwrap_or(0);
                g.entry(k).or_default().insert(id);
            }
            g.into_iter().map(|(k, v)| (if k == 0 { "ohne-gruppe".to_string() } else { format!("gruppe-{k}") }, v)).collect()
        }
    }
}

/// Result of the stem export
#[derive(Debug, Clone, Default)]
pub struct StemResult { pub files: Vec<PathBuf>, pub gain_db: f32, pub mix_lufs: f32, pub mix_peak_db: f32 }

/// write stems to a folder (`mix.wav`, `01-kick-2.wav` …, optionally `stems-mehrkanal.wav`, `stems.zip`, `info.txt`)
pub fn export_stems(scene: &Scene, o: &StemOptions, dir: &Path) -> Result<StemResult> { export_stems_with(scene, o, dir, Factories::default()) }
pub fn export_stems_with(scene: &Scene, o: &StemOptions, dir: &Path, f: Factories) -> Result<StemResult> { stems_impl(scene, o, dir, f, false) }

/// stems with "returns": the source stems are rendered **dry** (all effects bypassed), plus a return stem per effect puck
/// `returns-NN-<name>.wav` with the pure effect share. It is measured as a difference: one after another (order of the pucks in the scene)
/// one effect is switched on at a time, return = mix(up to here) − mix(before); the differences are thus exactly additive:
/// sum of the dry stems + sum of the returns = `mix.wav` (apart from rounding). The same random seed in all runs.
/// Without (audible, not bypassed) effects it equals `export_stems`. Costs one additional render per effect.
pub fn export_stems_returns(scene: &Scene, o: &StemOptions, dir: &Path) -> Result<StemResult> { export_stems_returns_with(scene, o, dir, Factories::default()) }
pub fn export_stems_returns_with(scene: &Scene, o: &StemOptions, dir: &Path, f: Factories) -> Result<StemResult> { stems_impl(scene, o, dir, f, true) }

fn stems_impl(scene: &Scene, o: &StemOptions, dir: &Path, f: Factories, returns: bool) -> Result<StemResult> {
    std::fs::create_dir_all(dir).with_context(|| format!("Ordner nicht anlegbar: {}", dir.display()))?;
    let sr = o.render.sample_rate;
    let mix = render_with(scene, &o.render, f, None);
    let (mix_lufs, mix_peak) = (mix.lufs(), peak_db(&mix.l, &mix.r));
    let gain_db = match o.level {
        Level::None => 0.0,
        Level::Peak(t) => t - mix_peak,
        Level::Lufs(t) => if mix_lufs.is_finite() { t - mix_lufs } else { 0.0 },
    };
    let k = 10f32.powf(gain_db / 20.0);
    let scale = |v: &mut Vec<f32>| if k != 1.0 { for x in v.iter_mut() { *x *= k; } };
    let mut wo = o.wav.clone();
    if o.render.fold_tail { wo.loop_points = Some((0, mix.loop_frames as u32)); }
    wo.tempo = Some((mix.bpm, o.render.bars));
    let mut res = StemResult { gain_db, mix_lufs, mix_peak_db: mix_peak, ..Default::default() };
    let mut entries: Vec<(String, Vec<u8>)> = Vec::new();
    let mut emit = |name: String, l: &[f32], r: &[f32], res: &mut StemResult| -> Result<()> {
        let bytes = encode_wav(l, r, sr, &wo);
        if o.zip { entries.push((name.clone(), bytes)); } else { let p = dir.join(&name); std::fs::write(&p, bytes).with_context(|| format!("nicht schreibbar: {}", p.display()))?; res.files.push(p); }
        Ok(())
    };
    let (mut ml, mut mr) = (mix.l.clone(), mix.r.clone());
    scale(&mut ml); scale(&mut mr);
    if o.include_mix { emit("mix.wav".into(), &ml, &mr, &mut res)?; }
    let mut chans: Vec<Vec<f32>> = Vec::new();
    // returns: effective effects (not muted, not bypassed); the source stems then run without them
    let fx_ids: Vec<PuckId> = if returns {
        scene.pucks.iter().filter(|p| catalog::kind(&p.ty) == Some(Kind::Fx) && !p.mute && !p.bypass).map(|p| p.id).collect()
    } else { Vec::new() };
    let mut dry = scene.clone();
    for id in &fx_ids { if let Some(p) = dry.puck_mut(*id) { p.bypass = true; } }
    let stem_scene: &Scene = if fx_ids.is_empty() { scene } else { &dry };
    for (i, (name, set)) in stem_plan(scene, o.mode).into_iter().enumerate() {
        let mut r = render_with(stem_scene, &o.render, f, Some(&set));
        scale(&mut r.l); scale(&mut r.r);
        emit(format!("{:02}-{}.wav", i + 1, name), &r.l, &r.r, &mut res)?;
        if o.multichannel { chans.push(r.l); chans.push(r.r); }
    }
    if !fx_ids.is_empty() {
        let mut prev = render_with(&dry, &o.render, f, None);
        let mut cur = dry.clone();
        for (j, id) in fx_ids.iter().enumerate() {
            if let Some(p) = cur.puck_mut(*id) { p.bypass = false; }
            let next = if j + 1 == fx_ids.len() { mix.clone() } else { render_with(&cur, &o.render, f, None) };
            let n = next.l.len().min(prev.l.len());
            let mut dl: Vec<f32> = (0..n).map(|i| next.l[i] - prev.l[i]).collect();
            let mut dr: Vec<f32> = (0..n).map(|i| next.r[i] - prev.r[i]).collect();
            scale(&mut dl); scale(&mut dr);
            emit(format!("returns-{:02}-{}.wav", j + 1, label_of(scene, *id)), &dl, &dr, &mut res)?;
            if o.multichannel { chans.push(dl); chans.push(dr); }
            prev = next;
        }
    }
    if o.multichannel && !chans.is_empty() {
        let refs: Vec<&[f32]> = chans.iter().map(|c| c.as_slice()).collect();
        let bytes = encode_wav_multi(&refs, sr, &wo);
        if o.zip { entries.push(("stems-mehrkanal.wav".into(), bytes)); } else { let p = dir.join("stems-mehrkanal.wav"); std::fs::write(&p, bytes)?; res.files.push(p); }
    }
    let mut info = format!("Patchtable Stem-Export\nSzene: {}\nTakte: {}\nTempo: {:.2} BPM\nAbtastrate: {} Hz\nFormat: {:?}\nLautheit Mix: {:.1} LUFS\nSpitze Mix: {:.1} dBFS\nPegelanpassung: {:+.2} dB\nKanäle: je Stem Stereo (Mehrkanal: Paare in Reihenfolge der Dateien)\n",
        scene.name, o.render.bars, mix.bpm, sr, o.wav.format, mix_lufs, mix_peak, gain_db);
    if !fx_ids.is_empty() { info.push_str(&format!("Returns: {} (Quellen-Stems trocken, ohne Effekte; je Effekt ein Return mit dem reinen Effektanteil; Summe aller Stems = Mix)\n", fx_ids.len())); }
    if o.zip {
        entries.push(("info.txt".into(), info.into_bytes()));
        let p = dir.join("stems.zip");
        write_zip(&p, &entries)?;
        res.files.push(p);
    } else {
        let p = dir.join("info.txt"); std::fs::write(&p, info)?; res.files.push(p);
    }
    Ok(res)
}

/// export a loop: `bars` bars, tail folded back, `smpl` markers, any file name
pub fn export_loop(scene: &Scene, o: &RenderOptions, wav: &WavOptions, path: &Path) -> Result<Rendered> {
    let mut ro = o.clone(); ro.fold_tail = true;
    let r = render_scene(scene, &ro);
    let mut w = wav.clone();
    w.loop_points = Some((0, r.loop_frames as u32));
    w.tempo = Some((r.bpm, o.bars));
    write_wav(path, &r.l, &r.r, r.sample_rate, &w)?;
    Ok(r)
}

// ====================================================================================================== ZIP (stored, without compression)
fn crc32(data: &[u8]) -> u32 {
    let mut table = [0u32; 256];
    for i in 0..256u32 { let mut c = i; for _ in 0..8 { c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 }; } table[i as usize] = c; }
    let mut c = 0xFFFF_FFFFu32;
    for b in data { c = table[((c ^ *b as u32) & 0xFF) as usize] ^ (c >> 8); }
    c ^ 0xFFFF_FFFF
}
/// write a ZIP (method "stored", UTF-8 names); entries up to 4 GB
pub fn write_zip(path: &Path, entries: &[(String, Vec<u8>)]) -> Result<()> {
    let mut out = Vec::new();
    let mut central = Vec::new();
    for (name, data) in entries {
        let off = out.len() as u32;
        let crc = crc32(data);
        let mut h = Vec::new();
        put_u32(&mut h, 0x0403_4b50); put_u16(&mut h, 20); put_u16(&mut h, 0x0800); put_u16(&mut h, 0); put_u16(&mut h, 0); put_u16(&mut h, 0x21);
        put_u32(&mut h, crc); put_u32(&mut h, data.len() as u32); put_u32(&mut h, data.len() as u32); put_u16(&mut h, name.len() as u16); put_u16(&mut h, 0);
        out.extend_from_slice(&h); out.extend_from_slice(name.as_bytes()); out.extend_from_slice(data);
        put_u32(&mut central, 0x0201_4b50); put_u16(&mut central, 20); put_u16(&mut central, 20); put_u16(&mut central, 0x0800); put_u16(&mut central, 0); put_u16(&mut central, 0); put_u16(&mut central, 0x21);
        put_u32(&mut central, crc); put_u32(&mut central, data.len() as u32); put_u32(&mut central, data.len() as u32); put_u16(&mut central, name.len() as u16);
        put_u16(&mut central, 0); put_u16(&mut central, 0); put_u16(&mut central, 0); put_u16(&mut central, 0); put_u32(&mut central, 0); put_u32(&mut central, off);
        central.extend_from_slice(name.as_bytes());
    }
    let cd_off = out.len() as u32;
    out.extend_from_slice(&central);
    put_u32(&mut out, 0x0605_4b50); put_u16(&mut out, 0); put_u16(&mut out, 0); put_u16(&mut out, entries.len() as u16); put_u16(&mut out, entries.len() as u16);
    put_u32(&mut out, central.len() as u32); put_u32(&mut out, cd_off); put_u16(&mut out, 0);
    std::fs::write(path, out).with_context(|| format!("ZIP nicht schreibbar: {}", path.display()))
}

// ====================================================================================================== recording from live operation
/// start a recording into a 32-bit float WAV (ring from the audio thread to a writer thread; the audio thread never blocks).
/// The result (path or error) arrives via `EngineHandle::take_recording_result` and as `EngineEvent::RecordingFinished`.
pub fn start_live_recording(sh: &Shared, path: PathBuf) {
    if sh.recording.lock().is_some() { return; }
    let (tx, rx) = crossbeam_channel::bounded::<crate::engine::RecChunk>(2048);
    let sr = sh.sample_rate() as u32;
    let ev = sh.ev_tx.clone();
    let slot = sh.rec_slot();
    let stop = sh.rec_stop.clone();
    stop.store(false, std::sync::atomic::Ordering::Relaxed);
    let p2 = path.clone();
    let handle = std::thread::Builder::new().name("pt-recorder".into()).spawn(move || {
        let r = (|| -> Result<PathBuf> {
            let f = std::fs::File::create(&p2).with_context(|| format!("Aufnahme-Datei nicht anlegbar: {}", p2.display()))?;
            let mut w = BufWriter::with_capacity(1 << 16, f);
            let mut hdr = Vec::new();
            hdr.extend_from_slice(b"RIFF"); put_u32(&mut hdr, 0); hdr.extend_from_slice(b"WAVE");
            hdr.extend_from_slice(b"fmt "); put_u32(&mut hdr, 16); put_u16(&mut hdr, 3); put_u16(&mut hdr, 2); put_u32(&mut hdr, sr); put_u32(&mut hdr, sr * 8); put_u16(&mut hdr, 8); put_u16(&mut hdr, 32);
            hdr.extend_from_slice(b"data"); put_u32(&mut hdr, 0);
            w.write_all(&hdr)?;
            let mut bytes: u64 = 0;
            loop {
                match rx.recv_timeout(std::time::Duration::from_millis(20)) {
                    Ok(c) => {
                        for v in &c.data[..c.n as usize * 2] { w.write_all(&v.to_le_bytes())?; }
                        bytes += c.n as u64 * 8;
                    }
                    Err(crossbeam_channel::RecvTimeoutError::Timeout) => { if stop.load(std::sync::atomic::Ordering::Relaxed) { break; } }
                    Err(_) => break,
                }
            }
            w.flush()?;
            let mut f = w.into_inner().map_err(|e| anyhow!("{e}"))?;
            f.seek(SeekFrom::Start(4))?; f.write_all(&((36 + bytes.min(u32::MAX as u64 - 36)) as u32).to_le_bytes())?;
            f.seek(SeekFrom::Start(40))?; f.write_all(&(bytes.min(u32::MAX as u64) as u32).to_le_bytes())?;
            Ok(p2.clone())
        })();
        let r = r.map_err(|e| format!("{e:#}"));
        *slot.lock() = Some(r.clone());
        let _ = ev.try_send(crate::engine::EngineEvent::RecordingFinished(r));
    });
    match handle {
        Ok(h) => { *sh.recording.lock() = Some(h); sh.set_record_sender(Some(tx)); }
        Err(e) => { *sh.rec_result.lock() = Some(Err(format!("Aufnahme-Thread: {e}"))); }
    }
}
/// end the recording (closes the file; result via `take_recording_result`)
pub fn stop_live_recording(sh: &Shared) {
    sh.set_record_sender(None);
    sh.rec_stop.store(true, std::sync::atomic::Ordering::Relaxed);
    // wait for it to finish, so that the file is complete when the UI picks up the result – not in the audio thread
    if let Some(h) = sh.recording.lock().take() { let _ = h.join(); }
}

#[cfg(test)]
mod tests;
