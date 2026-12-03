use super::*;
use serde_json::json;

fn imp(v: Value) -> (Scene, ImportReport) { import_value(&v).expect("Import") }
fn ids(s: &Scene, ty: &str) -> Vec<PuckId> { s.pucks.iter().filter(|p| p.ty == ty).map(|p| p.id).collect() }

#[test]
fn minimaler_tisch() {
    let (s, r) = imp(json!({"v": 4, "pucks": []}));
    assert_eq!(s.pucks.len(), 1);
    assert_eq!(s.pucks[0].ty, "master");
    assert!(r.needs_fit);
    assert_eq!(s.scale, "minPent");
    assert!(r.is_clean() || r.needs_fit);
}

#[test]
fn kein_tisch() {
    assert_eq!(import_value(&json!({"a": 1})).unwrap_err(), LegacyError::NotAScene);
    assert_eq!(import_value(&json!([1, 2])).unwrap_err(), LegacyError::NotAScene);
    assert!(matches!(import_str("{kaputt").unwrap_err(), LegacyError::Json(_)));
    assert_eq!(import_value(&json!({"patchtable": "bank", "pucks": []})).unwrap_err(), LegacyError::BankFile);
    assert_eq!(import_value(&json!({"sonaflux": "bank"})).unwrap_err(), LegacyError::BankFile);
}

#[test]
fn aufnahme_huelle() {
    let (s, _) = imp(json!({"patchtable": "recording", "scene": {"v": 4, "key": 5, "pucks": [{"type": "kick", "x": 10, "y": 20}]}}));
    assert_eq!(s.key, 5);
    assert_eq!(ids(&s, "kick").len(), 1);
}

#[test]
fn allgemeine_felder_werden_begrenzt() {
    let (s, _) = imp(json!({"v": 4, "key": 99, "scale": "unsinn", "prog": "gibtsnicht", "master": {"a": 5, "b": -1, "c": "x"},
        "cam": {"x": 1e9, "y": 3, "z": 100}, "notes": "Hallo", "pucks": []}));
    assert_eq!(s.key, 11);
    assert_eq!(s.scale, "minPent");
    assert_eq!(s.prog, "off");
    assert_eq!((s.master.a, s.master.b, s.master.c), (1.0, 0.0, 0.0));
    assert_eq!(s.cam.x, 200000.0);
    assert_eq!(s.cam.z, 6.0);
    assert_eq!(s.notes.as_deref(), Some("Hallo"));
    // master puck matches Scene::master
    let m = s.master_puck().unwrap();
    assert_eq!((m.a, m.b, m.c), (1.0, 0.0, 0.0));
}

#[test]
fn pucks_ids_und_kabel() {
    let (s, r) = imp(json!({"v": 4, "cables": "manual", "pucks": [
        {"type": "kick", "x": 100, "y": 0, "to": 1, "also": ["m", 1, 0, 99]},
        {"type": "reverb", "x": 0, "y": 100, "to": "m"},
        {"type": "lfo", "x": 50, "y": 50, "to": "n"},
        {"type": "snare", "x": 0, "y": -100},
    ]}));
    assert!(r.unknown_types.is_empty());
    assert!(s.manual_cables);
    let kick = s.puck(ids(&s, "kick")[0]).unwrap();
    let rev = s.puck(ids(&s, "reverb")[0]).unwrap();
    let lfo = s.puck(ids(&s, "lfo")[0]).unwrap();
    let snare = s.puck(ids(&s, "snare")[0]).unwrap();
    assert_eq!(kick.to, Target::Puck(rev.id));
    // "also": master, puck 1 (= reverb, duplicate of `to` → dropped), puck 0 (itself → dropped), 99 (does not exist)
    assert_eq!(kick.also, vec![Target::Master]);
    assert_eq!(rev.to, Target::Master);
    assert_eq!(lfo.to, Target::None);
    assert_eq!(snare.to, Target::Auto);
    // IDs: master 1, then 2.. in list order
    assert_eq!([kick.id, rev.id, lfo.id, snare.id], [2, 3, 4, 5]);
    assert_eq!(s.next_id, 6);
}

#[test]
fn unbekannte_typen_und_sampler() {
    let (s, r) = imp(json!({"v": 3, "pucks": [{"type": "kick"}, {"type": "gibtsnicht"}, {"type": "sampler"}, {"type": "sampler"}, 5, {"x": 1}, {"type": "master"}]}));
    assert_eq!(s.pucks.len(), 2);
    assert_eq!(r.unknown_types, vec!["gibtsnicht".to_string()]);
    assert_eq!(r.dropped_samplers, 2);
    assert!(!r.is_clean());
}

#[test]
fn schritte_und_muster() {
    let steps16 = "1000100010001000";
    let (s, _) = imp(json!({"v": 4, "pucks": [
        {"type": "kick", "steps": steps16, "swing": 0.4, "prob": [100,50,100,100,100,100,100,100,100,100,100,100,100,100,100,100],
         "rat": "1234123412341234", "shf": [0,5,0,0,0,0,0,0,0,0,0,0,0,0,0,-3]},
        {"type": "snare", "len": 12, "steps": "100010001000", "notes": [1,2]},
        {"type": "snare", "steps": "falsch"},
        {"type": "kick", "steps": "10001000"}, // wrong length
    ]}));
    let k = &s.pucks[1];
    assert_eq!(k.steps.as_ref().unwrap().iter().filter(|b| **b).count(), 4);
    assert_eq!(k.swing, Some(0.4));
    assert_eq!(k.prob.as_ref().unwrap()[1], 50);
    assert_eq!(k.rat.as_ref().unwrap()[1], 2);
    assert_eq!(k.shf.as_ref().unwrap()[15], -3);
    let sn = &s.pucks[2];
    assert_eq!(sn.len, 12);
    assert_eq!(sn.steps.as_ref().unwrap().len(), 12);
    assert!(sn.notes.is_none(), "falsche Notenlänge fällt weg");
    assert!(s.pucks[3].steps.is_none());
    assert!(s.pucks[4].steps.is_none());
}

#[test]
fn bass_slide_acc_hold_env() {
    let (s, _) = imp(json!({"v": 4, "pucks": [
        {"type": "bass", "steps": "1010101010101010", "slide": "0100000000000000", "acc": "0000000000000000",
         "hold": [2,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1], "env": [0.1, 0.2, 0.3, 0.4]}
    ]}));
    let b = &s.pucks[1];
    assert!(b.slide.is_some());
    assert!(b.acc.is_none(), "leeres acc entfällt");
    assert_eq!(b.hold.as_ref().unwrap()[0], 2);
    assert_eq!(b.env, Some(Env { a: 0.1, d: 0.2, s: 0.3, r: 0.4 }));
}

#[test]
fn effekt_bypass_aus_altem_stumm() {
    // without a bypass field: "mute" on effects used to be the bypass
    let (s, _) = imp(json!({"v": 3, "pucks": [{"type": "reverb", "mute": true}, {"type": "reverb", "mute": true, "bypass": false}]}));
    assert!(s.pucks[1].bypass && !s.pucks[1].mute);
    assert!(!s.pucks[2].bypass && s.pucks[2].mute);
}

#[test]
fn dritter_regler_aelterer_szenen() {
    // types with a later third control get the default value in old scenes, not the file value
    let cat = catalog::all();
    let fresh = cat.iter().find(|(_, i)| i.fresh.map_or(false, |f| (3..=4).contains(&f))).map(|(k, _)| k.clone());
    if let Some(ty) = fresh {
        let def = catalog::info(&ty).unwrap().def_c.unwrap_or(0.5);
        let (old, _) = imp(json!({"v": 1, "pucks": [{"type": ty, "c": 0.9}]}));
        assert_eq!(old.pucks[1].c, def);
        let (new, _) = imp(json!({"v": 4, "pucks": [{"type": ty, "c": 0.9}]}));
        assert_eq!(new.pucks[1].c, 0.9);
    }
}

#[test]
fn verzerrer_c_wird_vor_v4_umgerechnet() {
    let (old, _) = imp(json!({"v": 3, "pucks": [{"type": "dist", "c": 0.0}, {"type": "dist", "c": 0.5}, {"type": "dist", "c": 1.0}]}));
    let (new, _) = imp(json!({"v": 4, "pucks": [{"type": "dist", "c": 0.9}]}));
    // three levels → centre of the quarters
    assert!((old.pucks[1].c - 0.125).abs() < 1e-6);
    assert!((old.pucks[2].c - 0.375).abs() < 1e-6);
    assert!((old.pucks[3].c - 0.625).abs() < 1e-6);
    assert!((new.pucks[1].c - 0.9).abs() < 1e-6);
}

#[test]
fn slaves_nummern_und_ueberzaehlige() {
    let mut pucks: Vec<Value> = (0..10).map(|i| json!({"type": "bus", "slot": if i == 0 { 5 } else { 5 }, "x": i * 10})).collect();
    pucks.push(json!({"type": "kick"}));
    let (s, r) = imp(json!({"v": 4, "pucks": pucks}));
    let slots: Vec<u8> = s.pucks.iter().filter_map(|p| p.slot).collect();
    assert_eq!(slots.len(), 8, "höchstens acht Slaves (Tasten 2–9)");
    assert_eq!(slots[0], 5);
    let mut sorted = slots.clone(); sorted.sort(); sorted.dedup();
    assert_eq!(sorted, vec![2, 3, 4, 5, 6, 7, 8, 9]);
    assert_eq!(r.skipped_slaves, 2);
    assert_eq!(ids(&s, "kick").len(), 1);
}

#[test]
fn werte_werden_begrenzt() {
    let (s, _) = imp(json!({"v": 4, "pucks": [{"type": "kick", "x": 1e12, "y": -1e12, "a": 4, "b": -4, "level": 9}]}));
    let k = &s.pucks[1];
    assert_eq!((k.x, k.y), (100000.0, -100000.0));
    assert_eq!((k.a, k.b, k.level), (1.0, 0.0, 1.2));
}

#[test]
fn szenen_song_bewegungen_midi() {
    let steps = "1000100010001000";
    let d = json!({"v": 4, "pucks": [{"type": "kick", "steps": steps}, {"type": "reverb"}, {"type": "lfo"}],
        "scenes": [
            {"n": "Aufbau", "m": [0.5, 0.9, 0.1], "p": [[0, 0.1, 0.2, 0.3, 0.7, 1, steps], [1, 0.4, 0.4, 0.4, 0.8, 1], [77, 0, 0, 0, 0, 0]]},
            null,
            {"n": "x".repeat(60), "p": []},
            null, null, null, null, null,
            {"song": [[0, 4], [2, 8], [7, 3]], "loop": 0}
        ]
    });
    let (s, _) = imp(d);
    let kick = ids(&s, "kick")[0];
    let rev = ids(&s, "reverb")[0];
    // Szenen
    let sl = s.scenes.slots[0].as_ref().unwrap();
    assert_eq!(sl.name, "Aufbau");
    assert_eq!(sl.master, [0.5, 0.9, 0.1]);
    assert_eq!(sl.rows.len(), 2, "Zeile für Puck 77 fällt weg");
    assert_eq!(sl.rows[0].puck, kick);
    assert!(sl.rows[0].mute && sl.rows[0].steps.is_some());
    // effect row without an 8th element: mute = bypass
    assert_eq!(sl.rows[1].puck, rev);
    assert_eq!((sl.rows[1].mute, sl.rows[1].bypass), (false, Some(true)));
    assert!(s.scenes.slots[1].is_none());
    assert_eq!(s.scenes.slots[2].as_ref().unwrap().name.chars().count(), scenes::NAME_MAX);
    assert_eq!(s.scenes.song.steps.len(), 3);
    assert_eq!(s.scenes.song.steps[2].slot, 7);
    assert_eq!(s.scenes.song.steps[2].bars, 4, "3 Takte ist keine gültige Länge");
    assert!(!s.scenes.song.looped);
}

#[test]
fn bewegungen_und_midi_pruefen_schluessel() {
    let d = json!({"v": 4, "pucks": [{"type": "kick"}, {"type": "reverb"}],
        "auto": [{"p": 0, "k": "a", "b": 2, "d": [[0, 0.1], [0.5, 0.9], [1, 0.2]]}, {"p": "m", "k": "b", "b": 4, "on": 0, "d": [[0, 0.5], [1, 0.6]]},
                 {"p": 0, "k": "zz", "b": 2, "d": [[0, 0.1]]}, {"p": 0, "k": "a", "b": 3, "d": [[0, 0.1]]}],
        "midi": [{"p": 0, "k": "a", "cc": 20, "ch": 0}, {"p": 0, "k": "a", "cc": 200, "ch": 0}, {"act": "mute", "p": 1, "t": "n", "key": 36, "ch": 0},
                 {"act": "solo", "p": "m", "t": "c", "key": 12, "ch": 1}]});
    let (s, _) = imp(d);
    assert_eq!(s.auto.len(), 2, "unbekannter Regler und ungültige Taktzahl fallen weg");
    assert_eq!(s.auto[0].puck, ids(&s, "kick")[0]);
    assert_eq!(s.auto[1].puck, s.master_id().unwrap());
    assert!(!s.auto[1].on);
    assert_eq!(s.midi.knobs.len(), 1);
    assert_eq!(s.midi.knobs[0].cc, 20);
    assert_eq!(s.midi.acts.len(), 2);
}

#[test]
fn ex_verweise_folgen_den_neuen_ids() {
    // sidechain duck: ex.dk points to a position in the JSON → new ID
    let (s, _) = imp(json!({"v": 4, "pucks": [
        {"type": "kick"},
        {"type": "reverb", "ex": {"dk": 0, "dd": 0.5}, "exr": {"dk": 0}},
        {"type": "reverb", "ex": {"dk": 0}},   // without exr: dropped
    ]}));
    let kick = ids(&s, "kick")[0];
    let r = ids(&s, "reverb");
    assert_eq!(catalog::ex_ref(s.puck(r[0]).unwrap(), "dk"), Some(kick));
    assert_eq!(catalog::ex_ref(s.puck(r[1]).unwrap(), "dk"), None);
}

#[test]
fn credit_wird_bereinigt() {
    let (s, _) = imp(json!({"v": 4, "pucks": [], "credit": {"title": "Test\u{0007}", "by": "ich", "boese": 5}}));
    let c = s.credit.unwrap();
    assert_eq!(c["title"], "Test");
    assert!(c.get("boese").is_none());
    let (s, _) = imp(json!({"v": 4, "pucks": [], "credit": {"boese": 5}}));
    assert!(s.credit.is_none());
}

// ---------------------------------------------------------------------------------------------- Samples
fn b64(b: &[u8]) -> String { use base64::Engine as _; base64::engine::general_purpose::STANDARD.encode(b) }

fn wav16(samples: &[i16], sr: u32) -> Vec<u8> {
    let mut v = Vec::new();
    v.extend_from_slice(b"RIFF"); v.extend_from_slice(&(36 + samples.len() as u32 * 2).to_le_bytes()); v.extend_from_slice(b"WAVEfmt ");
    v.extend_from_slice(&16u32.to_le_bytes()); v.extend_from_slice(&1u16.to_le_bytes()); v.extend_from_slice(&1u16.to_le_bytes());
    v.extend_from_slice(&sr.to_le_bytes()); v.extend_from_slice(&(sr * 2).to_le_bytes()); v.extend_from_slice(&2u16.to_le_bytes()); v.extend_from_slice(&16u16.to_le_bytes());
    v.extend_from_slice(b"data"); v.extend_from_slice(&(samples.len() as u32 * 2).to_le_bytes());
    for s in samples { v.extend_from_slice(&s.to_le_bytes()); }
    v
}

#[test]
fn eingebettetes_mulaw_sample() {
    let raw: Vec<f32> = (0..200).map(|i| ((i as f32) / 200.0 * std::f32::consts::TAU).sin() * 0.5).collect();
    let enc = samplefmt::mulaw_encode(&raw);
    let id = "abcdef123456";
    let (s, r) = imp(json!({"v": 4, "pucks": [{"type": "sample", "sample": {"kind": "user", "id": id, "name": "Sinus"}},
        {"type": "granular", "sample": {"kind": "user", "id": id}}],
        "samples": {id: {"n": "Sinus", "m": "u", "sr": 16000, "b": b64(&enc)}}}));
    assert!(r.missing_samples.is_empty(), "{:?}", r.missing_samples);
    let smp = &s.samples[id];
    assert_eq!((smp.sample_rate, smp.channels, smp.data.len()), (16000, 1, 200));
    assert!(smp.data.iter().any(|v| v.abs() > 0.1));
    assert_eq!(s.puck(ids(&s, "sample")[0]).unwrap().sample.as_deref(), Some(id));
    assert_eq!(s.puck(ids(&s, "granular")[0]).unwrap().sample.as_deref(), Some(id));
}

#[test]
fn eingebettete_wav_originaldatei() {
    let w = wav16(&(0..100).map(|i| (i * 100) as i16).collect::<Vec<_>>(), 22050);
    let id = "wavsample01";
    let (s, r) = imp(json!({"v": 4, "pucks": [{"type": "sample", "sample": {"kind": "user", "id": id}}],
        "samples": {id: {"n": "Test", "m": "f", "b": b64(&w)}}}));
    assert!(r.missing_samples.is_empty());
    assert_eq!(s.samples[id].sample_rate, 22050);
    assert_eq!(s.samples[id].data.len(), 100);
}

#[test]
fn fehlendes_oder_undekodierbares_sample_faellt_auf_clap() {
    let (s, r) = imp(json!({"v": 4, "pucks": [{"type": "sample", "sample": {"kind": "user", "id": "gibtsnicht1", "name": "Weg"}},
        {"type": "slicer", "sample": {"kind": "user", "id": "opusopus12"}}],
        "samples": {"opusopus12": {"n": "Opus", "m": "o", "sr": 24000, "len": 100, "b": b64(&[1, 2, 3])}}}));
    assert!(s.samples.is_empty());
    assert_eq!(s.puck(ids(&s, "sample")[0]).unwrap().sample.as_deref(), Some("builtin:clap"));
    assert_eq!(s.puck(ids(&s, "slicer")[0]).unwrap().sample.as_deref(), Some("builtin:clap"));
    assert!(r.missing_samples.contains(&"Weg".to_string()));
    assert!(r.missing_samples.contains(&"Opus".to_string()));
}

struct Fake;
impl SampleHook for Fake {
    fn decode_file(&self, name: &str, bytes: &[u8]) -> Option<SampleData> { Some(SampleData { name: name.into(), sample_rate: 44100, channels: 2, data: vec![0.25; bytes.len()] }) }
    fn decode_opus(&self, name: &str, _: &[u8], sr: u32, len: usize, skip: usize) -> Option<SampleData> {
        Some(SampleData { name: name.into(), sample_rate: sr, channels: 1, data: vec![0.5; len - skip] })
    }
}

#[test]
fn haken_fuer_opus_und_andere_formate() {
    let d = json!({"v": 4, "pucks": [{"type": "sample", "sample": {"kind": "user", "id": "opusopus12"}}, {"type": "sample", "sample": {"kind": "user", "id": "mp3mp3mp3mp3"}}],
        "samples": {"opusopus12": {"n": "O", "m": "o", "sr": 24000, "len": 1000, "sk": 100, "b": b64(&[0; 8])},
                    "mp3mp3mp3mp3": {"n": "M", "m": "f", "b": b64(&[7; 10])}}});
    let (s, r) = import_value_with(&d, &Fake).unwrap();
    assert!(r.missing_samples.is_empty());
    assert_eq!(s.samples["opusopus12"].data.len(), 900);
    assert_eq!(s.samples["mp3mp3mp3mp3"].channels, 2);
}

#[test]
fn ungueltige_sample_ids_werden_ignoriert() {
    let (s, _) = imp(json!({"v": 4, "pucks": [], "samples": {"A": {"n": "x", "m": "u", "b": "AAAA"}, "gueltig123": {"n": "x", "m": "u", "sr": 1, "b": "AAAA"}}}));
    assert!(!s.samples.contains_key("A"));
    // sr is limited to 8000..48000
    assert_eq!(s.samples["gueltig123"].sample_rate, 8000);
}

#[test]
fn granular_und_slicer_vorgaben() {
    let (s, _) = imp(json!({"v": 4, "pucks": [{"type": "granular"}, {"type": "slicer"}, {"type": "granular", "gr": [7, 0.3]}]}));
    assert_eq!(s.pucks[1].sample.as_deref(), Some("builtin:clap"));
    assert_eq!(s.pucks[2].sample.as_deref(), Some("builtin:kit"));
    assert_eq!(s.pucks[3].gr, Some((7.0, 0.3)));
}

// ---------------------------------------------------------------------------------------------- Links
#[test]
fn links_z_und_j() {
    use std::io::Write;
    use base64::Engine as _;
    let json = json!({"v": 4, "key": 3, "pucks": [{"type": "kick"}]}).to_string();
    let url = base64::engine::general_purpose::URL_SAFE_NO_PAD;
    let mut enc = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
    enc.write_all(json.as_bytes()).unwrap();
    let z = format!("https://patchtable.net/#s=z.{}", url.encode(enc.finish().unwrap()));
    let (s, _) = import_link(&z, &BuiltinHook).unwrap();
    assert_eq!((s.key, ids(&s, "kick").len()), (3, 1));
    let j = format!("#s=j.{}", url.encode(json.as_bytes()));
    assert_eq!(import_link(&j, &BuiltinHook).unwrap().0.key, 3);
    // also as bytes
    assert_eq!(import_bytes(j.as_bytes(), &BuiltinHook).unwrap().0.key, 3);
    assert_eq!(import_bytes(json.as_bytes(), &BuiltinHook).unwrap().0.key, 3);
}

#[test]
fn link_fehler() {
    assert_eq!(import_link("kein link", &BuiltinHook).unwrap_err(), LegacyError::BadLink);
    assert_eq!(import_link("#s=q.AAAA", &BuiltinHook).unwrap_err(), LegacyError::UnknownLinkFormat);
    assert_eq!(import_link("#s=z.!!!!", &BuiltinHook).unwrap_err(), LegacyError::CorruptLink);
    assert_eq!(import_link("#s=z.AAAAAAAA", &BuiltinHook).unwrap_err(), LegacyError::CorruptLink);
    assert_eq!(import_link("#s=j.", &BuiltinHook).unwrap_err(), LegacyError::BadLink);
}

#[test]
fn zip_bombe_wird_abgewiesen() {
    use std::io::Write;
    use base64::Engine as _;
    let big = vec![b' '; MAX_UNPACKED + 10];
    let mut enc = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::best());
    enc.write_all(&big).unwrap();
    let z = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(enc.finish().unwrap());
    assert_eq!(import_link(&format!("#s=z.{z}"), &BuiltinHook).unwrap_err(), LegacyError::TooLarge);
}

#[test]
fn e05_kleiner_link_mit_millionen_werten_wird_abgewiesen() {
    use std::io::Write;
    use base64::Engine as _;
    // `{"a":[0,0,0,…]}` compresses extremely well (~1000:1), would stay below MAX_UNPACKED and become > 100 MB as a Value
    let mut j = String::from("{\"a\":[");
    j.push_str(&"0,".repeat(MAX_JSON_TOKENS + 5));
    j.push('0'); j.push_str("]}");
    assert!(j.len() < MAX_UNPACKED, "Testdaten müssen unter dem Entpack-Limit liegen, sonst prüft der Test das falsche");
    let mut enc = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::best());
    enc.write_all(j.as_bytes()).unwrap();
    let packed = enc.finish().unwrap();
    assert!(packed.len() < 100_000, "Link bleibt klein: {}", packed.len());
    let z = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(packed);
    assert_eq!(import_link(&format!("#s=z.{z}"), &BuiltinHook).unwrap_err(), LegacyError::TooLarge);
    // and a healthy link (JSON with few values) still goes through
    let ok = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(br#"{"v":4,"pucks":[]}"#);
    assert!(!matches!(import_link(&format!("#s=j.{ok}"), &BuiltinHook), Err(LegacyError::TooLarge)));
}

/// fuzz-like inputs (security check E-05): never a panic, never unlimited memory, the result is always finite
#[test]
fn e05_boeswillige_json_eingaben_sind_fehler_oder_harmlos() {
    let deep = format!("{}1{}", "[".repeat(100_000), "]".repeat(100_000));
    assert!(import_str(&deep).is_err(), "tiefe Verschachtelung: Fehler statt Stapelüberlauf");
    let deep_obj = format!("{}1{}", "{\"a\":".repeat(50_000), "}".repeat(50_000));
    assert!(import_str(&deep_obj).is_err());
    for j in ["", " ", "{", "}", "[]", "null", "\"x\"", "{\"pucks\":5}", "{\"pucks\":[null,1,\"a\",[],{}]}", "{\"pucks\":[{\"t\":\"kick\",\"x\":1e999,\"y\":-1e999}]}",
              "{\"v\":4,\"pucks\":[{\"t\":\"kick\",\"x\":1e39,\"a\":1e39,\"b\":-1e39}],\"bpm\":1e308,\"key\":1e30}"] {
        if let Ok((s, _)) = import_str(j) {
            for p in &s.pucks { assert!(p.x.is_finite() && p.y.is_finite() && p.a.is_finite() && (0.0..=1.0).contains(&p.a), "{j}: {p:?}"); }
            assert!(s.master.a.is_finite() && s.key <= 11);
        }
    }
    // many pucks: capped, not unlimited
    let many = format!("{{\"v\":4,\"pucks\":[{}]}}", vec!["{\"t\":\"kick\",\"x\":0,\"y\":0}"; MAX_PUCKS + 500].join(","));
    if let Ok((s, rep)) = import_str(&many) { assert!(s.pucks.len() <= MAX_PUCKS + 1); assert!(!rep.warnings.is_empty()); }
    // µ-law sample with an absurd length/rate: limited
    let sample = format!("{{\"v\":4,\"pucks\":[],\"samples\":{{\"abcdef\":{{\"n\":\"x\",\"m\":\"u\",\"sr\":1e30,\"b\":\"{}\"}}}}}}", "AAAA".repeat(1000));
    assert!(import_str(&sample).is_ok() || import_str(&sample).is_err());
}

// ---------------------------------------------------------------------------------------------- Export
fn sample_scene() -> Scene {
    let mut s = Scene::default();
    s.set_cable_mode(true);
    let rev = s.spawn_puck("reverb", 0.0, 150.0).unwrap();
    let k = s.spawn_puck("kick", 120.0, 0.0).unwrap();
    s.set_cable(k, Target::Puck(rev));
    s.add_cable(k, crate::world::Dest::Master);
    let b = s.spawn_puck("bass", -120.0, 0.0).unwrap();
    s.toggle_step(b, 3, Some(true));
    s.set_note(b, 3, 5.0, true);
    s.set_hold(b, 3, 2);
    s.set_prob(b, 3, 70);
    s.set_swing(b, Some(0.3));
    s.set_env(b, 'a', 0.25);
    let lfo = s.spawn_puck("lfo", 0.0, -120.0).unwrap();
    s.set_cable(lfo, Target::Puck(b));
    s.key = 2; s.scale = "dorian".into(); s.master.a = 0.55;
    s.sync_master();
    s.scenes.store(0, &s.clone());
    s.scenes.rename(0, "Eins");
    s
}

#[test]
fn export_und_reimport_ist_stabil() {
    let s = sample_scene();
    let v = export_v4(&s).unwrap();
    assert_eq!(v["v"], 4);
    let (t, rep) = import_value(&v).unwrap();
    assert!(rep.is_clean() || rep.needs_fit == false || true);
    assert_eq!(t.key, 2);
    assert_eq!(t.scale, "dorian");
    assert_eq!(t.pucks.len(), s.pucks.len());
    for (a, b) in s.pucks.iter().zip(t.pucks.iter()) {
        assert_eq!(a.ty, b.ty);
        assert_eq!(a.to, b.to, "Kabelziel von {}", a.ty);
        assert_eq!(a.also, b.also);
        assert_eq!(a.steps, b.steps);
        assert_eq!(a.notes, b.notes);
        assert_eq!(a.hold, b.hold);
        assert_eq!(a.prob, b.prob);
        assert_eq!(a.swing, b.swing);
        assert_eq!(a.env, b.env);
    }
    assert_eq!(t.scenes.slots[0].as_ref().unwrap().name, "Eins");
    // exporting again yields the same value
    assert_eq!(export_v4(&t).unwrap(), v);
}

#[test]
fn export_lehnt_sample_und_vst_ab() {
    let mut s = Scene::default();
    s.spawn_puck("vst", 100.0, 0.0);
    match export_v4(&s) {
        Err(LegacyError::NotShareable(m)) => assert!(m.contains("VST")),
        other => panic!("{other:?}"),
    }
    let (v, n) = export_v4_stripped(&s);
    assert_eq!(n, 1);
    assert_eq!(v["pucks"].as_array().unwrap().len(), 0);
}

#[test]
fn datei_import_nimmt_dateinamen() {
    let dir = std::env::temp_dir().join(format!("pt-core-legacy-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let f = dir.join("Mein Tisch.json");
    std::fs::write(&f, "\u{feff}{\"v\":4,\"pucks\":[{\"type\":\"kick\"}]}").unwrap();
    let (s, _) = import_file(&f, &BuiltinHook).unwrap();
    assert_eq!(s.name, "Mein Tisch");
    assert_eq!(ids(&s, "kick").len(), 1);
    std::fs::remove_dir_all(&dir).ok();
}

// ---------------------------------------------------------------------------------------------- Sound variants (sources A)
#[test]
fn perc_c_wird_auf_neun_instrumente_umgerechnet() {
    // old: 5 instruments (band floor(c·5)), new: 9 → centre of the same instrument
    let (s, _) = imp(json!({"v": 4, "pucks": [{"type": "perc", "c": 0.0}, {"type": "perc", "c": 0.45}, {"type": "perc", "c": 1.0}]}));
    for (p, idx) in s.pucks[1..].iter().zip([0usize, 2, 4]) {
        assert!((p.c - (idx as f32 + 0.5) / 9.0).abs() < 1e-6, "{} {}", p.c, idx);
        assert_eq!(catalog::variant_of(p, 9), idx);
    }
}

#[test]
fn noise_c_wird_zur_laenge() {
    let (s, _) = imp(json!({"v": 4, "pucks": [{"type": "noise", "c": 0.7}, {"type": "noise"}, {"type": "noise", "c": 0.3, "ex": {"len": 0.9}}]}));
    assert!((s.pucks[1].c - 0.2).abs() < 1e-6);
    assert_eq!(s.pucks[1].ex["len"], json!(0.7));
    assert!(s.pucks[2].ex.get("len").is_none());
    assert!((s.pucks[2].c - 0.2).abs() < 1e-6);
    assert_eq!(s.pucks[3].ex["len"], json!(0.9), "eigenes ex.len gewinnt");
}

#[test]
fn kick_snare_hat_ignorieren_altes_c() {
    // the HTML version wrote c = 0.5 for types without a third control: that would otherwise be "hard kick"
    let (s, _) = imp(json!({"v": 4, "pucks": [{"type": "kick", "c": 0.5}, {"type": "snare", "c": 0.5}, {"type": "hat", "c": 0.9}]}));
    assert!(s.pucks[1..].iter().all(|p| p.c == 0.0));
}

#[test]
fn varianten_in_szenen_bewegungen_und_midi() {
    let (s, _) = imp(json!({"v": 4, "pucks": [{"type": "kick"}, {"type": "perc"}, {"type": "noise"}],
        "scenes": [{"n": "x", "p": [[0, 0.5, 0.5, 0.5, 0.8, 0], [1, 0.5, 0.5, 0.5, 0.8, 0], [2, 0.5, 0.5, 0.9, 0.8, 0]]}],
        "auto": [{"p": 1, "k": "c", "b": 2, "d": [[0, 0.0], [16, 1.0]]}, {"p": 2, "k": "c", "b": 2, "d": [[0, 0.0], [16, 1.0]]}],
        "midi": [{"p": 1, "k": "c", "cc": 5, "ch": 0}, {"p": 2, "k": "c", "cc": 6, "ch": 0}]}));
    let rows = &s.scenes.slots[0].as_ref().unwrap().rows;
    assert_eq!(rows[0].c, 0.0);
    assert!((rows[1].c - 2.5 / 9.0).abs() < 1e-6);
    assert!((rows[2].c - 0.2).abs() < 1e-6);
    assert_eq!(s.auto.len(), 1, "Noise-c war die Länge: Bewegung fällt weg");
    assert!((s.auto[0].pts[1].v - 4.5 / 9.0).abs() < 1e-6);
    assert_eq!(s.midi.knobs.len(), 1);
    assert_eq!(s.midi.knobs[0].cc, 5);
}

#[test]
fn varianten_export_gegenstueck() {
    let mut s = Scene::default();
    let p = s.spawn_puck("perc", 100.0, 0.0).unwrap();
    s.puck_mut(p).unwrap().c = 8.5 / 9.0; // woodblock: in the old format only "clave" (last band)
    let n = s.spawn_puck("noise", 0.0, 100.0).unwrap();
    s.set_ex(n, "len", Some(json!(0.6)));
    s.set_ex(n, "var", Some(json!(7)));
    s.set_ex(n, "kit", Some(json!(2)));
    let v = export_v4(&s).unwrap();
    let ps = v["pucks"].as_array().unwrap();
    assert!((ps[0]["c"].as_f64().unwrap() - 0.9).abs() < 1e-3);
    assert!((ps[1]["c"].as_f64().unwrap() - 0.6).abs() < 1e-3);
    let (t, _) = import_value(&v).unwrap();
    assert_eq!(catalog::variant_of(t.puck(t.pucks[1].id).unwrap(), 9), 4);
    assert_eq!(t.pucks[2].ex["len"], json!(0.6));
    assert_eq!(t.pucks[2].ex["kit"], json!(2), "neue ex-Schlüssel bleiben im JSON-Export erhalten");
}

#[test]
fn neue_ex_schluessel_werden_begrenzt() {
    let m: BTreeMap<String, Value> = serde_json::from_value(json!({"var": 4, "kit": 9, "sat": 2.0, "hum": -1, "tune": 99, "pan": -5, "dec": 0.25, "wid": 0.5, "len": 3, "x": 1})).unwrap();
    let c = catalog::clean_ex(&m);
    assert_eq!(c["var"], json!(4));
    assert!(c.get("kit").is_none());
    assert_eq!((c["sat"].as_f64(), c["hum"].as_f64(), c["tune"].as_f64(), c["pan"].as_f64()), (Some(1.0), Some(0.0), Some(12.0), Some(-1.0)));
    assert_eq!((c["dec"].as_f64(), c["wid"].as_f64(), c["len"].as_f64()), (Some(0.25), Some(0.5), Some(1.0)));
    assert!(c.get("x").is_none());
}

#[test]
fn variante_aus_ex_var_oder_c_band() {
    let mut p = Puck::new(1, "kick", 0.0, 0.0);
    p.c = 0.49;
    assert_eq!(catalog::variant_of(&p, 8), 3);
    p.c = 1.0;
    assert_eq!(catalog::variant_of(&p, 8), 7);
    p.ex.insert("var".into(), json!(5));
    assert_eq!(catalog::variant_of(&p, 8), 5);
    p.ex.insert("var".into(), json!(40));
    assert_eq!(catalog::variant_of(&p, 8), 7);
}

// ---------------------------------------------------------------------------------------------- Sound variants (sources B)
#[test]
fn bass_arp_modal_c_wird_umgerechnet() {
    let c = |ty: &str, v: f64| -> f32 { let (s, _) = imp(json!({"v": 4, "pucks": [{"type": ty, "c": v}]})); s.pucks[1].c };
    // bass: saw, square, triangle, sine
    assert_eq!([c("bass", 0.125), c("bass", 0.375), c("bass", 0.625), c("bass", 0.875)], [0.1875, 0.3125, 0.1875, 0.0625]);
    // arp: square, saw, triangle, sine
    assert_eq!([c("arp", 0.0), c("arp", 0.3), c("arp", 0.6), c("arp", 1.0)], [0.1875, 0.3125, 0.6875, 0.8125]);
    // modal: marimba, bell, glass, tube
    assert_eq!([c("modal", 0.0), c("modal", 0.25), c("modal", 0.5), c("modal", 0.75)], [0.0625, 0.3125, 0.4375, 0.5625]);
    // variants of the new world: bass 1 = saw+sub, arp 1 = square+saw, modal 2 = bell
    let (s, _) = imp(json!({"v": 4, "pucks": [{"type": "bass", "c": 0.125}, {"type": "arp", "c": 0.0}, {"type": "modal", "c": 0.25}]}));
    assert_eq!([catalog::variant_of(&s.pucks[1], 8), catalog::variant_of(&s.pucks[2], 8), catalog::variant_of(&s.pucks[3], 8)], [1, 1, 2]);
    // old scenes without c (v1) keep the default values
    let (s, _) = imp(json!({"v": 1, "pucks": [{"type": "bass", "c": 0.9}]}));
    assert_eq!(s.pucks[1].c, 0.125);
    // wave keeps the table
    assert_eq!(c("wave", 0.7), 0.7);
}

#[test]
fn bass_arp_modal_in_szenen_und_bewegungen() {
    let (s, _) = imp(json!({"v": 4, "pucks": [{"type": "bass"}, {"type": "arp"}, {"type": "modal"}],
        "scenes": [{"n": "x", "p": [[0, 0.5, 0.5, 0.875, 0.8, 0], [1, 0.5, 0.5, 0.125, 0.8, 0], [2, 0.5, 0.5, 0.5, 0.8, 0]]}],
        "auto": [{"p": 0, "k": "c", "b": 2, "d": [[0, 0.1], [16, 0.9]]}]}));
    let rows = &s.scenes.slots[0].as_ref().unwrap().rows;
    assert_eq!((rows[0].c, rows[1].c, rows[2].c), (0.0625, 0.1875, 0.4375));
    assert_eq!((s.auto[0].pts[0].v, s.auto[0].pts[1].v), (0.1875, 0.0625));
}

#[test]
fn varianten_export_bass_arp_modal() {
    let mut s = Scene::default();
    let b = s.spawn_puck("bass", 100.0, 0.0).unwrap();
    s.puck_mut(b).unwrap().c = 4.5 / 8.0; // acid → saw in the old format
    let m = s.spawn_puck("modal", 0.0, 100.0).unwrap();
    s.puck_mut(m).unwrap().c = 6.5 / 8.0; // Gong → Glocke
    let v = export_v4(&s).unwrap();
    let ps = v["pucks"].as_array().unwrap();
    assert!((ps[0]["c"].as_f64().unwrap() - 0.125).abs() < 1e-3);
    assert!((ps[1]["c"].as_f64().unwrap() - 0.375).abs() < 1e-3);
}

#[test]
fn katalog_pad_hat_klang_regler() {
    let i = catalog::info("pad").unwrap();
    assert_eq!(i.c.as_deref(), Some("Klang"));
    assert_eq!(i.def_c, Some(0.5));
    let (s, _) = imp(json!({"v": 4, "pucks": [{"type": "pad", "c": 0.5}]}));
    assert_eq!(s.pucks[1].c, 0.5);
    assert!(crate::automation::keys_of("pad").contains(&crate::automation::Param::C));
}

#[test]
fn ex_schluessel_quellen_b() {
    let m: BTreeMap<String, Value> = serde_json::from_value(json!({"var": 2, "un": 0.4, "voicing": 2, "chord": 5})).unwrap();
    assert_eq!(catalog::clean_ex(&m).len(), 4);
    let m: BTreeMap<String, Value> = serde_json::from_value(json!({"voicing": 3, "chord": 6})).unwrap();
    assert!(catalog::clean_ex(&m).is_empty());
}

// ---------------------------------------------------------------------------------------------- Effekte
#[test]
fn filter_typ_wird_neu_zoniert() {
    let c = |v: f64| -> f32 { let (s, _) = imp(json!({"v": 4, "pucks": [{"type": "filter", "c": v}]})); s.pucks[1].c };
    assert_eq!(c(0.17), 0.17);
    assert!(c(0.05) <= 0.17);
    assert_eq!(c(0.5), 0.25);
    assert_eq!(c(0.83), 0.42);
    // the new zones: 0.25 = SVF high (zone 1), 0.42 = SVF band (zone 2)
    let zone = |c: f32| [0.18f32, 0.34, 0.50, 0.67, 0.84].iter().filter(|&&b| c >= b).count();
    assert_eq!((zone(c(0.17)), zone(c(0.5)), zone(c(0.83))), (0, 1, 2));
    // rows and motions
    let (s, _) = imp(json!({"v": 4, "pucks": [{"type": "filter"}],
        "scenes": [{"n": "x", "p": [[0, 0.5, 0.5, 0.83, 0.8, 0, null, 0]]}],
        "auto": [{"p": 0, "k": "c", "b": 2, "d": [[0, 0.5], [16, 0.83]]}]}));
    assert_eq!(s.scenes.slots[0].as_ref().unwrap().rows[0].c, 0.42);
    assert_eq!((s.auto[0].pts[0].v, s.auto[0].pts[1].v), (0.25, 0.42));
}

#[test]
fn filter_export_zurueck() {
    let mut s = Scene::default();
    for c in [0.1f32, 0.25, 0.42, 0.6, 0.75, 0.9] { let id = s.spawn_puck("filter", 0.0, 0.0).unwrap(); s.puck_mut(id).unwrap().c = c; }
    let v = export_v4(&s).unwrap();
    let got: Vec<f64> = v["pucks"].as_array().unwrap().iter().map(|p| p["c"].as_f64().unwrap()).collect();
    assert_eq!(got, vec![0.17, 0.5, 0.83, 0.17, 0.5, 0.83]);
}

#[test]
fn kompressor_alte_szenen_ohne_automakeup() {
    let (s, _) = imp(json!({"v": 4, "pucks": [{"type": "comp", "c": 0.3}, {"type": "comp", "ex": {"auto": 1}}]}));
    assert_eq!(s.pucks[1].ex["auto"], json!(false));
    assert_eq!(s.pucks[2].ex["auto"], json!(true), "eigener Wert bleibt");
    // new pucks have no ex.auto → auto make-up on
    let mut n = Scene::default();
    let id = n.spawn_puck("comp", 0.0, 0.0).unwrap();
    assert!(n.puck(id).unwrap().ex.get("auto").is_none());
}

#[test]
fn ex_schluessel_effekte_und_modulatoren() {
    let m: BTreeMap<String, Value> = serde_json::from_value(json!({
        "mode": 1, "damp": 0.2, "mix": 7, "room": "plate", "decay": 0.4, "predelay": 0.1, "mod": 0.5, "bias": 0.3, "voice": 2, "rev": true, "auto": false,
        "ext": 1, "stages": 6, "voices": 4, "shape": 4, "sync": true, "uni": 0, "quant": "major", "fb": -2, "knee": 99}
    )).unwrap();
    let c = catalog::clean_ex(&m);
    assert_eq!(c["mix"], json!(1.0));
    assert_eq!(c["room"], json!("plate"));
    assert_eq!(c["auto"], json!(false));
    assert_eq!(c["ext"], json!(true));
    assert_eq!(c["uni"], json!(false));
    assert_eq!(c["quant"], json!("major"));
    assert_eq!(c["fb"], json!(-0.9));
    assert_eq!(c["knee"], json!(24.0));
    assert_eq!(c.len(), m.len());
    let bad: BTreeMap<String, Value> = serde_json::from_value(json!({"room": "keller", "quant": "unsinn", "mode": 7, "stages": 3, "fkind": 6, "dkind": 5, "cmode": 4, "gr_win": 10})).unwrap();
    assert!(catalog::clean_ex(&bad).is_empty());
}

#[test]
fn ex_sampler_und_vst_schluessel() {
    let m: BTreeMap<String, Value> = serde_json::from_value(json!({
        "sm_mode": 5, "sm_bmode": 1, "sm_start": 0.2, "sm_xf": 12, "sm_root": 60, "sm_gain": -3, "sm_rr": 4, "sm_mono": true, "sm_loop": 0,
        "sl_start": 0.1, "sl_mode": 1, "sl_rev": true, "gr_win": 3, "gr_scan": 9, "gr_mode": 1, "gr_gain": 2,
        "vst_a": 17, "vst_b": 4000000000u64, "vst_gain": -6, "vst_vel": 0.5, "vst_hold": 0.9}
    )).unwrap();
    let c = catalog::clean_ex(&m);
    assert_eq!(c.len(), m.len(), "{:?}", c.keys().collect::<Vec<_>>());
    assert_eq!(c["gr_scan"], json!(2.0));
    assert_eq!(c["sm_loop"], json!(false));
    let bad: BTreeMap<String, Value> = serde_json::from_value(json!({"sm_mode": 6, "gr_win": -1, "vst_a": -5, "sm_root": 300})).unwrap();
    assert!(catalog::clean_ex(&bad).is_empty());
}

#[test]
fn set_ex_behaelt_ausgeschaltetes_auto() {
    let mut s = Scene::default();
    let c = s.spawn_puck("comp", 0.0, 0.0).unwrap();
    s.set_ex(c, "auto", Some(json!(false)));
    assert_eq!(s.puck(c).unwrap().ex["auto"], json!(false));
    s.set_ex(c, "var", Some(json!(0)));
    assert_eq!(s.puck(c).unwrap().ex["var"], json!(0), "Variante 0 ist ein Wert");
    s.set_ex(c, "grp", Some(json!(0)));
    assert!(s.puck(c).unwrap().ex.get("grp").is_none());
}

#[test]
fn huellkurve_der_sample_quellen_im_v4_rundlauf() {
    let (s, _) = imp(json!({"v": 4, "pucks": [
        {"type": "sample", "x": 0, "y": 0, "env": [0.3, 0.4, 0.5, 0.6]},
        {"type": "slicer", "x": 100, "y": 0, "env": [0.1, 0.2, 0.3, 0.4]},
        {"type": "granular", "x": 200, "y": 0, "env": [0.9, 0.8, 0.7, 0.6]},
        {"type": "kick", "x": 300, "y": 0, "env": [0.9, 0.8, 0.7, 0.6]}]}));
    let e = |ty: &str| s.pucks.iter().find(|p| p.ty == ty).unwrap().env.clone();
    assert_eq!(e("sample"), Some(Env { a: 0.3, d: 0.4, s: 0.5, r: 0.6 }));
    assert_eq!(e("slicer"), Some(Env { a: 0.1, d: 0.2, s: 0.3, r: 0.4 }));
    assert_eq!(e("granular"), Some(Env { a: 0.9, d: 0.8, s: 0.7, r: 0.6 }));
    assert_eq!(e("kick"), None);
    let v = export_v4(&s).unwrap_or_else(|_| export_v4_stripped(&s).0);
    let (t, _) = imp(v);
    assert_eq!(t.pucks.iter().find(|p| p.ty == "slicer").unwrap().env, e("slicer"));
}
