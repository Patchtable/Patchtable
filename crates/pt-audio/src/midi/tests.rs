//! Tests for parser, router (drum assignment, channels, learn, actions), clock and MIDI file export.
use super::*;
use crate::api::ModKind;
use pt_core::Target;

fn scene() -> Scene {
    let mut s = Scene::default();
    s.master.a = (120.0 - 70.0) / 110.0; s.sync_master();
    s
}
fn add(s: &mut Scene, ty: &str, x: f32) -> PuckId { let id = s.add_puck(ty, x, 100.0); s.puck_mut(id).unwrap().to = Target::Master; id }

#[test]
fn parser() {
    assert_eq!(parse(&[0x90, 60, 100]), MidiMsg::NoteOn { ch: 0, note: 60, vel: 100 });
    assert_eq!(parse(&[0x99, 36, 0]), MidiMsg::NoteOff { ch: 9, note: 36, vel: 0 });
    assert_eq!(parse(&[0x83, 40, 7]), MidiMsg::NoteOff { ch: 3, note: 40, vel: 7 });
    assert_eq!(parse(&[0xb2, 74, 99]), MidiMsg::Cc { ch: 2, cc: 74, val: 99 });
    assert_eq!(parse(&[0xc5, 3]), MidiMsg::Program { ch: 5, prog: 3 });
    assert_eq!(parse(&[0xd1, 50]), MidiMsg::ChannelPressure { ch: 1, val: 50 });
    assert_eq!(parse(&[0xa0, 60, 33]), MidiMsg::PolyPressure { ch: 0, note: 60, val: 33 });
    assert_eq!(parse(&[0xe0, 0, 64]), MidiMsg::PitchBend { ch: 0, value: 0 });
    assert_eq!(parse(&[0xe0, 127, 127]), MidiMsg::PitchBend { ch: 0, value: 8191 });
    assert_eq!(parse(&[0xe0, 0, 0]), MidiMsg::PitchBend { ch: 0, value: -8192 });
    assert_eq!(parse(&[0xf8]), MidiMsg::Clock);
    assert_eq!(parse(&[0xfa]), MidiMsg::Start);
    assert_eq!(parse(&[0xfc]), MidiMsg::Stop);
    assert_eq!(parse(&[0xf2, 1, 2]), MidiMsg::SongPosition(1 + 2 * 128));
    assert_eq!(parse(&[]), MidiMsg::Other);
    assert_eq!(parse(&[0x90, 60]), MidiMsg::Other); // truncated
    assert_eq!(gm_drum_type(36), Some("kick"));
    assert_eq!(gm_drum_type(38), Some("snare"));
    assert_eq!(gm_drum_type(46), Some("hat"));
    assert_eq!(gm_drum_type(47), Some("perc"));
    assert_eq!(gm_drum_type(70), Some("noise"));
    assert_eq!(gm_drum_type(1), None);
}

#[test]
fn router_schlagzeug_kanal_10_und_melodie() {
    let mut s = scene();
    let k = add(&mut s, "kick", 0.0);
    let sn = add(&mut s, "snare", 10.0);
    let b = add(&mut s, "bass", 20.0);
    let mut r = Router::new();
    r.set_scene(&s);
    // Channel 10: note 36 → kick, 38 → snare, unknown note → nothing
    assert_eq!(r.handle(MidiMsg::NoteOn { ch: 9, note: 36, vel: 127 }), vec![Out::NoteOn { puck: k, note: 60, vel: 1.0 }]);
    assert_eq!(r.handle(MidiMsg::NoteOn { ch: 9, note: 38, vel: 64 }).len(), 1);
    assert!(r.handle(MidiMsg::NoteOn { ch: 9, note: 20, vel: 64 }).is_empty());
    let _ = sn;
    // Channel 1 without selection: nothing; with selected bass: plays it; note-off follows
    assert!(r.handle(MidiMsg::NoteOn { ch: 0, note: 48, vel: 100 }).is_empty());
    r.selected = Some(b);
    let o = r.handle(MidiMsg::NoteOn { ch: 0, note: 48, vel: 100 });
    assert_eq!(o, vec![Out::NoteOn { puck: b, note: 48, vel: 100.0 / 127.0 }]);
    assert_eq!(r.handle(MidiMsg::NoteOff { ch: 0, note: 48, vel: 0 }), vec![Out::NoteOff { puck: b, note: 48 }]);
    assert!(r.handle(MidiMsg::NoteOff { ch: 0, note: 48, vel: 0 }).is_empty());
    // own channel (ex.ch = 3) beats the selection
    s.puck_mut(k).unwrap().ex.insert("ch".into(), serde_json::json!(3));
    r.set_scene(&s);
    assert_eq!(r.handle(MidiMsg::NoteOn { ch: 2, note: 50, vel: 90 }).len(), 1);
    // selected puck with its own channel does not react to other channels
    s.puck_mut(b).unwrap().ex.insert("ch".into(), serde_json::json!(5));
    r.set_scene(&s);
    assert!(r.handle(MidiMsg::NoteOn { ch: 0, note: 48, vel: 100 }).is_empty());
    // Slicer: slice number from C2
    assert_eq!(engine_note("slicer", 40), 4);
    assert_eq!(engine_note("slicer", 20), 0);
    assert_eq!(engine_note("bass", 40), 40);
}

#[test]
fn router_learn_knoepfe_und_aktionen() {
    let mut s = scene();
    let k = add(&mut s, "kick", 0.0);
    let mut r = Router::new();
    r.set_scene(&s);
    r.learn_knob(k, Param::Level);
    assert!(r.learning().is_some());
    let o = r.handle(MidiMsg::Cc { ch: 1, cc: 21, val: 10 });
    assert_eq!(o, vec![Out::LearnedKnob(MidiKnob { ch: 1, cc: 21, puck: k, k: Param::Level })]);
    assert!(r.learning().is_none());
    let o = r.handle(MidiMsg::Cc { ch: 1, cc: 21, val: 127 });
    match &o[0] { Out::SetParam { puck, key, v } => { assert_eq!(*puck, k); assert_eq!(*key, "level"); assert!((v - 1.2).abs() < 1e-5); } x => panic!("{x:?}") }
    assert!(r.handle(MidiMsg::Cc { ch: 0, cc: 21, val: 127 }).is_empty()); // other channel
    assert_eq!(r.map().knobs.len(), 1);
    // Learn action (note) and trigger it; the key then does not play
    r.learn_action(MidiAction::Scene(2), None);
    let o = r.handle(MidiMsg::NoteOn { ch: 0, note: 60, vel: 100 });
    assert!(matches!(o[0], Out::LearnedAction(_)));
    assert_eq!(r.handle(MidiMsg::NoteOn { ch: 0, note: 60, vel: 100 }), vec![Out::Action { action: MidiAction::Scene(2), puck: None }]);
    // CC action triggers only on a rising edge
    r.learn_action(MidiAction::Play, None);
    r.handle(MidiMsg::Cc { ch: 0, cc: 64, val: 127 });
    assert_eq!(r.handle(MidiMsg::Cc { ch: 0, cc: 64, val: 0 }), vec![]);
    assert_eq!(r.handle(MidiMsg::Cc { ch: 0, cc: 64, val: 127 }), vec![Out::Action { action: MidiAction::Play, puck: None }]);
    assert!(r.handle(MidiMsg::Cc { ch: 0, cc: 64, val: 127 }).is_empty());
    // Mappings come from the scene
    let mut s2 = scene();
    s2.midi.bind(MidiKnob { ch: 0, cc: 7, puck: 1, k: Param::A });
    r.set_scene(&s2);
    assert_eq!(r.map().knobs.len(), 1);
    // Program change, touch, bend, transport
    assert_eq!(r.handle(MidiMsg::Program { ch: 0, prog: 3 }), vec![Out::Recall(3)]);
    assert!(r.handle(MidiMsg::Program { ch: 0, prog: 30 }).is_empty());
    assert_eq!(r.handle(MidiMsg::ChannelPressure { ch: 0, val: 127 }), vec![Out::Touch { press: 1.0, slide: 0.0 }]);
    assert_eq!(r.handle(MidiMsg::Cc { ch: 0, cc: 74, val: 127 }), vec![Out::Touch { press: 1.0, slide: 1.0 }]);
    assert!(matches!(r.handle(MidiMsg::PitchBend { ch: 0, value: -8192 })[0], Out::Bend { value, .. } if (value + 1.0).abs() < 1e-6));
    assert_eq!(r.handle(MidiMsg::Stop), vec![Out::Transport(Transport::Pause)]);
    assert_eq!(r.handle(MidiMsg::Start).len(), 2);
}

#[test]
fn router_wirkt_auf_die_engine() {
    use crate::engine::Synth;
    let mut s = scene();
    let k = add(&mut s, "kick", 0.0);
    s.puck_mut(k).unwrap().level = 0.3;
    let (mut syn, sh) = Synth::standalone(48000.0);
    let h = EngineHandle::new(sh);
    h.set_scene(s.clone());
    let mut r = Router::new();
    r.set_scene(&s);
    r.learn_knob(k, Param::Level);
    r.handle(MidiMsg::Cc { ch: 0, cc: 1, val: 0 });
    for o in r.handle(MidiMsg::Cc { ch: 0, cc: 1, val: 127 }) { assert!(apply(&h, &o).is_none()); }
    for o in r.handle(MidiMsg::Start) { apply(&h, &o); }
    let (mut l, mut rr) = (vec![0.0; 512], vec![0.0; 512]);
    syn.process(&mut l, &mut rr);
    assert!(h.position().playing);
    assert!((h.scene().puck(k).unwrap().level - 1.2).abs() < 1e-5);
    assert!((h.live_value(k, "level").unwrap() - 1.2).abs() < 0.5);
    assert_eq!(apply(&h, &Out::Action { action: MidiAction::Undo, puck: None }), Some(UiAction::Undo));
    // Mute action toggles the puck
    apply(&h, &Out::Action { action: MidiAction::Mute, puck: Some(k) });
    assert!(h.scene().puck(k).unwrap().mute);
}

#[test]
fn uhr_tempo_aus_impulsen() {
    let mut c = ClockIn::new();
    let tick_us = (60_000_000.0f64 / 133.0 / 24.0) as u64; // 133 BPM
    let mut got = None;
    for i in 0..200u64 { if let Some(b) = c.tick(1000 + i * tick_us) { got = Some(b); } }
    assert!((got.unwrap() - 133.0).abs() < 0.5, "{got:?}");
    // Jitter ±5 %
    let mut c = ClockIn::new();
    let mut got = None;
    for i in 0..300u64 { let j = if i % 2 == 0 { 1.05 } else { 0.95 }; if let Some(b) = c.tick(1000 + ((i as f64) * tick_us as f64 * 1.0 + (j - 1.0) * tick_us as f64 * 0.5) as u64) { got = Some(b); } }
    assert!((got.unwrap() - 133.0).abs() < 3.0);
}

#[test]
fn geraetelisten_stuerzen_nicht() { let _ = list_inputs(); let _ = list_outputs(); }

// ------------------------------------------------------------------------------ SMF
#[derive(Debug, PartialEq, Clone)]
struct Note { t: i64, ch: u8, k: u8, vel: u8, end: i64 }
struct Smf { division: u16, tracks: Vec<Vec<(i64, Vec<u8>)>> }
fn read_vlq(b: &[u8], p: &mut usize) -> i64 { let mut v = 0i64; loop { let x = b[*p]; *p += 1; v = (v << 7) | (x & 0x7f) as i64; if x & 0x80 == 0 { break v; } } }
fn read_smf(b: &[u8]) -> Smf {
    assert_eq!(&b[0..4], b"MThd");
    assert_eq!(u32::from_be_bytes([b[4], b[5], b[6], b[7]]), 6);
    assert_eq!(u16::from_be_bytes([b[8], b[9]]), 1);
    let n = u16::from_be_bytes([b[10], b[11]]) as usize;
    let division = u16::from_be_bytes([b[12], b[13]]);
    let mut p = 14;
    let mut tracks = vec![];
    for _ in 0..n {
        assert_eq!(&b[p..p + 4], b"MTrk");
        let len = u32::from_be_bytes([b[p + 4], b[p + 5], b[p + 6], b[p + 7]]) as usize;
        let (mut q, end) = (p + 8, p + 8 + len);
        let (mut t, mut st) = (0i64, 0u8);
        let mut ev = vec![];
        while q < end {
            t += read_vlq(b, &mut q);
            if b[q] == 0xff { let ty = b[q + 1]; q += 2; let l = read_vlq(b, &mut q) as usize; let mut d = vec![0xff, ty]; d.extend(&b[q..q + l]); q += l; ev.push((t, d)); continue; }
            if b[q] & 0x80 != 0 { st = b[q]; q += 1; }
            let l = if st & 0xf0 == 0xc0 || st & 0xf0 == 0xd0 { 1 } else { 2 };
            let mut d = vec![st]; d.extend(&b[q..q + l]); q += l; ev.push((t, d));
        }
        assert_eq!(q, end);
        tracks.push(ev);
        p = end;
    }
    assert_eq!(p, b.len());
    Smf { division, tracks }
}
fn notes_of(tr: &[(i64, Vec<u8>)]) -> Vec<Note> {
    let mut out: Vec<Note> = vec![];
    for (t, d) in tr {
        match d[0] & 0xf0 {
            0x90 => out.push(Note { t: *t, ch: d[0] & 15, k: d[1], vel: d[2], end: -1 }),
            0x80 => { if let Some(n) = out.iter_mut().rev().find(|n| n.k == d[1] && n.end < 0) { n.end = *t; } }
            _ => {}
        }
    }
    out
}

#[test]
fn smf_struktur_tempo_und_schlagzeug() {
    let mut s = scene();
    let k = add(&mut s, "kick", 0.0);
    s.puck_mut(k).unwrap().steps = Some((0..16).map(|i| i % 4 == 0).collect());
    let bytes = export_smf(&s, &MidiExportOptions { bars: Some(2), ..Default::default() });
    let m = read_smf(&bytes);
    assert_eq!(m.division, 480);
    assert_eq!(m.tracks.len(), 2);
    // Tempo track: 120 BPM = 500000 µs
    let tempo = m.tracks[0].iter().find(|(_, d)| d[0] == 0xff && d[1] == 0x51).unwrap();
    assert_eq!(&tempo.1[2..], &[0x07, 0xa1, 0x20]);
    let ts = m.tracks[0].iter().find(|(_, d)| d[0] == 0xff && d[1] == 0x58).unwrap();
    assert_eq!(&ts.1[2..], &[4, 2, 24, 8]);
    let n = notes_of(&m.tracks[1]);
    assert_eq!(n.len(), 8);
    assert!(n.iter().all(|x| x.ch == 9 && x.k == 36 && x.vel == 100));
    assert_eq!(n[1].t, 4 * 120); // Quarter note = 480 ticks
    assert_eq!(n[0].end - n[0].t, 60); // Drums: half step
}

#[test]
fn smf_melodie_swing_ratchet_akzent_und_wahrscheinlichkeit() {
    let mut s = scene();
    s.master.c = 1.0; s.sync_master();
    let b = add(&mut s, "bass", 0.0);
    {
        let p = s.puck_mut(b).unwrap();
        p.steps = Some((0..16).map(|i| i < 4).collect());
        p.acc = Some({ let mut v = vec![false; 16]; v[1] = true; v });
        p.hold = Some({ let mut v = vec![1u8; 16]; v[2] = 2; v });
        p.rat = Some({ let mut v = vec![1u8; 16]; v[3] = 2; v });
    }
    let m = read_smf(&export_smf(&s, &MidiExportOptions { bars: Some(1), ..Default::default() }));
    let n = notes_of(&m.tracks[1]);
    assert_eq!(n[0].ch, 0);
    assert_eq!(n.len(), 5); // Step 3 with two hits
    assert_eq!(n[0].t, 0);
    assert_eq!(n[1].t, 120 + 60); // Swing 100 % = half a step later
    assert_eq!(n[1].vel, 127); // Accent
    assert_eq!(n[0].vel, 100);
    assert_eq!(n[2].t, 240); // Step 2 even → without swing
    assert!(n[2].end - n[2].t > n[0].end - n[0].t); // Hold 2 steps (each mono note until the next)
    assert_eq!(n[3].t, 360 + 60);
    assert_eq!(n[4].t, 360 + 60 + 60);
    // Chord progression, key: root C minor bass base 36 → 36 on the first step
    assert_eq!(n[0].k, 36);
    s.key = 2;
    let m = read_smf(&export_smf(&s, &MidiExportOptions { bars: Some(1), ..Default::default() }));
    assert_eq!(notes_of(&m.tracks[1])[0].k, 38);
    // Probability 0: nothing
    s.puck_mut(b).unwrap().prob = Some(vec![0; 16]);
    let m = read_smf(&export_smf(&s, &MidiExportOptions { bars: Some(1), ..Default::default() }));
    assert!(notes_of(&m.tracks[1]).is_empty());
}

#[test]
fn smf_stumme_fehlen_kanaele_und_tonart() {
    let mut s = scene();
    let a = add(&mut s, "bass", 0.0);
    let b = add(&mut s, "arp", 10.0);
    let c = add(&mut s, "kick", 20.0);
    s.puck_mut(b).unwrap().mute = true;
    let m = read_smf(&export_smf(&s, &MidiExportOptions { bars: Some(1), ..Default::default() }));
    assert_eq!(m.tracks.len(), 3); // Tempo + bass + kick
    assert!(audible(&s, a) && !audible(&s, b) && audible(&s, c));
    // Melody channels skip 10 (index 9)
    let mut s2 = scene();
    for i in 0..11 { add(&mut s2, "bass", i as f32); }
    let m = read_smf(&export_smf(&s2, &MidiExportOptions { bars: Some(1), ..Default::default() }));
    let chans: Vec<u8> = m.tracks[1..].iter().filter_map(|t| notes_of(t).first().map(|n| n.ch)).collect();
    assert!(!chans.contains(&9));
    assert_eq!(chans[9], 10);
    // Key signature
    assert_eq!(key_signature(0, "major"), (0, 0));
    assert_eq!(key_signature(7, "major"), (1, 0));
    assert_eq!(key_signature(9, "minor"), (0, 1)); // A minor
    assert_eq!(key_signature(0, "minor"), (-3, 1)); // C minor
    assert_eq!(default_bars(&scene()), 4);
    let mut s3 = scene(); s3.prog = "pop".into();
    assert_eq!(default_bars(&s3), 8);
    // Length: default 4 bars → track end
    let m = read_smf(&export_smf(&scene(), &MidiExportOptions::default()));
    assert_eq!(m.tracks[0].last().unwrap().0, 4 * 16 * 120);
}

#[test]
fn smf_stunde_der_wahrheit_gate_und_chord() {
    // GATE halves the steps, chord puck delivers multiple notes
    let mut s = scene();
    let k = add(&mut s, "kick", 0.0);
    s.puck_mut(k).unwrap().steps = Some(vec![true; 16]);
    let g = s.add_puck("gate", 20.0, 100.0);
    {
        let p = s.puck_mut(g).unwrap(); p.a = 1.0; p.b = 0.17; p.c = 0.0; // every 2nd
    }
    let m = read_smf(&export_smf(&s, &MidiExportOptions { bars: Some(1), ..Default::default() }));
    assert_eq!(notes_of(&m.tracks[1]).len(), 8);
    let mut s = scene();
    let c = add(&mut s, "chord", 0.0);
    s.puck_mut(c).unwrap().steps = Some((0..16).map(|i| i == 0).collect());
    let m = read_smf(&export_smf(&s, &MidiExportOptions { bars: Some(1), ..Default::default() }));
    assert!(notes_of(&m.tracks[1]).len() >= 3, "Akkord = mehrere Töne gleichzeitig");
}

// ------------------------------------------------------------------------------ Pitch bend, aftertouch, MPE
fn mods(o: &[Out]) -> Vec<(PuckId, Option<u8>, ModKind, f32)> {
    o.iter().filter_map(|x| if let Out::Modulate { puck, note, kind, value } = x { Some((*puck, *note, *kind, *value)) } else { None }).collect()
}

#[test]
fn pitch_bend_wirkt_auf_ausgewaehlten_puck_mit_bereich() {
    let mut s = scene();
    let b = add(&mut s, "bass", 0.0);
    let k = add(&mut s, "kick", 10.0);
    let mut r = Router::new();
    r.set_scene(&s);
    // without selection and without held notes: nothing to bend (raw value is still reported)
    let o = r.handle(MidiMsg::PitchBend { ch: 0, value: 8191 });
    assert!(matches!(o[0], Out::Bend { .. }) && mods(&o).is_empty());
    r.selected = Some(b);
    let o = r.handle(MidiMsg::PitchBend { ch: 0, value: -8192 });
    let m = mods(&o);
    assert_eq!(m.len(), 1);
    assert_eq!((m[0].0, m[0].1, m[0].2), (b, None, ModKind::Bend));
    assert!((m[0].3 + 2.0).abs() < 1e-5, "Standard ±2: {}", m[0].3);
    r.bend_range = 12.0;
    let m = mods(&r.handle(MidiMsg::PitchBend { ch: 0, value: 4096 }));
    assert!((m[0].3 - 6.0).abs() < 1e-3, "{}", m[0].3);
    // Drums are never bent
    r.selected = Some(k);
    assert!(mods(&r.handle(MidiMsg::PitchBend { ch: 0, value: 8191 })).is_empty());
}

#[test]
fn aftertouch_kanal_und_poly() {
    let mut s = scene();
    let b = add(&mut s, "bass", 0.0);
    let mut r = Router::new();
    r.selected = Some(b);
    r.set_scene(&s);
    r.handle(MidiMsg::NoteOn { ch: 0, note: 48, vel: 100 });
    let m = mods(&r.handle(MidiMsg::ChannelPressure { ch: 0, val: 127 }));
    assert_eq!(m, vec![(b, None, ModKind::Pressure, 1.0)]);
    let m = mods(&r.handle(MidiMsg::PolyPressure { ch: 0, note: 48, val: 127 }));
    assert_eq!(m, vec![(b, Some(48), ModKind::Pressure, 1.0)]);
    let m = mods(&r.handle(MidiMsg::Cc { ch: 0, cc: 74, val: 127 }));
    assert_eq!(m, vec![(b, None, ModKind::Slide, 1.0)]);
    // Release resets the poly pressure of the note
    let o = r.handle(MidiMsg::NoteOff { ch: 0, note: 48, vel: 0 });
    assert_eq!(mods(&o), vec![(b, Some(48), ModKind::Pressure, 0.0)]);
}

#[test]
fn mpe_je_note_bend_druck_slide() {
    let mut s = scene();
    let b = add(&mut s, "bass", 0.0);
    let mut r = Router::new();
    r.selected = Some(b);
    r.set_scene(&s);
    // Configuration: master channel 1, 8 members (RPN 6) → MPE is detected
    assert!(!r.mpe_active());
    for (cc, v) in [(101u8, 0u8), (100, 6), (6, 8)] { r.handle(MidiMsg::Cc { ch: 0, cc, val: v }); }
    assert!(r.mpe_active());
    // Bend before the note (channel 2 = index 1), then note: expression applies from the start
    r.handle(MidiMsg::PitchBend { ch: 1, value: 8191 });
    let o = r.handle(MidiMsg::NoteOn { ch: 1, note: 60, vel: 100 });
    assert!(matches!(o[0], Out::NoteOn { puck, note: 60, .. } if puck == b));
    let m = mods(&o);
    assert!(m.iter().any(|x| x.1 == Some(60) && x.2 == ModKind::Bend && (x.3 - 48.0 * 8191.0 / 8192.0).abs() < 1e-2), "{m:?}");
    // second note on channel 3: own bend, the first stays untouched
    r.handle(MidiMsg::NoteOn { ch: 2, note: 64, vel: 100 });
    let m = mods(&r.handle(MidiMsg::PitchBend { ch: 2, value: -4096 }));
    assert_eq!(m.len(), 1);
    assert_eq!((m[0].0, m[0].1, m[0].2), (b, Some(64), ModKind::Bend));
    assert!((m[0].3 + 24.0).abs() < 1e-3);
    // Pressure and slide per note
    let m = mods(&r.handle(MidiMsg::ChannelPressure { ch: 1, val: 127 }));
    assert_eq!(m, vec![(b, Some(60), ModKind::Pressure, 1.0)]);
    let m = mods(&r.handle(MidiMsg::Cc { ch: 2, cc: 74, val: 64 }));
    assert_eq!((m[0].1, m[0].2), (Some(64), ModKind::Slide));
    // Master channel: global, range ±2
    let m = mods(&r.handle(MidiMsg::PitchBend { ch: 0, value: 8191 }));
    assert_eq!((m[0].1, m[0].2), (None, ModKind::Bend));
    assert!((m[0].3 - 2.0).abs() < 1e-2);
    // RPN 0 of the controller changes the range of a member
    for (cc, v) in [(101u8, 0u8), (100, 0), (6, 12)] { r.handle(MidiMsg::Cc { ch: 2, cc, val: v }); }
    let m = mods(&r.handle(MidiMsg::PitchBend { ch: 2, value: 8191 }));
    assert!((m[0].3 - 12.0).abs() < 0.01, "{}", m[0].3);
    // Note off: pressure/slide end, bend stays (tail), channel state is reset for the next note
    let o = r.handle(MidiMsg::NoteOff { ch: 1, note: 60, vel: 0 });
    assert!(matches!(o[0], Out::NoteOff { .. }));
    assert!(mods(&o).iter().all(|x| x.2 != ModKind::Bend));
    let o = r.handle(MidiMsg::NoteOn { ch: 1, note: 62, vel: 90 });
    assert!(mods(&o).iter().any(|x| x.2 == ModKind::Bend && x.3 == 0.0));
    // MPE off: channel bend global again
    r.set_mpe(MpeMode::Off);
    let m = mods(&r.handle(MidiMsg::PitchBend { ch: 1, value: 8191 }));
    assert!(m.iter().all(|x| x.1.is_none()));
}

#[test]
fn bend_bis_in_die_engine_verdoppelt_die_frequenz() {
    use crate::engine::Synth;
    use crate::voices::util_b::testutil::{peak_near, spectrum};
    let mut s = scene();
    let b = add(&mut s, "bass", 0.0);
    {
        let p = s.puck_mut(b).unwrap();
        p.c = 0.0; // Sub sine
        p.steps = Some(vec![false; 16]);
    }
    let measure = |bend: Option<f32>| -> f32 {
        let (mut syn, sh) = Synth::standalone(48000.0);
        let h = EngineHandle::new(sh);
        h.set_scene(s.clone());
        let mut r = Router::new();
        r.set_scene(&s);
        r.selected = Some(b);
        let (mut l, mut rr) = (vec![0.0; 256], vec![0.0; 256]);
        syn.process(&mut l, &mut rr);
        for o in r.handle(MidiMsg::NoteOn { ch: 0, note: 45, vel: 120 }) { apply(&h, &o); }
        if let Some(semi) = bend {
            // Wheel fully up with range = desired semitones
            r.bend_range = semi;
            for o in r.handle(MidiMsg::PitchBend { ch: 0, value: 8191 }) { apply(&h, &o); }
        }
        let mut out = vec![];
        for _ in 0..300 { let (mut l, mut rr) = (vec![0.0; 256], vec![0.0; 256]); syn.process(&mut l, &mut rr); out.extend(l); }
        let seg = &out[out.len() - 32768..];
        let sp = spectrum(seg, 32768);
        let (f, _) = peak_near(&sp, 32768, 48000.0, 110.0 * if bend.is_some() { 2.0 } else { 1.0 }, 100.0);
        f
    };
    let (f0, f1) = (measure(None), measure(Some(12.0 * 8192.0 / 8191.0)));
    let cents = 1200.0 * (f1 / f0).log2();
    assert!((cents - 1200.0).abs() < 10.0, "{f0} → {f1}: {cents} Cent");
}
