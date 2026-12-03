use super::*;

fn sc() -> Scene { Scene::default() }
fn add(s: &mut Scene, ty: &str, x: f32, y: f32) -> PuckId { s.spawn_puck(ty, x, y).unwrap_or_else(|| panic!("spawn {ty}")) }

#[test]
fn radien() {
    assert_eq!(radius_of("kick"), R);
    assert_eq!(radius_of("master"), R_MASTER);
    assert_eq!(radius_of("bus"), R_BUS);
}

#[test]
fn quelle_ohne_effekt_geht_an_den_master() {
    let mut s = sc();
    let k = add(&mut s, "kick", 100.0, 0.0);
    let l = compute_links(&s);
    assert_eq!(l.audio[&k], Dest::Master);
    assert!(l.pinned.is_empty());
}

#[test]
fn naechster_effekt_in_reichweite() {
    let mut s = sc();
    let near = add(&mut s, "reverb", 200.0, 0.0);
    let far = add(&mut s, "delay", 0.0, 200.0);
    let k = add(&mut s, "kick", 150.0, 0.0);
    let l = compute_links(&s);
    assert_eq!(l.audio[&k], Dest::Puck(near));
    // reverb near the delay (distance ~283 > 260) → master
    assert_eq!(l.audio[&near], Dest::Master);
    let _ = far;
}

#[test]
fn ausserhalb_der_reichweite_master() {
    let mut s = sc();
    let _r = add(&mut s, "reverb", 0.0, 100.0);
    let k = add(&mut s, "kick", 1000.0, 1000.0);
    assert_eq!(compute_links(&s).audio[&k], Dest::Master);
}

#[test]
fn festes_kabel_hat_vorrang_und_ungueltiges_wird_ignoriert() {
    let mut s = sc();
    let near = add(&mut s, "reverb", 100.0, 0.0);
    let far = add(&mut s, "delay", 0.0, 240.0);
    let k = add(&mut s, "kick", 90.0, 0.0);
    s.puck_mut(k).unwrap().to = Target::Puck(far);
    let l = compute_links(&s);
    assert_eq!(l.audio[&k], Dest::Puck(far));
    assert!(l.pinned.contains(&k));
    // target is not an effect (another source): ignored → automatic
    let k2 = add(&mut s, "snare", 80.0, 0.0);
    s.puck_mut(k2).unwrap().to = Target::Puck(k);
    let l = compute_links(&s);
    assert_eq!(l.audio[&k2], Dest::Puck(near));
    assert!(!l.pinned.contains(&k2));
}

#[test]
fn manueller_modus_nur_feste_kabel() {
    let mut s = sc();
    let r = add(&mut s, "reverb", 100.0, 0.0);
    let k = add(&mut s, "kick", 90.0, 0.0);
    s.manual_cables = true;
    assert_eq!(compute_links(&s).audio[&k], Dest::Master);
    s.puck_mut(k).unwrap().to = Target::Puck(r);
    s.puck_mut(k).unwrap().also = vec![Target::Master];
    let l = compute_links(&s);
    assert_eq!(l.audio[&k], Dest::Puck(r));
    assert_eq!(l.extra[&k], vec![Dest::Master]);
    assert_eq!(l.outs_of(k), vec![Dest::Puck(r), Dest::Master]);
}

#[test]
fn rueckkopplung_wird_aufgeloest() {
    let mut s = sc();
    let a = add(&mut s, "reverb", 100.0, 0.0);
    let b = add(&mut s, "delay", 150.0, 0.0);
    s.puck_mut(a).unwrap().to = Target::Puck(b);
    s.puck_mut(b).unwrap().to = Target::Puck(a);
    let l = compute_links(&s);
    // at most one of the two cables remains, no cycle
    let order = l.signal_order(&s);
    assert_eq!(order.len(), 2);
    let ab = l.audio[&a] == Dest::Puck(b);
    let ba = l.audio[&b] == Dest::Puck(a);
    assert!(!(ab && ba));
    // chain ends at the master
    for id in [a, b] { assert!(!l.path_to_master(&s, id, false).is_empty() || l.audio[&id] == Dest::Master); }
}

#[test]
fn kette_quelle_effekt_effekt_master() {
    let mut s = sc();
    let r = add(&mut s, "reverb", 300.0, 0.0);
    let d = add(&mut s, "delay", 150.0, 0.0);
    let k = add(&mut s, "kick", 20.0, 0.0);
    s.manual_cables = true;
    s.set_cable(k, Target::Puck(d));
    s.set_cable(d, Target::Puck(r));
    let l = compute_links(&s);
    assert_eq!(l.path_to_master(&s, k, false), vec![d, r]);
    let ord = l.signal_order(&s);
    let pos = |i| ord.iter().position(|x| *x == i).unwrap();
    assert!(pos(k) < pos(d) && pos(d) < pos(r));
    assert_eq!(l.feeders_of(&s, r), vec![k]);
    assert!(l.reaches_audio(k, r));
    assert!(!l.reaches_audio(r, k));
}

#[test]
fn bypass_wird_durchlaufen() {
    let mut s = sc();
    let r = add(&mut s, "reverb", 300.0, 0.0);
    let d = add(&mut s, "delay", 150.0, 0.0);
    let k = add(&mut s, "kick", 20.0, 0.0);
    s.manual_cables = true;
    s.set_cable(k, Target::Puck(d));
    s.set_cable(d, Target::Puck(r));
    s.puck_mut(d).unwrap().bypass = true;
    let l = compute_links(&s);
    assert_eq!(l.through_bypass(&s, Dest::Puck(d)), Dest::Puck(r));
    assert_eq!(l.path_to_master(&s, k, true), vec![r]);
    assert!(l.bypass.contains(&d));
}

#[test]
fn modulator_nimmt_naechsten_puck_oder_sein_kabel() {
    let mut s = sc();
    let k = add(&mut s, "kick", 200.0, 0.0);
    let lfo = add(&mut s, "lfo", 100.0, 0.0);
    let l = compute_links(&s);
    assert_eq!(l.modulation[&lfo], Some(k));
    s.puck_mut(lfo).unwrap().to = Target::None;
    assert_eq!(compute_links(&s).modulation[&lfo], None);
    s.puck_mut(lfo).unwrap().to = Target::Puck(k);
    assert_eq!(compute_links(&s).modulation[&lfo], Some(k));
}

#[test]
fn slave_nur_an_effekte() {
    let mut s = sc();
    let b = add(&mut s, "bus", 100.0, 0.0);
    let k = add(&mut s, "kick", 100.0, 100.0);
    let r = add(&mut s, "reverb", 150.0, 0.0);
    s.puck_mut(r).unwrap().to = Target::Master;
    let l = compute_links(&s);
    // source → slave (slaves are targets), slave → effect within range
    assert_eq!(l.audio[&k], Dest::Puck(b));
    assert_eq!(l.audio[&b], Dest::Puck(r));
    assert!(l.via_bus(&s, k));
    assert_eq!(l.attached_to(&s, b), vec![k]);
    assert!(l.followers_of(&s, &[b]).contains(&k));
}

#[test]
fn stumm_hinter_effekt_und_master() {
    let mut s = sc();
    let r = add(&mut s, "reverb", 100.0, 0.0);
    let k = add(&mut s, "kick", 80.0, 0.0);
    let n = add(&mut s, "snare", 60.0, 300.0);
    let l = compute_links(&s);
    assert!(!l.silenced(&s, None, k));
    s.puck_mut(r).unwrap().mute = true;
    assert!(l.silenced(&s, None, k));
    assert!(!l.silenced(&s, None, n), "snare hängt nicht am stummen Hall");
    s.puck_mut(r).unwrap().mute = false;
    // solo on kick: snare falls silent
    assert!(l.silenced(&s, Some(k), n));
    assert!(!l.silenced(&s, Some(k), k));
    // master muted: sources without a slave are quiet
    s.master_puck_mut().unwrap().mute = true;
    assert!(l.silenced(&s, None, n));
}

#[test]
fn auswahlrahmen() {
    let mut s = sc();
    let k = add(&mut s, "kick", 100.0, 100.0);
    let _f = add(&mut s, "snare", 500.0, 500.0);
    let m = s.master_id().unwrap();
    let hit = s.in_rect(60.0, 60.0, 160.0, 160.0);
    assert_eq!(hit, vec![k]);
    // Rahmen verkehrt herum gezogen
    assert_eq!(s.in_rect(160.0, 160.0, 60.0, 60.0), vec![k]);
    // master only if its center is inside the frame
    assert!(s.in_rect(-10.0, -10.0, 10.0, 10.0).contains(&m));
    assert!(!s.in_rect(30.0, 30.0, 60.0, 60.0).contains(&m));
    // circle touches the frame
    assert!(s.in_rect(100.0 + R - 1.0, 0.0, 300.0, 100.0).contains(&k));
}

#[test]
fn auswahl() {
    let mut sel = Selection::default();
    sel.select_one(3);
    assert_eq!(sel.single(), Some(3));
    sel.toggle(4);
    assert_eq!(sel.single(), None);
    assert!(sel.contains(4));
    sel.toggle(3);
    assert_eq!(sel.single(), Some(4));
    let s = sc();
    sel.prune(&s);
    assert!(sel.ids.is_empty());
    sel.set([1, 1, 2]);
    assert_eq!(sel.ids.len(), 2);
    sel.clear();
    assert!(sel.ids.is_empty());
}

#[test]
fn trefferzonen_fein_und_grob() {
    let ctx = HitCtx::default();
    let z = zones(&Puck::new(1, "kick", 0.0, 0.0), &ctx);
    assert_eq!((z.body, z.rim, z.ring), (0.68, 1.12, 1.78));
    let far = HitCtx { zoom: 0.2, coarse: true, ..Default::default() };
    let z = zones(&Puck::new(1, "kick", 0.0, 0.0), &far);
    assert!(z.body > 0.68 && z.rim > z.body && z.ring > z.rim);
    // with the mouse the fixed value applies independently of the zoom
    let z2 = zones(&Puck::new(1, "kick", 0.0, 0.0), &HitCtx { zoom: 0.2, ..Default::default() });
    assert_eq!(z2.body, 0.68);
}

#[test]
fn trefferproben() {
    let mut s = sc();
    let k = add(&mut s, "kick", 300.0, 0.0);
    let ctx = HitCtx::default();
    let r = R;
    let at = |dx: f32, dy: f32| hit_zone(&s, 300.0 + dx, dy, &ctx);
    assert_eq!(at(0.0, 0.0), Some(Hit { puck: k, zone: Zone::Body }));
    assert_eq!(at(r * 0.9, 0.0), Some(Hit { puck: k, zone: Zone::Rim }));
    assert_eq!(at(r * 1.5, 0.0), Some(Hit { puck: k, zone: Zone::Ring }));
    assert_eq!(at(r * 2.5, 0.0), None);
    // Master liegt oben
    let m = s.master_id().unwrap();
    assert_eq!(hit_zone(&s, 0.0, 0.0, &ctx), Some(Hit { puck: m, zone: Zone::Body }));
}

#[test]
fn step_treffer_nur_wenn_sichtbar() {
    let mut s = sc();
    let k = add(&mut s, "kick", 300.0, 0.0);
    let r = radius_of("kick");
    // step 0 lies at the top of the step ring
    let (wx, wy) = (300.0, -STEP_RING * r);
    assert_eq!(hit_zone(&s, wx, wy, &HitCtx::default()), None);
    let sel = HitCtx { selected: Some(k), ..Default::default() };
    assert_eq!(hit_zone(&s, wx, wy, &sel), Some(Hit { puck: k, zone: Zone::Step(0) }));
    // zoomed in is enough too
    let near = HitCtx { zoom: 2.0, ..Default::default() };
    assert_eq!(hit_zone(&s, wx, wy, &near), Some(Hit { puck: k, zone: Zone::Step(0) }));
    // Step 4 (16 steps → right)
    let (wx, wy) = (300.0 + STEP_RING * r, 0.0);
    assert_eq!(hit_zone(&s, wx, wy, &sel), Some(Hit { puck: k, zone: Zone::Step(4) }));
}

#[test]
fn lange_muster_taktweise() {
    let mut s = sc();
    let k = add(&mut s, "kick", 300.0, 0.0);
    s.set_length(k, 48);
    let p = s.puck(k).unwrap();
    let sv = step_view(p, &HitCtx::default());
    assert_eq!((sv.slots, sv.bars, sv.total, sv.follow), (16, 3, 48, true));
    let ctx = HitCtx { play_gs: Some(33), ..Default::default() };
    let sv = step_view(p, &ctx);
    assert_eq!((sv.bar, sv.off), (2, 32));
    let mut ctx = HitCtx::default();
    ctx.view_bars.insert(k, 1);
    let sv = step_view(p, &ctx);
    assert_eq!((sv.bar, sv.off, sv.follow), (1, 16, false));
    // Reiter anklicken
    let (tx, ty, _, _) = bar_tab(p, 2, 3);
    let sel = HitCtx { selected: Some(k), ..Default::default() };
    assert_eq!(hit_zone(&s, tx, ty, &sel), Some(Hit { puck: k, zone: Zone::Bar(2) }));
}

#[test]
fn buchse_nur_im_manuellen_modus() {
    let mut s = sc();
    let k = add(&mut s, "kick", 300.0, 0.0);
    let (sx, sy) = socket_pos(s.puck(k).unwrap());
    assert!(!matches!(hit_zone(&s, sx, sy, &HitCtx::default()), Some(Hit { zone: Zone::Socket, .. })));
    s.manual_cables = true;
    assert_eq!(hit_zone(&s, sx, sy, &HitCtx::default()), Some(Hit { puck: k, zone: Zone::Socket }));
}

#[test]
fn regler_winkel() {
    let p = Puck::new(1, "kick", 0.0, 0.0);
    // top = centre (0.5)
    assert!((param_from_pointer(&p, 0.0, -40.0) - 0.5).abs() < 1e-3);
    // links unten = Anfang, rechts unten = Ende
    assert!(param_from_pointer(&p, -40.0, 30.0) < 0.05);
    assert!(param_from_pointer(&p, 40.0, 30.0) > 0.95);
    assert!(knob_angle(0.5).abs() < 1e-6);
    assert!((knob_angle(1.0) - 135f32.to_radians()).abs() < 1e-5);
}

#[test]
fn kamera() {
    let cam = Camera { x: 10.0, y: -20.0, z: 2.0 };
    let v = View { w: 800.0, h: 600.0 };
    let (wx, wy) = cam.screen_to_world(v, 123.0, 456.0);
    let (sx, sy) = cam.world_to_screen(v, wx, wy);
    assert!((sx - 123.0).abs() < 1e-3 && (sy - 456.0).abs() < 1e-3);
    let mut c = cam.clone();
    let before = c.screen_to_world(v, 200.0, 100.0);
    c.zoom_at(v, 200.0, 100.0, 1.5);
    let after = c.screen_to_world(v, 200.0, 100.0);
    assert!((before.0 - after.0).abs() < 1e-3 && (before.1 - after.1).abs() < 1e-3);
    assert!((c.z - 3.0).abs() < 1e-6);
    c.zoom_at(v, 0.0, 0.0, 100.0);
    assert_eq!(c.z, ZOOM_MAX);
    let mut p = cam.clone();
    p.pan_by(20.0, 0.0);
    assert!((p.x - 0.0).abs() < 1e-5);
}

#[test]
fn einpassen() {
    let mut s = sc();
    add(&mut s, "kick", 1000.0, 0.0);
    add(&mut s, "snare", -1000.0, 0.0);
    let c = fit_camera(&s, View { w: 1000.0, h: 700.0 }, 64.0, 120.0);
    assert!(c.z < 0.5 && c.z >= ZOOM_MIN);
    assert!(c.x.abs() < 1.0);
    // empty table: only master → zoom ≤ 1.4
    assert!(fit_camera(&sc(), View { w: 1000.0, h: 700.0 }, 64.0, 120.0).z <= 1.4);
}

#[test]
fn tempo() {
    let mut s = sc();
    s.master.a = 0.0;
    assert!((s.bpm() - 70.0).abs() < 1e-4);
    s.master.a = 1.0;
    assert!((s.bpm() - 180.0).abs() < 1e-4);
    assert!((s.step_dur() - 15.0 / 180.0).abs() < 1e-6);
    assert!((s.bar_dur() - 16.0 * 15.0 / 180.0).abs() < 1e-6);
}

#[test]
fn signalordnung_ist_stabil_und_vollstaendig() {
    let mut s = sc();
    for i in 0..6 { add(&mut s, if i % 2 == 0 { "kick" } else { "reverb" }, 100.0 * i as f32, 50.0); }
    let l = compute_links(&s);
    let ord = l.signal_order(&s);
    let nodes = s.pucks.iter().filter(|p| catalog::is_audio_node(&p.ty)).count();
    assert_eq!(ord.len(), nodes);
    assert_eq!(ord, l.signal_order(&s));
}

#[test]
fn gate_und_trigger_verknuepfungen() {
    let mut s = sc();
    let k = add(&mut s, "kick", 100.0, 0.0);
    let g = add(&mut s, "gate", 150.0, 0.0);
    let l = compute_links(&s);
    assert_eq!(l.modulation[&g], Some(k));
    assert_eq!(l.gate.get(&k), Some(&g));
    // ENV triggers the source on whose path the target lies
    let r = add(&mut s, "reverb", 400.0, 0.0);
    let e = add(&mut s, "env", 380.0, 30.0);
    s.puck_mut(k).unwrap().to = Target::Puck(r);
    s.puck_mut(e).unwrap().to = Target::Puck(r);
    let l = compute_links(&s);
    assert_eq!(l.trig[&e], vec![k]);
}
