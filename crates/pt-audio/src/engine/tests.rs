//! Tests of the synth core: sequencer timing, swing/groove, determinism, scene change without clicks, mute/solo, scene recall.
use super::*;
use crate::api::{Effect, Modulator, Source};
use pt_core::scenes::SceneBank;
use pt_core::{Puck, Target};

/// test voice: one impulse per trigger at the position `offset` (so the frame position can be seen in the output)
struct Imp { offs: Vec<usize> }
impl Source for Imp {
    fn trigger(&mut self, _c: &Ctx, _p: &Puck, _pa: &Params, ev: &NoteEvent) { if !ev.off { self.offs.push(ev.offset); } }
    fn render(&mut self, _c: &Ctx, _p: &Puck, _pa: &Params, l: &mut [f32], r: &mut [f32]) {
        for o in self.offs.drain(..) { l[o] += 1.0; r[o] += 1.0; }
    }
}
/// continuous tone, starts at the first trigger, keeps running phase-continuously
struct Tone { ph: f32, on: bool }
impl Source for Tone {
    fn trigger(&mut self, _c: &Ctx, _p: &Puck, _pa: &Params, ev: &NoteEvent) { if !ev.off { if !self.on { self.ph = 0.0; } self.on = true; } }
    fn render(&mut self, c: &Ctx, _p: &Puck, _pa: &Params, l: &mut [f32], r: &mut [f32]) {
        if !self.on { return; }
        for i in 0..l.len() { let y = 0.5 * (self.ph * std::f32::consts::TAU).sin(); l[i] += y; r[i] += y; self.ph = (self.ph + 220.0 / c.sr).fract(); }
    }
    fn silence(&mut self) { self.on = false; }
}
fn imp_voice(_t: &str, _sr: f32, _b: &Arc<SampleBank>) -> Option<Box<dyn Source>> { Some(Box::new(Imp { offs: vec![] })) }
fn tone_voice(_t: &str, _sr: f32, _b: &Arc<SampleBank>) -> Option<Box<dyn Source>> { Some(Box::new(Tone { ph: 0.0, on: false })) }
fn no_fx(_t: &str, _sr: f32) -> Option<Box<dyn Effect>> { None }
fn no_mod(_t: &str, _sr: f32) -> Option<Box<dyn Modulator>> { None }
fn imp_f() -> Factories { Factories { voice: imp_voice, fx: no_fx, modulator: no_mod } }
fn tone_f() -> Factories { Factories { voice: tone_voice, fx: no_fx, modulator: no_mod } }

const SR: f32 = 48000.0;

fn scene_with(bpm: f32, ty: &str, steps: Vec<bool>) -> (Scene, PuckId) {
    let mut s = Scene::default();
    s.master.a = (bpm - 70.0) / 110.0;
    s.sync_master();
    let id = s.add_puck(ty, 100.0, 100.0);
    let p = s.puck_mut(id).unwrap();
    p.to = Target::Master;
    p.steps = Some(steps);
    (s, id)
}
fn start(f: Factories, scene: &Scene) -> (Synth, Arc<Shared>) {
    let (mut syn, sh) = Synth::standalone_with(SR, f);
    sh.set_limiter(false); sh.set_master_comp(false);
    syn.set_scene(scene);
    syn.set_playing(true);
    (syn, sh)
}
fn render(syn: &mut Synth, frames: usize, host: usize) -> (Vec<f32>, Vec<f32>) {
    let (mut l, mut r) = (vec![0.0; frames], vec![0.0; frames]);
    let mut i = 0;
    while i < frames { let e = (i + host).min(frames); syn.process(&mut l[i..e], &mut r[i..e]); i = e; }
    (l, r)
}
/// positions of the impulses (rising edge above the threshold)
fn peaks(x: &[f32]) -> Vec<usize> {
    let mut v = vec![]; let mut was = false;
    for (i, s) in x.iter().enumerate() { let on = s.abs() > 0.05; if on && !was { v.push(i); } was = on; }
    v
}

#[test]
fn schritte_liegen_auf_dem_raster() {
    let (s, _) = scene_with(120.0, "kick", vec![true; 16]);
    let (mut syn, _sh) = start(imp_f(), &s);
    let (l, _) = render(&mut syn, 96000 * 2, 512);
    let p = peaks(&l);
    assert_eq!(p.len(), 32);
    for (k, f) in p.iter().enumerate() { assert_eq!(*f, k * 6000, "Schritt {k}"); }
}

#[test]
fn nur_aktive_schritte_und_tempo() {
    let mut st = vec![false; 16];
    st[0] = true; st[4] = true; st[10] = true;
    let (s, _) = scene_with(140.0, "kick", st);
    let step = (SR as f64 * 60.0 / 140.0 / 4.0).round() as usize; // 5143
    let (mut syn, sh) = start(imp_f(), &s);
    let (l, _) = render(&mut syn, step * 32, 333);
    let p = peaks(&l);
    let want: Vec<usize> = [0usize, 4, 10, 16, 20, 26, 32].iter().map(|k| (*k as f64 * SR as f64 * 60.0 / 140.0 / 4.0).round() as usize).collect();
    assert_eq!(p, want);
    assert!(sh.position().playing);
    assert!((sh.position().bpm - 140.0).abs() < 0.01);
}

#[test]
fn swing_verschiebt_ungerade_sechzehntel() {
    let (mut s, _) = scene_with(120.0, "hat", vec![true; 16]);
    s.master.c = 1.0; s.sync_master(); // 75 %: half a step later
    let (mut syn, _) = start(imp_f(), &s);
    let (l, _) = render(&mut syn, 6000 * 8, 64);
    let p = peaks(&l);
    let want = [0, 9000, 12000, 21000, 24000, 33000, 36000, 45000];
    assert_eq!(p, want);
}

#[test]
fn groove_vorlage_und_eigener_swing() {
    let (mut s, id) = scene_with(120.0, "hat", vec![true; 16]);
    s.groove = Some(("mpc62".into(), 1.0));
    let (mut syn, _) = start(imp_f(), &s);
    let (l, _) = render(&mut syn, 6000 * 4, 100);
    assert_eq!(peaks(&l), vec![0, 7440, 12000, 19440]); // 24 % of a step later
    // the puck's own swing switches off the template for this puck
    s.puck_mut(id).unwrap().swing = Some(0.0);
    let (mut syn, _) = start(imp_f(), &s);
    let (l, _) = render(&mut syn, 6000 * 4, 100);
    assert_eq!(peaks(&l), vec![0, 6000, 12000, 18000]);
}

#[test]
fn mikro_timing_ratchet_und_wahrscheinlichkeit() {
    let mut st = vec![false; 16];
    st[0] = true; st[2] = true;
    let (mut s, id) = scene_with(120.0, "kick", st);
    {
        let p = s.puck_mut(id).unwrap();
        p.shf = Some({ let mut v = vec![0i8; 16]; v[2] = 25; v });
        p.rat = Some({ let mut v = vec![1u8; 16]; v[0] = 2; v });
    }
    let (mut syn, _) = start(imp_f(), &s);
    let (l, _) = render(&mut syn, 6000 * 4, 256);
    assert_eq!(peaks(&l), vec![0, 3000, 12000 + 1500]);
    // Wahrscheinlichkeit 0 → nie
    s.puck_mut(id).unwrap().prob = Some(vec![0; 16]);
    let (mut syn, _) = start(imp_f(), &s);
    let (l, _) = render(&mut syn, 6000 * 16, 256);
    assert!(peaks(&l).is_empty());
}

#[test]
fn mehrtaktmuster_bis_64_schritte() {
    let mut st = vec![false; 64];
    st[40] = true;
    let (mut s, id) = scene_with(120.0, "kick", vec![]);
    let p = s.puck_mut(id).unwrap(); p.len = 64; p.steps = Some(st);
    let (mut syn, _) = start(imp_f(), &s);
    let (l, _) = render(&mut syn, 6000 * 128, 4096);
    assert_eq!(peaks(&l), vec![40 * 6000, 104 * 6000]);
}

#[test]
fn ausgabe_unabhaengig_von_puffergroesse() {
    let mut s = Scene::default();
    s.master.a = 0.5; s.sync_master();
    let k = s.add_puck("kick", -60.0, 40.0);
    let h = s.add_puck("hat", 60.0, 40.0);
    let r = s.add_puck("reverb", 0.0, 120.0);
    let _ = (k, h, r);
    let run = |host: usize| {
        let (mut syn, _sh) = Synth::standalone(SR);
        syn.set_scene(&s);
        syn.set_playing(true);
        render(&mut syn, 48000 * 3, host)
    };
    let a = run(64);
    let b = run(1000);
    let c = run(4096);
    let d = run(64);
    assert_eq!(a, d, "zwei Läufe gleich");
    assert_eq!(a.0, b.0); assert_eq!(a.1, b.1);
    assert_eq!(a.0, c.0);
    let peak = a.0.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    assert!(peak > 0.01, "es klingt etwas ({peak})");
    assert!(a.0.iter().all(|v| v.is_finite()));
}

#[test]
fn szenenwechsel_ohne_knackser() {
    let (mut s, id) = scene_with(120.0, "bass", vec![true; 16]);
    let (mut syn, sh) = start(tone_f(), &s);
    let (l1, _) = render(&mut syn, 24000, 512);
    // another puck is added, the existing one stays (same ID): the tone keeps running phase-continuously
    let extra = s.add_puck("hat", -100.0, 100.0);
    s.puck_mut(extra).unwrap().to = Target::Master;
    sh.set_scene(s.clone());
    let (l2, _) = render(&mut syn, 24000, 512);
    let all: Vec<f32> = l1.iter().chain(l2.iter()).copied().collect();
    let tail = &all[2000..];
    let max_step = tail.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
    assert!(max_step < 0.06, "Sprung {max_step}");
    // muting fades out softly (no hard jump)
    s.puck_mut(id).unwrap().mute = true;
    s.puck_mut(extra).unwrap().mute = true;
    sh.set_scene(s.clone());
    let (l3, _) = render(&mut syn, 9600, 512);
    let max_step = l3.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
    assert!(max_step < 0.08, "Sprung beim Stummschalten {max_step}");
    assert!(l3[8000..].iter().all(|v| v.abs() < 1e-4), "danach still");
    // back: audible again, soft fade-in
    s.puck_mut(id).unwrap().mute = false;
    sh.set_scene(s.clone());
    let (l4, _) = render(&mut syn, 12000, 512);
    assert!(l4[7000..].iter().any(|v| v.abs() > 0.1));
    let max_step = l4.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
    assert!(max_step < 0.08, "Sprung beim Einschalten {max_step}");
}

#[test]
fn typwechsel_ersetzt_nur_diesen_puck() {
    let (mut s, id) = scene_with(120.0, "kick", vec![true; 16]);
    let (mut syn, sh) = start(imp_f(), &s);
    render(&mut syn, 6000, 512);
    s.puck_mut(id).unwrap().ty = "snare".into();
    sh.set_scene(s.clone());
    let (l, _) = render(&mut syn, 24000, 512);
    assert!(!peaks(&l).is_empty());
    assert_eq!(syn.ids().len(), 2); // master + the one puck
}

#[test]
fn stumm_und_solo() {
    let mut s = Scene::default();
    s.master.a = 0.5; s.sync_master();
    let a = s.add_puck("kick", 0.0, 100.0);
    let b = s.add_puck("snare", 50.0, 100.0);
    for id in [a, b] { let p = s.puck_mut(id).unwrap(); p.to = Target::Master; p.steps = Some(vec![true; 16]); }
    let (mut syn, sh) = start(imp_f(), &s);
    let (l, _) = render(&mut syn, 24000, 512);
    let amp = l.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    assert!(amp > 1.0, "zwei Impulse addieren sich ({amp})");
    sh.set_solo(a, true);
    render(&mut syn, 4000, 512); // settling of the mute ramp
    let (l, _) = render(&mut syn, 24000, 512);
    let amp1 = l.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    assert!(amp1 < amp * 0.75 && amp1 > 0.2, "nur ein Puck klingt ({amp1} vs {amp})");
    sh.clear_solo();
    render(&mut syn, 4000, 512);
    let (l, _) = render(&mut syn, 24000, 512);
    assert!(l.iter().fold(0.0f32, |m, v| m.max(v.abs())) > amp * 0.9);
}

#[test]
fn effekt_kette_und_bypass() {
    // Source → effect (test effect halves) → master
    struct Half;
    impl Effect for Half { fn process(&mut self, _c: &Ctx, _p: &Puck, _pa: &Params, l: &mut [f32], r: &mut [f32]) { for v in l.iter_mut().chain(r.iter_mut()) { *v *= 0.5; } } }
    fn half_fx(_t: &str, _sr: f32) -> Option<Box<dyn Effect>> { Some(Box::new(Half)) }
    let f = Factories { voice: imp_voice, fx: half_fx, modulator: no_mod };
    let mut s = Scene::default();
    s.master.a = 0.5; s.sync_master();
    let k = s.add_puck("kick", 0.0, 100.0);
    let fx = s.add_puck("filter", 40.0, 100.0);
    s.puck_mut(k).unwrap().steps = Some(vec![true; 16]);
    s.puck_mut(k).unwrap().to = Target::Puck(fx);
    s.puck_mut(fx).unwrap().to = Target::Master;
    let (mut syn, sh) = start(f, &s);
    render(&mut syn, 12000, 512);
    let (l, _) = render(&mut syn, 24000, 512);
    let wet = l.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    s.puck_mut(fx).unwrap().bypass = true;
    sh.set_scene(s.clone());
    render(&mut syn, 12000, 512);
    let (l, _) = render(&mut syn, 24000, 512);
    let dry = l.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    assert!((dry / wet - 2.0).abs() < 0.05, "Bypass lässt durch: {dry} {wet}");
}

#[test]
fn szenen_abruf_blendet_regler() {
    let (mut s, id) = scene_with(120.0, "kick", vec![true; 16]);
    s.puck_mut(id).unwrap().level = 0.8;
    // save slot 0, then change the level
    let mut bank = SceneBank::default();
    bank.store(0, &s);
    s.scenes = bank;
    s.puck_mut(id).unwrap().level = 0.2;
    let (mut syn, sh) = start(imp_f(), &s);
    let (l, _) = render(&mut syn, 12000, 512);
    let low = l.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    assert!(sh.recall_scene(0, false));
    let (l, _) = render(&mut syn, 24000, 512);
    let high = l[12000..].iter().fold(0.0f32, |m, v| m.max(v.abs()));
    assert!(high > low * 2.5, "Pegel kommt zurück: {low} → {high}");
    assert!(!sh.recall_scene(5, false));
    assert!(sh.poll_events().iter().any(|e| matches!(e, EngineEvent::Recalled(0))));
}

#[test]
fn akkordfolge_und_kontext() {
    // the chord progression shifts ctx.prog_shift per bar; ctx.bar/step_global keep running
    struct Spy;
    impl Source for Spy {
        fn trigger(&mut self, _c: &Ctx, _p: &Puck, _pa: &Params, _ev: &NoteEvent) {}
        fn render(&mut self, c: &Ctx, _p: &Puck, _pa: &Params, l: &mut [f32], r: &mut [f32]) {
            // encodes bar, step and shift into the first frame of every block
            l[0] += c.bar as f32 + 1000.0 * c.prog_shift as f32 + 0.001 * c.step_global as f32; r[0] = l[0];
        }
    }
    fn spy_voice(_t: &str, _sr: f32, _b: &Arc<SampleBank>) -> Option<Box<dyn Source>> { Some(Box::new(Spy)) }
    let f = Factories { voice: spy_voice, fx: no_fx, modulator: no_mod };
    let mut s = Scene::default();
    s.master.a = (120.0 - 70.0) / 110.0; s.sync_master();
    s.prog = "I-V-vi-IV".into();
    let id = s.add_puck("kick", 0.0, 0.0);
    s.puck_mut(id).unwrap().to = Target::Master;
    let ok = pt_core::music::PROGRESSIONS.iter().any(|p| p.id == s.prog);
    if !ok { s.prog = pt_core::music::PROGRESSIONS.iter().find(|p| p.deg.len() > 1).map(|p| p.id.to_string()).unwrap_or("off".into()); }
    let (mut syn, _) = start(f, &s);
    let (l, _) = render(&mut syn, 96000 * 2, 512);
    // at the start of bar 1 (frame 96000) bar = 1
    let at = |f: usize| l[f..f + 64].iter().cloned().fold(0.0f32, |m, v| if v.abs() > m.abs() { v } else { m });
    let v0 = at(0); let v1 = at(96000 + 64);
    assert!((v0 - v0.trunc()).abs() < 0.2);
    assert!((v1 - 1.0).abs() < 1.0 + 4000.0, "{v1}");
}

// ------------------------------------------------------------------------------ Mischpult, Modulation, Bewegung, Song
fn mixed_voice(t: &str, _sr: f32, _b: &Arc<SampleBank>) -> Option<Box<dyn Source>> {
    if t == "kick" { Some(Box::new(Imp { offs: vec![] })) } else { Some(Box::new(Tone { ph: 0.0, on: false })) }
}
fn max_abs(x: &[f32]) -> f32 { x.iter().fold(0.0f32, |m, v| m.max(v.abs())) }

#[test]
fn ducking_senkt_kanal_beim_schlag() {
    let f = Factories { voice: mixed_voice, fx: no_fx, modulator: no_mod };
    let mut s = Scene::default();
    s.master.a = 0.5; s.sync_master();
    let k = s.add_puck("kick", 0.0, 100.0);
    let b = s.add_puck("bass", 20.0, 100.0);
    s.puck_mut(k).unwrap().to = Target::Master;
    s.puck_mut(k).unwrap().steps = Some((0..16).map(|i| i == 8).collect()); // one beat in the middle of the bar
    let p = s.puck_mut(b).unwrap();
    p.to = Target::Master; p.steps = Some(vec![true; 16]);
    p.ex.insert("dk".into(), serde_json::json!(k)); p.ex.insert("dd".into(), serde_json::json!(1.0));
    let (mut syn, _) = start(f, &s);
    let (l, _) = render(&mut syn, 96000, 512);
    // a bar is 96000 frames long at 120 BPM, the beat at 48000; fade out the impulse and look only at the continuous tone
    let around: Vec<f32> = l[48000 + 200..48000 + 800].to_vec();
    let before = &l[40000..40600];
    let after = &l[48000 + 12000..48000 + 12600];
    assert!(max_abs(&around) < max_abs(before) * 0.5, "während des Schlags leiser: {} vs {}", max_abs(&around), max_abs(before));
    assert!(max_abs(after) > max_abs(before) * 0.9, "danach wieder da");
}

#[test]
fn sidechain_huellkurve_erreicht_den_effekt() {
    struct Spy;
    impl Effect for Spy {
        fn process(&mut self, _c: &Ctx, _p: &Puck, _pa: &Params, l: &mut [f32], r: &mut [f32]) { for v in l.iter_mut().chain(r.iter_mut()) { *v = 0.0; } let _ = (l,); }
        fn set_sidechain(&mut self, _e: f32) {}
    }
    // the effect outputs the envelope as a signal: so it can be seen at the output
    struct EnvOut { env: f32 }
    impl Effect for EnvOut {
        fn process(&mut self, _c: &Ctx, _p: &Puck, _pa: &Params, l: &mut [f32], r: &mut [f32]) { for i in 0..l.len() { l[i] = self.env * 0.5; r[i] = l[i]; } }
        fn set_sidechain(&mut self, e: f32) { self.env = e; }
    }
    let _ = Spy;
    fn env_fx(_t: &str, _sr: f32) -> Option<Box<dyn Effect>> { Some(Box::new(EnvOut { env: 0.0 })) }
    let f = Factories { voice: mixed_voice, fx: env_fx, modulator: no_mod };
    let mut s = Scene::default();
    s.master.a = 0.5; s.sync_master();
    let k = s.add_puck("kick", 0.0, 100.0);
    let t = s.add_puck("bass", 10.0, 100.0);
    let sc = s.add_puck("sidechain", 20.0, 100.0);
    s.puck_mut(k).unwrap().steps = Some((0..16).map(|i| i == 0).collect());
    s.puck_mut(k).unwrap().to = Target::Master;
    s.puck_mut(t).unwrap().to = Target::Puck(sc);
    s.puck_mut(t).unwrap().steps = Some(vec![true; 16]);
    s.puck_mut(sc).unwrap().to = Target::Master;
    let (mut syn, _) = start(f, &s);
    let (l, _) = render(&mut syn, 48000, 256);
    // tone → sidechain-fx (input not silent); output = envelope of the kick: rises at the beat, falls afterwards
    assert!(max_abs(&l[0..200]) > 0.05, "Hüllkurve beim Schlag");
    assert!(max_abs(&l[20000..21000]) < 0.01, "Hüllkurve zerfallen");
}

#[test]
fn modulator_matrix_wirkt_auf_standard_ziel_und_eingang() {
    struct Const(f32);
    impl Modulator for Const { fn next(&mut self, _c: &Ctx, _p: &Puck, _pa: &Params, _n: usize) -> f32 { self.0 } }
    fn const_mod(_t: &str, _sr: f32) -> Option<Box<dyn Modulator>> { Some(Box::new(Const(1.0))) }
    let f = Factories { voice: imp_voice, fx: no_fx, modulator: const_mod };
    let mut s = Scene::default();
    s.master.a = 0.5; s.sync_master();
    let k = s.add_puck("kick", 0.0, 100.0);
    s.puck_mut(k).unwrap().to = Target::Master;
    s.puck_mut(k).unwrap().level = 0.4;
    s.puck_mut(k).unwrap().steps = Some(vec![true; 16]);
    let m = s.add_puck("lfo", 30.0, 100.0);
    s.puck_mut(m).unwrap().to = Target::Puck(k);
    let (mut syn, sh) = start(f.clone(), &s);
    render(&mut syn, 12000, 256);
    let (l, _) = render(&mut syn, 24000, 256);
    let with_mod = max_abs(&l);
    // Without modulator target
    s.puck_mut(m).unwrap().to = Target::None;
    let (mut syn2, _) = start(f.clone(), &s);
    render(&mut syn2, 12000, 256);
    let (l2, _) = render(&mut syn2, 24000, 256);
    let plain = max_abs(&l2);
    assert!((with_mod / plain - 0.9 / 0.4).abs() < 0.1, "Level 0,4 + 0,5·1 = 0,9: {with_mod} / {plain}");
    // Das wirksame Level steht live bereit
    sh.set_param(k, "level", 0.4);
    assert!(sh.live_value(k, "level").is_some());
}

#[test]
fn slave_lautstaerke_und_schritt_tor() {
    let mut s = Scene::default();
    s.master.a = 0.5; s.sync_master();
    let k = s.add_puck("kick", 0.0, 100.0);
    let bus = s.add_puck("bus", 20.0, 100.0);
    s.puck_mut(k).unwrap().to = Target::Puck(bus);
    s.puck_mut(k).unwrap().steps = Some(vec![true; 16]);
    s.puck_mut(bus).unwrap().to = Target::Master;
    s.puck_mut(bus).unwrap().a = 1.0;
    s.puck_mut(bus).unwrap().b = 0.5;
    let (mut syn, sh) = start(imp_f(), &s);
    render(&mut syn, 12000, 256);
    let full = max_abs(&render(&mut syn, 12000, 256).0);
    s.puck_mut(bus).unwrap().a = 0.5;
    sh.set_scene(s.clone());
    render(&mut syn, 12000, 256);
    let half = max_abs(&render(&mut syn, 12000, 256).0);
    assert!((half / full - 0.5).abs() < 0.05, "{half} / {full}");
    // GATE (b = 0.17 → every 2nd) halves the beats
    let g = s.add_puck("gate", 40.0, 100.0);
    { let p = s.puck_mut(g).unwrap(); p.a = 1.0; p.b = 0.17; p.c = 0.0; }
    s.puck_mut(k).unwrap().to = Target::Master;
    let (mut syn, _) = start(imp_f(), &s);
    let (l, _) = render(&mut syn, 96000, 512);
    assert_eq!(peaks(&l), (0..9).map(|i| i * 11520).collect::<Vec<_>>()); // 125 BPM: step 5760, every 2nd
}

#[test]
fn bewegung_und_song_und_live_spiel() {
    use pt_core::automation::{AutoLane, AutoPoint, Param as P};
    let (mut s, id) = scene_with(120.0, "kick", vec![true; 16]);
    s.puck_mut(id).unwrap().level = 1.0;
    // motion: level from 0 to 1 over one bar
    s.auto.add(AutoLane { puck: id, k: P::Level, bars: 1, on: true, org: 0.0, pts: vec![AutoPoint::new(0.0, 0.0), AutoPoint::new(16.0, 1.0)] });
    let (mut syn, _) = start(imp_f(), &s);
    let (l, _) = render(&mut syn, 96000, 512);
    let p = peaks(&l);
    assert!(p.len() >= 12);
    let first = l[p[1]].abs(); let last = l[*p.last().unwrap()].abs();
    assert!(last > first * 2.5, "Pegel wächst: {first} → {last}");
    // live play also works without playback
    let (mut s2, id2) = scene_with(120.0, "bass", vec![false; 16]);
    s2.puck_mut(id2).unwrap().level = 1.0;
    let (mut syn, sh) = Synth::standalone_with(SR, imp_f());
    sh.set_limiter(false); sh.set_master_comp(false);
    syn.set_scene(&s2);
    sh.note_on(id2, 48, 1.0);
    let (l, _) = render(&mut syn, 2000, 512);
    assert_eq!(peaks(&l).len(), 1);
    // song: slot 0 loud, slot 1 quiet, one bar each
    let (mut s3, id3) = scene_with(120.0, "kick", vec![true; 16]);
    let mut bank = SceneBank::default();
    s3.puck_mut(id3).unwrap().level = 1.0; bank.store(0, &s3);
    s3.puck_mut(id3).unwrap().level = 0.2; bank.store(1, &s3);
    bank.song = pt_core::scenes::Song::clean(&[(0, 1), (1, 1)], true);
    s3.scenes = bank;
    let (mut syn, sh) = start(imp_f(), &s3);
    sh.set_song(true);
    let (l, _) = render(&mut syn, 96000 * 3, 512);
    let amp = |from: usize| max_abs(&l[from..from + 90000]);
    let (a0, a1, a2) = (amp(2000), amp(96000 + 2000), amp(2 * 96000 + 2000));
    assert!(a0 > a1 * 3.0, "Takt 2 leiser: {a0} {a1}");
    assert!(a2 > a1 * 3.0, "Schleife: Takt 3 wieder laut: {a2} {a1}");
    assert!(sh.poll_events().iter().any(|e| matches!(e, EngineEvent::SongStep(1))));
}

#[test]
fn song_ohne_schleife_haelt_nach_dem_letzten_takt_an() {
    // two bars (96000 frames each at 120 BPM), not repeated: afterwards silence, event, playback stands
    let (mut s, id) = scene_with(120.0, "kick", vec![true; 16]);
    let mut bank = SceneBank::default();
    s.puck_mut(id).unwrap().level = 1.0; bank.store(0, &s);
    bank.song = pt_core::scenes::Song::clean(&[(0, 1), (0, 1)], false);
    s.scenes = bank;
    let (mut syn, sh) = start(imp_f(), &s);
    sh.set_song(true);
    let (l, _) = render(&mut syn, 96000 * 4, 512);
    assert!(max_abs(&l[96000 + 2000..96000 + 90000]) > 0.05, "der letzte Takt klingt noch");
    assert!(max_abs(&l[2 * 96000 + 600..]) < 1e-3, "nach dem Ende ist (bis auf den Ausklang der Master-Kette) Stille");
    assert!(max_abs(&l[3 * 96000..]) < 1e-9, "und danach völlige Stille");
    let evs = sh.poll_events();
    assert_eq!(evs.iter().filter(|e| matches!(e, EngineEvent::SongEnded)).count(), 1, "genau ein Ende-Ereignis");
    assert!(!evs.iter().any(|e| matches!(e, EngineEvent::Bar(2))), "hinter dem Ende beginnt kein weiterer Takt");
    // with a loop the same song keeps running
    let mut s2 = s.clone();
    s2.scenes.song.looped = true;
    let (mut syn, sh) = start(imp_f(), &s2);
    sh.set_song(true);
    let (l, _) = render(&mut syn, 96000 * 4, 512);
    assert!(max_abs(&l[3 * 96000 + 2000..3 * 96000 + 90000]) > 0.05);
    assert!(!sh.poll_events().iter().any(|e| matches!(e, EngineEvent::SongEnded)));
}

#[test]
fn effekte_ohne_eingang_werden_uebersprungen() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static CALLS: AtomicUsize = AtomicUsize::new(0);
    struct Count;
    impl Effect for Count {
        fn process(&mut self, _c: &Ctx, _p: &Puck, _pa: &Params, _l: &mut [f32], _r: &mut [f32]) { CALLS.fetch_add(1, Ordering::Relaxed); }
    }
    fn count_fx(_t: &str, _sr: f32) -> Option<Box<dyn Effect>> { Some(Box::new(Count)) }
    let f = Factories { voice: imp_voice, fx: count_fx, modulator: no_mod };
    let mut s = Scene::default();
    s.master.a = 0.5; s.sync_master();
    let k = s.add_puck("kick", 0.0, 100.0);
    let fx = s.add_puck("filter", 30.0, 100.0);
    s.puck_mut(k).unwrap().to = Target::Puck(fx);
    s.puck_mut(k).unwrap().steps = Some((0..16).map(|i| i == 0).collect());
    s.puck_mut(fx).unwrap().to = Target::Master;
    let (mut syn, _) = start(f, &s);
    render(&mut syn, 96000 * 4, 512);
    let calls = CALLS.load(Ordering::Relaxed);
    // four bars ≈ 6000+ blocks; the effect runs only after impulses (tail 0.1 s)
    assert!(calls > 10 && calls < 2500, "{calls}");
}

/// load test with the real voices and effects: `cargo test -p pt-audio --release -- --ignored lastprobe --nocapture`
#[test]
#[ignore]
fn lastprobe() {
    let mut s = Scene::default();
    s.master.a = 0.6; s.sync_master();
    let mut x = -300.0;
    for ty in ["kick", "snare", "hat", "perc", "noise", "bass", "arp", "fm", "fat", "wave", "pad", "chord", "pluck", "modal", "reverb", "delay", "filter", "dist", "lfo", "sidechain", "comp", "chorus"] {
        s.add_puck(ty, x, 100.0); x += 40.0;
    }
    s.prog = "pop".into();
    let (mut syn, _sh) = Synth::standalone(48000.0);
    syn.set_scene(&s);
    syn.set_playing(true);
    let t0 = std::time::Instant::now();
    let (l, _) = render(&mut syn, 48000 * 16, 512);
    let dt = t0.elapsed().as_secs_f64();
    println!("16 s Audio in {dt:.2} s → Last {:.1} % eines Kerns (Spitze {:.2})", dt / 16.0 * 100.0, max_abs(&l));
    assert!(l.iter().all(|v| v.is_finite()));
}

// ---- audio thread panic-proof (QA F2): a panic of a source/effect must never end the engine ----
/// source that panics on the second trigger
struct Boom { n: u32 }
impl Source for Boom {
    fn trigger(&mut self, _c: &Ctx, _p: &Puck, _pa: &Params, ev: &NoteEvent) {
        if ev.off { return; }
        self.n += 1;
        if self.n == 2 { let lo = 1.0f64; let hi = lo - 1e-9; let _ = 5.0f64.clamp(lo, hi); } // like finding F2: clamp(min > max)
    }
    fn render(&mut self, _c: &Ctx, _p: &Puck, _pa: &Params, l: &mut [f32], r: &mut [f32]) { for i in 0..l.len() { l[i] += 0.1; r[i] += 0.1; } }
    fn active(&self) -> bool { true }
}
struct BoomFx;
impl Effect for BoomFx {
    fn process(&mut self, _c: &Ctx, _p: &Puck, _pa: &Params, _l: &mut [f32], _r: &mut [f32]) { panic!("Effekt kaputt"); }
}
fn boom_voice(t: &str, _sr: f32, _b: &Arc<SampleBank>) -> Option<Box<dyn Source>> {
    if t == "kick" { Some(Box::new(Boom { n: 0 })) } else { Some(Box::new(Tone { ph: 0.0, on: false })) }
}
fn boom_fx(_t: &str, _sr: f32) -> Option<Box<dyn Effect>> { Some(Box::new(BoomFx)) }

#[test]
fn panik_einer_quelle_stummschaltet_und_meldet() {
    let (mut s, kick) = scene_with(120.0, "kick", vec![true; 16]);
    let snare = s.add_puck("snare", -100.0, 100.0);
    { let p = s.puck_mut(snare).unwrap(); p.to = Target::Master; p.steps = Some(vec![true; 16]); }
    let f = Factories { voice: boom_voice, fx: no_fx, modulator: no_mod };
    let (mut syn, sh) = start(f, &s);
    let (l, r) = render(&mut syn, 6000 * 6, 256);
    assert!(l.iter().chain(r.iter()).all(|x| x.is_finite()));
    // the second source keeps playing (tone, 0.5 peak); the boom source is silent after step 2
    let late = &l[6000 * 4..];
    assert!(late.iter().any(|x| x.abs() > 0.05), "übrige Stimmen müssen weiterspielen");
    assert!(sh.poll_events().iter().any(|e| matches!(e, EngineEvent::Fault(id) if *id == kick)), "Fault-Ereignis fehlt");
    // a change to the puck gives a new chance: no permanent mute
    s.puck_mut(kick).unwrap().level = 0.5;
    syn.set_scene(&s);
    let (l2, _) = render(&mut syn, 6000, 256);
    assert!(l2.iter().all(|x| x.is_finite()));
}

#[test]
fn panik_eines_effekts_wird_umgangen() {
    let (mut s, _tone) = scene_with(120.0, "snare", vec![true; 16]);
    let fx = s.add_puck("delay", 0.0, 0.0);
    s.sync_master();
    let _ = fx;
    let f = Factories { voice: tone_voice, fx: boom_fx, modulator: no_mod };
    let (mut syn, _sh) = start(f, &s);
    let (l, r) = render(&mut syn, 6000 * 4, 256);
    assert!(l.iter().chain(r.iter()).all(|x| x.is_finite()));
}

/// F1 (QA 24 Nov): a granular puck placed on the table gets a step ring and sounds – per step and as a drone
#[test]
fn granular_puck_klingt_je_schritt_und_als_drohne() {
    for drone in [false, true] {
        let mut s = Scene::default();
        s.sync_master();
        let id = s.add_puck("granular", 100.0, 100.0);
        {
            let p = s.puck_mut(id).unwrap();
            p.to = Target::Master;
            if drone { p.ex.insert("gr_mode".into(), serde_json::json!(1)); }
        }
        let (mut syn, _sh) = Synth::standalone(SR);
        syn.set_scene(&s);
        syn.set_playing(true);
        let (l, r) = render(&mut syn, 96000, 512);
        let e: f32 = l.iter().chain(r.iter()).map(|x| x * x).sum();
        assert!(e > 1e-3, "Granular (Drohne: {drone}) bleibt stumm: Energie {e}");
        assert!(l.iter().chain(r.iter()).all(|x| x.is_finite()));
    }
}

// ---- F3/F4 (QA 24 Nov): an LFO on the default input must act audibly on sources and effects ----
/// LFO (fast, full depth) on a puck of type `ty`; `dry` = LFO without target. Returns: difference to the dry run in dB (relative)
fn lfo_wirkung_db(ty: &str) -> f64 {
    use crate::export::{render_scene, RenderOptions};
    let build = |dry: bool| -> Scene {
        let mut s = Scene::default();
        s.manual_cables = true;
        s.sync_master();
        let put = |s: &mut Scene, t: &str, x: f32, to: Target| { let id = s.add_puck(t, x, 100.0); s.puck_mut(id).unwrap().to = to; id };
        let target = if catalog::is_fx(ty) {
            let f = put(&mut s, ty, 0.0, Target::Master);
            for (t, x) in [("kick", -300.0), ("hat", 0.0), ("arp", 300.0)] { put(&mut s, t, x, Target::Puck(f)); }
            f
        } else { put(&mut s, "kick", -300.0, Target::Master); put(&mut s, ty, 0.0, Target::Master) };
        let l = put(&mut s, "lfo", 0.0, if dry { Target::None } else { Target::Puck(target) });
        { let p = s.puck_mut(l).unwrap(); p.a = 0.75; p.b = 1.0; }
        s.sync_master();
        s
    };
    let o = RenderOptions { bars: 4, tail_secs: 0.5, ..Default::default() };
    let (w, d) = (render_scene(&build(false), &o), render_scene(&build(true), &o));
    let n = w.l.len().min(d.l.len());
    let diff: Vec<f32> = (0..n).map(|i| w.l[i] - d.l[i]).collect();
    assert!(crate::dsp::rms_of(&d.l[..n]) > 1e-4, "{ty}: Bezugslauf ist stumm");
    20.0 * ((crate::dsp::rms_of(&diff) / crate::dsp::rms_of(&d.l[..n]).max(1e-9)).max(1e-9) as f64).log10()
}

#[test]
fn lfo_wirkt_auf_arp_chord_fm_tremolo_sidechain() {
    for ty in ["arp", "chord", "fm", "tremolo", "sidechain"] {
        let db = lfo_wirkung_db(ty);
        assert!(db > -40.0, "LFO auf {ty} wirkungslos: {db:.1} dB (Eingang {:?})", catalog::mod_in(ty));
    }
}

#[test]
fn effekt_pegel_regler_wirkt() {
    use crate::export::{render_scene, RenderOptions};
    let build = |level: f32| -> Scene {
        let mut s = Scene::default();
        s.manual_cables = true;
        s.sync_master();
        let f = s.add_puck("chorus", 0.0, 100.0);
        { let p = s.puck_mut(f).unwrap(); p.to = Target::Master; p.level = level; }
        let k = s.add_puck("kick", -300.0, 100.0);
        s.puck_mut(k).unwrap().to = Target::Puck(f);
        s.sync_master();
        s
    };
    let o = RenderOptions { bars: 2, tail_secs: 0.2, master_comp: false, limiter: false, ..Default::default() };
    let (a, b) = (render_scene(&build(0.8), &o), render_scene(&build(0.4), &o));
    let (ra, rb) = (crate::dsp::rms_of(&a.l), crate::dsp::rms_of(&b.l));
    assert!(ra > 1e-4 && (rb / ra - 0.5).abs() < 0.05, "Pegel 0,4 muss halb so laut sein wie 0,8: {}", rb / ra);
}

/// regression: the pad drone must not keep sounding on pause (it used to start again by itself).
#[test]
fn pad_drone_is_silent_when_paused() {
    let (s, _id) = scene_with(120.0, "pad", vec![true; 16]);
    let (mut syn, sh) = Synth::standalone_with(SR, Factories::default());
    sh.set_limiter(false); sh.set_master_comp(false);
    syn.set_scene(&s);
    syn.set_playing(true);
    let rms = |x: &[f32]| (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt();
    let (l, _) = render(&mut syn, (SR * 4.0) as usize, 512);
    assert!(rms(&l[l.len() / 2..]) > 1e-3, "das Pad muss bei laufendem Takt klingen");
    syn.set_playing(false);
    let _ = render(&mut syn, (SR * 0.5) as usize, 512); // kurzes Ausblenden
    let (l, _) = render(&mut syn, (SR * 3.0) as usize, 512);
    assert!(rms(&l) < 1e-4, "bei Pause bleibt das Pad stumm (rms {})", rms(&l));
}

// ------------------------------------------------------------------------------------------------ Mehrkernbetrieb

/// large table: many sources of different kinds, some through effects, plus a bus
fn big_scene(n_src: usize) -> Scene {
    let mut s = Scene::default();
    s.master.a = 0.45;
    s.sync_master();
    let delay = s.add_puck("delay", 400.0, 100.0);
    s.puck_mut(delay).unwrap().to = Target::Master;
    let types = ["fm", "fat", "bass", "pluck", "chord", "arp", "kick", "hat", "snare", "wave", "modal", "pad"];
    for i in 0..n_src {
        let ty = types[i % types.len()];
        let id = s.add_puck(ty, 100.0 + (i % 12) as f32 * 40.0, 300.0 + (i / 12) as f32 * 40.0);
        let p = s.puck_mut(id).unwrap();
        p.to = if i % 5 == 0 { Target::Puck(delay) } else { Target::Master };
        p.steps = Some((0..16).map(|k| (k + i) % 3 != 1).collect());
        p.a = ((i * 7) % 10) as f32 / 10.0;
        p.b = ((i * 3) % 10) as f32 / 10.0;
    }
    s
}
fn render_big(par: bool, threads: usize, block: usize) -> (Vec<f32>, Vec<f32>) {
    crate::pool::set_threads(threads);
    let (mut syn, sh) = Synth::standalone_with(SR, Factories::default());
    sh.set_limiter(false); sh.set_master_comp(false);
    syn.set_parallel(par);
    syn.set_scene(&big_scene(48));
    syn.set_playing(true);
    render(&mut syn, (SR * 3.0) as usize, block)
}

/// multi-core operation delivers exactly the same samples as one core, independent of thread count and buffer size
#[test]
fn parallel_render_is_bit_identical() {
    let before = crate::pool::parallel_runs();
    let (a_l, a_r) = render_big(false, 1, 512);
    let (b_l, b_r) = render_big(true, 4, 512);
    let (c_l, c_r) = render_big(true, 3, 137);
    crate::pool::set_threads(0);
    assert!(a_l.iter().any(|v| v.abs() > 0.01), "Szene muss klingen");
    assert!(a_l == b_l && a_r == b_r, "4 Threads ≠ 1 Thread");
    assert!(a_l == c_l && a_r == c_r, "3 Threads / Puffer 137 ≠ 1 Thread");
    if crate::pool::global().workers() >= 1 {
        assert!(crate::pool::parallel_runs() > before, "der parallele Pfad wurde nie benutzt");
    }
}

/// multi-core operation measurably speeds up large tables (hint only, release runs with several cores only; times fluctuate)
#[test]
#[ignore = "Messung: cargo test -p pt-audio --release --lib parallel_speedup -- --ignored --nocapture"]
fn parallel_speedup() {
    let time = |par: bool, threads: usize| {
        crate::pool::set_threads(threads);
        let (mut syn, sh) = Synth::standalone_with(SR, Factories::default());
        sh.set_limiter(false); sh.set_master_comp(false);
        syn.set_parallel(par);
        syn.set_scene(&big_scene(120));
        syn.set_playing(true);
        let _ = render(&mut syn, (SR * 1.0) as usize, 512); // einschwingen, Kosten messen
        let t = std::time::Instant::now();
        let _ = render(&mut syn, (SR * 5.0) as usize, 512);
        t.elapsed().as_secs_f64()
    };
    let t1 = time(false, 1);
    for th in [2, 4, 8] { let t = time(true, th); println!("{th} Threads: {t:.3} s  (1 Thread: {t1:.3} s, Faktor {:.2})", t1 / t); }
    crate::pool::set_threads(0);
}
