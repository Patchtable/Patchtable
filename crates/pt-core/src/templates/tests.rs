use super::*;
use crate::format::{load_bytes, save_bytes, SaveOptions};
use serde_json::json;

const GALERIE: [&str; 25] = [
    "first-beat", "bass-beat", "pad-arp", "chill-keys", "arp-echo", "dirty-bass", "sunrise",
    "techno", "house", "lofi", "dub", "dnb", "synthwave", "trap", "disco", "chiptune",
    "ambient", "electro", "minimal", "werkstatt", "generative", "polyrhythm", "glitch", "dub-techno", "resonance-lab",
];

#[test]
fn galerie_hat_25_vorlagen_in_reihenfolge() {
    assert_eq!(ids(), GALERIE.to_vec());
    let g = gallery();
    assert_eq!(g.len(), 25);
    assert_eq!(g[0].name, "Erster Beat");
    assert_eq!(g[7].name, "Techno-Starter");
    assert!(g.iter().all(|t| !t.info.is_empty()));
    assert!(info("gibtsnicht").is_none());
    assert!(build("gibtsnicht").is_none());
}

/// The gallery is sorted by level (beginner first, then advanced, then expert) and each level has enough templates
#[test]
fn stufen_sind_sortiert_und_gut_gefuellt() {
    let g = gallery();
    let rank = |l: &str| match l { "beginner" => 0, "advanced" => 1, "expert" => 2, x => panic!("unbekannte Stufe {x}") };
    let r: Vec<i32> = g.iter().map(|t| rank(&t.level)).collect();
    assert!(r.windows(2).all(|w| w[0] <= w[1]), "nicht nach Stufen sortiert: {r:?}");
    for (l, min) in [("beginner", 6), ("advanced", 8), ("expert", 8)] {
        let n = g.iter().filter(|t| t.level == l).count();
        assert!(n >= min, "{l}: nur {n} Vorlagen");
    }
    // the empty table counts as beginner
    assert_eq!(info(EMPTY).unwrap().level, "beginner");
}

#[test]
fn anzahlen_pucks_szenen_song_bewegungen() {
    let soll = [
        ("first-beat", 3, 3, 3, 0),
        ("bass-beat", 6, 3, 4, 0),
        ("pad-arp", 6, 3, 3, 0),
        ("chill-keys", 5, 3, 3, 0),
        ("arp-echo", 7, 3, 4, 0),
        ("dirty-bass", 7, 3, 4, 0),
        ("sunrise", 10, 4, 4, 0),
        ("techno", 14, 4, 5, 1),
        ("house", 14, 4, 5, 1),
        ("lofi", 14, 4, 5, 1),
        ("dub", 11, 5, 5, 1),
        ("dnb", 12, 4, 4, 1),
        ("synthwave", 11, 4, 5, 0),
        ("trap", 10, 4, 5, 0),
        ("disco", 11, 4, 4, 0),
        ("chiptune", 8, 4, 4, 0),
        ("ambient", 10, 4, 5, 1),
        ("electro", 14, 4, 5, 1),
        ("minimal", 9, 4, 5, 1),
        ("werkstatt", 18, 4, 5, 1),
        ("generative", 11, 4, 4, 1),
        ("polyrhythm", 10, 4, 4, 0),
        ("glitch", 12, 4, 5, 0),
        ("dub-techno", 10, 4, 5, 1),
        ("resonance-lab", 10, 4, 4, 0),
    ];
    for (id, pucks, scenes, song, bewegungen) in soll {
        let s = build(id).unwrap_or_else(|| panic!("{id}"));
        assert_eq!(s.pucks.len(), pucks + 1, "{id}: Pucks plus Master");
        assert_eq!(s.scenes.used(), scenes, "{id}: Szenen");
        assert_eq!(s.scenes.song.steps.len(), song, "{id}: Song");
        assert!(s.scenes.song.looped, "{id}");
        assert_eq!(s.auto.0.len(), bewegungen, "{id}: Bewegung");
        assert_eq!(info(id).unwrap().pucks, pucks);
        assert_eq!(s.name, info(id).unwrap().name);
        assert_eq!(s.pucks[0].ty, "master");
        assert_eq!(s.pucks[0].id, 1);
        assert_eq!(s.pucks[1].id, 2);
    }
    assert_eq!(soll.len(), ids().len());
}

#[test]
fn alle_typen_bekannt_und_alles_sauber() {
    for id in ids().into_iter().chain([EMPTY]) {
        let v = to_v4(id).unwrap();
        let (s, rep) = legacy::import_value(&v).unwrap();
        assert!(rep.unknown_types.is_empty(), "{id}: {:?}", rep.unknown_types);
        assert_eq!(rep.dropped_samplers, 0, "{id}");
        assert_eq!(rep.skipped_slaves, 0, "{id}");
        assert!(rep.warnings.is_empty(), "{id}: {:?}", rep.warnings);
        for p in &s.pucks { assert!(crate::catalog::is_known(&p.ty), "{id}: {}", p.ty); }
        let mut t = build(id).unwrap();
        let w = t.sanitize();
        assert!(w.is_empty(), "{id}: {w:?}");
    }
}

#[test]
fn leerer_tisch() {
    let s = empty();
    assert_eq!(s.pucks.len(), 1);
    assert_eq!(s.pucks[0].ty, "master");
    assert_eq!(s.scale, "minPent");
    assert_eq!(s.key, 0);
    assert!((s.master.a - 0.4).abs() < 1e-6 && (s.master.b - 0.8).abs() < 1e-6);
    assert!(s.scenes.is_empty() && s.auto.0.is_empty());
    assert_eq!(s.name, "Leerer Tisch");
    assert!(!s.manual_cables);
    assert_eq!(gallery().iter().filter(|t| t.id == EMPTY).count(), 0);
}

#[test]
fn techno_inhalt_stimmt_mit_der_html_version() {
    let s = build("techno").unwrap();
    let snare = s.pucks.iter().find(|p| p.ty == "snare").unwrap();
    let st = snare.steps.as_ref().unwrap();
    assert_eq!(st.len(), 16);
    assert_eq!(st.iter().enumerate().filter(|(_, x)| **x).map(|(i, _)| i).collect::<Vec<_>>(), vec![4, 12, 15]);
    assert_eq!(snare.prob.as_ref().unwrap()[15], 40);
    let bass = s.pucks.iter().find(|p| p.ty == "bass").unwrap();
    assert_eq!(bass.len, 32);
    assert_eq!(bass.ex.get("name"), Some(&json!("ACID")));
    // the revised techno no longer needs ducking (beginner/advanced view): no expert reference
    assert!(s.pucks.iter().all(|p| crate::catalog::ex_ref(p, "dk").is_none()));
    // the ducking of the dub techno template targets its kick
    let dt = build("dub-techno").unwrap();
    let dkick = dt.pucks.iter().find(|p| p.ty == "kick").unwrap();
    let dbass = dt.pucks.iter().find(|p| p.ty == "bass").unwrap();
    assert_eq!(crate::catalog::ex_ref(dbass, "dk"), Some(dkick.id));
    // every scene describes all pucks (excluding the master); pucks with their own pattern carry it in every row
    for slot in s.scenes.slots.iter().flatten() {
        assert_eq!(slot.rows.len(), 14);
        assert!(!slot.name.is_empty());
        let row = slot.rows.iter().find(|r| r.puck == snare.id).unwrap();
        assert!(row.steps.is_some());
    }
    assert!(s.scenes.slots[0].is_some());
}

#[test]
fn werkstatt_ist_von_hand_verkabelt() {
    let s = build("werkstatt").unwrap();
    assert!(s.manual_cables);
    let ids: Vec<PuckId> = s.pucks.iter().map(|p| p.id).collect();
    let mut gezielt = 0;
    for p in &s.pucks {
        if let Target::Puck(t) = p.to { assert!(ids.contains(&t)); assert_ne!(t, p.id); gezielt += 1; }
        for a in &p.also { if let Target::Puck(t) = a { assert!(ids.contains(t)); } }
    }
    assert!(gezielt >= 3);
    // at least one puck with multiple targets
    assert!(s.pucks.iter().any(|p| !p.also.is_empty()));
    // references to puck numbers (sc/dk) point to existing pucks
    for p in &s.pucks { for k in ["sc", "dk"] { if let Some(t) = crate::catalog::ex_ref(p, k) { assert!(ids.contains(&t)); } } }
}

#[test]
fn andere_vorlagen_verkabeln_automatisch() {
    for id in ids().into_iter().filter(|id| *id != "werkstatt") {
        assert!(!build(id).unwrap().manual_cables, "{id}");
    }
}

#[test]
fn vorlagen_sind_teilbar() {
    for id in ids() {
        let s = build(id).unwrap();
        assert!(s.shareable().is_ok(), "{id}");
        assert!(s.samples.is_empty());
    }
}

#[test]
fn ptable_rundreise() {
    for id in ids().into_iter().chain([EMPTY]) {
        let s = build(id).unwrap();
        let bytes = save_bytes(&s, &SaveOptions::default()).unwrap();
        let l = load_bytes(&bytes).unwrap();
        assert_eq!(l.scene, s, "{id}");
    }
}

#[test]
fn v4_export_und_neuimport_stabil() {
    for id in ids() {
        let s = build(id).unwrap();
        let v = legacy::export_v4(&s).unwrap();
        let (t, rep) = legacy::import_value(&v).unwrap();
        assert!(rep.unknown_types.is_empty(), "{id}");
        assert_eq!(t.pucks.len(), s.pucks.len(), "{id}");
        assert_eq!(t.scenes.used(), s.scenes.used(), "{id}");
        assert_eq!(t.scenes.song.steps, s.scenes.song.steps, "{id}");
        assert_eq!(t.auto.0.len(), s.auto.0.len(), "{id}");
        assert_eq!(t.manual_cables, s.manual_cables, "{id}");
    }
}

#[test]
fn kamera_ist_eingepasst() {
    for id in ids() {
        let s = build(id).unwrap();
        let c = s.cam;
        assert!(c.z > 0.0 && c.z.is_finite() && c.x.is_finite() && c.y.is_finite(), "{id}");
        // all pucks are within the view
        let v = View { w: 1280.0, h: 720.0 };
        for p in &s.pucks {
            let (sx, sy) = c.world_to_screen(v, p.x, p.y);
            assert!(sx > 0.0 && sx < v.w && sy > 0.0 && sy < v.h, "{id}: Puck {} außerhalb ({sx},{sy})", p.id);
        }
    }
}

#[test]
fn bauen_ist_deterministisch() {
    for id in ids() { assert_eq!(build(id).unwrap(), build(id).unwrap()); }
}

// ------------------------------------------------------------------------------------------------ Table construction
/// No puck overlaps another; pucks with a step ring (pattern) keep twice the ring radius apart (ring ≈ 1.95 · R)
#[test]
fn pucks_ueberlappen_nicht() {
    use crate::world::{radius_of, R};
    for id in ids() {
        let s = build(id).unwrap();
        for (i, a) in s.pucks.iter().enumerate() {
            for b in &s.pucks[i + 1..] {
                let d = (a.x - b.x).hypot(a.y - b.y);
                let need = radius_of(&a.ty) + radius_of(&b.ty) + 14.0;
                assert!(d >= need, "{id}: Puck {} und {} nur {d:.0} auseinander (nötig {need:.0})", a.id, b.id);
                if a.steps.is_some() && b.steps.is_some() {
                    let ring = 2.0 * 1.95 * R + 8.0;
                    assert!(d >= ring, "{id}: Schrittringe von {} und {} überlappen ({d:.0} < {ring:.0})", a.id, b.id);
                }
            }
        }
    }
}

/// The camera does not show any template too small (otherwise the pucks are tiny in the gallery preview and on the table)
#[test]
fn vorlagen_bleiben_gut_lesbar() {
    for id in ids() {
        let s = build(id).unwrap();
        assert!(s.cam.z >= 0.4, "{id}: Zoom {} zu klein", s.cam.z);
    }
}

/// Automatic cables: every signal reaches the master (no loop), every modulator has a target
#[test]
fn kabel_enden_am_master_und_modulatoren_haben_ziele() {
    use crate::world::{compute_links, Dest};
    for id in ids().into_iter().filter(|id| *id != "werkstatt") {
        let s = build(id).unwrap();
        let links = compute_links(&s);
        for (&from, _) in &links.audio {
            let mut cur = Dest::Puck(from);
            let mut hops = 0;
            while let Dest::Puck(p) = cur {
                cur = links.audio[&p];
                hops += 1;
                assert!(hops < 32, "{id}: Schleife ab Puck {from}");
            }
        }
        for p in s.pucks.iter().filter(|p| matches!(p.ty.as_str(), "lfo" | "env" | "random" | "stepcv" | "follow")) {
            assert!(links.modulation.get(&p.id).copied().flatten().is_some(), "{id}: {} (Puck {}) moduliert nichts", p.ty, p.id);
        }
    }
}

/// Dub techno: the chord travels via ping-pong, tape and shimmer into the reverb and from there to the master
#[test]
fn dub_techno_kette_liegt_nach_innen() {
    use crate::world::{compute_links, Dest};
    let s = build("dub-techno").unwrap();
    let id_of = |ty: &str| s.pucks.iter().find(|p| p.ty == ty).unwrap().id;
    let l = compute_links(&s);
    let kette = ["chord", "pingpong", "tape", "shimmer", "reverb"];
    for w in kette.windows(2) { assert_eq!(l.audio[&id_of(w[0])], Dest::Puck(id_of(w[1])), "{} → {}", w[0], w[1]); }
    assert_eq!(l.audio[&id_of("reverb")], Dest::Master);
}

/// Workshop: pluck → frequency shifter → tape → shimmer is cabled by hand (as in the lesson "Shift, Tape and Shimmer")
#[test]
fn werkstatt_pluck_kette() {
    let s = build("werkstatt").unwrap();
    let id_of = |ty: &str| s.pucks.iter().find(|p| p.ty == ty).unwrap().id;
    let pluck = s.pucks.iter().find(|p| p.ty == "pluck").unwrap();
    assert_eq!(pluck.to, Target::Puck(id_of("fshift")));
    assert!(!pluck.also.is_empty());
    assert_eq!(s.pucks.iter().find(|p| p.ty == "fshift").unwrap().to, Target::Puck(id_of("tape")));
    assert_eq!(s.pucks.iter().find(|p| p.ty == "tape").unwrap().to, Target::Puck(id_of("shimmer")));
}

/// The template's `ex` (sound variant, extra effect controls) arrives at the puck
#[test]
fn klangvarianten_und_effekt_extras_kommen_an() {
    let num = |p: &Puck, k: &str| p.ex.get(k).and_then(|v| v.as_f64());
    let s = build("dnb").unwrap();
    let fat = s.pucks.iter().find(|p| p.ty == "fat").unwrap();
    assert_eq!(num(fat, "var"), Some(7.0));
    assert_eq!(s.pucks.iter().find(|p| p.ty == "reverb").map(|p| num(p, "room")), Some(Some(5.0)));
    assert_eq!(s.pucks.iter().find(|p| p.ty == "delay").map(|p| num(p, "mode")), Some(Some(6.0)));
    // Names and groups are preserved alongside the passed-through keys
    assert_eq!(fat.ex.get("name"), Some(&json!("REESE")));
    // new sound variant (Trap-808, no. 9) is chosen only via ex.var
    let t = build("trap").unwrap();
    assert_eq!(num(t.pucks.iter().find(|p| p.ty == "kick").unwrap(), "var"), Some(9.0));
}

/// Beginner templates: no names, colors, groups and no expert properties
#[test]
fn einsteiger_vorlagen_sind_schlicht() {
    for t in gallery().into_iter().filter(|t| t.level == "beginner") {
        let s = build(&t.id).unwrap();
        assert!(!s.manual_cables, "{}", t.id);
        for p in &s.pucks {
            for k in ["name", "col", "grp", "ch", "tp", "un", "sc", "dk"] { assert!(p.ex.get(k).is_none(), "{}: {} hat {k}", t.id, p.ty); }
        }
    }
}

// ------------------------------------------------------------------------------------------------ preset_opt
#[test]
fn opt_muster_als_text_und_liste() {
    let o = preset_opt(&json!({"steps": "x... x... | x.x. ...x"}));
    assert_eq!(o["steps"], json!("1000100010100001"));
    let o = preset_opt(&json!({"steps": [0, 4, 8, 99]}));
    assert_eq!(o["steps"], json!("1000100010000000"));
    let o = preset_opt(&json!({"len": 8, "steps": [1, 7, 9]}));
    assert_eq!(o["len"], json!(8));
    assert_eq!(o["steps"], json!("01000001"));
    // invalid length → 16, no len
    let o = preset_opt(&json!({"len": 1000, "steps": [15]}));
    assert!(o.get("len").is_none());
    assert_eq!(o["steps"].as_str().unwrap().len(), 16);
}

#[test]
fn opt_noten_als_objekt_aktivieren_genau_diese_schritte() {
    let o = preset_opt(&json!({"notes": {"0": 0, "3": 2, "8": -1}}));
    assert_eq!(o["steps"], json!("1001000010000000"));
    let n = o["notes"].as_array().unwrap();
    assert_eq!(n.len(), 16);
    assert_eq!(n[3], json!(2));
    assert!(n[1].is_null());
    // explicit steps takes precedence
    let o = preset_opt(&json!({"steps": [1], "notes": {"0": 0}}));
    assert_eq!(o["steps"], json!("0100000000000000"));
}

#[test]
fn opt_hold_prob_rat_shf_fuellen() {
    let o = preset_opt(&json!({"hold": 2, "prob": {"3": 50}, "rat": {"14": 2}, "shf": [1, 2]}));
    assert_eq!(o["hold"].as_array().unwrap().len(), 16);
    assert!(o["hold"].as_array().unwrap().iter().all(|v| *v == json!(2)));
    let p = o["prob"].as_array().unwrap();
    assert_eq!(p[3], json!(50));
    assert_eq!(p[0], json!(100));
    let r = o["rat"].as_str().unwrap();
    assert_eq!(r.len(), 16);
    assert_eq!(&r[14..15], "2");
    assert_eq!(o["shf"], json!([1, 2]));
    let o = preset_opt(&json!({"rat": "1 1 2 1"}));
    assert_eq!(o["rat"], json!("1121"));
}

#[test]
fn opt_ex_und_platzhalter() {
    let o = preset_opt(&json!({"name": "Bass", "col": "#fff", "grp": 2, "tp": "a", "un": 3, "sc": 4, "dk": 5, "dd": 0.6, "noprog": true, "swing": 0.2}));
    let ex = o["ex"].as_object().unwrap();
    assert_eq!(ex["name"], json!("Bass"));
    assert_eq!(ex["grp"], json!(2));
    assert_eq!(ex["sc"], json!(0));
    assert_eq!(ex["dk"], json!(0));
    assert_eq!(ex["dd"], json!(0.6));
    assert_eq!(o["exr"], json!({"sc": 4, "dk": 5}));
    assert_eq!(o["noprog"], json!(true));
    assert_eq!(o["swing"], json!(0.2));
    // dd without dk is dropped
    let o = preset_opt(&json!({"dd": 0.5}));
    assert!(o.get("ex").is_none());
}

#[test]
fn opt_ex_wird_durchgereicht() {
    let o = preset_opt(&json!({"name": "A", "ex": {"var": 9, "room": 5, "name": "B", "leer": null}}));
    let ex = o["ex"].as_object().unwrap();
    assert_eq!(ex["var"], json!(9));
    assert_eq!(ex["room"], json!(5));
    // the explicit keys take precedence, null is ignored
    assert_eq!(ex["name"], json!("A"));
    assert!(ex.get("leer").is_none());
    // a standalone ex is enough
    let o = preset_opt(&json!({"ex": {"mode": 4}}));
    assert_eq!(o["ex"], json!({"mode": 4}));
}

#[test]
fn szenen_mit_set_off_und_master() {
    let pr = json!({
        "key": 0, "scale": "minor", "master": [0.5, 0.8, 0.1],
        "pucks": [["kick", 0, 0, 0.3, 0.4, 0.9, null, {"steps": "x..."}], ["hat", 50, 0, null, null, null, null]],
        "scenes": [
            {"n": "A"},
            {"n": "B", "off": [1], "set": {"0": {"a": 0.9, "steps": [0, 2]}}, "m": {"a": 0.7}}
        ],
        "song": [[0, 4], [1, 2]], "loop": false
    });
    let out = preset_scenes(&pr).unwrap();
    let a = out.as_array().unwrap();
    assert_eq!(a.len(), 9);
    assert!(a[2].is_null());
    assert_eq!(a[8], json!({"song": [[0, 4], [1, 2]], "loop": 0}));
    assert_eq!(a[0]["m"], json!([0.5, 0.8, 0.1]));
    assert_eq!(a[1]["m"], json!([0.7, 0.8, 0.1]));
    let r0 = a[0]["p"][0].as_array().unwrap();
    assert_eq!(r0[1], json!(0.3));
    assert_eq!(r0[5], json!(0));
    assert_eq!(r0[6], json!("1000"));
    let r1 = a[1]["p"][0].as_array().unwrap();
    assert_eq!(r1[1], json!(0.9));
    assert_eq!(r1[6], json!("1010000000000000"));
    assert_eq!(a[1]["p"][1][5], json!(1));
    // Has, without specifications: catalog default
    let h = a[0]["p"][1].as_array().unwrap();
    assert_eq!(h[4], json!(0.8));
    assert!(h[6].is_null());
}

#[test]
fn song_endlos_standard() {
    let pr = json!({"master": [0.4, 0.8, 0], "pucks": [["kick", 0, 0, null, null, null, null]], "scenes": [{"n": "x"}], "song": [[0, 1]]});
    let out = preset_scenes(&pr).unwrap();
    assert_eq!(out[8]["loop"], json!(1));
    assert!(preset_scenes(&json!({"master": [0.4, 0.8, 0], "pucks": []})).is_none());
}

#[test]
fn ohne_scenes_keine_szenen() {
    let s = build("empty").unwrap();
    assert_eq!(s.scenes.used(), 0);
}
