use super::*;
use crate::automation::{AutoLane, Param};
use serde_json::json;

fn setup() -> (Scene, History) {
    let mut s = Scene::default();
    s.spawn_puck("kick", 100.0, 0.0);
    s.spawn_puck("reverb", 0.0, 150.0);
    let h = History::new(&s);
    (s, h)
}
/// Change something and watch across the idle time
fn edit(h: &mut History, s: &Scene, t: &mut u64) -> bool {
    *t += MIN_CHECK_MS + 5;
    h.observe(s, *t);
    *t += IDLE_MS + 100;
    h.observe(s, *t)
}

#[test]
fn schritt_entsteht_erst_nach_ruhe() {
    let (mut s, mut h) = setup();
    let k = s.pucks[1].id;
    let mut t = 1000;
    assert!(!h.observe(&s, t));
    s.set_param(k, Param::A, 0.9);
    t += 100;
    assert!(!h.observe(&s, t), "Änderung bemerkt, aber noch nicht ruhig");
    assert!(h.pending());
    t += 100;
    assert!(!h.observe(&s, t));
    assert!(!h.can_undo());
    t += IDLE_MS;
    assert!(h.observe(&s, t));
    assert!(h.can_undo() && !h.can_redo() && !h.pending());
    assert_eq!(h.sizes(), (1, 0));
}

#[test]
fn zieh_folge_ist_ein_schritt() {
    let (mut s, mut h) = setup();
    let k = s.pucks[1].id;
    let mut t = 0;
    for i in 0..20 {
        s.set_param(k, Param::A, i as f32 / 20.0);
        t += 40;
        h.observe(&s, t);
    }
    t += 400;
    assert!(h.observe(&s, t));
    assert_eq!(h.sizes().0, 1);
}

#[test]
fn geste_haelt_den_schritt_zurueck() {
    let (mut s, mut h) = setup();
    let k = s.pucks[1].id;
    let mut t = 0;
    h.pointer_down(t);
    s.puck_mut(k).unwrap().x = 500.0;
    h.observe(&s, t);
    t += 2000;
    assert!(!h.observe(&s, t), "Zeiger gedrückt: nichts festhalten");
    h.pointer_up();
    t += 10;
    assert!(h.observe(&s, t));
    assert_eq!(h.sizes().0, 1);
}

#[test]
fn haengender_zeiger_sperrt_nicht_ewig() {
    let (mut s, mut h) = setup();
    let k = s.pucks[1].id;
    h.pointer_down(0);
    s.puck_mut(k).unwrap().x = 5.0;
    h.observe(&s, 0);
    assert!(!h.observe(&s, 5000));
    assert!(h.observe(&s, GESTURE_TIMEOUT_MS + 10));
    h.pointer_reset();
}

#[test]
fn mausrad_folge_ist_ein_schritt() {
    let (mut s, mut h) = setup();
    let k = s.pucks[1].id;
    let mut t = 0;
    for i in 0..5 {
        s.set_param(k, Param::B, 0.5 + 0.05 * i as f32);
        h.wheel(t);
        h.observe(&s, t);
        t += 400; // longer than IDLE, shorter than WHEEL_GAP
    }
    assert_eq!(h.sizes().0, 0);
    t += WHEEL_GAP_MS + 10;
    assert!(h.observe(&s, t));
    assert_eq!(h.sizes().0, 1);
}

#[test]
fn rueckgaengig_und_wiederholen() {
    let (mut s, mut h) = setup();
    let k = s.pucks[1].id;
    let mut t = 0;
    s.set_param(k, Param::A, 0.9);
    edit(&mut h, &s, &mut t);
    s.set_param(k, Param::A, 0.1);
    t += 10;
    edit(&mut h, &s, &mut t);
    assert_eq!(h.sizes(), (2, 0));
    let r = h.undo(&mut s, t).unwrap();
    assert_eq!(r.steps, 1);
    assert_eq!(r.select, vec![k]);
    assert_eq!(s.puck(k).unwrap().a, 0.9);
    h.undo(&mut s, t).unwrap();
    assert_ne!(s.puck(k).unwrap().a, 0.9);
    assert_eq!(h.undo(&mut s, t), None);
    h.redo(&mut s, t).unwrap();
    assert_eq!(s.puck(k).unwrap().a, 0.9);
    h.redo(&mut s, t).unwrap();
    assert_eq!(s.puck(k).unwrap().a, 0.1);
    assert_eq!(h.redo(&mut s, t), None);
    // undo/redo create no new steps
    t += 2000;
    assert!(!h.observe(&s, t));
    assert_eq!(h.sizes(), (2, 0));
}

#[test]
fn neue_aenderung_loescht_wiederholen() {
    let (mut s, mut h) = setup();
    let k = s.pucks[1].id;
    let mut t = 0;
    s.set_param(k, Param::A, 0.9);
    edit(&mut h, &s, &mut t);
    h.undo(&mut s, t);
    assert!(h.can_redo());
    s.set_param(k, Param::B, 0.7);
    t += 10;
    edit(&mut h, &s, &mut t);
    assert!(!h.can_redo());
}

#[test]
fn nicht_festgehaltene_aenderung_wird_beim_undo_mitgenommen() {
    // a change still within the idle time is first recorded by undo and then reverted
    let (mut s, mut h) = setup();
    let k = s.pucks[1].id;
    let a0 = s.puck(k).unwrap().a;
    s.set_param(k, Param::A, 0.95);
    h.observe(&s, 10);
    assert!(h.undo(&mut s, 20).is_some());
    assert_eq!(s.puck(k).unwrap().a, a0);
    assert!(h.can_redo());
}

#[test]
fn loeschen_und_zurueckholen_behaelt_id_und_kabel() {
    let (mut s, mut h) = setup();
    let (k, r) = (s.pucks[1].id, s.pucks[2].id);
    s.set_cable_mode(true);
    s.set_cable(k, Target::Puck(r));
    s.toggle_step(k, 3, Some(true));
    let mut t = 0;
    edit(&mut h, &s, &mut t);
    let before = s.puck(k).unwrap().clone();
    s.remove_puck(k);
    t += 10;
    edit(&mut h, &s, &mut t);
    assert!(s.puck(k).is_none());
    let res = h.undo(&mut s, t).unwrap();
    assert_eq!(s.puck(k).unwrap(), &before);
    assert_eq!(res.select, vec![k]);
    // same order as before, master stays exactly once
    assert_eq!(s.pucks.iter().filter(|p| p.ty == "master").count(), 1);
    assert_eq!(s.pucks.iter().map(|p| p.id).collect::<Vec<_>>(), vec![1, k, r]);
}

#[test]
fn master_puck_wird_nicht_zurueckgeholt() {
    let (mut s, mut h) = setup();
    let k = s.pucks[1].id;
    let m = s.master_id().unwrap();
    let mut t = 0;
    s.set_param(k, Param::A, 0.9);
    s.master_puck_mut().unwrap().mute = true;
    s.master_puck_mut().unwrap().x = 77.0;
    edit(&mut h, &s, &mut t);
    h.undo(&mut s, t);
    assert!(s.puck(m).unwrap().mute, "Master-Stumm nie zurückholen");
    assert_eq!(s.puck(m).unwrap().x, 77.0);
}

#[test]
fn master_regler_tonart_und_kabelmodus_gehoeren_dazu() {
    let (mut s, mut h) = setup();
    let mut t = 0;
    s.master.a = 0.9; s.key = 5; s.scale = "dorian".into();
    s.sync_master();
    edit(&mut h, &s, &mut t);
    s.set_cable_mode(true);
    t += 10;
    edit(&mut h, &s, &mut t);
    h.undo(&mut s, t);
    assert!(!s.manual_cables);
    h.undo(&mut s, t);
    assert_eq!((s.key, s.master.a), (0, 0.4));
    assert_eq!(s.master_puck().unwrap().a, 0.4, "Master-Puck folgt");
    h.redo(&mut s, t);
    assert_eq!((s.key, s.scale.as_str(), s.master.a), (5, "dorian", 0.9));
}

#[test]
fn kamera_szenen_und_notizen_sind_kein_schritt() {
    let (mut s, mut h) = setup();
    let mut t = 0;
    s.cam.x = 500.0;
    s.name = "anders".into();
    s.notes = Some("x".into());
    s.scenes.store(0, &s.clone());
    assert!(!edit(&mut h, &s, &mut t));
    assert_eq!(h.sizes(), (0, 0));
}

#[test]
fn gelenkte_regler_sind_kein_schritt_und_bleiben_beim_zurueckholen() {
    let (mut s, mut h) = setup();
    let k = s.pucks[1].id;
    s.auto.add(AutoLane::clean(k, Param::A, 2, true, &[(0.0, 0.1, None), (16.0, 0.9, None)]).unwrap());
    h.reset(&s);
    let mut t = 0;
    // the movement turns a – that is not a change by the user
    for v in [0.2, 0.4, 0.6] { s.puck_mut(k).unwrap().a = v; t += 500; assert!(!h.observe(&s, t)); }
    assert_eq!(h.sizes().0, 0);
    // a real change counts anyway
    s.puck_mut(k).unwrap().x = 300.0;
    t += 10;
    edit(&mut h, &s, &mut t);
    assert_eq!(h.sizes().0, 1);
    s.puck_mut(k).unwrap().a = 0.77; // Bewegung hat weitergedreht
    h.undo(&mut s, t).unwrap();
    assert_eq!(s.puck(k).unwrap().a, 0.77, "gelenkter Regler bleibt");
    assert_eq!(s.puck(k).unwrap().x, 100.0);
}

#[test]
fn begrenzte_tiefe() {
    let mut s = Scene::default();
    let k = s.spawn_puck("kick", 0.0, 0.0).unwrap();
    let mut h = History::with_limits(5, IDLE_MS);
    h.reset(&s);
    let mut t = 0;
    for i in 0..12 {
        s.puck_mut(k).unwrap().x = 10.0 * (i + 1) as f32;
        edit(&mut h, &s, &mut t);
    }
    assert_eq!(h.sizes().0, 5);
    assert_eq!(h.list(&s)[0].text, "Ältester gemerkter Stand");
    for _ in 0..5 { h.undo(&mut s, t).unwrap(); }
    assert_eq!(h.undo(&mut s, t), None);
    assert_eq!(s.puck(k).unwrap().x, 70.0, "ältester gemerkter Stand");
}

#[test]
fn speicher_bleibt_klein() {
    let mut s = Scene::default();
    for i in 0..40 { s.spawn_puck(if i % 2 == 0 { "kick" } else { "reverb" }, i as f32 * 80.0, 0.0); }
    let mut h = History::new(&s);
    let mut t = 0;
    for i in 0..100 {
        let id = s.pucks[1 + i % 40].id;
        s.puck_mut(id).unwrap().a = (i as f32 * 0.01) % 1.0;
        s.puck_mut(id).unwrap().x += 1.0;
        edit(&mut h, &s, &mut t);
    }
    assert_eq!(h.sizes().0, 100);
    assert!(h.memory_bytes() < 600_000, "{}", h.memory_bytes());
}

#[test]
fn gruppe_ist_ein_schritt() {
    let (mut s, mut h) = setup();
    let k = s.pucks[1].id;
    let mut t = 0;
    h.begin_group(&s, t);
    for i in 0..6 {
        s.puck_mut(k).unwrap().x = 10.0 * i as f32;
        t += 600;
        assert!(!h.observe(&s, t));
    }
    assert!(h.grouping());
    assert!(h.undo(&mut s, t).is_none(), "während der Gruppe kein Undo");
    assert!(h.end_group(&s, t));
    assert_eq!(h.sizes().0, 1);
    h.undo(&mut s, t);
    assert_eq!(s.puck(k).unwrap().x, 100.0);
    // empty group → no step
    h.begin_group(&s, t);
    assert!(!h.end_group(&s, t));
}

#[test]
fn leise_aenderungen() {
    let (mut s, mut h) = setup();
    let k = s.pucks[1].id;
    let mut t = 0;
    h.quietly(&mut s, t, |s| { s.puck_mut(k).unwrap().a = 0.12; });
    t += 2000;
    assert!(!h.observe(&s, t));
    assert!(!h.can_undo());
    // hold/loslassen
    h.hold(&s, true, t);
    s.puck_mut(k).unwrap().a = 0.34;
    t += 2000;
    assert!(!h.observe(&s, t));
    h.hold(&s, false, t);
    t += 2000;
    assert!(!h.observe(&s, t));
    assert!(!h.can_undo());
    // a later step goes back to the quietly changed state
    s.puck_mut(k).unwrap().x = 1.0;
    edit(&mut h, &s, &mut t);
    h.undo(&mut s, t);
    assert_eq!(s.puck(k).unwrap().a, 0.34);
}

#[test]
fn tisch_ersetzen_ist_ein_schritt() {
    let (mut s, mut h) = setup();
    h.replace_all(&mut s, 5, |s| { s.clear_pucks(); s.spawn_puck("snare", 0.0, 0.0); s.spawn_puck("hat", 0.0, 0.0); s.spawn_puck("bass", 0.0, 0.0); });
    assert_eq!(h.sizes(), (1, 0));
    let items = h.list(&s);
    assert!(items.last().unwrap().text.starts_with("Tisch ersetzt (3 Pucks)"), "{:?}", items);
    h.undo(&mut s, 10).unwrap();
    assert_eq!(s.pucks.len(), 3);
    assert!(s.pucks.iter().any(|p| p.ty == "kick") && s.pucks.iter().any(|p| p.ty == "reverb"));
    assert!(s.next_id > 4, "IDs werden nicht wiederverwendet");
}

#[test]
fn sprung_in_der_liste() {
    let (mut s, mut h) = setup();
    let k = s.pucks[1].id;
    let mut t = 0;
    for i in 1..=4 {
        s.puck_mut(k).unwrap().x = 100.0 * i as f32 + 7.0;
        edit(&mut h, &s, &mut t);
    }
    let items = h.list(&s);
    assert_eq!(items.len(), 5);
    assert_eq!(items[0].kind, ItemKind::Start);
    assert_eq!(items[0].pos, -4);
    assert_eq!(items.last().unwrap().kind, ItemKind::Now);
    assert_eq!(items.last().unwrap().pos, 0);
    let r = h.jump(&mut s, t, -3).unwrap();
    assert_eq!(r.steps, 3);
    assert_eq!(s.puck(k).unwrap().x, 107.0);
    let items = h.list(&s);
    assert_eq!(items.iter().filter(|i| i.kind == ItemKind::Redo).count(), 3);
    assert_eq!(items.iter().find(|i| i.kind == ItemKind::Now).unwrap().pos, 0);
    h.jump(&mut s, t, 2).unwrap();
    assert_eq!(s.puck(k).unwrap().x, 307.0);
    assert_eq!(h.jump(&mut s, t, 0), None);
    // jumping too far goes to the end
    assert_eq!(h.jump(&mut s, t, -50).unwrap().steps, 3);
}

#[test]
fn beschreibungen_auf_deutsch() {
    let (mut s, mut h) = setup();
    let k = s.pucks[1].id;
    let mut t = 0;
    s.puck_mut(k).unwrap().x = 500.0;
    edit(&mut h, &s, &mut t);
    s.set_param(k, Param::A, 0.9);
    t += 10;
    edit(&mut h, &s, &mut t);
    s.key = 7; s.master.a = 1.0; s.sync_master();
    t += 10;
    edit(&mut h, &s, &mut t);
    let n = s.spawn_puck("snare", 0.0, 0.0).unwrap();
    t += 10;
    edit(&mut h, &s, &mut t);
    s.remove_puck(n);
    t += 10;
    edit(&mut h, &s, &mut t);
    s.toggle_mute(k);
    t += 10;
    edit(&mut h, &s, &mut t);
    let texts: Vec<String> = h.list(&s).into_iter().map(|i| i.text).collect();
    assert_eq!(texts[0], "Ausgangszustand");
    assert_eq!(texts[1], "KICK verschoben");
    assert!(texts[2].starts_with("KICK: Schläge"), "{}", texts[2]);
    assert!(texts[3].contains("Tonart C → G") && texts[3].contains("Tempo 114 → 180 BPM"), "{}", texts[3]);
    assert_eq!(texts[4], "SNARE angelegt");
    assert_eq!(texts[5], "SNARE gelöscht");
    assert_eq!(texts[6], "KICK stumm");
}

#[test]
fn zurueckholen_ersetzt_fehlende_samples_und_slave_tasten() {
    let mut s = Scene::default();
    let g = s.spawn_puck("granular", 0.0, 0.0).unwrap();
    let b1 = s.spawn_puck("bus", 100.0, 0.0).unwrap();
    s.samples.insert("mein".into(), SampleData { name: "m".into(), sample_rate: 8000, channels: 1, data: vec![0.1; 8] });
    s.set_sample(g, "mein");
    let mut h = History::new(&s);
    let mut t = 0;
    s.remove_puck(b1);
    edit(&mut h, &s, &mut t);
    s.samples.clear();
    s.spawn_puck("bus", 0.0, 0.0);
    h.undo(&mut s, t);
    h.undo(&mut s, t);
    assert_eq!(s.puck(g).unwrap().sample.as_deref(), Some("builtin:clap"));
    let slots: Vec<_> = s.buses().iter().map(|p| p.slot).collect();
    assert_eq!(slots.len(), 1);
}

#[test]
fn zustand_ist_serialisierbar_und_deterministisch() {
    let (s, _) = setup();
    let st = State::capture(&s);
    assert_eq!(st.pucks.len(), 2, "ohne Master");
    let j = serde_json::to_string(&st).unwrap();
    assert_eq!(serde_json::from_str::<State>(&j).unwrap(), st);
    let _ = json!(null);
}
