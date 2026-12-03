//! Sampler basics: decoding (symphonia), resampling, editing (normalise, trim, loop points,
//! waveform preview, time stretch/pitch), built-in sounds and the `SampleBank`, from which the sources
//! `sample`, `slicer` and `granular` read **without a lock** in the audio thread.
//!
//! Structure
//! - [`Pcm`]            stereo f32 buffer with sample rate (working format for all editing, UI side)
//! - decoding            [`decode_file`], [`decode_bytes`], [`import_file`] (→ `pt_core::SampleData` for the scene)
//! - resampling          [`resample`], [`resample_ratio`] (Kaiser-sinc, polyphase table)
//! - editing             methods of `Pcm` (`normalize`, `trim`, `trim_silence`, `find_loop`, `waveform_peaks` …),
//!                       [`time_stretch`], [`pitch_shift`] (WSOLA)
//! - [`Sample`]          fully prepared sample of the bank (engine sample rate, transients for the slicer)
//! - [`SampleBank`]      Arc-shared samples; the UI thread fills it (`sync_scene`), the audio thread reads through [`Snapshot`]
//! - helpers for voices  [`Adsr`], [`PlayerPool`] (playback voices), [`Rng`], `ex_*` readers, Hermite interpolation
//!
//! Nothing here except `PlayerPool::render`, `Adsr::tick`, `cubic`, `Rng` and `Snapshot::get` runs in the audio thread;
//! these parts reserve no memory and take no locks.
use anyhow::{anyhow, bail, Context, Result};
use arc_swap::{ArcSwap, Guard};
use parking_lot::Mutex;
use pt_core::{Env, Puck, SampleData, Scene};
use std::collections::{HashMap, VecDeque};
use std::io::Cursor;
use std::path::Path;
use std::sync::Arc;

/// upper limit when decoding (seconds); longer files are cut off
pub const MAX_SECONDS: f64 = 600.0;
/// maximum number of slicer parts
pub const MAX_SLICES: usize = 16;

/// puck types that cannot be shared online (user request, RUST-PLAN.md 8b). For network/core code.
pub const UNSHAREABLE_PUCK_TYPES: &[&str] = &["sample", "vst"];
/// true if the puck type must stay local (sample/VST puck)
pub fn is_unshareable_puck_type(ty: &str) -> bool { UNSHAREABLE_PUCK_TYPES.contains(&ty) }
/// true if the scene contains embedded samples or sample/VST pucks and must not be shared online
pub fn scene_has_unshareable(scene: &Scene) -> bool {
    !scene.samples.is_empty() || scene.pucks.iter().any(|p| is_unshareable_puck_type(&p.ty))
}

// ====================================================================================================================
// Pcm
// ====================================================================================================================

/// stereo buffer (always two channels of equal length; mono is doubled)
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Pcm {
    pub sr: u32,
    pub l: Vec<f32>,
    pub r: Vec<f32>,
}

impl Pcm {
    pub fn new(sr: u32, l: Vec<f32>, mut r: Vec<f32>) -> Self {
        let mut l = l;
        let n = l.len().max(r.len());
        l.resize(n, 0.0);
        r.resize(n, 0.0);
        Pcm { sr, l, r }
    }
    pub fn mono(sr: u32, l: Vec<f32>) -> Self { let r = l.clone(); Pcm { sr, l, r } }
    pub fn silence(sr: u32, frames: usize) -> Self { Pcm { sr, l: vec![0.0; frames], r: vec![0.0; frames] } }
    pub fn frames(&self) -> usize { self.l.len() }
    pub fn is_empty(&self) -> bool { self.l.is_empty() }
    pub fn seconds(&self) -> f64 { if self.sr == 0 { 0.0 } else { self.frames() as f64 / self.sr as f64 } }
    /// both channels identical (originally mono)
    pub fn is_dual_mono(&self) -> bool { self.l == self.r }

    /// from the scene format (interleaved, 1 or 2 channels; with more channels the first two are taken)
    pub fn from_sample_data(sd: &SampleData) -> Pcm {
        let ch = sd.channels.max(1) as usize;
        let n = sd.data.len() / ch;
        let mut l = Vec::with_capacity(n);
        let mut r = Vec::with_capacity(n);
        for i in 0..n {
            let a = sd.data[i * ch];
            l.push(a);
            r.push(if ch >= 2 { sd.data[i * ch + 1] } else { a });
        }
        Pcm { sr: sd.sample_rate.max(1), l, r }
    }
    /// into the scene format (mono if both channels are equal: halves the space in the .ptbl)
    pub fn to_sample_data(&self, name: &str) -> SampleData {
        if self.is_dual_mono() {
            SampleData { name: name.to_string(), sample_rate: self.sr, channels: 1, data: self.l.clone() }
        } else {
            let mut d = Vec::with_capacity(self.l.len() * 2);
            for i in 0..self.l.len() { d.push(self.l[i]); d.push(self.r[i]); }
            SampleData { name: name.to_string(), sample_rate: self.sr, channels: 2, data: d }
        }
    }

    /// largest magnitude of both channels
    pub fn peak(&self) -> f32 {
        self.l.iter().chain(self.r.iter()).fold(0.0f32, |m, x| m.max(x.abs()))
    }
    /// Gleichanteil entfernen
    pub fn remove_dc(&mut self) {
        for ch in [&mut self.l, &mut self.r] {
            if ch.is_empty() { continue; }
            let m = (ch.iter().map(|x| *x as f64).sum::<f64>() / ch.len() as f64) as f32;
            for x in ch.iter_mut() { *x -= m; }
        }
    }
    /// normalise to a peak level of `target_db` dBFS; returns the applied factor (1.0 for silence)
    pub fn normalize(&mut self, target_db: f32) -> f32 {
        let pk = self.peak();
        if pk < 1e-9 { return 1.0; }
        let g = 10f32.powf(target_db / 20.0) / pk;
        for x in self.l.iter_mut().chain(self.r.iter_mut()) { *x *= g; }
        g
    }
    pub fn gain(&mut self, g: f32) { for x in self.l.iter_mut().chain(self.r.iter_mut()) { *x *= g; } }
    /// cut to [start, end) (frames)
    pub fn trim(&mut self, start: usize, end: usize) {
        let n = self.frames();
        let end = end.min(n);
        let start = start.min(end);
        self.l = self.l[start..end].to_vec();
        self.r = self.r[start..end].to_vec();
    }
    /// range without leading/trailing silence (threshold in dBFS, margin in milliseconds); None for pure silence
    pub fn silence_bounds(&self, thresh_db: f32, pad_ms: f32) -> Option<(usize, usize)> {
        let thr = 10f32.powf(thresh_db / 20.0);
        let n = self.frames();
        let first = (0..n).find(|&i| self.l[i].abs().max(self.r[i].abs()) > thr)?;
        let last = (0..n).rev().find(|&i| self.l[i].abs().max(self.r[i].abs()) > thr)?;
        let pad = (pad_ms * 0.001 * self.sr as f32) as usize;
        Some((first.saturating_sub(pad), (last + 1 + pad).min(n)))
    }
    /// cut off silence at the start/end; returns the removed range as (start, end)
    pub fn trim_silence(&mut self, thresh_db: f32, pad_ms: f32) -> Option<(usize, usize)> {
        let (s, e) = self.silence_bounds(thresh_db, pad_ms)?;
        self.trim(s, e);
        Some((s, e))
    }
    pub fn fade_in(&mut self, frames: usize) {
        let f = frames.min(self.frames());
        for i in 0..f { let g = i as f32 / f as f32; self.l[i] *= g; self.r[i] *= g; }
    }
    pub fn fade_out(&mut self, frames: usize) {
        let n = self.frames();
        let f = frames.min(n);
        for i in 0..f { let g = i as f32 / f as f32; self.l[n - 1 - i] *= g; self.r[n - 1 - i] *= g; }
    }
    pub fn reverse(&mut self) { self.l.reverse(); self.r.reverse(); }

    /// nearest zero crossing (ascending preferred) around `pos` within a distance ≤ `max_dist`; otherwise `pos`
    pub fn snap_to_zero_crossing(&self, pos: usize, max_dist: usize) -> usize {
        let n = self.frames();
        if n < 2 { return pos.min(n.saturating_sub(1)); }
        let m = |i: usize| 0.5 * (self.l[i] + self.r[i]);
        let pos = pos.min(n - 1);
        for d in 0..=max_dist {
            for cand in [pos.checked_sub(d), pos.checked_add(d)].into_iter().flatten() {
                if cand + 1 < n && m(cand) <= 0.0 && m(cand + 1) > 0.0 { return cand + 1; }
            }
        }
        pos
    }

    /// suggest loop points (start, end in frames): zero crossings with surroundings that are as similar as possible.
    /// The loop start is searched in the range 10–50 % and the end in the range 60–100 % of the sample.
    pub fn find_loop(&self) -> Option<(usize, usize)> {
        let n = self.frames();
        if n < 2048 { return None; }
        let m: Vec<f32> = (0..n).map(|i| 0.5 * (self.l[i] + self.r[i])).collect();
        let ups = |lo: usize, hi: usize| -> Vec<usize> {
            let mut v: Vec<usize> = (lo.max(1)..hi.min(n - 1)).filter(|&i| m[i - 1] <= 0.0 && m[i] > 0.0).collect();
            // at most 96 evenly distributed candidates
            if v.len() > 96 { let step = v.len() as f32 / 96.0; v = (0..96).map(|k| v[(k as f32 * step) as usize]).collect(); }
            v
        };
        let starts = ups(n / 10, n / 2);
        let ends = ups(n * 6 / 10, n);
        let w = (n / 16).clamp(64, 1024);
        let mut best: Option<(f64, usize, usize)> = None;
        for &s in &starts {
            for &e in &ends {
                if e <= s + n / 8 || s < w || e + w > n { continue; }
                let mut err = 0.0f64;
                for k in 0..w {
                    err += (m[s + k] - m[e + k]).abs() as f64;
                    err += (m[s - 1 - k] - m[e - 1 - k]).abs() as f64;
                }
                if best.is_none_or(|b| err < b.0) { best = Some((err, s, e)); }
            }
        }
        best.map(|b| (b.1, b.2))
    }

    /// waveform preview: (min, max) per column, `bins` columns over the whole sample
    pub fn waveform_peaks(&self, bins: usize) -> Vec<(f32, f32)> { self.waveform_peaks_range(0, self.frames(), bins) }
    /// waveform preview of a section [start, end) (for zoom)
    pub fn waveform_peaks_range(&self, start: usize, end: usize, bins: usize) -> Vec<(f32, f32)> {
        let n = self.frames();
        let end = end.min(n);
        let start = start.min(end);
        let bins = bins.max(1);
        let len = end - start;
        let mut out = Vec::with_capacity(bins);
        for b in 0..bins {
            let a = start + len * b / bins;
            let z = (start + len * (b + 1) / bins).max(a + 1).min(end.max(a));
            let (mut lo, mut hi) = (0.0f32, 0.0f32);
            if a < z {
                lo = f32::MAX; hi = f32::MIN;
                for i in a..z {
                    lo = lo.min(self.l[i]).min(self.r[i]);
                    hi = hi.max(self.l[i]).max(self.r[i]);
                }
            }
            out.push((lo, hi));
        }
        out
    }

    /// convert to another sample rate (Kaiser-sinc, about −90 dB alias suppression)
    pub fn resampled(&self, to_sr: u32) -> Pcm {
        if to_sr == self.sr || to_sr == 0 || self.is_empty() { return self.clone(); }
        Pcm { sr: to_sr, l: resample(&self.l, self.sr, to_sr), r: resample(&self.r, self.sr, to_sr) }
    }
}

// ====================================================================================================================
// Dekodieren
// ====================================================================================================================

/// decode a file (WAV, AIFF, FLAC, MP3, OGG/Vorbis, AAC/M4A) → stereo, original sample rate
pub fn decode_file(path: &Path) -> Result<Pcm> {
    let bytes = std::fs::read(path).with_context(|| format!("Datei nicht lesbar: {}", path.display()))?;
    let ext = path.extension().and_then(|e| e.to_str()).map(|s| s.to_ascii_lowercase());
    decode_bytes(bytes, ext.as_deref())
}

/// decode a file and prepare it for the scene format (name = file name without extension if `name` is empty)
pub fn import_file(path: &Path, name: &str) -> Result<SampleData> {
    let pcm = decode_file(path)?;
    let nm = if name.is_empty() {
        path.file_stem().and_then(|s| s.to_str()).unwrap_or("Sample").to_string()
    } else { name.to_string() };
    Ok(pcm.to_sample_data(&nm))
}

/// decode bytes; `ext` is an optional hint about the format (e.g. "mp3")
pub fn decode_bytes(bytes: Vec<u8>, ext: Option<&str>) -> Result<Pcm> {
    use symphonia::core::audio::SampleBuffer;
    use symphonia::core::codecs::{DecoderOptions, CODEC_TYPE_NULL};
    use symphonia::core::errors::Error as SErr;
    use symphonia::core::formats::FormatOptions;
    use symphonia::core::io::MediaSourceStream;
    use symphonia::core::meta::MetadataOptions;
    use symphonia::core::probe::Hint;

    if bytes.is_empty() { bail!("Leere Datei"); }
    let mss = MediaSourceStream::new(Box::new(Cursor::new(bytes)), Default::default());
    let mut hint = Hint::new();
    if let Some(e) = ext { hint.with_extension(e); }
    let probed = symphonia::default::get_probe()
        .format(&hint, mss, &FormatOptions::default(), &MetadataOptions::default())
        .map_err(|e| anyhow!("Unbekanntes Audioformat: {e}"))?;
    let mut format = probed.format;
    let track = format
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
        .ok_or_else(|| anyhow!("Keine Audiospur gefunden"))?;
    let track_id = track.id;
    let mut sr = track.codec_params.sample_rate.unwrap_or(44100);
    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .map_err(|e| anyhow!("Codec nicht unterstützt: {e}"))?;

    let mut l: Vec<f32> = Vec::new();
    let mut r: Vec<f32> = Vec::new();
    let mut sbuf: Option<SampleBuffer<f32>> = None;
    let mut sbuf_cap = 0usize;
    let mut decode_errors = 0;
    loop {
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(SErr::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(SErr::ResetRequired) => break,
            Err(e) => { if l.is_empty() { return Err(anyhow!("Lesefehler: {e}")); } else { break; } }
        };
        if packet.track_id() != track_id { continue; }
        match decoder.decode(&packet) {
            Ok(buf) => {
                let spec = *buf.spec();
                sr = spec.rate;
                let ch = spec.channels.count().max(1);
                let cap = buf.capacity();
                if sbuf.is_none() || cap > sbuf_cap {
                    sbuf = Some(SampleBuffer::<f32>::new(cap as u64, spec));
                    sbuf_cap = cap;
                }
                let sb = sbuf.as_mut().unwrap();
                sb.copy_interleaved_ref(buf);
                let data = sb.samples();
                for fr in data.chunks_exact(ch) {
                    let (a, b) = match ch {
                        1 => (fr[0], fr[0]),
                        2 => (fr[0], fr[1]),
                        // multichannel: first two channels, the rest (centre, rear …) mixed in evenly at −6 dB
                        _ => {
                            let rest: f32 = fr[2..].iter().sum::<f32>() * 0.5 / (ch - 2) as f32;
                            (fr[0] + rest, fr[1] + rest)
                        }
                    };
                    l.push(a);
                    r.push(b);
                }
                if l.len() as f64 > MAX_SECONDS * sr as f64 { break; }
            }
            Err(SErr::DecodeError(_)) | Err(SErr::IoError(_)) => {
                // skip a damaged packet; give up after very many errors
                decode_errors += 1;
                if decode_errors > 200 && l.is_empty() { bail!("Dekodieren fehlgeschlagen"); }
            }
            Err(SErr::ResetRequired) => break,
            Err(e) => { if l.is_empty() { return Err(anyhow!("Dekodierfehler: {e}")); } else { break; } }
        }
    }
    if l.is_empty() { bail!("Die Datei enthält kein hörbares Audio"); }
    let max = (MAX_SECONDS * sr as f64) as usize;
    l.truncate(max);
    r.truncate(max);
    for x in l.iter_mut().chain(r.iter_mut()) { if !x.is_finite() { *x = 0.0; } }
    Ok(Pcm { sr, l, r })
}

// ====================================================================================================================
// resampling (Kaiser-sinc, polyphase table with linear interpolation between the phases)
// ====================================================================================================================

fn bessel_i0(x: f64) -> f64 {
    let mut sum = 1.0;
    let mut term = 1.0;
    let q = x * x / 4.0;
    for k in 1..60 {
        term *= q / (k * k) as f64;
        sum += term;
        if term < 1e-14 * sum { break; }
    }
    sum
}

/// conversion from `from` to `to` Hz
pub fn resample(input: &[f32], from: u32, to: u32) -> Vec<f32> {
    if from == to || input.is_empty() { return input.to_vec(); }
    let step = from as f64 / to as f64;
    let out_len = ((input.len() as f64) / step).round() as usize;
    resample_ratio(input, step, out_len)
}

/// general resampler: output frame j reads the input at position `j * step` (step > 1 = higher/shorter).
/// With step > 1 it is low-pass filtered beforehand (alias protection).
pub fn resample_ratio(input: &[f32], step: f64, out_len: usize) -> Vec<f32> {
    const ZEROS: f64 = 16.0;
    const PHASES: usize = 1024;
    const BETA: f64 = 9.0;
    if input.is_empty() || out_len == 0 { return vec![0.0; out_len]; }
    let fc = (1.0 / step).min(1.0) * 0.985;
    let half = (ZEROS / fc).ceil() as usize;
    let taps = half * 2;
    let i0b = bessel_i0(BETA);
    let mut table = vec![0.0f32; (PHASES + 1) * taps];
    for p in 0..=PHASES {
        let frac = p as f64 / PHASES as f64;
        let row = &mut table[p * taps..(p + 1) * taps];
        let mut sum = 0.0f64;
        let mut tmp = vec![0.0f64; taps];
        for k in 0..taps {
            let x = (k as f64 - (half as f64 - 1.0)) - frac;
            let u = x / half as f64;
            let w = if u.abs() >= 1.0 { 0.0 } else { bessel_i0(BETA * (1.0 - u * u).sqrt()) / i0b };
            let a = std::f64::consts::PI * fc * x;
            let s = if a.abs() < 1e-12 { 1.0 } else { a.sin() / a };
            let h = fc * s * w;
            tmp[k] = h;
            sum += h;
        }
        for k in 0..taps { row[k] = (tmp[k] / sum) as f32; }
    }
    let pad = half + 1;
    let mut padded = vec![0.0f32; input.len() + pad * 2 + 2];
    padded[pad..pad + input.len()].copy_from_slice(input);
    let mut out = Vec::with_capacity(out_len);
    for j in 0..out_len {
        let t = j as f64 * step;
        let i0 = t.floor() as isize;
        let frac = t - i0 as f64;
        let fp = frac * PHASES as f64;
        let p = (fp as usize).min(PHASES - 1);
        let ff = (fp - p as f64) as f32;
        let r0 = &table[p * taps..(p + 1) * taps];
        let r1 = &table[(p + 1) * taps..(p + 2) * taps];
        let base = (i0 - half as isize + 1 + pad as isize).max(0) as usize;
        let x = &padded[base..base + taps];
        let mut acc = 0.0f32;
        for k in 0..taps { acc += x[k] * (r0[k] + (r1[k] - r0[k]) * ff); }
        out.push(acc);
    }
    out
}

// ====================================================================================================================
// time stretch / pitch (WSOLA)
// ====================================================================================================================

/// time stretch without a pitch change: `ratio` > 1 makes it longer (slower), < 1 shorter. WSOLA with a Hann window of 40 ms.
pub fn time_stretch(p: &Pcm, ratio: f64) -> Pcm {
    let n = p.frames();
    let ratio = ratio.clamp(0.25, 4.0);
    if n < 512 || (ratio - 1.0).abs() < 1e-6 { return p.clone(); }
    let win = (((p.sr as f64 * 0.04) as usize) & !1).max(256);
    let hop_s = win / 2;
    let hop_a = hop_s as f64 / ratio;
    let tol = win / 4;
    const D: usize = 4;
    let out_len = (n as f64 * ratio).round() as usize;
    let hann: Vec<f32> = (0..win).map(|i| (0.5 - 0.5 * (2.0 * std::f64::consts::PI * i as f64 / win as f64).cos()) as f32).collect();
    // mono, decimated 4× (average) for the similarity search
    let dm: Vec<f32> = (0..n / D).map(|j| (0..D).map(|k| 0.5 * (p.l[j * D + k] + p.r[j * D + k])).sum::<f32>() / D as f32).collect();
    let tlen = (hop_s / D).max(8);
    let mut ol = vec![0.0f32; out_len + win];
    let mut or_ = vec![0.0f32; out_len + win];
    let mut ws = vec![0.0f32; out_len + win];
    let mut prev: isize = 0;
    let mut k = 0usize;
    while k * hop_s < out_len {
        let nominal = (k as f64 * hop_a).round() as isize;
        let chosen: isize = if k == 0 {
            0
        } else {
            let target = prev + hop_s as isize;
            let t0 = (target.max(0) as usize) / D;
            if t0 + tlen > dm.len() {
                nominal
            } else {
                let tpl = &dm[t0..t0 + tlen];
                let te: f32 = tpl.iter().map(|x| x * x).sum::<f32>() + 1e-9;
                let mut best = (f32::MIN, nominal);
                let lo = (nominal - tol as isize).max(0);
                let hi = nominal + tol as isize;
                let mut cand = lo - lo % D as isize;
                while cand <= hi {
                    let c0 = (cand.max(0) as usize) / D;
                    if c0 + tlen <= dm.len() {
                        let seg = &dm[c0..c0 + tlen];
                        let mut dot = 0.0f32;
                        let mut en = 1e-9f32;
                        for i in 0..tlen { dot += seg[i] * tpl[i]; en += seg[i] * seg[i]; }
                        let score = dot / (en * te).sqrt();
                        if score > best.0 { best = (score, cand); }
                    }
                    cand += D as isize;
                }
                best.1
            }
        };
        let o = k * hop_s;
        for i in 0..win {
            let ip = chosen + i as isize;
            let (a, b) = if ip >= 0 && (ip as usize) < n { (p.l[ip as usize], p.r[ip as usize]) } else { (0.0, 0.0) };
            ol[o + i] += a * hann[i];
            or_[o + i] += b * hann[i];
            ws[o + i] += hann[i];
        }
        prev = chosen;
        k += 1;
    }
    for i in 0..out_len {
        if ws[i] > 0.1 { ol[i] /= ws[i]; or_[i] /= ws[i]; }
    }
    ol.truncate(out_len);
    or_.truncate(out_len);
    Pcm { sr: p.sr, l: ol, r: or_ }
}

/// change the pitch by `semitones`, length stays (WSOLA stretch + resampling)
pub fn pitch_shift(p: &Pcm, semitones: f64) -> Pcm {
    if semitones.abs() < 1e-6 || p.frames() < 512 { return p.clone(); }
    let r = 2f64.powf(semitones / 12.0);
    let ts = time_stretch(p, r);
    let n = p.frames();
    Pcm { sr: p.sr, l: resample_ratio(&ts.l, r, n), r: resample_ratio(&ts.r, r, n) }
}

/// stretch to a target length in seconds (e.g. fit a loop to one bar)
pub fn fit_to_duration(p: &Pcm, seconds: f64) -> Pcm {
    if p.is_empty() || seconds <= 0.0 { return p.clone(); }
    time_stretch(p, seconds / p.seconds())
}

// ====================================================================================================================
// Transienten (Slicer)
// ====================================================================================================================

/// onset positions (frames), sorted by strength descending (at most `max`); minimum spacing 30 ms.
pub fn detect_onsets(p: &Pcm, max: usize) -> Vec<usize> {
    let n = p.frames();
    let hop = ((p.sr as f32 * 0.005) as usize).max(16);
    if n < hop * 8 { return vec![]; }
    let nb = n / hop;
    // envelope of the difference (emphasises highs/attacks)
    let mut env = vec![0.0f32; nb];
    for b in 0..nb {
        let mut e = 0.0f32;
        for i in b * hop..(b + 1) * hop {
            let m = 0.5 * (p.l[i] + p.r[i]);
            let prev = if i > 0 { 0.5 * (p.l[i - 1] + p.r[i - 1]) } else { 0.0 };
            let d = m - prev;
            e += d * d;
        }
        env[b] = (e / hop as f32).sqrt();
    }
    let mut flux = vec![0.0f32; nb];
    for b in 1..nb {
        let back = (b.saturating_sub(6)..b).map(|i| env[i]).fold(0.0f32, f32::max);
        flux[b] = (env[b] - back).max(0.0);
    }
    let fmax = flux.iter().cloned().fold(0.0f32, f32::max);
    if fmax <= 1e-9 { return vec![]; }
    let mut peaks: Vec<(f32, usize)> = (1..nb.saturating_sub(1))
        .filter(|&b| flux[b] > fmax * 0.02 && flux[b] >= flux[b - 1] && flux[b] > flux[b + 1])
        .map(|b| (flux[b], b))
        .collect();
    peaks.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    let min_gap = ((p.sr as f32 * 0.03) as usize / hop).max(1);
    let mut chosen: Vec<usize> = Vec::new();
    for (_, b) in peaks {
        if chosen.iter().all(|&c| c.abs_diff(b) >= min_gap) { chosen.push(b); }
        if chosen.len() >= max { break; }
    }
    chosen
        .into_iter()
        .map(|b| p.snap_to_zero_crossing(b * hop, hop))
        .collect()
}

// ====================================================================================================================
// sample of the bank
// ====================================================================================================================

/// prepared sample of the bank: engine sample rate, stereo, with onset positions for the slicer
#[derive(Debug, Clone)]
pub struct Sample {
    pub pcm: Pcm,
    /// onset positions in frames, sorted by strength descending (at most 32)
    pub onsets: Vec<u32>,
    /// sample rate of the source (before conversion)
    pub src_rate: u32,
}

impl Sample {
    pub fn from_pcm(pcm: &Pcm, target_sr: u32) -> Sample {
        let p = pcm.resampled(target_sr);
        let onsets = detect_onsets(&p, 32).into_iter().map(|x| x as u32).collect();
        Sample { pcm: p, onsets, src_rate: pcm.sr }
    }
    pub fn frames(&self) -> usize { self.pcm.frames() }

    /// boundaries of `n` parts in the range [lo, hi): `out[0..=n]`, ascending, `out[0] = lo`, `out[n] = hi`.
    /// `transient` = cut at onset positions (missing cuts are filled in by halving the largest gap).
    /// No memory allocation (suitable for the audio thread).
    pub fn slice_bounds(&self, lo: usize, hi: usize, n: usize, transient: bool, out: &mut [usize; MAX_SLICES + 1]) -> usize {
        let n = n.clamp(1, MAX_SLICES);
        let hi = hi.max(lo + 1);
        if !transient {
            for i in 0..=n { out[i] = lo + (hi - lo) * i / n; }
            return n;
        }
        let guard = (self.pcm.sr as usize / 50).max(1); // 20 ms distance from the edges
        let mut cuts = [0usize; MAX_SLICES + 1];
        let mut k = 0usize;
        for &o in &self.onsets {
            if k >= n - 1 { break; }
            let o = o as usize;
            if o > lo + guard && o + guard < hi { cuts[k] = o; k += 1; }
        }
        // missing cuts: halve the largest gap
        let mut all = [0usize; MAX_SLICES + 2];
        loop {
            all[0] = lo;
            let mut cnt = 1;
            let mut sorted = cuts;
            sorted[..k].sort_unstable();
            for i in 0..k { all[cnt] = sorted[i]; cnt += 1; }
            all[cnt] = hi;
            cnt += 1;
            if k >= n - 1 { for i in 0..cnt { out[i] = all[i]; } return n; }
            let (mut bi, mut bg) = (0, 0usize);
            for i in 0..cnt - 1 { let g = all[i + 1] - all[i]; if g > bg { bg = g; bi = i; } }
            cuts[k] = all[bi] + bg / 2;
            k += 1;
        }
    }
}

// ====================================================================================================================
// SampleBank
// ====================================================================================================================

struct BankMap { map: HashMap<String, Arc<Sample>> }

/// read access of the audio thread to the bank (valid as long as the value lives; fetch once per block)
pub struct Snapshot(Guard<Arc<BankMap>>);

impl Snapshot {
    /// sample by name: exact, otherwise `builtin:<name>`
    pub fn get(&self, name: &str) -> Option<&Sample> {
        let m = &self.0.map;
        if let Some(s) = m.get(name) { return Some(s); }
        // fallback without memory allocation: not possible via a fallback field only, hence linear search
        m.iter().find(|(k, _)| k.strip_prefix("builtin:") == Some(name)).map(|(_, v)| &**v)
    }
    /// resolve a puck reference; without a reference or with a missing sample the built-in default
    pub fn resolve(&self, name: Option<&str>, default_builtin: &str) -> Option<&Sample> {
        if let Some(n) = name { if let Some(s) = self.get(n) { return Some(s); } }
        self.get(default_builtin)
    }
    pub fn len(&self) -> usize { self.0.map.len() }
}

/// sample collection shared by the engine. The UI/loader thread writes, the audio thread reads lock-free.
pub struct SampleBank {
    sr: u32,
    cur: ArcSwap<BankMap>,
    /// versions that were just replaced stay alive here for a while, so that the audio thread never drops the last reference
    retired: Mutex<VecDeque<Arc<BankMap>>>,
    /// fingerprint of the samples loaded from the scene (to detect changes)
    prints: Mutex<HashMap<String, u64>>,
}

impl SampleBank {
    /// new bank for the sample rate of the engine; contains the built-in sounds (`builtin:clap`, `rim`, `tom`, `chime`, `kit`)
    pub fn new(sr: u32) -> Arc<SampleBank> {
        let mut map = HashMap::new();
        for id in BUILTIN_IDS {
            map.insert(format!("builtin:{id}"), Arc::new(Sample::from_pcm(&make_builtin(id, sr), sr)));
        }
        Arc::new(SampleBank {
            sr,
            cur: ArcSwap::from_pointee(BankMap { map }),
            retired: Mutex::new(VecDeque::new()),
            prints: Mutex::new(HashMap::new()),
        })
    }
    pub fn sample_rate(&self) -> u32 { self.sr }

    /// audio thread: fetch read access (once per block). On the first call per thread arc-swap creates a small
    /// thread storage once – so the engine calls `prime()` once when the stream starts.
    pub fn snapshot(&self) -> Snapshot { Snapshot(self.cur.load()) }
    /// call once in the audio thread before the first block (see `snapshot`)
    pub fn prime(&self) { let _ = self.snapshot(); }

    fn publish(&self, map: HashMap<String, Arc<Sample>>) {
        let old = self.cur.swap(Arc::new(BankMap { map }));
        let mut r = self.retired.lock();
        r.push_back(old);
        while r.len() > 4 { r.pop_front(); }
    }
    fn current_map(&self) -> HashMap<String, Arc<Sample>> { self.cur.load().map.clone() }

    /// insert or replace a custom sample (e.g. preview in the UI); it is converted to the engine rate
    pub fn insert(&self, name: &str, pcm: &Pcm) {
        let mut m = self.current_map();
        m.insert(name.to_string(), Arc::new(Sample::from_pcm(pcm, self.sr)));
        self.publish(m);
    }
    pub fn remove(&self, name: &str) {
        let mut m = self.current_map();
        if m.remove(name).is_some() { self.publish(m); }
        self.prints.lock().remove(name);
    }
    pub fn contains(&self, name: &str) -> bool { self.snapshot().get(name).is_some() }
    pub fn names(&self) -> Vec<String> {
        let mut v: Vec<String> = self.cur.load().map.keys().cloned().collect();
        v.sort();
        v
    }

    /// reconcile the bank with `scene.samples`: load and convert new/changed samples, delete removed ones,
    /// reuse unchanged ones, keep built-in sounds. Do not call in the audio thread.
    /// Returns the number of newly prepared samples.
    pub fn sync_scene(&self, scene: &Scene) -> usize {
        let mut prints = self.prints.lock();
        let old = self.current_map();
        let mut map: HashMap<String, Arc<Sample>> = old.iter().filter(|(k, _)| k.starts_with("builtin:")).map(|(k, v)| (k.clone(), v.clone())).collect();
        let mut new_prints = HashMap::new();
        let mut changed = 0;
        for (name, sd) in &scene.samples {
            let fp = fingerprint(sd);
            new_prints.insert(name.clone(), fp);
            match (prints.get(name), old.get(name)) {
                (Some(&p), Some(s)) if p == fp => { map.insert(name.clone(), s.clone()); }
                _ => {
                    map.insert(name.clone(), Arc::new(Sample::from_pcm(&Pcm::from_sample_data(sd), self.sr)));
                    changed += 1;
                }
            }
        }
        let removed = old.keys().any(|k| !k.starts_with("builtin:") && !scene.samples.contains_key(k));
        if changed > 0 || removed {
            self.publish(map);
        }
        *prints = new_prints;
        changed
    }
}

fn fingerprint(sd: &SampleData) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    let mut mix = |x: u64| { h ^= x; h = h.wrapping_mul(0x100000001b3); };
    mix(sd.sample_rate as u64);
    mix(sd.channels as u64);
    mix(sd.data.len() as u64);
    let stride = (sd.data.len() / (1 << 20)).max(1);
    let mut i = 0;
    while i < sd.data.len() { mix(sd.data[i].to_bits() as u64); i += stride; }
    h
}

// ====================================================================================================================
// built-in sounds (ported from samples.js)
// ====================================================================================================================

pub const BUILTIN_IDS: [&str; 5] = ["clap", "rim", "tom", "chime", "kit"];

/// kleiner deterministischer Zufall (mulberry32)
#[derive(Debug, Clone)]
pub struct Rng(pub u32);
impl Rng {
    pub fn new(seed: u32) -> Self { Rng(seed) }
    /// seed from puck ID and salt
    pub fn for_puck(id: u32, salt: u32) -> Self { Rng(id.wrapping_mul(0x85eb_ca6b) ^ salt ^ 0x9e37_79b9) }
    #[inline]
    pub fn next_f32(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(0x6d2b_79f5);
        let mut r = (self.0 ^ (self.0 >> 15)).wrapping_mul(self.0 | 1);
        r ^= r.wrapping_add((r ^ (r >> 7)).wrapping_mul(r | 61));
        ((r ^ (r >> 14)) as f64 / 4294967296.0) as f32
    }
    /// −1..1
    #[inline]
    pub fn bipolar(&mut self) -> f32 { self.next_f32() * 2.0 - 1.0 }
}

pub fn make_builtin(id: &str, sr: u32) -> Pcm {
    let seconds = match id { "clap" => 0.4, "rim" => 0.15, "tom" => 0.6, "chime" => 1.6, "kit" => 2.0, _ => 0.3 };
    let n = (sr as f64 * seconds) as usize;
    let tau = std::f64::consts::TAU;
    let srf = sr as f64;
    let mut d = vec![0.0f32; n];
    let (mut lp, mut hp, mut ph) = (0.0f64, 0.0f64, 0.0f64);
    let mut rng = Rng::new(0x5eed1234);
    let clap_env = |t: f64| {
        let mut e = 0.0;
        for k in [0.0, 0.012, 0.024] { if t >= k { e += (-(t - k) * 220.0).exp(); } }
        if t >= 0.036 { e += (-(t - 0.036) * 14.0).exp() * 0.9; }
        e
    };
    for i in 0..n {
        let t = i as f64 / srf;
        let nz = rng.bipolar() as f64;
        let y = match id {
            "kit" => {
                // eight hits of 0.25 s each: kick, snare, closed hat, open hat, clap, rim, tom, cymbal
                let slot = ((t / 0.25).floor() as usize).min(7);
                let u = t - slot as f64 * 0.25;
                let y = match slot {
                    0 => { ph += tau * (45.0 + 120.0 * (-u * 35.0).exp()) / srf; ph.sin() * (-u * 9.0).exp() }
                    1 => { ph += tau * 190.0 / srf; (nz * 0.8 + ph.sin() * 0.5) * (-u * 22.0).exp() }
                    2 | 3 | 7 => {
                        lp += (nz - lp) * 0.4;
                        (nz - lp) * (-u * match slot { 2 => 70.0, 3 => 14.0, _ => 8.0 }).exp()
                    }
                    4 => { lp += (nz - lp) * 0.55; lp * clap_env(u) * 0.8 }
                    5 => ((tau * 1700.0 * u).sin() * 0.5 + (tau * 820.0 * u).sin() * 0.5) * (-u * 70.0).exp() + nz * (-u * 300.0).exp() * 0.3,
                    _ => { ph += tau * (110.0 + 110.0 * (-u * 20.0).exp()) / srf; ph.sin() * (-u * 6.5).exp() }
                };
                if u < 0.0005 && slot > 0 { ph = 0.0; lp = 0.0; }
                y
            }
            "clap" => {
                lp += (nz - lp) * 0.55;
                hp += (lp - hp) * 0.05;
                (lp - hp) * clap_env(t)
            }
            "rim" => ((tau * 1700.0 * t).sin() * 0.5 + (tau * 820.0 * t).sin() * 0.5) * (-t * 70.0).exp() + nz * (-t * 300.0).exp() * 0.3,
            "tom" => { ph += tau * (110.0 + 110.0 * (-t * 20.0).exp()) / srf; ph.sin() * (-t * 6.5).exp() }
            _ => [(880.0, 1.0, 3.2), (1318.5, 0.6, 4.5), (2217.0, 0.35, 6.0), (3520.0, 0.2, 9.0)]
                .iter()
                .map(|&(f, a, dec)| (tau * f * t).sin() * a * (-t * dec).exp())
                .sum(),
        };
        d[i] = y as f32;
    }
    let pk = d.iter().fold(0.0f32, |m, x| m.max(x.abs()));
    if pk > 0.0 { for x in d.iter_mut() { *x *= 0.9 / pk; } }
    Pcm::mono(sr, d)
}

// ====================================================================================================================
// helpers for voices (suitable for the audio thread)
// ====================================================================================================================

/// Like `f64::clamp`, but never panics: with `lo > hi` (e.g. from rounded computed bounds) or NaN bounds `lo` wins.
/// Use it instead of `clamp` with computed bounds in audio code.
#[inline]
pub fn clamp_safe(x: f64, lo: f64, hi: f64) -> f64 {
    if lo.is_nan() { return if x.is_nan() { 0.0 } else { x }; }
    let hi = if hi.is_nan() || hi < lo { lo } else { hi };
    if x.is_nan() { lo } else { x.max(lo).min(hi) }
}

/// number from `ex` (number or boolean), otherwise the default
pub fn ex_f(p: &Puck, key: &str, def: f32) -> f32 {
    match p.ex.get(key) {
        Some(serde_json::Value::Number(n)) => n.as_f64().map(|x| x as f32).filter(|x| x.is_finite()).unwrap_or(def),
        Some(serde_json::Value::Bool(b)) => if *b { 1.0 } else { 0.0 },
        _ => def,
    }
}
pub fn ex_i(p: &Puck, key: &str, def: i32) -> i32 { ex_f(p, key, def as f32).round() as i32 }
pub fn ex_b(p: &Puck, key: &str, def: bool) -> bool { ex_f(p, key, if def { 1.0 } else { 0.0 }) >= 0.5 }

/// pitch offset in semitones from the note relative to the root note.
/// `mode`: 0 = never, 1 = automatic (MIDI play always, sequencer only with an explicitly set note degree), 2 = always.
pub fn key_offset(puck: &Puck, ev: &crate::api::NoteEvent, root: f32, mode: i32) -> f32 {
    let on = match mode {
        0 => false,
        2 => true,
        _ => match ev.step {
            None => true,
            Some(s) => puck.notes.as_ref().and_then(|n| n.get(s)).is_some_and(|x| x.is_some()),
        },
    };
    if on { (ev.note - root).clamp(-120.0, 120.0) } else { 0.0 }
}

/// Catmull-Rom interpolation at position `pos` (outside the buffer: silence)
#[inline]
pub fn cubic(buf: &[f32], pos: f64) -> f32 {
    if !pos.is_finite() { return 0.0; }
    let i = pos.floor();
    let f = (pos - i) as f32;
    // far outside the buffer: silence (and no overflow at `i + 2`; `as isize` saturates at huge values)
    if i < -4.0 || i > buf.len() as f64 + 4.0 { return 0.0; }
    let i = i as isize;
    let n = buf.len() as isize;
    let (y0, y1, y2, y3) = if i >= 1 && i + 2 < n {
        let u = i as usize;
        (buf[u - 1], buf[u], buf[u + 1], buf[u + 2])
    } else {
        let g = |k: isize| if k >= 0 && k < n { buf[k as usize] } else { 0.0 };
        (g(i - 1), g(i), g(i + 1), g(i + 2))
    };
    let c1 = 0.5 * (y2 - y0);
    let c2 = y0 - 2.5 * y1 + 2.0 * y2 - 0.5 * y3;
    let c3 = 0.5 * (y3 - y0) + 1.5 * (y1 - y2);
    ((c3 * f + c2) * f + c1) * f + y1
}

/// Gleichleistungs-Balance: pan −1..1 → (links, rechts)
#[inline]
pub fn pan_gains(pan: f32) -> (f32, f32) {
    let a = (pan.clamp(-1.0, 1.0) + 1.0) * std::f32::consts::FRAC_PI_4;
    // at centre 1.0/1.0 (a stereo sample stays unchanged), equal-power towards the edges
    (a.cos() * std::f32::consts::SQRT_2, a.sin() * std::f32::consts::SQRT_2)
}

/// envelope in seconds (A, D, sustain level S, R)
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AdsrTimes { pub a: f32, pub d: f32, pub s: f32, pub r: f32 }
impl AdsrTimes {
    /// default for samples: short onset protection, full level, short fade-out
    pub const DEFAULT: AdsrTimes = AdsrTimes { a: 0.001, d: 0.05, s: 1.0, r: 0.015 };
    /// normalised values 0..1 as in the HTML version (A 2–400 ms, D 30 ms–1.2 s, R 30 ms–1.5 s)
    pub fn from_env(e: &Env) -> Self {
        let m = |t: f32, lo: f32, hi: f32| lo * (hi / lo).powf(t.clamp(0.0, 1.0));
        AdsrTimes { a: m(e.a, 0.002, 0.4), d: m(e.d, 0.03, 1.2), s: e.s.clamp(0.0, 1.0), r: m(e.r, 0.03, 1.5) }
    }
    pub fn from_puck(p: &Puck) -> Self { p.env.as_ref().map_or(Self::DEFAULT, Self::from_env) }
}

/// ADSR with linear rise and exponential decay (per sample, without memory allocation)
#[derive(Debug, Clone, Copy)]
pub struct Adsr { stage: u8, lvl: f32, a_inc: f32, d_coef: f32, sus: f32, r_coef: f32 }
impl Default for Adsr { fn default() -> Self { Adsr { stage: 0, lvl: 0.0, a_inc: 1.0, d_coef: 0.01, sus: 1.0, r_coef: 0.01 } } }
impl Adsr {
    pub fn trigger(&mut self, t: &AdsrTimes, sr: f32) {
        self.a_inc = 1.0 / (t.a.max(0.0005) * sr);
        self.d_coef = 1.0 - (-4.6 / (t.d.max(0.001) * sr)).exp();
        self.r_coef = 1.0 - (-6.9 / (t.r.max(0.0005) * sr)).exp();
        self.sus = t.s;
        self.lvl = 0.0;
        self.stage = 1;
    }
    pub fn release(&mut self, r_secs: f32, sr: f32) {
        if self.stage == 0 || self.stage == 3 { return; }
        self.r_coef = 1.0 - (-6.9 / (r_secs.max(0.0005) * sr)).exp();
        self.stage = 3;
    }
    /// fade out with the envelope release time (only if not already in the release)
    pub fn release_default(&mut self) { if self.stage != 0 && self.stage != 3 { self.stage = 3; } }
    pub fn is_releasing(&self) -> bool { self.stage == 3 }
    pub fn idle(&self) -> bool { self.stage == 0 }
    pub fn level(&self) -> f32 { self.lvl }
    #[inline]
    pub fn tick(&mut self) -> f32 {
        match self.stage {
            1 => { self.lvl += self.a_inc; if self.lvl >= 1.0 { self.lvl = 1.0; self.stage = 2; } }
            2 => { self.lvl += (self.sus - self.lvl) * self.d_coef; }
            3 => { self.lvl -= self.lvl * self.r_coef; if self.lvl < 1e-4 { self.lvl = 0.0; self.stage = 0; } }
            _ => {}
        }
        self.lvl
    }
}

/// job for the voice pool
#[derive(Debug, Clone, Copy)]
pub struct PlayCfg {
    /// Playback range in frames (bank sample rate)
    pub lo: f64,
    pub hi: f64,
    /// loop (frames); effective only with `looping`
    pub loop_lo: f64,
    pub loop_hi: f64,
    pub looping: bool,
    pub pingpong: bool,
    pub reverse: bool,
    /// read speed (1.0 = original, already multiplied by the bank/engine rate ratio)
    pub rate: f64,
    pub gain: f32,
    pub pan: f32,
    pub times: AdsrTimes,
    /// hold time in frames from the start, then release; None = until the end or note-off
    pub gate_frames: Option<usize>,
    /// start delay within the block
    pub delay: usize,
    /// identifier (note/slice) for note-off
    pub key: i32,
    /// crossfade length at the loop end in frames
    pub xfade: f64,
    /// fade out previous voices (monophonic)
    pub choke: bool,
}
impl PlayCfg {
    pub fn simple(lo: f64, hi: f64, rate: f64) -> PlayCfg {
        PlayCfg { lo, hi, loop_lo: lo, loop_hi: hi, looping: false, pingpong: false, reverse: false, rate, gain: 1.0, pan: 0.0,
            times: AdsrTimes::DEFAULT, gate_frames: None, delay: 0, key: i32::MIN, xfade: 0.0, choke: false }
    }
}

#[derive(Debug, Clone, Copy)]
struct Player {
    on: bool,
    delay: usize,
    pos: f64,
    rate: f64,
    fwd: bool,
    lo: f64,
    hi: f64,
    loop_lo: f64,
    loop_hi: f64,
    looping: bool,
    pingpong: bool,
    xf: f64,
    gain: f32,
    pl: f32,
    pr: f32,
    env: Adsr,
    release_secs: f32,
    gate_left: i64,
    key: i32,
    age: u64,
    fade_n: f64,
}
impl Player {
    const OFF: Player = Player {
        on: false, delay: 0, pos: 0.0, rate: 1.0, fwd: true, lo: 0.0, hi: 0.0, loop_lo: 0.0, loop_hi: 0.0, looping: false, pingpong: false,
        xf: 0.0, gain: 1.0, pl: 1.0, pr: 1.0,
        env: Adsr { stage: 0, lvl: 0.0, a_inc: 1.0, d_coef: 0.01, sus: 1.0, r_coef: 0.01 },
        release_secs: 0.015, gate_left: -1, key: i32::MIN, age: 0, fade_n: 64.0,
    };
}

/// fixed pool of playback voices (stereo, Hermite interpolation, ADSR, loops with crossfade, reverse, ping-pong).
/// All memory is reserved on creation.
pub struct PlayerPool {
    sr: f32,
    voices: Vec<Player>,
    counter: u64,
    /// pitch bend (channel and per note): multiplies the read speed
    bus: crate::modbus::ModBus,
}

impl PlayerPool {
    pub fn new(n: usize, sr: f32) -> Self { PlayerPool { sr, voices: vec![Player::OFF; n.max(1)], counter: 0, bus: crate::modbus::ModBus::new() } }
    pub fn active(&self) -> bool { self.voices.iter().any(|v| v.on) }
    pub fn active_count(&self) -> usize { self.voices.iter().filter(|v| v.on).count() }
    pub fn silence(&mut self) { for v in self.voices.iter_mut() { v.on = false; v.env = Adsr::default(); } self.bus.clear_keyed(); }
    /// play expression (pitch bend in semitones; pressure/slide are not evaluated by sample voices). `key` = note/identifier of the voice.
    pub fn modulate(&mut self, key: Option<f32>, kind: crate::api::ModKind, value: f32) {
        let idle = !self.active();
        self.bus.set(key, kind, value);
        if idle { self.bus.snap(); }
    }
    /// current (smoothed) bend of the voices with this identifier in semitones
    pub fn bend_semis(&self, key: Option<f32>) -> f32 { self.bus.semis_opt(key) }

    /// start a voice (takes a free voice, otherwise the quietest)
    pub fn start(&mut self, c: &PlayCfg) {
        if c.choke {
            for v in self.voices.iter_mut().filter(|v| v.on) { v.env.release(0.006, self.sr); }
        }
        let idx = match self.voices.iter().position(|v| !v.on) {
            Some(i) => i,
            None => (0..self.voices.len())
                .min_by(|&a, &b| {
                    let (va, vb) = (&self.voices[a], &self.voices[b]);
                    let ka = (if va.env.is_releasing() { 0 } else { 1 }, va.env.level());
                    let kb = (if vb.env.is_releasing() { 0 } else { 1 }, vb.env.level());
                    ka.partial_cmp(&kb).unwrap_or(std::cmp::Ordering::Equal)
                })
                .unwrap_or(0),
        };
        self.counter += 1;
        let (pl, pr) = pan_gains(c.pan);
        let lo = c.lo.max(0.0);
        let hi = c.hi.max(lo + 1.0);
        let span = c.loop_hi - c.loop_lo;
        let looping = c.looping && span >= 4.0;
        let mut v = Player::OFF;
        v.on = true;
        v.delay = c.delay;
        v.rate = c.rate.max(1e-4);
        v.fwd = !c.reverse;
        v.pos = if c.reverse { hi - 1.0 } else { lo };
        v.lo = lo;
        v.hi = hi;
        v.loop_lo = c.loop_lo;
        v.loop_hi = c.loop_hi;
        v.looping = looping;
        v.pingpong = looping && c.pingpong;
        v.xf = if looping && !c.pingpong && !c.reverse { c.xfade.min(c.loop_lo).min(span * 0.5).max(0.0) } else { 0.0 };
        v.gain = c.gain;
        v.pl = pl;
        v.pr = pr;
        v.env.trigger(&c.times, self.sr);
        v.release_secs = c.times.r;
        v.gate_left = c.gate_frames.map_or(-1, |g| g as i64);
        v.key = c.key;
        v.age = self.counter;
        v.fade_n = (self.sr as f64 * 0.0015).max(8.0);
        self.voices[idx] = v;
    }

    /// note-off for all voices with this identifier after `delay` frames
    pub fn release_key(&mut self, key: i32, delay: usize) {
        for v in self.voices.iter_mut().filter(|v| v.on && v.key == key) {
            let d = delay as i64;
            if v.gate_left < 0 || d < v.gate_left { v.gate_left = d; }
        }
    }
    pub fn release_all(&mut self, delay: usize) {
        for v in self.voices.iter_mut().filter(|v| v.on) { let d = delay as i64; if v.gate_left < 0 || d < v.gate_left { v.gate_left = d; } }
    }
    /// fade out all voices quickly (the source has no sample any more or similar)
    pub fn fast_release_all(&mut self) { for v in self.voices.iter_mut().filter(|v| v.on) { v.env.release(0.005, self.sr); } }

    /// Block rendern: addiert in `l`/`r`
    pub fn render(&mut self, s: &Sample, l: &mut [f32], r: &mut [f32]) {
        let (sl, srr) = (&s.pcm.l[..], &s.pcm.r[..]);
        let sr = self.sr;
        let n = l.len().min(r.len());
        self.bus.advance(n, sr);
        for v in self.voices.iter_mut().filter(|v| v.on) {
            let span = v.loop_hi - v.loop_lo;
            let step = if self.bus.bending() { v.rate * self.bus.ratio(v.key as f32) as f64 } else { v.rate };
            for i in 0..n {
                if v.delay > 0 { v.delay -= 1; continue; }
                if v.gate_left >= 0 {
                    if v.gate_left == 0 { let rs = v.release_secs; v.env.release(rs, sr); v.gate_left = -1; } else { v.gate_left -= 1; }
                }
                let e = v.env.tick();
                if v.env.idle() { v.on = false; break; }
                let (mut yl, mut yr) = (cubic(sl, v.pos), cubic(srr, v.pos));
                if v.xf > 0.0 && v.fwd {
                    let d = v.loop_hi - v.pos;
                    if d < v.xf {
                        let t = (1.0 - d / v.xf) as f32;
                        let p2 = v.pos - span;
                        yl = yl * (1.0 - t) + cubic(sl, p2) * t;
                        yr = yr * (1.0 - t) + cubic(srr, p2) * t;
                    }
                }
                let mut g = v.gain * e;
                if !v.looping {
                    let rem = if v.fwd { v.hi - v.pos } else { v.pos - v.lo };
                    if rem < v.fade_n { g *= (rem / v.fade_n).max(0.0) as f32; }
                }
                l[i] += yl * g * v.pl;
                r[i] += yr * g * v.pr;
                // weiter
                if v.fwd { v.pos += step; } else { v.pos -= step; }
                if v.looping {
                    if v.pingpong {
                        if v.pos >= v.loop_hi { v.pos = 2.0 * v.loop_hi - v.pos; v.fwd = false; }
                        else if v.pos < v.loop_lo { v.pos = 2.0 * v.loop_lo - v.pos; v.fwd = true; }
                    } else if v.fwd {
                        if v.pos >= v.loop_hi { v.pos -= span; }
                    } else if v.pos < v.loop_lo {
                        v.pos += span;
                    }
                } else if (v.fwd && v.pos >= v.hi) || (!v.fwd && v.pos <= v.lo) {
                    v.on = false;
                    break;
                }
            }
        }
    }
}

// ====================================================================================================================
// Tests
// ====================================================================================================================
#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// create a WAV file in memory: 16-bit PCM, 24-bit PCM or 32-bit float
    pub fn make_wav(sr: u32, channels: u16, frames: &[Vec<f32>], bits: u16, float: bool) -> Vec<u8> {
        let n = frames[0].len();
        let bytes_per = (bits / 8) as usize;
        let data_len = n * channels as usize * bytes_per;
        let mut w = Vec::new();
        w.extend_from_slice(b"RIFF");
        w.extend_from_slice(&((36 + data_len) as u32).to_le_bytes());
        w.extend_from_slice(b"WAVEfmt ");
        w.extend_from_slice(&16u32.to_le_bytes());
        w.extend_from_slice(&(if float { 3u16 } else { 1u16 }).to_le_bytes());
        w.extend_from_slice(&channels.to_le_bytes());
        w.extend_from_slice(&sr.to_le_bytes());
        w.extend_from_slice(&(sr * channels as u32 * bytes_per as u32).to_le_bytes());
        w.extend_from_slice(&(channels * bytes_per as u16).to_le_bytes());
        w.extend_from_slice(&bits.to_le_bytes());
        w.extend_from_slice(b"data");
        w.extend_from_slice(&(data_len as u32).to_le_bytes());
        for i in 0..n {
            for c in 0..channels as usize {
                let x = frames[c][i];
                match (bits, float) {
                    (16, false) => w.extend_from_slice(&((x * 32767.0).round() as i16).to_le_bytes()),
                    (24, false) => { let v = (x * 8388607.0).round() as i32; w.extend_from_slice(&v.to_le_bytes()[..3]); }
                    (32, true) => w.extend_from_slice(&x.to_le_bytes()),
                    _ => panic!("nicht unterstützt"),
                }
            }
        }
        w
    }
    pub fn sine(sr: u32, hz: f64, secs: f64, amp: f32) -> Vec<f32> {
        (0..(sr as f64 * secs) as usize).map(|i| (amp as f64 * (std::f64::consts::TAU * hz * i as f64 / sr as f64).sin()) as f32).collect()
    }
    /// frequency via zero crossings (ascending) in the middle range
    pub fn est_freq(x: &[f32], sr: u32) -> f64 {
        let a = x.len() / 4;
        let b = x.len() * 3 / 4;
        let mut first = None;
        let mut last = 0usize;
        let mut cnt = 0usize;
        for i in a..b {
            if x[i - 1] <= 0.0 && x[i] > 0.0 {
                // linear interpolation for fractions
                let frac = -x[i - 1] / (x[i] - x[i - 1]);
                let pos = i as f64 - 1.0 + frac as f64;
                if first.is_none() { first = Some(pos); }
                last = i;
                cnt += 1;
                let _ = pos;
            }
        }
        let f0 = first.unwrap();
        let li = last;
        let frac = -x[li - 1] / (x[li] - x[li - 1]);
        let lpos = li as f64 - 1.0 + frac as f64;
        (cnt - 1) as f64 * sr as f64 / (lpos - f0)
    }

    #[test]
    fn decode_wav16_mono() {
        let s = sine(22050, 440.0, 0.5, 0.5);
        let wav = make_wav(22050, 1, &[s.clone()], 16, false);
        let p = decode_bytes(wav, Some("wav")).unwrap();
        assert_eq!(p.sr, 22050);
        assert_eq!(p.frames(), s.len());
        assert!(p.is_dual_mono());
        let err = p.l.iter().zip(&s).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
        assert!(err < 1e-3, "err {err}");
    }
    #[test]
    fn decode_wav24_stereo() {
        let l = sine(44100, 300.0, 0.2, 0.4);
        let r = sine(44100, 500.0, 0.2, 0.3);
        let p = decode_bytes(make_wav(44100, 2, &[l.clone(), r.clone()], 24, false), None).unwrap();
        assert_eq!(p.frames(), l.len());
        assert!(!p.is_dual_mono());
        for i in (0..l.len()).step_by(97) { assert!((p.l[i] - l[i]).abs() < 1e-5 && (p.r[i] - r[i]).abs() < 1e-5); }
    }
    #[test]
    fn decode_wav_float() {
        let s = sine(48000, 1000.0, 0.1, 0.9);
        let p = decode_bytes(make_wav(48000, 1, &[s.clone()], 32, true), Some("wav")).unwrap();
        assert_eq!(p.sr, 48000);
        for i in 0..s.len() { assert!((p.l[i] - s[i]).abs() < 1e-6); }
    }
    #[test]
    fn decode_garbage_errors() {
        assert!(decode_bytes(vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16], None).is_err());
        assert!(decode_bytes(vec![], None).is_err());
        assert!(decode_file(Path::new("/nonexistent/x.wav")).is_err());
    }
    #[test]
    fn sample_data_roundtrip() {
        let p = Pcm::new(44100, sine(44100, 220.0, 0.05, 0.5), sine(44100, 330.0, 0.05, 0.5));
        let sd = p.to_sample_data("x");
        assert_eq!(sd.channels, 2);
        assert_eq!(Pcm::from_sample_data(&sd), p);
        let m = Pcm::mono(8000, vec![0.1, 0.2, 0.3]);
        let sd = m.to_sample_data("m");
        assert_eq!(sd.channels, 1);
        assert_eq!(Pcm::from_sample_data(&sd), m);
    }

    #[test]
    fn resample_accuracy_up_and_down() {
        for (from, to) in [(44100u32, 48000u32), (48000, 44100), (22050, 48000), (96000, 48000), (44100, 44100)] {
            let hz = 1000.0;
            let src = sine(from, hz, 0.5, 0.8);
            let out = resample(&src, from, to);
            let expect = (src.len() as f64 * to as f64 / from as f64).round() as usize;
            assert_eq!(out.len(), expect);
            // comparison with an ideal sine oscillation (leave out a 5 ms margin)
            let skip = (to as f64 * 0.02) as usize;
            let mut max_err = 0.0f64;
            for i in skip..out.len() - skip {
                let ideal = 0.8 * (std::f64::consts::TAU * hz * i as f64 / to as f64).sin();
                max_err = max_err.max((out[i] as f64 - ideal).abs());
            }
            assert!(max_err < 2e-3, "{from}->{to}: Fehler {max_err}");
        }
    }
    #[test]
    fn resample_downsample_removes_alias() {
        // 30 kHz at 96 kHz → after conversion to 48 kHz (Nyquist 24 kHz) it must be strongly attenuated
        let src = sine(96000, 30000.0, 0.3, 0.8);
        let out = resample(&src, 96000, 48000);
        let rms = (out[2000..out.len() - 2000].iter().map(|x| (*x as f64).powi(2)).sum::<f64>() / (out.len() - 4000) as f64).sqrt();
        assert!(rms < 0.8 * std::f64::consts::FRAC_1_SQRT_2 * 0.01, "rms {rms}");
    }

    #[test]
    fn edit_ops() {
        let mut p = Pcm::mono(1000, vec![0.0, 0.0, 0.1, 0.5, -0.25, 0.0, 0.0, 0.0]);
        let (s, e) = p.silence_bounds(-40.0, 0.0).unwrap();
        assert_eq!((s, e), (2, 5));
        p.trim_silence(-40.0, 0.0);
        assert_eq!(p.frames(), 3);
        let g = p.normalize(0.0);
        assert!((g - 2.0).abs() < 1e-5 && (p.peak() - 1.0).abs() < 1e-5);
        assert!(Pcm::silence(1000, 10).silence_bounds(-60.0, 0.0).is_none());
        let mut q = Pcm::mono(1000, vec![1.0; 100]);
        q.fade_in(10);
        q.fade_out(10);
        assert_eq!(q.l[0], 0.0);
        assert!((q.l[50] - 1.0).abs() < 1e-6);
        assert!(q.l[99] < 0.2);
    }
    #[test]
    fn waveform_preview() {
        let mut v = vec![0.0f32; 1000];
        v[250] = 0.8;
        v[750] = -0.6;
        let p = Pcm::mono(1000, v);
        let w = p.waveform_peaks(4);
        assert_eq!(w.len(), 4);
        assert!((w[1].1 - 0.8).abs() < 1e-6 && (w[3].0 + 0.6).abs() < 1e-6);
        assert_eq!(w[0], (0.0, 0.0));
        let z = p.waveform_peaks_range(200, 300, 10);
        assert_eq!(z.len(), 10);
        assert!(z.iter().any(|x| x.1 > 0.79));
        assert_eq!(Pcm::default().waveform_peaks(3).len(), 3);
    }
    #[test]
    fn loop_points_of_periodic_signal() {
        let p = Pcm::mono(44100, sine(44100, 441.0, 1.0, 0.7)); // Period exactly 100 frames
        let (s, e) = p.find_loop().expect("Schleife");
        assert!(e > s + 4000);
        assert_eq!((e - s) % 100, 0, "Schleifenlänge {} nicht Vielfaches der Periode", e - s);
        let z = p.snap_to_zero_crossing(1234, 60);
        assert!(p.l[z - 1] <= 0.0 && p.l[z] > 0.0);
    }

    #[test]
    fn stretch_keeps_pitch_and_scales_length() {
        let p = Pcm::mono(44100, sine(44100, 440.0, 1.0, 0.6));
        let s = time_stretch(&p, 2.0);
        assert!((s.frames() as i64 - 88200).abs() <= 1);
        let f = est_freq(&s.l, 44100);
        assert!((f - 440.0).abs() < 440.0 * 0.03, "f {f}");
        let c = time_stretch(&p, 0.5);
        assert!((c.frames() as i64 - 22050).abs() <= 1);
        assert!((est_freq(&c.l, 44100) - 440.0).abs() < 440.0 * 0.03);
        assert!(s.l.iter().all(|x| x.is_finite()));
    }
    #[test]
    fn pitch_shift_octave_up_keeps_length() {
        let p = Pcm::mono(44100, sine(44100, 440.0, 1.0, 0.6));
        let s = pitch_shift(&p, 12.0);
        assert!((s.frames() as i64 - p.frames() as i64).abs() <= 2);
        let f = est_freq(&s.l, 44100);
        assert!((f - 880.0).abs() < 880.0 * 0.03, "f {f}");
        let d = pitch_shift(&p, -5.0);
        let fd = est_freq(&d.l, 44100);
        let expect = 440.0 * 2f64.powf(-5.0 / 12.0);
        assert!((fd - expect).abs() < expect * 0.03, "fd {fd}");
    }

    pub fn click_train(sr: u32, positions: &[f64], total: f64) -> Pcm {
        let mut v = vec![0.0f32; (sr as f64 * total) as usize];
        let mut rng = Rng::new(7);
        for &pos in positions {
            let s = (pos * sr as f64) as usize;
            for k in 0..(sr as usize / 20) {
                if s + k < v.len() { v[s + k] += rng.bipolar() * (-(k as f32) / (sr as f32 * 0.008)).exp(); }
            }
        }
        Pcm::mono(sr, v)
    }
    #[test]
    fn slice_positions_equal_and_transient() {
        let positions = [0.0, 0.25, 0.5, 0.75];
        let p = click_train(44100, &positions, 1.0);
        let s = Sample::from_pcm(&p, 44100);
        let mut b = [0usize; MAX_SLICES + 1];
        let n = s.slice_bounds(0, s.frames(), 4, false, &mut b);
        assert_eq!(n, 4);
        assert_eq!(&b[..5], &[0, 11025, 22050, 33075, 44100]);
        let n = s.slice_bounds(0, s.frames(), 4, true, &mut b);
        assert_eq!(n, 4);
        for (i, &pos) in positions.iter().enumerate().skip(1) {
            let want = (pos * 44100.0) as i64;
            assert!((b[i] as i64 - want).abs() < 441 * 2, "Schnitt {i}: {} statt {want}", b[i]);
        }
        assert_eq!((b[0], b[4]), (0, 44100));
        // more parts than onsets: filled up, ascending
        let n = s.slice_bounds(0, s.frames(), 7, true, &mut b);
        assert_eq!(n, 7);
        for i in 0..7 { assert!(b[i] < b[i + 1]); }
    }

    #[test]
    fn builtin_samples_are_sane() {
        for id in BUILTIN_IDS {
            let p = make_builtin(id, 48000);
            assert!(p.frames() > 1000 && p.peak() > 0.5 && p.peak() <= 0.91, "{id}");
            assert!(p.l.iter().all(|x| x.is_finite()));
        }
        assert_eq!(make_builtin("kit", 48000), make_builtin("kit", 48000)); // deterministisch
    }

    #[test]
    fn bank_sync_scene() {
        let bank = SampleBank::new(48000);
        assert!(bank.contains("builtin:clap") && bank.contains("clap"));
        let mut scene = Scene::default();
        let src = Pcm::mono(24000, sine(24000, 500.0, 0.5, 0.5));
        scene.samples.insert("mein".into(), src.to_sample_data("mein"));
        assert_eq!(bank.sync_scene(&scene), 1);
        {
            let snap = bank.snapshot();
            let s = snap.get("mein").unwrap();
            assert_eq!(s.pcm.sr, 48000);
            assert_eq!(s.src_rate, 24000);
            assert_eq!(s.pcm.frames(), 24000);
            assert!(snap.resolve(Some("fehlt"), "kit").is_some());
            assert!(snap.resolve(None, "clap").is_some());
        }
        assert_eq!(bank.sync_scene(&scene), 0); // unchanged
        scene.samples.clear();
        bank.sync_scene(&scene);
        assert!(!bank.contains("mein"));
        assert!(bank.contains("kit"));
        // an old snapshot stays valid, even after new publications
        let old = bank.snapshot();
        for i in 0..8 { bank.insert(&format!("x{i}"), &src); }
        assert!(old.get("kit").is_some());
    }

    #[test]
    fn unshareable_helpers() {
        assert!(is_unshareable_puck_type("sample") && is_unshareable_puck_type("vst"));
        assert!(!is_unshareable_puck_type("kick") && !is_unshareable_puck_type("granular"));
        let mut s = Scene::default();
        assert!(!scene_has_unshareable(&s));
        s.add_puck("vst", 0.0, 0.0);
        assert!(scene_has_unshareable(&s));
    }

    #[test]
    fn player_pool_plays_and_ends() {
        let s = Sample::from_pcm(&Pcm::mono(48000, vec![0.5; 4800]), 48000);
        let mut pool = PlayerPool::new(4, 48000.0);
        pool.start(&PlayCfg::simple(0.0, 4800.0, 1.0));
        let (mut l, mut r) = (vec![0.0; 512], vec![0.0; 512]);
        pool.render(&s, &mut l, &mut r);
        assert!(l[100] > 0.4 && (l[100] - r[100]).abs() < 1e-6);
        for _ in 0..10 { pool.render(&s, &mut l, &mut r); }
        assert!(!pool.active());
        // delay
        pool.start(&PlayCfg { delay: 200, ..PlayCfg::simple(0.0, 4800.0, 1.0) });
        let (mut l, mut r) = (vec![0.0; 512], vec![0.0; 512]);
        pool.render(&s, &mut l, &mut r);
        assert_eq!(l[199], 0.0);
        assert!(l[300] > 0.1);
        pool.silence();
        assert!(!pool.active());
    }
}
