//! Audio device (cpal) and the UI's control handle. API contract: do not change signatures without agreement;
//! extensions only additive.
//!
//! Flow: `AudioDevice::start` picks host/device/format, creates the `Synth` (sample rate = the device's) and starts the
//! stream. The audio callback renders in chunks via `Synth::process` (no allocation, no lock except a
//! `try_lock` that is only ever held while the device restarts). Errors and device-gone end up as `EngineEvent`
//! at the UI; `AudioDevice::tick` then restarts on request.
use crate::engine::{self, EngineEvent, Factories, Shared, Synth};
use anyhow::{anyhow, bail, Context, Result};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, SizedSample};
use parking_lot::Mutex;
use pt_core::{PuckId, Scene};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct AudioSettings {
    /// None = system default
    pub host: Option<String>,
    pub device: Option<String>,
    pub sample_rate: Option<u32>,
    /// Buffer size in frames (None = device default)
    pub buffer: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceInfo { pub host: String, pub name: String, pub is_default: bool, pub sample_rates: Vec<u32>, pub channels: u16 }

const COMMON_RATES: [u32; 7] = [22050, 44100, 48000, 88200, 96000, 176400, 192000];

/// Names of the available hosts (WASAPI, CoreAudio, ALSA, JACK …)
pub fn list_hosts() -> Vec<String> { cpal::available_hosts().iter().map(|h| h.name().to_string()).collect() }

fn host_by_name(name: Option<&str>) -> Result<cpal::Host> {
    match name {
        None => Ok(cpal::default_host()),
        Some(n) => {
            let id = cpal::available_hosts().into_iter().find(|h| h.name().eq_ignore_ascii_case(n)).ok_or_else(|| anyhow!("Audio-Host „{n}“ gibt es auf diesem System nicht"))?;
            cpal::host_from_id(id).map_err(|e| anyhow!("Audio-Host „{n}“ lässt sich nicht öffnen: {e}"))
        }
    }
}

/// All output devices of all hosts (empty if there are none – no crash even without a sound card)
pub fn list_output_devices() -> Vec<DeviceInfo> {
    let mut out = Vec::new();
    for hid in cpal::available_hosts() {
        let Ok(host) = cpal::host_from_id(hid) else { continue };
        let def = host.default_output_device().and_then(|d| d.name().ok());
        let Ok(devs) = host.output_devices() else { continue };
        for d in devs {
            let Ok(name) = d.name() else { continue };
            let mut rates = Vec::new();
            let mut ch = 0u16;
            if let Ok(cfgs) = d.supported_output_configs() {
                for c in cfgs {
                    ch = ch.max(c.channels());
                    for r in COMMON_RATES { if r >= c.min_sample_rate().0 && r <= c.max_sample_rate().0 && !rates.contains(&r) { rates.push(r); } }
                }
            }
            rates.sort();
            out.push(DeviceInfo { host: hid.name().to_string(), is_default: def.as_deref() == Some(name.as_str()), name, sample_rates: rates, channels: ch });
        }
    }
    out
}

/// Level, written live by the audio thread (read atomically)
#[derive(Debug, Clone, Copy, Default)]
pub struct Meters { pub peak_l: f32, pub peak_r: f32, pub rms_l: f32, pub rms_r: f32, pub lufs_short: f32, pub cpu: f32, pub xruns: u32 }

/// Sequencer position
#[derive(Debug, Clone, Copy, Default)]
pub struct Position { pub playing: bool, pub bar: i64, pub step: i64, pub bpm: f32 }

/// What the UI controls. Cloneable, thread-safe. No method blocks.
#[derive(Clone)]
pub struct EngineHandle { pub(crate) inner: Arc<engine::Shared> }

/// Owns the cpal stream; when dropped, the output goes silent.
pub struct AudioDevice {
    stream: Option<cpal::Stream>,
    synth: Arc<Mutex<Synth>>,
    shared: Arc<Shared>,
    settings: AudioSettings,
    lost: Arc<AtomicBool>,
    pub device_name: String,
    pub host_name: String,
    sample_rate: u32,
    buffer: Option<u32>,
}

struct Chosen { device: cpal::Device, cfg: cpal::StreamConfig, fmt: SampleFormat, name: String, host: String, buffer: Option<u32> }

/// Best configuration: first sample format and channels (f32 before i16 before u16, stereo first), then the sample rate **closest to the request**.
/// (Android reports many individual rates 5512 … 192000 Hz with min = max: without the rate as a tiebreak the smallest, 5512 Hz, would have been chosen
/// and opening fails with "The requested stream configuration is not supported by the device".)
fn pick_config(cfgs: Vec<cpal::SupportedStreamConfigRange>, wanted: Option<u32>, target: u32) -> Option<((i32, i64), cpal::SupportedStreamConfig)> {
    let rank = |c: &cpal::SupportedStreamConfigRange| -> i32 {
        let f = match c.sample_format() { SampleFormat::F32 => 0, SampleFormat::I16 => 1, SampleFormat::U16 => 2, _ => 9 };
        let ch = if c.channels() == 2 { 0 } else if c.channels() > 2 { 1 } else { 5 };
        f * 10 + ch
    };
    let mut best: Option<((i32, i64), cpal::SupportedStreamConfig)> = None;
    for c in cfgs {
        if rank(&c) >= 9 { continue; }
        let sr = target.clamp(c.min_sample_rate().0, c.max_sample_rate().0);
        if wanted.is_some() && sr != target { continue; }
        let key = (rank(&c), (sr as i64 - target as i64).abs());
        let cfg = c.with_sample_rate(cpal::SampleRate(sr));
        if best.as_ref().is_none_or(|(b, _)| key < *b) { best = Some((key, cfg)); }
    }
    best
}

fn choose(s: &AudioSettings, want_sr: Option<u32>) -> Result<Chosen> {
    let host = host_by_name(s.host.as_deref())?;
    let device = match s.device.as_deref() {
        Some(n) => host.output_devices().context("Geräteliste nicht lesbar")?.find(|d| d.name().is_ok_and(|x| x == n))
            .ok_or_else(|| anyhow!("Ausgabegerät „{n}“ nicht gefunden (abgezogen oder umbenannt)"))?,
        None => host.default_output_device().ok_or_else(|| anyhow!("Kein Audio-Ausgabegerät gefunden"))?,
    };
    let name = device.name().unwrap_or_else(|_| "?".into());
    let wanted = want_sr.or(s.sample_rate);
    let default = device.default_output_config().ok();
    let cfgs: Vec<_> = device.supported_output_configs().context("Gerät meldet keine Ausgabeformate")?.collect();
    if cfgs.is_empty() { bail!("Gerät „{name}“ unterstützt keine Ausgabe"); }
    let target = wanted.or(default.as_ref().map(|d| d.sample_rate().0)).unwrap_or(48000);
    let (_, sc) = pick_config(cfgs, wanted, target).ok_or_else(|| match wanted {
        Some(w) => anyhow!("Gerät „{name}“ unterstützt {w} Hz nicht (mit f32/i16/u16)"),
        None => anyhow!("Gerät „{name}“ bietet kein unterstütztes Sampleformat (f32, i16, u16)"),
    })?;
    let fmt = sc.sample_format();
    let mut cfg: cpal::StreamConfig = sc.config();
    let mut buffer = None;
    if let Some(b) = s.buffer {
        let ok = match sc.buffer_size() { cpal::SupportedBufferSize::Range { min, max } => b >= *min && b <= *max, cpal::SupportedBufferSize::Unknown => true };
        if ok { cfg.buffer_size = cpal::BufferSize::Fixed(b); buffer = Some(b); }
    }
    Ok(Chosen { device, cfg, fmt, name, host: host.id().name().to_string(), buffer })
}

/// Callback state: intermediate buffer and counters
struct Cb { synth: Arc<Mutex<Synth>>, shared: Arc<Shared>, l: Vec<f32>, r: Vec<f32>, channels: usize, sr: f32, xr_last: bool }
impl Cb {
    fn run<T: SizedSample + cpal::FromSample<f32> + Copy>(&mut self, data: &mut [T]) {
        let t0 = std::time::Instant::now();
        let frames = data.len() / self.channels;
        let cap = self.l.len();
        let mut done = 0;
        let silence = T::from_sample(0.0f32);
        match self.synth.try_lock() {
            Some(mut syn) => {
                while done < frames {
                    let n = (frames - done).min(cap);
                    syn.process(&mut self.l[..n], &mut self.r[..n]);
                    for i in 0..n {
                        let o = (done + i) * self.channels;
                        data[o] = T::from_sample(self.l[i]);
                        data[o + 1.min(self.channels - 1)] = T::from_sample(self.r[i]);
                        for c in 2..self.channels { data[o + c] = silence; }
                    }
                    done += n;
                }
            }
            None => { for v in data.iter_mut() { *v = silence; } }
        }
        let used = t0.elapsed().as_secs_f32();
        let avail = frames as f32 / self.sr;
        let over = used > avail;
        if over && !self.xr_last { self.shared.xruns.fetch_add(1, Relaxed); }
        self.xr_last = over;
    }
}

fn build_stream(ch: &Chosen, synth: Arc<Mutex<Synth>>, shared: Arc<Shared>, lost: Arc<AtomicBool>) -> Result<cpal::Stream> {
    let channels = ch.cfg.channels as usize;
    let sr = ch.cfg.sample_rate.0 as f32;
    let mk = || Cb { synth: synth.clone(), shared: shared.clone(), l: vec![0.0; 16384], r: vec![0.0; 16384], channels, sr, xr_last: false };
    let (sh2, lost2) = (shared.clone(), lost.clone());
    let err = move |e: cpal::StreamError| {
        match e {
            cpal::StreamError::DeviceNotAvailable => { lost2.store(true, Relaxed); sh2.push_event(EngineEvent::DeviceLost("Audio-Gerät nicht mehr verfügbar".into())); }
            other => { sh2.xruns.fetch_add(1, Relaxed); sh2.push_event(EngineEvent::Error(format!("Audio-Stream: {other}"))); }
        }
    };
    let stream = match ch.fmt {
        SampleFormat::F32 => { let mut cb = mk(); ch.device.build_output_stream(&ch.cfg, move |d: &mut [f32], _| cb.run(d), err, None) }
        SampleFormat::I16 => { let mut cb = mk(); ch.device.build_output_stream(&ch.cfg, move |d: &mut [i16], _| cb.run(d), err, None) }
        SampleFormat::U16 => { let mut cb = mk(); ch.device.build_output_stream(&ch.cfg, move |d: &mut [u16], _| cb.run(d), err, None) }
        f => bail!("Sampleformat {f:?} wird nicht unterstützt"),
    };
    stream.map_err(|e| anyhow!("Stream lässt sich nicht öffnen: {e}"))
}

impl AudioDevice {
    /// Start the stream. Error → message for the UI (device missing, format not supported …)
    pub fn start(settings: &AudioSettings) -> anyhow::Result<(AudioDevice, EngineHandle)> { Self::start_with(settings, Factories::default()) }

    /// Like `start`, with custom factories (tests)
    pub fn start_with(settings: &AudioSettings, f: Factories) -> anyhow::Result<(AudioDevice, EngineHandle)> {
        let ch = choose(settings, None)?;
        let sr = ch.cfg.sample_rate.0;
        let (mut syn, shared) = Synth::standalone_with(sr as f32, f);
        syn.set_realtime(true);
        let synth = Arc::new(Mutex::new(syn));
        let lost = Arc::new(AtomicBool::new(false));
        let stream = build_stream(&ch, synth.clone(), shared.clone(), lost.clone())?;
        stream.play().map_err(|e| anyhow!("Stream lässt sich nicht starten: {e}"))?;
        let dev = AudioDevice { stream: Some(stream), synth, shared: shared.clone(), settings: settings.clone(), lost, device_name: ch.name, host_name: ch.host, sample_rate: sr, buffer: ch.buffer };
        Ok((dev, EngineHandle { inner: shared }))
    }

    pub fn sample_rate(&self) -> u32 { self.sample_rate }
    pub fn buffer_frames(&self) -> Option<u32> { self.buffer }
    pub fn handle(&self) -> EngineHandle { EngineHandle { inner: self.shared.clone() } }
    /// Is the device gone (unplugged)?
    pub fn is_lost(&self) -> bool { self.lost.load(Relaxed) }
    /// Pause/resume output (e.g. when the window has been idle for a long time)
    pub fn pause(&self) { if let Some(s) = &self.stream { let _ = s.pause(); } }
    pub fn resume(&self) { if let Some(s) = &self.stream { let _ = s.play(); } }

    /// Reopen the stream with new settings (or the same); the engine's scene and state are kept.
    /// The sample rate stays that of the running engine; if the new device does not support it, an error is returned.
    pub fn restart(&mut self, settings: Option<&AudioSettings>) -> Result<()> {
        let s = settings.cloned().unwrap_or_else(|| self.settings.clone());
        self.stream = None; // close the old stream first
        let ch = choose(&s, Some(self.sample_rate))?;
        let stream = build_stream(&ch, self.synth.clone(), self.shared.clone(), self.lost.clone())?;
        stream.play().map_err(|e| anyhow!("Stream lässt sich nicht starten: {e}"))?;
        self.lost.store(false, Relaxed);
        self.stream = Some(stream);
        self.settings = s;
        self.device_name = ch.name; self.host_name = ch.host; self.buffer = ch.buffer;
        Ok(())
    }
    /// Call regularly (e.g. with the UI): if the device is gone, switches to the default device.
    /// Returns: a message for the user if something happened.
    pub fn tick(&mut self) -> Option<String> {
        if !self.is_lost() { return None; }
        let old = self.device_name.clone();
        let mut fallback = self.settings.clone();
        fallback.device = None; fallback.host = None;
        match self.restart(Some(&fallback)) {
            Ok(()) => Some(format!("Audio-Gerät „{old}“ ist weg – weiter auf „{}“", self.device_name)),
            Err(e) => Some(format!("Audio-Gerät „{old}“ ist weg, Neustart nicht möglich: {e}")),
        }
    }
}

impl EngineHandle {
    pub fn new(shared: Arc<Shared>) -> Self { EngineHandle { inner: shared } }
    /// Apply the whole scene (load, undo). The engine compares and applies it without clicks.
    pub fn set_scene(&self, scene: Scene) { self.inner.set_scene(scene) }
    pub fn set_playing(&self, on: bool) { self.inner.set_playing(on) }
    pub fn rewind(&self) { self.inner.rewind() }
    /// Set a single control quickly (while dragging), key: "a" | "b" | "c" | "level"
    pub fn set_param(&self, puck: PuckId, key: &str, v: f32) { self.inner.set_param(puck, key, v) }
    pub fn set_tempo_bpm(&self, bpm: f32) { self.inner.set_tempo_bpm(bpm) }
    pub fn set_master_volume(&self, v: f32) { self.inner.set_master_volume(v) }
    /// MIDI play on a puck (source): note on/off
    pub fn note_on(&self, puck: PuckId, note: u8, velocity: f32) { self.inner.note_on(puck, note, velocity) }
    pub fn note_off(&self, puck: PuckId, note: u8) { self.inner.note_off(puck, note) }
    /// Performance expression: pitch bend (semitones, `note` = specific key, `None` = whole puck), pressure and slide (0..1) to the source
    pub fn modulate(&self, puck: PuckId, note: Option<u8>, kind: crate::api::ModKind, value: f32) { self.inner.modulate(puck, note, kind, value) }
    pub fn bend(&self, puck: PuckId, note: Option<u8>, semitones: f32) { self.inner.bend(puck, note, semitones) }
    pub fn pressure(&self, puck: PuckId, note: Option<u8>, v: f32) { self.inner.modulate(puck, note, crate::api::ModKind::Pressure, v) }
    pub fn slide(&self, puck: PuckId, note: Option<u8>, v: f32) { self.inner.modulate(puck, note, crate::api::ModKind::Slide, v) }
    pub fn meters(&self) -> Meters { self.inner.meters() }
    pub fn position(&self) -> Position { self.inner.position() }
    /// Start/stop recording to WAV (path), result via `take_recording_result`
    pub fn start_recording(&self, path: std::path::PathBuf) { crate::export::start_live_recording(&self.inner, path) }
    pub fn stop_recording(&self) { crate::export::stop_live_recording(&self.inner) }

    // ---- additive extensions ----
    /// Result of the last recording (path or error text); can be fetched once
    pub fn take_recording_result(&self) -> Option<Result<std::path::PathBuf, String>> { self.inner.rec_result.lock().take() }
    pub fn is_recording(&self) -> bool { self.inner.recording.lock().is_some() }
    pub fn set_solo(&self, puck: PuckId, on: bool) { self.inner.set_solo(puck, on) }
    pub fn clear_solo(&self) { self.inner.clear_solo() }
    /// Recall scene slot 0–7 (`at_bar`: only at the start of the bar); false for an empty slot
    pub fn recall_scene(&self, slot: u8, at_bar: bool) -> bool { self.inner.recall_scene(slot, at_bar) }
    pub fn set_fade(&self, bars: u32, curve: pt_core::scenes::Curve) { self.inner.set_fade(bars, curve) }
    pub fn set_song_mode(&self, on: bool) { self.inner.set_song(on) }
    pub fn set_limiter(&self, on: bool) { self.inner.set_limiter(on) }
    pub fn set_master_comp(&self, on: bool) { self.inner.set_master_comp(on) }
    pub fn set_touch(&self, press: f32, slide: f32) { self.inner.set_touch(press, slide) }
    pub fn silence_all(&self) { self.inner.silence_all() }
    pub fn puck_level(&self, puck: PuckId) -> f32 { self.inner.puck_level(puck) }
    pub fn live_value(&self, puck: PuckId, key: &str) -> Option<f32> { self.inner.live_value(puck, key) }
    pub fn poll_events(&self) -> Vec<EngineEvent> { self.inner.poll_events() }
    pub fn sample_rate(&self) -> f32 { self.inner.sample_rate() }
    /// Scene as the engine knows it (incl. control moves and scene recalls)
    pub fn scene(&self) -> Scene { self.inner.mirror() }
    pub fn sample_bank(&self) -> Arc<crate::sampler::SampleBank> { self.inner.bank() }
    pub fn dropped_commands(&self) -> u32 { self.inner.dropped_commands() }
    pub fn shared(&self) -> Arc<Shared> { self.inner.clone() }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Android reports many individual rates (min = max) from 5512 to 192000 Hz: the one matching the request is chosen, never the smallest
    fn android_like() -> Vec<cpal::SupportedStreamConfigRange> {
        let mut v = vec![];
        for fmt in [SampleFormat::I16, SampleFormat::F32] {
            for ch in [1u16, 2] {
                for r in [5512u32, 8000, 11025, 16000, 22050, 32000, 44100, 48000, 64000, 88200, 96000, 176_400, 192_000] {
                    v.push(cpal::SupportedStreamConfigRange::new(ch, cpal::SampleRate(r), cpal::SampleRate(r), cpal::SupportedBufferSize::Unknown, fmt));
                }
            }
        }
        v
    }
    #[test]
    fn einzelraten_wahl_nimmt_die_naechste_zum_standard() {
        let (_, c) = pick_config(android_like(), None, 44100).unwrap();
        assert_eq!((c.sample_rate().0, c.channels(), c.sample_format()), (44100, 2, SampleFormat::F32), "früher: 5512 Hz → Stream nicht unterstützt");
        let (_, c) = pick_config(android_like(), None, 48000).unwrap();
        assert_eq!(c.sample_rate().0, 48000);
        // Target between two individual rates: the nearer one (never the smallest)
        let (_, c) = pick_config(android_like(), None, 47000).unwrap();
        assert_eq!(c.sample_rate().0, 48000);
    }
    #[test]
    fn gewuenschte_rate_wird_genau_verlangt() {
        let (_, c) = pick_config(android_like(), Some(96000), 96000).unwrap();
        assert_eq!(c.sample_rate().0, 96000);
        assert!(pick_config(android_like(), Some(50000), 50000).is_none(), "50000 Hz gibt es nicht als Einzelrate");
    }
    #[test]
    fn bereich_wird_auf_das_ziel_begrenzt() {
        let r = cpal::SupportedStreamConfigRange::new(2, cpal::SampleRate(8000), cpal::SampleRate(96000), cpal::SupportedBufferSize::Unknown, SampleFormat::F32);
        let (_, c) = pick_config(vec![r], None, 44100).unwrap();
        assert_eq!(c.sample_rate().0, 44100);
    }
    #[test]
    fn f32_stereo_vor_i16() {
        let (_, c) = pick_config(android_like(), None, 48000).unwrap();
        assert_eq!((c.sample_format(), c.channels()), (SampleFormat::F32, 2));
    }
    #[test]
    fn geraeteliste_stuerzt_nie_ab() {
        let _ = list_output_devices();
        let _ = list_hosts();
    }
    #[test]
    fn start_ohne_geraet_ist_ein_fehler_kein_panic() {
        // On build machines without a sound card: Err with a message; with a sound card: Ok. Both are valid, just no panic.
        match AudioDevice::start(&AudioSettings { host: Some("gibt-es-nicht".into()), ..Default::default() }) {
            Ok(_) => panic!("unbekannter Host darf nicht gehen"),
            Err(e) => assert!(e.to_string().contains("gibt-es-nicht")),
        }
        let _ = AudioDevice::start(&AudioSettings { device: Some("Nicht vorhanden 123".into()), ..Default::default() }).map(|_| ()).map_err(|e| e.to_string());
    }
    #[test]
    fn handle_ohne_stream() {
        // The handle also works on an offline synth (without cpal)
        let (mut syn, sh) = Synth::standalone(48000.0);
        let h = EngineHandle::new(sh);
        h.set_scene(Scene::default());
        h.set_playing(true);
        let (mut l, mut r) = (vec![0.0; 1024], vec![0.0; 1024]);
        syn.process(&mut l, &mut r);
        assert!(h.position().playing);
        assert_eq!(h.meters().xruns, 0);
        assert!(!h.recall_scene(3, false));
    }
}
