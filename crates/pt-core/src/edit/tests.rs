use super::*;
use serde_json::json;

fn sc() -> Scene { Scene::default() }
fn add(s: &mut Scene, ty: &str, x: f32, y: f32) -> PuckId { s.spawn_puck(ty, x, y).unwrap_or_else(|| panic!("spawn {ty}")) }

#[test]
fn rng_ist_deterministisch() {
    let (mut a, mut b) = (Rng::new(42), Rng::new(42));
    for _ in 0..20 { assert_eq!(a.next_u64(), b.next_u64()); }
    let mut r = Rng::new(1);
    for _ in 0..1000 { let f = r.f32(); assert!((0.0..1.0).contains(&f)); }
}

#[test]
fn anlegen_und_ids() {
    let mut s = sc();
    let a = add(&mut s, "kick", 1e9, -1e9);
    assert_eq!(a, 2);
    assert_eq!(s.puck(a).unwrap().x, 100000.0);
    assert_eq!(s.puck(a).unwrap().y, -100000.0);
    assert!(s.spawn_puck("gibtsnicht", 0.0, 0.0).is_none());
    assert!(s.spawn_puck("master", 0.0, 0.0).is_none());
    let b = s.spawn_puck_with("snare", 0.0, 0.0, PuckInit { a: Some(7.0), level: Some(5.0), id: Some(50), ..Default::default() }).unwrap();
    assert_eq!(b, 50);
    assert_eq!(s.puck(b).unwrap().a, 1.0);
    assert_eq!(s.puck(b).unwrap().level, 1.2);
    assert_eq!(s.next_id, 51);
    // occupied ID is not used
    let c = s.spawn_puck_with("snare", 0.0, 0.0, PuckInit { id: Some(50), ..Default::default() }).unwrap();
    assert_eq!(c, 51);
}

#[test]
fn ids_zaehlen_fortlaufend() {
    let mut s = sc();
    s.next_id = 5;
    assert_eq!(s.alloc_id(), 5);
    assert_eq!(s.alloc_id(), 6);
}

#[test]
fn slave_tasten() {
    let mut s = sc();
    let mut slots = vec![];
    for _ in 0..8 { let id = add(&mut s, "bus", 0.0, 0.0); slots.push(s.puck(id).unwrap().slot.unwrap()); }
    assert_eq!(slots, vec![2, 3, 4, 5, 6, 7, 8, 9]);
    assert!(s.spawn_puck("bus", 0.0, 0.0).is_none(), "neunter Slave geht nicht");
    assert_eq!(s.free_slot(), None);
    let b5 = s.bus_by_key(5).unwrap().id;
    s.remove_puck(b5);
    assert_eq!(s.free_slot(), Some(5));
    assert!(s.slot_free(5) && !s.slot_free(4) && !s.slot_free(1));
    let n = add(&mut s, "bus", 0.0, 0.0);
    assert_eq!(s.puck(n).unwrap().slot, Some(5));
    assert_eq!(s.buses().len(), 8);
    assert_eq!(s.buses()[0].slot, Some(2));
}

#[test]
fn loeschen_raeumt_verweise_auf() {
    let mut s = sc();
    let r = add(&mut s, "reverb", 100.0, 0.0);
    let k = add(&mut s, "kick", 50.0, 0.0);
    let d = add(&mut s, "delay", 300.0, 0.0);
    s.set_cable_mode(true);
    s.set_cable(k, Target::Puck(r));
    s.add_cable(k, Dest::Puck(d));
    s.set_ex(d, "dk", Some(json!(k)));
    assert!(s.remove_puck(k));
    assert!(s.puck(k).is_none());
    assert!(s.puck(d).unwrap().ex.get("dk").is_none());
    assert!(s.remove_puck(r));
    assert!(!s.remove_puck(r));
    assert!(!s.remove_puck(s.master_id().unwrap()), "der Master bleibt");
    assert_eq!(s.pucks.len(), 2);
}

#[test]
fn loeschen_laesst_szenen_fuer_rueckgaengig_stehen_und_prune_raeumt_auf() {
    let mut s = sc();
    let k = add(&mut s, "kick", 100.0, 0.0);
    let n = add(&mut s, "snare", -100.0, 0.0);
    s.scenes.store(0, &s.clone());
    s.auto.add(crate::automation::AutoLane::clean(k, Param::A, 2, true, &[(0.0, 0.1, None), (8.0, 0.9, None)]).unwrap());
    assert_eq!(s.scenes.slots[0].as_ref().unwrap().rows.len(), 2);
    s.remove_puck(k);
    assert_eq!(s.scenes.slots[0].as_ref().unwrap().rows.len(), 2);
    s.prune_refs();
    let rows = &s.scenes.slots[0].as_ref().unwrap().rows;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].puck, n);
    assert!(s.auto.iter().all(|l| l.puck != k));
}

#[test]
fn alles_loeschen() {
    let mut s = sc();
    add(&mut s, "kick", 100.0, 0.0);
    s.credit = Some(json!({"title": "x"}));
    s.clear_pucks();
    assert_eq!(s.pucks.len(), 1);
    assert!(s.credit.is_none() && s.scenes.is_empty());
    let a = add(&mut s, "kick", 1.0, 1.0);
    let b = add(&mut s, "snare", 1.0, 1.0);
    assert_eq!(s.remove_group(&[a, b, 999, s.master_id().unwrap()]), 2);
}

#[test]
fn stumm_und_bypass() {
    let mut s = sc();
    let k = add(&mut s, "kick", 100.0, 0.0);
    let r = add(&mut s, "reverb", 100.0, 100.0);
    assert!(s.toggle_mute(k));
    assert!(s.puck(k).unwrap().mute);
    assert!(s.toggle_bypass(r));
    assert!(s.puck(r).unwrap().bypass);
    assert!(!s.toggle_bypass(k), "Quellen haben keinen Bypass");
    assert!(!s.toggle_mute(9999));
}

#[test]
fn kabelregeln() {
    let mut s = sc();
    let k = add(&mut s, "kick", 100.0, 0.0);
    let n = add(&mut s, "snare", 200.0, 0.0);
    let r = add(&mut s, "reverb", 0.0, 100.0);
    let d = add(&mut s, "delay", 0.0, 200.0);
    let b = add(&mut s, "bus", 0.0, -100.0);
    let l = add(&mut s, "lfo", 300.0, 0.0);
    assert!(s.can_cable(k, Dest::Master));
    assert!(s.can_cable(k, Dest::Puck(r)));
    assert!(s.can_cable(k, Dest::Puck(b)));
    assert!(!s.can_cable(k, Dest::Puck(n)), "Quelle nicht an Quelle");
    assert!(!s.can_cable(k, Dest::Puck(k)));
    assert!(!s.can_cable(k, Dest::Puck(l)));
    assert!(!s.can_cable(b, Dest::Puck(k)));
    assert!(s.can_cable(b, Dest::Puck(r)));
    assert!(!s.can_cable(l, Dest::Master));
    assert!(s.can_cable(l, Dest::Puck(k)));
    // Kreise verhindern
    assert!(s.set_cable(r, Target::Puck(d)));
    assert!(!s.can_cable(d, Dest::Puck(r)));
    assert!(!s.set_cable(d, Target::Puck(r)));
    // Modulatoren: None erlaubt
    assert!(s.set_cable(l, Target::None));
    assert!(!s.set_cable(k, Target::None));
    assert!(s.set_cable(k, Target::Auto));
}

#[test]
fn zusatzkabel() {
    let mut s = sc();
    let k = add(&mut s, "kick", 100.0, 0.0);
    let r = add(&mut s, "reverb", 0.0, 100.0);
    let d = add(&mut s, "delay", 0.0, 200.0);
    s.set_cable_mode(true);
    assert!(s.add_cable(k, Dest::Puck(d)));
    assert!(!s.add_cable(k, Dest::Puck(d)), "doppelt");
    let r2 = add(&mut s, "reverb", 300.0, 200.0);
    assert_eq!(s.toggle_cable(k, Dest::Puck(r2)), Toggled::Added);
    assert_eq!(s.toggle_cable(k, Dest::Puck(r2)), Toggled::Removed);
    assert_eq!(s.toggle_cable(k, Dest::Puck(r)), Toggled::Failed, "Hauptziel ist kein Zusatzkabel");
    s.set_cable(k, Target::Puck(r));
    let ex = s.extra_cables(k);
    assert!(ex.contains(&Dest::Puck(d)));
    assert!(!ex.contains(&Dest::Puck(r)));
    s.unplug(k);
    assert_eq!(s.puck(k).unwrap().to, Target::Auto);
    assert!(s.puck(k).unwrap().also.is_empty());
}

#[test]
fn maximal_zusatzkabel() {
    let mut s = sc();
    let k = add(&mut s, "kick", 100.0, 0.0);
    s.set_cable_mode(true);
    let fx: Vec<PuckId> = (0..catalog::MAX_EXTRA_CABLES + 3).map(|i| add(&mut s, if i % 2 == 0 { "reverb" } else { "delay" }, i as f32 * 10.0, 200.0)).collect();
    let mut ok = 0;
    for f in &fx { if s.add_cable(k, Dest::Puck(*f)) { ok += 1; } }
    assert_eq!(ok, catalog::MAX_EXTRA_CABLES);
}

#[test]
fn kabelmodus_friert_verbindungen_ein() {
    let mut s = sc();
    let r = add(&mut s, "reverb", 100.0, 0.0);
    let k = add(&mut s, "kick", 50.0, 0.0);
    let n = add(&mut s, "snare", 3000.0, 0.0);
    let l = add(&mut s, "lfo", 120.0, 20.0);
    let before = compute_links(&s);
    s.set_cable_mode(true);
    assert_eq!(s.puck(k).unwrap().to, Target::Puck(r));
    assert_eq!(s.puck(n).unwrap().to, Target::Master);
    assert_eq!(s.puck(l).unwrap().to, Target::Puck(before.modulation[&l].unwrap()));
    // same connections as before
    let after = compute_links(&s);
    assert_eq!(before.audio, after.audio);
    assert_eq!(before.modulation, after.modulation);
    s.set_cable_mode(false);
    s.clear_cables();
    assert!(s.pucks.iter().all(|p| p.to == Target::Auto && p.also.is_empty()));
}

#[test]
fn cable_targets_liste() {
    let mut s = sc();
    let k = add(&mut s, "kick", 100.0, 0.0);
    let r1 = add(&mut s, "reverb", 0.0, 100.0);
    let r2 = add(&mut s, "reverb", 0.0, 200.0);
    let t = s.cable_targets(k);
    assert_eq!(t[0].dest, Dest::Master);
    assert!(t.iter().any(|c| c.dest == Dest::Puck(r1)) && t.iter().any(|c| c.dest == Dest::Puck(r2)));
    assert!(t.iter().any(|c| c.label.ends_with('1')) && t.iter().any(|c| c.label.ends_with('2')), "{:?}", t);
}

#[test]
fn regler() {
    let mut s = sc();
    let k = add(&mut s, "kick", 100.0, 0.0);
    assert!(s.set_param(k, Param::A, 7.0));
    assert_eq!(s.puck(k).unwrap().a, 1.0);
    s.set_param(k, Param::Level, 5.0);
    assert_eq!(s.puck(k).unwrap().level, 1.2);
    s.set_param(k, Param::B, f32::NAN);
    assert_eq!(s.puck(k).unwrap().b, 0.0);
    assert!(!s.set_param(k, Param::Xy, 0.5));
    assert!(!s.set_param(999, Param::A, 0.5));
    let m = s.master_id().unwrap();
    s.set_param(m, Param::A, 0.9);
    assert_eq!(s.master.a, 0.9);
}

#[test]
fn drehen_am_musterregler_verwirft_eigene_steps() {
    let mut s = sc();
    let k = add(&mut s, "kick", 100.0, 0.0);
    let key = catalog::pattern_param("kick").expect("Kick hat einen Musterregler");
    let which = match key { "a" => Param::A, "b" => Param::B, _ => Param::C };
    s.toggle_step(k, 1, Some(true));
    assert!(s.puck(k).unwrap().steps.is_some());
    // small step that does not change the auto pattern → custom steps stay; large one → they are dropped
    let a0 = match which { Param::A => s.puck(k).unwrap().a, Param::B => s.puck(k).unwrap().b, _ => s.puck(k).unwrap().c };
    s.set_param(k, which, a0);
    assert!(s.puck(k).unwrap().steps.is_some());
    s.set_param(k, which, if a0 > 0.5 { 0.0 } else { 1.0 });
    assert!(s.puck(k).unwrap().steps.is_none());
}

#[test]
fn schritte_bearbeiten() {
    let mut s = sc();
    let k = add(&mut s, "kick", 100.0, 0.0);
    let n = catalog::pat_len(s.puck(k).unwrap());
    assert_eq!(n, 16);
    assert_eq!(s.toggle_step(k, 5, Some(true)), Some(true));
    assert_eq!(s.toggle_step(k, 5, None), Some(false));
    assert_eq!(s.toggle_step(k, 16, None), None);
    assert!(s.clear_steps(k));
    assert!(s.puck(k).unwrap().steps.as_ref().unwrap().iter().all(|b| !b));
    s.toggle_step(k, 0, Some(true));
    assert!(s.rotate_steps(k, 3));
    assert!(s.puck(k).unwrap().steps.as_ref().unwrap()[3]);
    assert!(s.rotate_steps(k, -3));
    assert!(s.puck(k).unwrap().steps.as_ref().unwrap()[0]);
    assert!(s.reset_steps(k));
    assert!(s.puck(k).unwrap().steps.is_none());
    // no patterns on effects and modulators
    let r = add(&mut s, "reverb", 0.0, 100.0);
    assert_eq!(s.toggle_step(r, 0, None), None);
    assert!(!s.clear_steps(r));
}

#[test]
fn zufallsmuster_sind_reproduzierbar() {
    let mut s = sc();
    let k = add(&mut s, "kick", 100.0, 0.0);
    let n = add(&mut s, "snare", 100.0, 0.0);
    s.randomize_steps(k, &mut Rng::new(7));
    let a = s.puck(k).unwrap().steps.clone().unwrap();
    s.randomize_steps(k, &mut Rng::new(7));
    assert_eq!(a, s.puck(k).unwrap().steps.clone().unwrap());
    assert!(a.iter().any(|x| *x));
    s.randomize_steps(n, &mut Rng::new(3));
    assert!(s.puck(n).unwrap().steps.as_ref().unwrap().iter().any(|x| *x));
}

#[test]
fn laenge_aendern() {
    let mut s = sc();
    let k = add(&mut s, "kick", 100.0, 0.0);
    s.toggle_step(k, 15, Some(true));
    assert!(s.set_length(k, 12));
    let p = s.puck(k).unwrap();
    assert_eq!((p.len, p.steps.as_ref().unwrap().len()), (12, 12));
    assert!(!s.set_length(k, 12));
    assert!(s.set_length(k, 1000));
    let p = s.puck(k).unwrap();
    assert_eq!((p.len as usize, p.steps.as_ref().unwrap().len()), (catalog::PAT_LEN_MAX, catalog::PAT_LEN_MAX));
    assert!(s.set_length(k, 0));
    assert_eq!(s.puck(k).unwrap().len as usize, catalog::PAT_LEN_MIN);
}

#[test]
fn noten_halten_slide_akzent() {
    let mut s = sc();
    let b = add(&mut s, "bass", 100.0, 0.0);
    assert!(s.set_note(b, 2, 3.0, true));
    let p = s.puck(b).unwrap();
    assert_eq!(p.notes.as_ref().unwrap()[2], Some(3));
    assert!(p.steps.as_ref().unwrap()[2]);
    assert!(!s.set_note(b, 99, 0.0, true));
    assert!(s.set_hold(b, 2, 4));
    assert_eq!(s.puck(b).unwrap().hold.as_ref().unwrap()[2], 4);
    s.set_hold(b, 2, 1);
    assert!(s.puck(b).unwrap().hold.is_none(), "alles 1 → Feld weg");
    assert!(s.set_step_flag(b, StepFlag::Slide, 2, None));
    assert!(s.puck(b).unwrap().slide.is_some());
    assert!(s.set_step_flag(b, StepFlag::Slide, 2, Some(false)));
    assert!(s.puck(b).unwrap().slide.is_none());
    assert!(s.set_step_flag(b, StepFlag::Acc, 1, Some(true)));
    assert!(s.clear_step_fx(b) && s.puck(b).unwrap().acc.is_none());
    assert!(s.reset_notes(b) && s.puck(b).unwrap().notes.is_none());
    // kick knows neither slide nor hold length
    let k = add(&mut s, "kick", 0.0, 0.0);
    assert!(!s.set_hold(k, 1, 2));
    assert!(!s.set_step_flag(k, StepFlag::Slide, 1, None));
    assert!(!s.set_note(k, 1, 2.0, false));
}

#[test]
fn zufallsmelodie_bleibt_im_bereich() {
    let mut s = sc();
    let b = add(&mut s, "bass", 100.0, 0.0);
    s.randomize_steps(b, &mut Rng::new(11));
    assert!(s.randomize_notes(b, &mut Rng::new(11)));
    let cfg = catalog::note_cfg("bass").unwrap();
    for x in s.puck(b).unwrap().notes.as_ref().unwrap().iter().flatten() { assert!((cfg.min..=cfg.max).contains(x)); }
}

#[test]
fn wahrscheinlichkeit_ratchet_verschiebung() {
    let mut s = sc();
    let k = add(&mut s, "kick", 100.0, 0.0);
    assert!(s.set_prob(k, 3, 250));
    assert!(s.puck(k).unwrap().prob.is_none(), "Werte über 100 werden auf 100 begrenzt → nichts zu speichern");
    s.set_prob(k, 3, 40);
    assert_eq!(s.puck(k).unwrap().prob.as_ref().unwrap()[3], 40);
    s.set_rat(k, 4, 9);
    assert_eq!(s.puck(k).unwrap().rat.as_ref().unwrap()[4], catalog::RAT_MAX);
    s.set_shift(k, 5, -100);
    assert_eq!(s.puck(k).unwrap().shf.as_ref().unwrap()[5], -catalog::SHIFT_MAX);
    assert!(s.clear_step_chance(k, Some("shf")));
    assert!(s.puck(k).unwrap().shf.is_none() && s.puck(k).unwrap().prob.is_some());
    assert!(s.clear_step_chance(k, None));
    assert!(s.puck(k).unwrap().prob.is_none() && s.puck(k).unwrap().rat.is_none());
    assert!(!s.clear_step_chance(k, Some("quatsch")));
    assert!(s.set_swing(k, Some(7.0)));
    assert_eq!(s.puck(k).unwrap().swing, Some(1.0));
    s.set_swing(k, None);
    assert_eq!(s.puck(k).unwrap().swing, None);
}

#[test]
fn zusatzwerte_und_gruppen() {
    let mut s = sc();
    let k = add(&mut s, "kick", 100.0, 0.0);
    let n = add(&mut s, "snare", 100.0, 0.0);
    s.set_ex(k, "grp", Some(json!(2)));
    s.set_ex(n, "grp", Some(json!(2)));
    assert_eq!(s.group_members(2), vec![k, n]);
    s.set_ex(k, "grp", Some(json!(0)));
    assert_eq!(s.group_members(2), vec![n]);
    s.set_ex(k, "name", Some(json!("Meine Kick")));
    assert_eq!(catalog::ex_name(s.puck(k).unwrap()).as_deref(), Some("Meine Kick"));
    s.set_ex(k, "name", Some(json!("")));
    assert!(s.puck(k).unwrap().ex.get("name").is_none());
    let bs = add(&mut s, "bass", 0.0, 0.0);
    assert!(s.set_follow_prog(bs, false));
    assert!(!s.set_follow_prog(k, false));
}

#[test]
fn huellkurve_granular_sample() {
    let mut s = sc();
    let b = add(&mut s, "bass", 100.0, 0.0);
    if catalog::env_has("bass") {
        assert!(s.set_env(b, 'a', 0.3));
        assert_eq!(s.puck(b).unwrap().env.as_ref().unwrap().a, 0.3);
        assert!(!s.set_env(b, 'x', 0.3));
        assert!(s.reset_env(b));
        assert!(s.puck(b).unwrap().env.is_none());
    }
    let g = add(&mut s, "granular", 0.0, 100.0);
    assert!(s.set_granular(g, Some(100.0), Some(-3.0)));
    let (p, sp) = s.puck(g).unwrap().gr.unwrap();
    assert!(p.abs() <= 24.0 && (0.0..=1.0).contains(&sp), "{p} {sp}");
    assert!(!s.set_granular(b, Some(1.0), None));
    // Sample wechseln
    assert!(s.set_sample(g, "builtin:rim"));
    assert!(!s.set_sample(g, "builtin:gibtsnicht"));
    assert!(!s.set_sample(g, "fremd"));
    assert!(!s.set_sample(b, "builtin:rim"));
    s.samples.insert("mein".into(), SampleData { name: "m".into(), sample_rate: 8000, channels: 1, data: vec![0.1; 4] });
    s.samples.insert("unbenutzt".into(), SampleData { name: "u".into(), sample_rate: 8000, channels: 1, data: vec![0.1; 4] });
    assert!(s.set_sample(g, "mein"));
    assert_eq!(s.drop_unused_samples(), 1);
    assert!(s.samples.contains_key("mein"));
}

#[test]
fn polyrhythmik() {
    let mut s = sc();
    let k = add(&mut s, "kick", 100.0, 0.0);
    let n = add(&mut s, "snare", 100.0, 300.0);
    s.set_length(k, 12);
    s.set_length(n, 16);
    let c = s.poly_cycle(None);
    assert_eq!(c.lens, vec![12, 16]);
    assert_eq!(c.steps, 48);
    assert!((c.bars - 3.0).abs() < 1e-6);
    // solo on kick → snare does not count
    let c = s.poly_cycle(Some(k));
    assert_eq!(c.steps, 12);
}

#[test]
fn kanaele() {
    let mut s = sc();
    let r = add(&mut s, "kick", 300.0, 0.0);
    let l = add(&mut s, "snare", -300.0, 0.0);
    let b = add(&mut s, "bus", 0.0, 0.0);
    let _fx = add(&mut s, "reverb", 0.0, 0.0);
    s.set_ex(r, "grp", Some(json!(1)));
    assert_eq!(s.channels(), vec![r, l, b]);
}

// ----------------------------------------------------------------------------------- Validation
#[test]
fn sanitize_repariert_vieles() {
    let mut s = sc();
    let k = add(&mut s, "kick", 100.0, 0.0);
    let n = add(&mut s, "snare", 100.0, 0.0);
    s.pucks.push(Puck::new(77, "bloedsinn", 0.0, 0.0));
    s.pucks.push(Puck::new(k, "reverb", 0.0, 0.0)); // doppelte ID
    let mut m2 = Puck::new(90, "master", 5.0, 5.0);
    m2.a = 0.1;
    s.pucks.push(m2);
    {
        let p = s.puck_mut(k).unwrap();
        p.a = 9.0; p.steps = Some(vec![true; 3]); p.to = Target::Puck(12345); p.also = vec![Target::Master, Target::Master, Target::Puck(k)];
        p.prob = Some(vec![100; 16]);
    }
    s.puck_mut(n).unwrap().to = Target::Puck(n);
    s.key = 50; s.scale = "x".into(); s.prog = "y".into();
    s.cam = Camera { x: f32::NAN, y: 0.0, z: -1.0 };
    let w = s.sanitize();
    assert!(!w.is_empty());
    assert!(s.pucks.iter().all(|p| catalog::is_known(&p.ty)));
    assert_eq!(s.pucks.iter().filter(|p| p.ty == "master").count(), 1);
    let ids: BTreeSet<_> = s.pucks.iter().map(|p| p.id).collect();
    assert_eq!(ids.len(), s.pucks.len());
    let p = s.puck(k).unwrap();
    assert_eq!(p.a, 1.0);
    assert!(p.steps.is_none());
    assert_eq!(p.to, Target::Auto);
    assert_eq!(p.also, vec![Target::Master]);
    assert!(p.prob.is_none());
    assert_eq!(s.puck(n).unwrap().to, Target::Auto);
    assert_eq!(s.key, 11);
    assert_eq!(s.scale, "minPent");
    assert_eq!(s.prog, "off");
    assert_eq!((s.cam.x, s.cam.z), (0.0, 0.9));
    assert!(s.next_id > s.pucks.iter().map(|p| p.id).max().unwrap());
}

#[test]
fn sanitize_ersetzt_fehlende_samples_und_kuerzt_slaves() {
    let mut s = sc();
    let g = add(&mut s, "granular", 0.0, 0.0);
    s.puck_mut(g).unwrap().sample = Some("fehlt".into());
    for _ in 0..8 { add(&mut s, "bus", 0.0, 0.0); }
    s.pucks.push({ let mut p = Puck::new(500, "bus", 0.0, 0.0); p.slot = Some(2); p });
    let w = s.sanitize();
    assert_eq!(s.puck(g).unwrap().sample.as_deref(), Some("builtin:clap"));
    assert_eq!(s.buses().len(), 8);
    assert!(w.iter().any(|x| x.contains("Slaves")));
    assert!(w.iter().any(|x| x.contains("Sample")));
    let slots: BTreeSet<_> = s.buses().iter().filter_map(|p| p.slot).collect();
    assert_eq!(slots.len(), 8);
}

#[test]
fn sanitize_ist_idempotent_bei_gesundem_tisch() {
    let mut s = sc();
    add(&mut s, "kick", 100.0, 0.0);
    add(&mut s, "reverb", 0.0, 100.0);
    let before = s.clone();
    let w = s.sanitize();
    assert!(w.is_empty(), "{w:?}");
    assert_eq!(before, s);
}

// ----------------------------------------------------------------------------------- Duplizieren
#[test]
fn duplizieren_eines_pucks() {
    let mut s = sc();
    let b = add(&mut s, "bass", 100.0, 0.0);
    s.set_note(b, 1, 2.0, true);
    s.set_ex(b, "name", Some(json!("Bassi")));
    let d = s.duplicate(b).unwrap();
    assert_ne!(d, b);
    let (p, q) = (s.puck(b).unwrap(), s.puck(d).unwrap());
    assert_eq!(p.notes, q.notes);
    assert_eq!(p.steps, q.steps);
    assert_eq!(p.ex, q.ex);
    assert!(q.x > p.x + R);
    assert!(s.duplicate(s.master_id().unwrap()).is_none());
    assert!(s.duplicate(9999).is_none());
}

#[test]
fn duplizieren_gruppe_erhaelt_innere_kabel_und_zeigt_nach_aussen() {
    let mut s = sc();
    let ext = add(&mut s, "reverb", 0.0, 400.0);
    let k = add(&mut s, "kick", 100.0, 0.0);
    let d = add(&mut s, "delay", 200.0, 0.0);
    s.set_cable_mode(true);
    s.set_cable(k, Target::Puck(d));
    s.set_cable(d, Target::Puck(ext));
    let r = s.duplicate_group(&[k, d]).unwrap();
    assert_eq!(r.made.len(), 2);
    let (k2, d2) = (r.made[0], r.made[1]);
    assert_eq!(s.puck(k2).unwrap().to, Target::Puck(d2), "inneres Kabel bleibt in der Kopie");
    assert_eq!(s.puck(d2).unwrap().to, Target::Puck(ext), "äußeres Kabel zeigt weiter zum Original-Ziel");
    // the original is unchanged
    assert_eq!(s.puck(k).unwrap().to, Target::Puck(d));
}

#[test]
fn duplizieren_mit_master_wird_zum_slave() {
    let mut s = sc();
    let k = add(&mut s, "kick", 100.0, 0.0);
    let m = s.master_id().unwrap();
    let r = s.duplicate_group(&[k, m]).unwrap();
    let slave = r.slave.expect("der Master wird zum Slave");
    assert_eq!(s.puck(slave).unwrap().ty, "bus");
    assert_eq!(r.made.len(), 2);
    // The kick copy ran directly to the master → hangs on the new slave
    let k2 = r.made[0];
    assert_eq!(s.puck(k2).unwrap().to, Target::Puck(slave));
    assert_eq!(s.pucks.iter().filter(|p| p.ty == "master").count(), 1);
}

#[test]
fn duplizieren_ohne_freie_slave_tasten() {
    let mut s = sc();
    for _ in 0..8 { add(&mut s, "bus", 0.0, 0.0); }
    let b = s.buses()[0].id;
    let r = s.duplicate_group(&[b]).unwrap();
    assert_eq!((r.made.len(), r.skipped), (0, 1));
}

#[test]
fn duplizieren_biegt_sidechain_verweise_auf_kopien() {
    let mut s = sc();
    let k = add(&mut s, "kick", 100.0, 0.0);
    let r = add(&mut s, "reverb", 200.0, 0.0);
    s.set_ex(r, "dk", Some(json!(k)));
    let res = s.duplicate_group(&[k, r]).unwrap();
    let (k2, r2) = (res.made[0], res.made[1]);
    assert_eq!(catalog::ex_ref(s.puck(r2).unwrap(), "dk"), Some(k2));
    assert_eq!(catalog::ex_ref(s.puck(r).unwrap(), "dk"), Some(k));
}

// ----------------------------------------------------------------------------------- Pakete (Bank)
#[test]
fn paket_packen_und_ablegen_mit_neuen_ids() {
    let mut s = sc();
    let rev = add(&mut s, "reverb", 200.0, 100.0);
    let k = add(&mut s, "kick", 100.0, 100.0);
    let b = add(&mut s, "bus", 150.0, 100.0);
    s.set_cable_mode(true);
    s.set_cable(k, Target::Puck(rev));
    s.set_cable(rev, Target::Master);
    s.set_ex(rev, "dk", Some(json!(k)));
    let pack = s.pack_pucks(&[k, rev, b, s.master_id().unwrap(), k]).unwrap();
    assert_eq!(pack.pucks.len(), 3, "Master zählt nicht, doppelte entfallen");
    assert!(pack.pucks.iter().all(|p| p.puck.id == 0 && p.puck.slot.is_none()));
    // zentriert
    let (cx, cy) = (150.0f32, 100.0f32);
    assert_eq!((pack.pucks[0].puck.x, pack.pucks[0].puck.y), (100.0 - cx, 100.0 - cy));
    assert_eq!(pack.pucks[0].to, PackTarget::Index(1));
    assert_eq!(pack.pucks[1].to, PackTarget::Master);
    assert_eq!(pack.pucks[1].exr["dk"], 0);
    // serialisable (bank files)
    let text = serde_json::to_string(&pack).unwrap();
    let pack2: PuckPack = serde_json::from_str(&text).unwrap();
    assert_eq!(pack, pack2);

    // place into another (non-empty) table: new IDs
    let mut t = sc();
    for _ in 0..5 { add(&mut t, "snare", 0.0, 0.0); }
    let res = t.spawn_packed(&pack2, 1000.0, 0.0);
    assert_eq!(res.made.len(), 3);
    assert!(res.made.iter().all(|i| *i >= 7));
    let (nk, nr) = (t.puck(res.made[0]).unwrap(), t.puck(res.made[1]).unwrap());
    assert_eq!(nk.to, Target::Puck(nr.id));
    assert_eq!(nr.to, Target::Master);
    assert_eq!(catalog::ex_ref(nr, "dk"), Some(nk.id));
    assert_eq!((nk.x, nk.y), (950.0, 0.0));
    // placing a second time: new IDs again, no overlaps
    let res2 = t.spawn_packed(&pack2, 2000.0, 0.0);
    assert!(res2.made.iter().all(|i| !res.made.contains(i)));
    let ids: BTreeSet<_> = t.pucks.iter().map(|p| p.id).collect();
    assert_eq!(ids.len(), t.pucks.len());
}

#[test]
fn paket_ohne_freie_slave_taste() {
    let mut s = sc();
    let b = add(&mut s, "bus", 0.0, 0.0);
    let pack = s.pack_pucks(&[b]).unwrap();
    let mut t = sc();
    for _ in 0..8 { add(&mut t, "bus", 0.0, 0.0); }
    let r = t.spawn_packed(&pack, 0.0, 0.0);
    assert_eq!((r.made.len(), r.skipped), (0, 1));
    assert!(s.pack_pucks(&[s.master_id().unwrap()]).is_none());
}

#[test]
fn paket_ignoriert_unbekanntes_und_master() {
    let mut s = sc();
    let k = add(&mut s, "kick", 0.0, 0.0);
    let mut pack = s.pack_pucks(&[k]).unwrap();
    pack.pucks.push(PackedPuck { puck: Puck::new(0, "master", 0.0, 0.0), to: PackTarget::Auto, also: vec![], exr: Default::default() });
    pack.pucks.push(PackedPuck { puck: Puck::new(0, "quatsch", 0.0, 0.0), to: PackTarget::Index(0), also: vec![PackTarget::Index(99)], exr: Default::default() });
    let mut t = sc();
    let r = t.spawn_packed(&pack, 10.0, 10.0);
    assert_eq!(r.made.len(), 1);
    assert_eq!(t.pucks.len(), 2);
}

// ------------------------------------------------------------------------------------------------ Security (validation report 2026-11-25)
#[test]
fn e01_vst_zustand_aus_fremddaten_wird_begrenzt() {
    let mut s = sc();
    let id = add(&mut s, "vst", 0.0, 0.0);
    let mut params = std::collections::BTreeMap::new();
    for i in 0..(VstState::MAX_PARAMS as u32 + 100) { params.insert(i, 0.5); }
    params.insert(7, f64::NAN);
    params.insert(8, 1e308);
    params.insert(9, -3.0);
    s.puck_mut(id).unwrap().vst = Some(VstState {
        path: "p\0fad".repeat(500), class_id: "c".repeat(500), name: "n".repeat(900),
        state_b64: "A".repeat(VstState::MAX_STATE_B64 + 1), params,
    });
    s.sanitize();
    let v = s.puck(id).unwrap().vst.clone().unwrap();
    assert!(v.path.chars().count() <= 1024 && !v.path.contains('\0'));
    assert!(v.class_id.chars().count() <= 64 && v.name.chars().count() <= 200);
    assert!(v.state_b64.is_empty(), "zu großer Zustand wird verworfen");
    assert!(v.params.len() <= VstState::MAX_PARAMS);
    assert!(v.params.values().all(|x| x.is_finite() && (0.0..=1.0).contains(x)));
    assert!(!v.params.contains_key(&7), "NaN entfällt");
    assert_eq!(v.params.get(&8), Some(&1.0));
    assert_eq!(v.params.get(&9), Some(&0.0));
}

#[test]
fn e01_drop_foreign_vst_entfernt_pfad_und_zustand() {
    let mut s = sc();
    let a = add(&mut s, "vst", 0.0, 0.0);
    let b = add(&mut s, "kick", 50.0, 0.0);
    s.puck_mut(a).unwrap().vst = Some(VstState { path: "\\\\angreifer\\share\\x.vst3".into(), ..Default::default() });
    assert_eq!(s.drop_foreign_vst(), 1);
    assert!(s.puck(a).unwrap().vst.is_none());
    assert!(s.puck(b).is_some());
    assert_eq!(s.drop_foreign_vst(), 0);
}

#[test]
fn e05_ptbl_mit_zu_vielen_pucks_wird_gekappt_master_bleibt() {
    let mut s = sc();
    let mut base = s.puck(s.pucks.iter().find(|p| p.ty == "kick").map_or(1, |p| p.id)).cloned();
    if base.is_none() { let id = add(&mut s, "kick", 0.0, 0.0); base = s.puck(id).cloned(); }
    let base = base.unwrap();
    let mut next = s.pucks.iter().map(|p| p.id).max().unwrap() + 1;
    while s.pucks.len() < crate::legacy::MAX_PUCKS + 300 { let mut p = base.clone(); p.id = next; next += 1; s.pucks.push(p); }
    s.next_id = next;
    let w = s.sanitize();
    assert!(s.pucks.len() <= crate::legacy::MAX_PUCKS);
    assert_eq!(s.pucks.iter().filter(|p| p.ty == "master").count(), 1, "der Master bleibt");
    assert!(w.iter().any(|x| x.contains("Pucks")), "{w:?}");
}
