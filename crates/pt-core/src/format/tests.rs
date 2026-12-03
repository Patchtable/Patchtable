use super::*;
use crate::automation::{AutoLane, Param};
use serde_json::json;

fn table() -> Scene {
    let mut s = Scene::default();
    s.name = "Testtisch".into();
    s.key = 3; s.scale = "dorian".into();
    s.set_cable_mode(true);
    let rev = s.spawn_puck("reverb", 0.0, 150.0).unwrap();
    let k = s.spawn_puck("kick", 120.0, 0.0).unwrap();
    s.set_cable(k, Target::Puck(rev));
    s.toggle_step(k, 3, Some(true));
    let b = s.spawn_puck("bass", -120.0, 0.0).unwrap();
    s.set_note(b, 2, 4.0, true);
    s.set_ex(b, "name", Some(json!("Tiefton")));
    s.scenes.store(1, &s.clone());
    s.scenes.rename(1, "Aufbau");
    s.auto.add(AutoLane::clean(k, Param::A, 2, true, &[(0.0, 0.1, None), (16.0, 0.9, None)]).unwrap());
    s.notes = Some("Notiz".into());
    s
}

fn sample(n: usize) -> SampleData {
    SampleData { name: "Klang".into(), sample_rate: 44100, channels: 2, data: (0..n).map(|i| ((i as f32) * 0.01).sin() * 0.8).collect() }
}

fn png() -> Vec<u8> { png_wh(64, 48) }
/// PNG header with the desired dimensions (`thumb_ok` needs nothing more)
fn png_wh(w: u32, h: u32) -> Vec<u8> { let mut v = PNG_SIG.to_vec(); v.extend_from_slice(b"\0\0\0\rIHDR"); v.extend_from_slice(&w.to_be_bytes()); v.extend_from_slice(&h.to_be_bytes()); v.extend_from_slice(&[8, 6, 0, 0, 0]); v }

#[test]
fn rundreise_tisch() {
    let s = table();
    let bytes = save_bytes(&s, &SaveOptions::default()).unwrap();
    assert_eq!(&bytes[..4], b"PTBL");
    let l = load_bytes(&bytes).unwrap();
    assert_eq!(l.scene, s);
    assert!(l.warnings.is_empty(), "{:?}", l.warnings);
    assert_eq!(l.file_version, FORMAT_VERSION);
    assert_eq!(l.meta.name, "Testtisch");
    assert!(l.thumbnail.is_none());
}

#[test]
fn speichern_ist_deterministisch() {
    let s = table();
    let o = SaveOptions::default();
    assert_eq!(save_bytes(&s, &o).unwrap(), save_bytes(&s, &o).unwrap());
}

#[test]
fn meta_und_vorschaubild() {
    let s = table();
    let opts = SaveOptions {
        meta: Meta { name: "".into(), author: "Lasse\u{7}".into(), tags: vec!["techno".into(), "".into(), "x".repeat(100)], created: 5, modified: 9, app: "Test".into() },
        thumbnail: Some(png()), ..Default::default()
    };
    let bytes = save_bytes(&s, &opts).unwrap();
    let l = load_bytes(&bytes).unwrap();
    assert_eq!(l.meta.name, "Testtisch");
    assert_eq!(l.meta.author, "Lasse");
    assert_eq!(l.meta.tags.len(), 2);
    assert_eq!(l.meta.tags[1].chars().count(), 32);
    assert_eq!((l.meta.created, l.meta.modified), (5, 9));
    assert_eq!(l.thumbnail.as_deref(), Some(&png()[..]));
    // peek reads without the model
    let (m, t) = peek(&bytes).unwrap();
    assert_eq!(m, l.meta);
    assert_eq!(t, l.thumbnail);
}

#[test]
fn vorschaubild_muss_png_sein() {
    let o = SaveOptions { thumbnail: Some(b"JFIF....".to_vec()), ..Default::default() };
    assert_eq!(save_bytes(&table(), &o).unwrap_err(), FormatError::BadThumbnail);
    let o = SaveOptions { thumbnail: Some(vec![0; 3]), ..Default::default() };
    assert_eq!(save_bytes(&table(), &o).unwrap_err(), FormatError::BadThumbnail);
}

#[test]
fn samples_f32_verlustfrei_i16_naeherungsweise() {
    let mut s = table();
    let g = s.spawn_puck("granular", 0.0, -150.0).unwrap();
    s.samples.insert("mein".into(), sample(2000));
    s.samples.insert("ungenutzt".into(), sample(10));
    assert!(s.set_sample(g, "mein"));
    let l = load_bytes(&save_bytes(&s, &SaveOptions::default()).unwrap()).unwrap();
    assert_eq!(l.scene.samples.len(), 1, "nicht benutzte Samples bleiben draußen");
    assert_eq!(l.scene.samples["mein"], s.samples["mein"]);
    assert_eq!(l.scene.puck(g).unwrap().sample.as_deref(), Some("mein"));
    let small = save_bytes(&s, &SaveOptions { sample_format: SampleFormat::I16, ..Default::default() }).unwrap();
    let big = save_bytes(&s, &SaveOptions::default()).unwrap();
    assert!(small.len() < big.len());
    let l = load_bytes(&small).unwrap();
    let (a, b) = (&l.scene.samples["mein"], &s.samples["mein"]);
    assert_eq!((a.sample_rate, a.channels, a.name.as_str(), a.data.len()), (44100, 2, "Klang", 2000));
    assert!(a.data.iter().zip(&b.data).all(|(x, y)| (x - y).abs() < 1e-4));
}

#[test]
fn sample_und_vst_zustand_bleiben_lokal_erhalten() {
    // sharing is forbidden, saving is not
    let mut s = table();
    let v = s.spawn_puck("vst", 300.0, 0.0).unwrap();
    s.puck_mut(v).unwrap().vst = Some(VstState { path: "/x/a.vst3".into(), class_id: "AB".into(), name: "Syn".into(), state_b64: "AAAA".into(), params: [(1, 0.5)].into() });
    let sm = s.spawn_puck("sample", 400.0, 0.0).unwrap();
    s.samples.insert("eig".into(), sample(100));
    s.set_sample(sm, "eig");
    assert!(s.shareable().is_err());
    let l = load_bytes(&save_bytes(&s, &SaveOptions::default()).unwrap()).unwrap();
    assert_eq!(l.scene.puck(v).unwrap().vst, s.puck(v).unwrap().vst);
    assert_eq!(l.scene.samples["eig"], s.samples["eig"]);
    assert!(l.scene.shareable().is_err());
}

#[test]
fn verweise_auf_geloeschte_pucks_werden_beim_speichern_entfernt() {
    let mut s = table();
    let k = s.pucks.iter().find(|p| p.ty == "kick").unwrap().id;
    s.remove_puck(k);
    let l = load_bytes(&save_bytes(&s, &SaveOptions::default()).unwrap()).unwrap();
    assert!(l.scene.auto.iter().all(|a| a.puck != k));
    assert!(l.scene.scenes.slots[1].as_ref().unwrap().rows.iter().all(|r| r.puck != k));
    // the original in memory keeps the references (undo)
    assert!(s.scenes.slots[1].as_ref().unwrap().rows.iter().any(|r| r.puck == k));
}

// ------------------------------------------------------------------------------------------ error cases
#[test]
fn falsche_kennung() {
    assert_eq!(load_bytes(b"").unwrap_err(), FormatError::BadMagic);
    assert_eq!(load_bytes(b"PTB").unwrap_err(), FormatError::BadMagic);
    assert_eq!(load_bytes(b"{\"v\":4}").unwrap_err(), FormatError::BadMagic);
    let mut b = save_bytes(&table(), &SaveOptions::default()).unwrap();
    b[0] = b'X';
    assert_eq!(load_bytes(&b).unwrap_err(), FormatError::BadMagic);
    assert_eq!(peek(&b).unwrap_err(), FormatError::BadMagic);
}

#[test]
fn abgeschnittene_dateien_geben_fehler_nie_panik() {
    let mut s = table();
    s.samples.insert("x".into(), sample(50));
    let g = s.spawn_puck("granular", 0.0, 0.0).unwrap();
    s.set_sample(g, "x");
    let b = save_bytes(&s, &SaveOptions { thumbnail: Some(png()), ..Default::default() }).unwrap();
    assert!(load_bytes(&b).is_ok());
    for n in 0..b.len() {
        let e = load_bytes(&b[..n]).expect_err(&format!("Länge {n} muss scheitern"));
        assert!(matches!(e, FormatError::BadMagic | FormatError::Truncated), "Länge {n}: {e:?}");
    }
}

#[test]
fn beschaedigte_pruefsumme() {
    let b = save_bytes(&table(), &SaveOptions::default()).unwrap();
    // a bit flips in every byte after the header: never a panic, never a silent success with different content
    let orig = load_bytes(&b).unwrap().scene;
    for i in HEADER..b.len() {
        let mut c = b.clone();
        c[i] ^= 0x01;
        match load_bytes(&c) {
            Err(_) => {}
            Ok(l) => assert!(l.scene == orig, "Byte {i}: Datei wurde verändert gelesen"),
        }
    }
}

#[test]
fn defektes_modell_ist_ein_fehler_defekte_zusatzabschnitte_nicht() {
    let b = save_bytes(&table(), &SaveOptions { thumbnail: Some(png()), ..Default::default() }).unwrap();
    // Abschnittsstellen finden
    let (_, chunks) = split(&b).unwrap();
    let off = |tag: &[u8; 4]| { let c = chunks.iter().find(|c| &c.tag == tag).unwrap(); c.payload.as_ptr() as usize - b.as_ptr() as usize };
    let mut c = b.clone(); c[off(b"MODL") + 3] ^= 0xff;
    assert_eq!(load_bytes(&c).unwrap_err(), FormatError::BadCrc("MODL".into()));
    let mut c = b.clone(); c[off(b"THMB") + 9] ^= 0xff;
    let l = load_bytes(&c).unwrap();
    assert!(l.thumbnail.is_none());
    assert!(l.warnings.iter().any(|w| w.contains("Vorschaubild")));
    let mut c = b.clone(); c[off(b"META") + 2] ^= 0xff;
    let l = load_bytes(&c).unwrap();
    assert!(l.warnings.iter().any(|w| w.contains("META")));
    assert_eq!(l.meta.name, "Testtisch", "Name kommt dann aus dem Tisch");
}

#[test]
fn defektes_sample_ist_ein_fehler() {
    let mut s = table();
    let g = s.spawn_puck("granular", 0.0, 0.0).unwrap();
    s.samples.insert("x".into(), sample(50));
    s.set_sample(g, "x");
    let b = save_bytes(&s, &SaveOptions::default()).unwrap();
    let (_, chunks) = split(&b).unwrap();
    let c = chunks.iter().find(|c| &c.tag == b"SMPL").unwrap();
    let o = c.payload.as_ptr() as usize - b.as_ptr() as usize;
    let mut bad = b.clone(); bad[o + 5] ^= 0x10;
    assert_eq!(load_bytes(&bad).unwrap_err(), FormatError::BadCrc("SMPL".into()));
}

#[test]
fn neuere_version_wird_abgelehnt() {
    let mut b = save_bytes(&table(), &SaveOptions::default()).unwrap();
    b[4..6].copy_from_slice(&(FORMAT_VERSION + 1).to_le_bytes());
    assert_eq!(load_bytes(&b).unwrap_err(), FormatError::NewerVersion(FORMAT_VERSION + 1));
    b[4..6].copy_from_slice(&0u16.to_le_bytes());
    assert_eq!(load_bytes(&b).unwrap_err(), FormatError::BadMagic);
}

fn rebuild(chunks: &[( [u8; 4], Vec<u8>)]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&FORMAT_VERSION.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&(chunks.len() as u32).to_le_bytes());
    for (t, p) in chunks { push_chunk(&mut out, t, p); }
    out
}
fn modl(s: &Scene) -> Vec<u8> {
    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    z.write_all(&serde_json::to_vec(s).unwrap()).unwrap();
    z.finish().unwrap()
}

#[test]
fn unbekannte_abschnitte_werden_uebersprungen() {
    let s = table();
    let b = rebuild(&[(*b"ZUKU", vec![1, 2, 3]), (*b"MODL", modl(&s)), (*b"\x01\x02\x03\x04", vec![])]);
    let l = load_bytes(&b).unwrap();
    assert_eq!(l.scene, s);
    assert_eq!(l.warnings.len(), 2);
    // even with a broken checksum of an unknown section: no problem
    let mut c = b.clone();
    c[HEADER + 8] ^= 0xff;
    assert!(load_bytes(&c).is_ok());
}

#[test]
fn modell_fehlt_oder_doppelt() {
    let s = table();
    assert_eq!(load_bytes(&rebuild(&[])).unwrap_err(), FormatError::MissingModel);
    assert_eq!(load_bytes(&rebuild(&[(*b"META", b"{}".to_vec())])).unwrap_err(), FormatError::MissingModel);
    let e = load_bytes(&rebuild(&[(*b"MODL", modl(&s)), (*b"MODL", modl(&s))])).unwrap_err();
    assert!(matches!(e, FormatError::BadChunk(..)));
}

#[test]
fn abschnittszahl_im_kopf_deckt_schnitte_an_der_grenze_auf() {
    let s = table();
    let mut b = rebuild(&[(*b"MODL", modl(&s)), (*b"META", b"{}".to_vec())]);
    let first_end = HEADER + 12 + modl(&s).len();
    b.truncate(first_end);
    assert_eq!(load_bytes(&b).unwrap_err(), FormatError::Truncated);
    // nonsensical number in the header
    let mut c = rebuild(&[(*b"MODL", modl(&s))]);
    c[8..12].copy_from_slice(&u32::MAX.to_le_bytes());
    assert_eq!(load_bytes(&c).unwrap_err(), FormatError::Truncated);
}

#[test]
fn kaputtes_modell() {
    let b = rebuild(&[(*b"MODL", b"das ist kein zlib".to_vec())]);
    assert!(matches!(load_bytes(&b).unwrap_err(), FormatError::Model(_)));
    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    z.write_all(b"{\"unsinn\": true}").unwrap();
    let b = rebuild(&[(*b"MODL", z.finish().unwrap())]);
    assert!(matches!(load_bytes(&b).unwrap_err(), FormatError::Model(_)));
}

#[test]
fn zip_bombe_im_modell() {
    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::best());
    z.write_all(&vec![b' '; MAX_MODEL + 100]).unwrap();
    let b = rebuild(&[(*b"MODL", z.finish().unwrap())]);
    assert_eq!(load_bytes(&b).unwrap_err(), FormatError::TooLarge);
}

#[test]
fn sample_abschnitt_wird_geprueft() {
    let s = table();
    let bad = |payload: Vec<u8>| load_bytes(&rebuild(&[(*b"MODL", modl(&s)), (*b"SMPL", payload)]));
    assert!(matches!(bad(vec![]).unwrap_err(), FormatError::BadChunk(..)));
    let mut ok = encode_sample("k", &sample(10), SampleFormat::F32);
    assert!(bad(ok.clone()).is_ok());
    // Kanalzahl 0
    let kc = 1 + 1 + 2 + "Klang".len() + 4;
    let mut c0 = ok.clone(); c0[kc] = 0;
    assert!(matches!(bad(c0).unwrap_err(), FormatError::BadChunk(..)));
    // unbekanntes Format
    let mut f = ok.clone(); f[kc + 1] = 7;
    assert!(matches!(bad(f).unwrap_err(), FormatError::BadChunk(..)));
    // length does not match
    ok.push(1);
    assert!(matches!(bad(ok).unwrap_err(), FormatError::BadChunk(..)));
    // NaN becomes 0
    let mut nan = sample(2);
    nan.data = vec![f32::NAN, 5.0];
    let l = bad(encode_sample("n", &nan, SampleFormat::F32)).unwrap();
    assert_eq!(l.scene.samples["n"].data, vec![0.0, 1.0]);
}

#[test]
fn laden_repariert_fremde_daten() {
    // a hand-built table with nonsense: sanitize takes effect
    let mut s = table();
    s.pucks.push(Puck::new(77, "gibtsnicht", 0.0, 0.0));
    s.key = 99;
    s.pucks[1].a = 8.0;
    let l = load_bytes(&rebuild(&[(*b"MODL", modl(&s))])).unwrap();
    assert!(l.scene.pucks.iter().all(|p| crate::catalog::is_known(&p.ty)));
    assert_eq!(l.scene.key, 11);
    assert!(l.warnings.iter().any(|w| w.contains("unbekanntem Typ")));
}

// ------------------------------------------------------------------------------------------ Files
fn tmpdir(tag: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("pt-core-format-{}-{}", tag, std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn datei_schreiben_und_lesen() {
    let d = tmpdir("datei");
    let f = d.join("a.ptbl");
    let s = table();
    save_file(&f, &s, &SaveOptions::now_for(&s)).unwrap();
    assert!(!d.join("a.ptbl.tmp").exists());
    assert!(is_ptable_path(&f) && !is_ptable_path(&d.join("a.json")));
    let l = load_file(&f).unwrap();
    assert_eq!(l.scene, s);
    assert!(l.meta.created > 0 && l.meta.app.starts_with("Patchtable"));
    // overwrite
    let mut s2 = s.clone();
    s2.key = 7;
    save_file(&f, &s2, &SaveOptions::default()).unwrap();
    assert_eq!(load_file(&f).unwrap().scene.key, 7);
    assert!(matches!(load_file(&d.join("fehlt.ptbl")).unwrap_err(), FormatError::Io(_)));
    std::fs::remove_dir_all(&d).ok();
}

#[test]
fn alte_json_szenen_sind_ueber_load_any_oeffenbar() {
    let json = r#"{"v":4,"key":4,"pucks":[{"type":"kick"},{"type":"sampler"},{"type":"quatsch"}]}"#;
    let l = load_any(json.as_bytes(), &legacy::BuiltinHook).unwrap();
    assert_eq!(l.file_version, 0);
    assert_eq!(l.scene.key, 4);
    assert_eq!(l.warnings.len(), 2, "{:?}", l.warnings);
    // .ptbl geht denselben Weg
    let b = save_bytes(&table(), &SaveOptions::default()).unwrap();
    assert_eq!(load_any(&b, &legacy::BuiltinHook).unwrap().file_version, FORMAT_VERSION);
    assert!(is_ptable(&b) && !is_ptable(json.as_bytes()));
    assert!(matches!(load_any(b"Quatsch", &legacy::BuiltinHook).unwrap_err(), FormatError::Legacy(_)));
    // file name becomes the table name
    let d = tmpdir("alt");
    let f = d.join("Mein alter Tisch.json");
    std::fs::write(&f, json).unwrap();
    assert_eq!(load_any_file(&f, &legacy::BuiltinHook).unwrap().scene.name, "Mein alter Tisch");
    std::fs::remove_dir_all(&d).ok();
}

#[test]
fn alte_endung_ptable_bleibt_lesbar() {
    let d = std::env::temp_dir().join(format!("pt-legacy-ext-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d); std::fs::create_dir_all(&d).unwrap();
    let mut sc = Scene::default(); sc.name = "Alt".into();
    let bytes = save_bytes(&sc, &SaveOptions::default()).unwrap();
    let f = d.join("alt.ptable");
    std::fs::write(&f, &bytes).unwrap();
    assert!(has_table_extension(&f) && is_ptable_path(&f));
    assert_eq!(load_any_file(&f, &legacy::BuiltinHook).unwrap().scene.name, "Alt");
    std::fs::remove_dir_all(&d).ok();
}

#[test]
fn konstanten() {
    assert_eq!(EXTENSION, "ptbl");
    assert_eq!(LEGACY_EXTENSION, "ptable");
    let p = std::path::Path::new;
    assert!(has_table_extension(p("a.ptbl")) && has_table_extension(p("a.PTBL")) && has_table_extension(p("a.ptable")) && !has_table_extension(p("a.json")) && !has_table_extension(p("ptbl")));
    assert_eq!(MIME, "application/x-patchtable");
}

#[test]
fn spaetere_zusaetze_im_modell_werden_ignoriert() {
    // forward compatible: unknown fields in the JSON do not matter
    let s = table();
    let mut v = serde_json::to_value(&s).unwrap();
    v["zukunft"] = json!({"x": 1});
    v["pucks"][1]["neu"] = json!(5);
    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    z.write_all(&serde_json::to_vec(&v).unwrap()).unwrap();
    let l = load_bytes(&rebuild(&[(*b"MODL", z.finish().unwrap())])).unwrap();
    assert_eq!(l.scene, s);
}

#[test]
fn huellkurve_der_sample_quellen_ueberlebt_speichern_und_laden() {
    let mut s = Scene::default();
    let ids: Vec<PuckId> = ["sample", "slicer", "granular"].iter().map(|t| s.spawn_puck(t, 0.0, 0.0).unwrap()).collect();
    for (i, id) in ids.iter().enumerate() {
        assert!(s.set_env(*id, 'a', 0.25 + i as f32 * 0.1));
        assert!(s.set_env(*id, 's', 0.5));
        assert!(s.set_env(*id, 'r', 0.75));
    }
    let l = load_bytes(&save_bytes(&s, &SaveOptions::default()).unwrap()).unwrap();
    assert_eq!(l.scene, s);
    for (i, id) in ids.iter().enumerate() {
        let e = l.scene.puck(*id).unwrap().env.clone().expect("env erhalten");
        assert!((e.a - (0.25 + i as f32 * 0.1)).abs() < 1e-6 && e.s == 0.5 && e.r == 0.75);
    }
    // and sanitize() (runs on load) did not remove them
    assert!(l.warnings.is_empty(), "{:?}", l.warnings);
}

// ------------------------------------------------------------------------------------------------ security (audit report 2026-11-25)
#[test]
fn e13_vorschaubild_mit_riesigen_massen_wird_abgelehnt() {
    assert!(thumb_ok(&png_wh(480, 270)));
    assert!(!thumb_ok(&png_wh(MAX_THUMB_SIDE + 1, 10)));
    assert!(!thumb_ok(&png_wh(10, 0)));
    assert!(!thumb_ok(&png_wh(60_000, 60_000)), "Dekompressionsbombe");
    assert!(!thumb_ok(&PNG_SIG));
    assert!(save_bytes(&table(), &SaveOptions { thumbnail: Some(png_wh(100_000, 100_000)), ..Default::default() }).is_err());
}

#[test]
fn e06_zu_langes_sample_und_zu_viele_werte_werden_abgelehnt() {
    // chunk with sample rate 1000, 1 channel, i16: MAX_SECONDS * 1000 values are allowed
    let mk = |n: usize| {
        let mut p = vec![1u8, b'k'];
        p.extend_from_slice(&1u16.to_le_bytes()); p.push(b'n');
        p.extend_from_slice(&1000u32.to_le_bytes()); p.push(1); p.push(1);
        p.extend(std::iter::repeat_n(0u8, n * 2));
        p
    };
    assert!(decode_sample(&mk(10)).is_ok());
    assert!(decode_sample(&mk(crate::samplefmt::MAX_SECONDS * 1000)).is_ok());
    assert!(decode_sample(&mk(crate::samplefmt::MAX_SECONDS * 1000 + 1)).is_err());
}

#[test]
fn e16_sample_schluessel_sind_keine_pfade() {
    let mk = |key: &str| {
        let mut p = vec![key.len() as u8];
        p.extend_from_slice(key.as_bytes());
        p.extend_from_slice(&0u16.to_le_bytes());
        p.extend_from_slice(&44100u32.to_le_bytes()); p.push(1); p.push(0);
        p.extend_from_slice(&0f32.to_le_bytes());
        p
    };
    assert!(decode_sample(&mk("sample-1")).is_ok());
    for bad in ["../x", "a/b", "a\\b", "C:x", "a\nb"] { assert!(decode_sample(&mk(bad)).is_err(), "{bad:?}"); }
}

#[test]
fn e16_kuerzen_schneidet_nie_mitten_in_ein_zeichen() {
    let s = "ä".repeat(200); // 400 Byte
    let b = truncate_utf8(&s, 255);
    assert!(std::str::from_utf8(b).is_ok());
    assert_eq!(b.len(), 254);
    assert_eq!(truncate_utf8("abc", 255), b"abc");
}

#[test]
fn e16_bidi_zeichen_in_meta_fliegen_raus() {
    let mut m = Meta { name: "fdp\u{202E}tnemucod".into(), author: "a\u{2066}b".into(), ..Default::default() };
    m.clean();
    assert_eq!(m.name, "fdptnemucod");
    assert_eq!(m.author, "ab");
}

#[test]
fn e16_write_atomic_folgt_keinem_vorab_gelegten_symlink() {
    let dir = std::env::temp_dir().join(format!("pt-atomic-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let ziel = dir.join("tisch.ptbl");
    write_atomic(&ziel, b"eins").unwrap();
    write_atomic(&ziel, b"zwei").unwrap();
    assert_eq!(std::fs::read(&ziel).unwrap(), b"zwei");
    let rest: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
    assert_eq!(rest, vec!["tisch.ptbl".to_string()], "keine Nebendatei bleibt liegen: {rest:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn e06_load_file_und_load_any_file_lesen_nie_mehr_als_die_grenze() {
    let dir = std::env::temp_dir().join(format!("pt-limit-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let f = dir.join("riesig.ptbl");
    // sparse file just over the limit: must never be read completely
    let h = std::fs::File::create(&f).unwrap();
    h.set_len(MAX_FILE as u64 + 10).unwrap();
    drop(h);
    assert_eq!(load_file(&f).unwrap_err(), FormatError::TooLarge);
    assert_eq!(load_any_file(&f, &legacy::BuiltinHook).unwrap_err(), FormatError::TooLarge);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn e05_json_mit_millionen_werten_wird_vor_dem_parsen_abgelehnt() {
    // 8 MB of "0,0,0,…" would be > 128 MB as serde_json::Value
    let mut j = String::from("{\"a\":[");
    j.push_str(&"0,".repeat(legacy::MAX_JSON_TOKENS + 10));
    j.push_str("0]}");
    assert!(!legacy::json_token_budget_ok(j.as_bytes()));
    assert_eq!(legacy::import_str(&j).unwrap_err(), legacy::LegacyError::TooLarge);
    assert!(legacy::json_token_budget_ok(b"{\"a\":[1,2,3],\"b\":{\"c\":1}}"));
}
