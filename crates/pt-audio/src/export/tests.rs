//! Tests for offline render, WAV, stems, level adjustment, loop, ZIP and recording.
use super::*;
use crate::api::{Ctx, Effect, Modulator, NoteEvent, Params, Source};
use crate::sampler::SampleBank;
use pt_core::{Puck, Scene, Target};
use std::sync::Arc;

struct Tone { ph: f32, hz: f32, amp: f32, env: f32 }
impl Source for Tone {
    fn trigger(&mut self, _c: &Ctx, _p: &Puck, _pa: &Params, ev: &NoteEvent) { if !ev.off { self.env = 1.0; } }
    fn render(&mut self, c: &Ctx, _p: &Puck, _pa: &Params, l: &mut [f32], r: &mut [f32]) {
        if self.env < 1e-4 { return; }
        let dec = (-1.0 / (c.sr * 0.4)).exp();
        for i in 0..l.len() { let y = self.amp * self.env * (self.ph * std::f32::consts::TAU).sin(); l[i] += y; r[i] += y; self.ph = (self.ph + self.hz / c.sr).fract(); self.env *= dec; }
    }
    fn silence(&mut self) { self.env = 0.0; }
    fn active(&self) -> bool { self.env > 1e-4 }
}
fn voice(ty: &str, _sr: f32, _b: &Arc<SampleBank>) -> Option<Box<dyn Source>> {
    let hz = if ty == "kick" { 110.0 } else { 440.0 };
    Some(Box::new(Tone { ph: 0.0, hz, amp: 0.5, env: 0.0 }))
}
fn no_fx(_t: &str, _sr: f32) -> Option<Box<dyn Effect>> { None }
fn no_mod(_t: &str, _sr: f32) -> Option<Box<dyn Modulator>> { None }
fn f() -> Factories { Factories { voice, fx: no_fx, modulator: no_mod } }

fn scene() -> Scene {
    let mut s = Scene::default();
    s.master.a = (120.0 - 70.0) / 110.0; s.sync_master();
    let k = s.add_puck("kick", 0.0, 100.0);
    let h = s.add_puck("hat", 50.0, 100.0);
    for id in [k, h] { s.puck_mut(id).unwrap().to = Target::Master; }
    s.puck_mut(k).unwrap().steps = Some((0..16).map(|i| i % 4 == 0).collect());
    s.puck_mut(h).unwrap().steps = Some((0..16).map(|i| i % 4 == 2).collect());
    s
}
fn opts(bars: u32) -> RenderOptions { RenderOptions { bars, tail_secs: 0.5, ..Default::default() } }
fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("pt-export-{}-{}", std::process::id(), name));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn wav_rundlauf_alle_formate() {
    let l: Vec<f32> = (0..2000).map(|i| 0.6 * (i as f32 * 0.07).sin()).collect();
    let r: Vec<f32> = (0..2000).map(|i| -0.4 * (i as f32 * 0.03).cos()).collect();
    for (fmt, tol) in [(WavFormat::Float32, 0.0), (WavFormat::Pcm24, 4.0 / 8388608.0), (WavFormat::Pcm16, 2.0 / 32768.0)] {
        for dither in [false, true] {
            let o = WavOptions { format: fmt, dither, ..Default::default() };
            let w = read_wav(&encode_wav(&l, &r, 44100, &o)).unwrap();
            assert_eq!(w.sample_rate, 44100);
            assert_eq!(w.channels.len(), 2);
            assert_eq!(w.channels[0].len(), 2000);
            assert_eq!(w.bits, fmt.bits());
            let err = l.iter().zip(&w.channels[0]).chain(r.iter().zip(&w.channels[1])).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
            assert!(err <= tol + 1e-9, "{fmt:?} dither {dither}: Fehler {err}");
            if fmt == WavFormat::Float32 { assert_eq!(w.channels[0], l); }
        }
    }
    // Dither is reproducible
    let o = WavOptions { format: WavFormat::Pcm16, dither: true, ..Default::default() };
    assert_eq!(encode_wav(&l, &r, 48000, &o), encode_wav(&l, &r, 48000, &o));
    // Overdrive is limited, NaN becomes 0
    let w = read_wav(&encode_wav(&[2.0, -2.0, f32::NAN], &[0.0; 3], 48000, &WavOptions { dither: false, ..Default::default() })).unwrap();
    assert!(w.channels[0][0] > 0.999 && w.channels[0][1] < -0.999 && w.channels[0][2] == 0.0);
}

#[test]
fn wav_mehrkanal_und_marken() {
    let a: Vec<f32> = (0..500).map(|i| i as f32 / 1000.0).collect();
    let chans: Vec<&[f32]> = vec![&a, &a, &a, &a, &a, &a];
    let o = WavOptions { format: WavFormat::Pcm24, dither: false, loop_points: Some((0, 500)), tempo: Some((123.5, 2)) };
    let w = read_wav(&encode_wav_multi(&chans, 48000, &o)).unwrap();
    assert_eq!(w.channels.len(), 6);
    assert!((w.channels[5][499] - a[499]).abs() < 1e-5);
    assert_eq!(w.loop_points, Some((0, 500)));
    assert_eq!(w.tempo, Some(123.5));
    assert!(read_wav(b"kaputt").is_err());
}

#[test]
fn render_ist_bit_identisch_und_hat_richtige_laenge() {
    let s = scene();
    let a = render_with(&s, &opts(2), f(), None);
    let b = render_with(&s, &opts(2), f(), None);
    assert_eq!(a, b);
    assert_eq!(a.loop_frames, 2 * 96000);
    assert_eq!(a.frames(), 2 * 96000 + 24000);
    assert!(a.peak() > 0.05);
    assert!((a.bpm - 120.0).abs() < 0.01);
    // different seed: same notes (these voices use no randomness), so also identical
    let c = render_with(&s, &RenderOptions { seed: 99, ..opts(2) }, f(), None);
    assert_eq!(a.l, c.l);
    // with real voices of the other agents: also bit-identical
    let x = render_scene(&s, &opts(1));
    let y = render_scene(&s, &opts(1));
    assert_eq!(x, y);
    assert!(x.peak() > 0.001);
}

#[test]
fn loop_export_faltet_den_nachklang_zurueck() {
    let s = scene();
    let plain = render_with(&s, &RenderOptions { fold_tail: false, ..opts(1) }, f(), None);
    let folded = render_with(&s, &RenderOptions { fold_tail: true, ..opts(1) }, f(), None);
    assert_eq!(folded.frames(), 96000);
    assert_eq!(plain.frames(), 96000 + 24000);
    // The tail of the last hit appears at the start of the folded loop
    let tail = &plain.l[96000..];
    let mut ok = false;
    for i in 0..tail.len() { if (folded.l[i] - plain.l[i] - tail[i]).abs() < 1e-5 && tail[i].abs() > 1e-4 { ok = true; break; } }
    assert!(ok, "Nachklang ist am Anfang eingemischt");
    // file with markers
    let d = tmp("loop");
    let p = d.join("loop.wav");
    let r = export_loop(&s, &opts(1), &WavOptions { format: WavFormat::Pcm16, ..Default::default() }, &p).unwrap();
    let w = read_wav(&std::fs::read(&p).unwrap()).unwrap();
    assert_eq!(w.loop_points, Some((0, r.loop_frames as u32)));
    assert!(w.tempo.is_some());
}

#[test]
fn stems_summe_ist_der_mix_und_pegelanpassung() {
    let s = scene();
    let d = tmp("stems");
    let mut o = StemOptions { render: RenderOptions { bars: 2, tail_secs: 0.2, master_comp: false, limiter: false, ..Default::default() }, ..Default::default() };
    o.wav = WavOptions { format: WavFormat::Float32, dither: false, ..Default::default() };
    o.multichannel = true;
    let res = export_stems_with(&s, &o, &d, f()).unwrap();
    let names: Vec<String> = res.files.iter().map(|p| p.file_name().unwrap().to_string_lossy().to_string()).collect();
    assert!(names.contains(&"mix.wav".to_string()) && names.contains(&"info.txt".to_string()) && names.contains(&"stems-mehrkanal.wav".to_string()));
    assert_eq!(names.iter().filter(|n| n.starts_with("0")).count(), 2, "{names:?}");
    let mix = read_wav(&std::fs::read(d.join("mix.wav")).unwrap()).unwrap();
    let stems: Vec<Wav> = names.iter().filter(|n| n.starts_with("0")).map(|n| read_wav(&std::fs::read(d.join(n)).unwrap()).unwrap()).collect();
    for i in 0..mix.channels[0].len() {
        let sum: f32 = stems.iter().map(|w| w.channels[0][i]).sum();
        assert!((sum - mix.channels[0][i]).abs() < 1e-5, "Frame {i}");
    }
    let mc = read_wav(&std::fs::read(d.join("stems-mehrkanal.wav")).unwrap()).unwrap();
    assert_eq!(mc.channels.len(), 4);
    assert_eq!(mc.channels[0], stems[0].channels[0]);
    // level adjustment to −23 LUFS
    let d2 = tmp("stems2");
    let mut o2 = o.clone(); o2.multichannel = false; o2.level = Level::Lufs(-23.0);
    export_stems_with(&s, &o2, &d2, f()).unwrap();
    let m2 = read_wav(&std::fs::read(d2.join("mix.wav")).unwrap()).unwrap();
    let lufs = integrated_lufs(&m2.channels[0], &m2.channels[1], 48000.0);
    assert!((lufs - -23.0).abs() < 0.15, "{lufs}");
    // peak at −1 dBFS
    let d3 = tmp("stems3");
    let mut o3 = o.clone(); o3.multichannel = false; o3.level = Level::Peak(-1.0);
    export_stems_with(&s, &o3, &d3, f()).unwrap();
    let m3 = read_wav(&std::fs::read(d3.join("mix.wav")).unwrap()).unwrap();
    assert!((peak_db(&m3.channels[0], &m3.channels[1]) - -1.0).abs() < 0.01);
}

#[test]
fn stems_in_zip_und_gruppen() {
    let mut s = scene();
    for p in s.pucks.iter_mut().filter(|p| p.ty == "kick" || p.ty == "hat") { p.ex.insert("grp".into(), serde_json::json!(2)); }
    assert_eq!(stem_plan(&s, StemMode::PerGroup).len(), 1);
    assert_eq!(stem_plan(&s, StemMode::PerPuck).len(), 2);
    let d = tmp("zip");
    let o = StemOptions { render: RenderOptions { bars: 1, tail_secs: 0.1, ..Default::default() }, zip: true, mode: StemMode::PerGroup, ..Default::default() };
    let r = export_stems_with(&s, &o, &d, f()).unwrap();
    assert_eq!(r.files.len(), 1);
    let z = std::fs::read(&r.files[0]).unwrap();
    assert_eq!(&z[0..4], b"PK\x03\x04");
    assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    // end marker with 3 entries (mix, group, info)
    let eocd = z.len() - 22;
    assert_eq!(&z[eocd..eocd + 4], b"PK\x05\x06");
    assert_eq!(u16::from_le_bytes([z[eocd + 10], z[eocd + 11]]), 3);
}

#[test]
fn aufnahme_aus_dem_live_betrieb() {
    let s = scene();
    let (mut syn, sh) = Synth::standalone_with(48000.0, f());
    syn.set_scene(&s);
    syn.set_playing(true);
    let d = tmp("rec");
    let p = d.join("aufnahme.wav");
    start_live_recording(&sh, p.clone());
    let mut played = (Vec::new(), Vec::new());
    for _ in 0..40 {
        let (mut l, mut r) = (vec![0.0; 1000], vec![0.0; 1000]);
        syn.process(&mut l, &mut r);
        played.0.extend(l); played.1.extend(r);
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    // The last partially filled block is not fully in the ring yet: the recording covers the completed blocks
    stop_live_recording(&sh);
    let res = sh.rec_result.lock().take().expect("Ergebnis");
    assert_eq!(res.unwrap(), p);
    let w = read_wav(&std::fs::read(&p).unwrap()).unwrap();
    assert!(w.float && w.bits == 32);
    assert!(w.channels[0].len() >= 39000 && w.channels[0].len() <= 40064, "{}", w.channels[0].len());
    let n = w.channels[0].len().min(played.0.len());
    assert_eq!(&w.channels[0][..n], &played.0[..n]);
    assert_eq!(&w.channels[1][..n], &played.1[..n]);
    assert!(w.channels[0].iter().any(|v| v.abs() > 0.01));
}

#[test]
fn normalisierung() {
    let mut l: Vec<f32> = (0..48000 * 5).map(|i| 0.1 * (i as f32 * 0.131).sin()).collect();
    let mut r = l.clone();
    let g = normalize_peak(&mut l, &mut r, -1.0);
    assert!(g > 0.0);
    assert!((peak_db(&l, &r) - -1.0).abs() < 0.01);
    normalize_lufs(&mut l, &mut r, 48000.0, -16.0);
    assert!((integrated_lufs(&l, &r, 48000.0) - -16.0).abs() < 0.05);
    let (mut z1, mut z2) = (vec![0.0f32; 100], vec![0.0f32; 100]);
    assert_eq!(normalize_peak(&mut z1, &mut z2, -1.0), 0.0); // silence stays silence
}

/// Test effect: echo (0.1 s, feedback 0.5) – non-empty only if there was input
struct Echo { buf: Vec<f32>, w: usize }
impl Effect for Echo {
    fn process(&mut self, _c: &Ctx, _p: &Puck, _pa: &Params, l: &mut [f32], r: &mut [f32]) {
        let n = self.buf.len();
        for i in 0..l.len() {
            let d = self.buf[self.w];
            let y = l[i] + d;
            self.buf[self.w] = l[i] + d * 0.5;
            self.w = (self.w + 1) % n;
            l[i] = y; r[i] = y;
        }
    }
    fn tail_secs(&self) -> f32 { 2.0 }
}
fn echo_fx(ty: &str, sr: f32) -> Option<Box<dyn Effect>> { if ty == "delay" { Some(Box::new(Echo { buf: vec![0.0; (sr * 0.1) as usize], w: 0 })) } else { None } }
fn fe() -> Factories { Factories { voice, fx: echo_fx, modulator: no_mod } }

#[test]
fn stems_returns_sind_der_reine_effektanteil_und_additiv() {
    let mut s = scene();
    let fx = s.add_puck("delay", 100.0, 100.0);
    s.puck_mut(fx).unwrap().to = Target::Master;
    let k = s.pucks.iter().find(|p| p.ty == "kick").unwrap().id;
    s.puck_mut(k).unwrap().to = Target::Puck(fx);
    let d = tmp("returns");
    let mut o = StemOptions { render: RenderOptions { bars: 2, tail_secs: 0.3, master_comp: false, limiter: false, ..Default::default() }, ..Default::default() };
    o.wav = WavOptions { format: WavFormat::Float32, dither: false, ..Default::default() };
    let res = export_stems_returns_with(&s, &o, &d, fe()).unwrap();
    let names: Vec<String> = res.files.iter().map(|p| p.file_name().unwrap().to_string_lossy().to_string()).collect();
    let ret: Vec<&String> = names.iter().filter(|n| n.starts_with("returns-")).collect();
    assert_eq!(ret.len(), 1, "{names:?}");
    let rd = |n: &str| read_wav(&std::fs::read(d.join(n)).unwrap()).unwrap();
    let mix = rd("mix.wav");
    let stems: Vec<Wav> = names.iter().filter(|n| n.starts_with("0")).map(|n| rd(n)).collect();
    let rw = rd(ret[0]);
    assert_eq!(stems.len(), 2);
    // sum of all stems (dry + return) = mix
    for i in 0..mix.channels[0].len() {
        let sum: f32 = stems.iter().map(|w| w.channels[0][i]).sum::<f32>() + rw.channels[0][i];
        assert!((sum - mix.channels[0][i]).abs() < 1e-4, "Frame {i}: {sum} vs {}", mix.channels[0][i]);
    }
    // The return contains only the echo: before the first echo (0.1 s) it is silent, afterwards it is not
    let sr = 48000usize;
    assert!(rw.channels[0][..sr / 10 - 8].iter().all(|x| x.abs() < 1e-6), "Return muss vor dem ersten Echo still sein");
    assert!(rw.channels[0][sr / 10 + 100..sr / 5].iter().any(|x| x.abs() > 1e-3), "Echo fehlt im Return");
    // The dry kick stem has no echo (after a 0.1 s pause between hits: value close to the pure sine decay curve – here only: stem ≠ mix portion)
    let kick = stems.iter().max_by(|a, b| a.channels[0].iter().map(|x| x.abs()).sum::<f32>().partial_cmp(&b.channels[0].iter().map(|x| x.abs()).sum::<f32>()).unwrap()).unwrap();
    assert!(kick.channels[0].iter().zip(mix.channels[0].iter()).any(|(a, m)| (a - m).abs() > 1e-3));
    // without effects: same as export_stems (no returns)
    let d2 = tmp("returns-none");
    let r2 = export_stems_returns_with(&scene(), &o, &d2, f()).unwrap();
    assert!(r2.files.iter().all(|p| !p.file_name().unwrap().to_string_lossy().starts_with("returns-")));
}
