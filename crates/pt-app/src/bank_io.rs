//! Bank file: `patchtable-bank-<date>.json` with `{ "patchtable": "bank", "v": 1, "items": [{ "name", "tag", "pack" }] }`.
//! The format is that of the HTML version (puck packs in scene format v4), so bank files work in both directions.
//! Own samples and VST pucks are not included (not shareable); on import, duplicates and invalid entries are skipped.
use crate::state::{Bank, BankEntry};
use pt_core::{legacy, Scene};
use serde_json::{json, Value};

pub const MAX_ITEMS: usize = 48;
pub const MAX_BYTES: usize = 4 * 1024 * 1024;
const NAME_MAX: usize = 24;

#[derive(Debug, Default, PartialEq, Eq)]
pub struct ImportReport { pub added: usize, pub skipped: usize }

/// entry → pack of the HTML version (`{ v, pucks: [...] }`); `None` if not shareable (sampler, VST)
fn to_html_pack(e: &BankEntry) -> Option<Value> {
    let mut s = Scene::default();
    s.spawn_packed(&e.pack, 0.0, 0.0);
    s.manual_cables = true;
    let v = legacy::export_v4(&s).ok()?;
    Some(json!({ "v": 4, "pucks": v.get("pucks")?.clone() }))
}

/// All entries as file content. Second value: number of entries that cannot be shared.
pub fn export(bank: &Bank, stamp: &str) -> (Value, usize) {
    let mut skipped = 0;
    let items: Vec<Value> = bank.entries.iter().filter_map(|e| match to_html_pack(e) {
        Some(p) => Some(json!({ "name": e.name, "tag": if e.group.is_empty() { Value::Null } else { json!(e.group) }, "pack": p })),
        None => { skipped += 1; None }
    }).collect();
    (json!({ "patchtable": "bank", "v": 1, "exported": stamp, "items": items }), skipped)
}

fn from_html_pack(pack: &Value) -> Option<pt_core::edit::PuckPack> {
    let pucks = pack.get("pucks")?.as_array()?;
    if pucks.is_empty() || pucks.len() > crate::scene_ext::MAX_PUCKS { return None; }
    if pucks.iter().any(|q| q.to_string().len() > 4000) { return None; }
    let d = json!({ "v": 4, "cables": "manual", "master": { "a": 0.5, "b": 0.8, "c": 0 }, "pucks": pucks });
    let (scene, _) = legacy::import_value(&d).ok()?;
    if scene.pucks.len() != pucks.len() + 1 { return None; } // unknown types (e.g. the former sampler) → whole entry invalid
    let ids: Vec<_> = scene.pucks.iter().filter(|p| p.ty != "master").map(|p| p.id).collect();
    scene.pack_pucks(&ids)
}

/// Read a bank file and add entries (never more than 48, nothing twice).
pub fn import(bank: &mut Bank, bytes: &[u8]) -> Result<ImportReport, String> {
    if bytes.len() > MAX_BYTES { return Err("Die Datei ist zu groß (über 4 MB)".into()); }
    let d: Value = serde_json::from_slice(bytes).map_err(|_| "Das ist keine Bank-Datei".to_string())?;
    let is_bank = d.get("patchtable").and_then(|v| v.as_str()) == Some("bank") || d.get("sonaflux").and_then(|v| v.as_str()) == Some("bank");
    let Some(items) = d.get("items").and_then(|v| v.as_array()).filter(|_| is_bank) else { return Err("Das ist keine Bank-Datei".into()) };
    let mut rep = ImportReport::default();
    for it in items {
        let Some(pack) = it.get("pack").and_then(from_html_pack) else { rep.skipped += 1; continue };
        let dup = bank.entries.iter().any(|e| e.pack == pack);
        if dup || bank.entries.len() >= MAX_ITEMS { rep.skipped += 1; continue; }
        let name: String = it.get("name").and_then(|n| n.as_str()).unwrap_or("").chars().take(NAME_MAX).collect();
        let group: String = it.get("tag").and_then(|n| n.as_str()).unwrap_or("").split_whitespace().collect::<Vec<_>>().join(" ").chars().take(24).collect();
        let name = if name.trim().is_empty() { default_name(&pack) } else { name };
        bank.entries.push(BankEntry { name, group, pack });
        rep.added += 1;
    }
    Ok(rep)
}

/// Default name: type of the single puck, otherwise "type + n more"
pub fn default_name(pack: &pt_core::edit::PuckPack) -> String {
    let label = |ty: &str| pt_core::catalog::info(ty).map(|i| i.label.clone()).unwrap_or_else(|| ty.to_uppercase());
    match pack.pucks.as_slice() { [] => String::new(), [one] => label(&one.puck.ty), [first, rest @ ..] => format!("{} +{}", label(&first.puck.ty), rest.len()) }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn bank_with(types: &[&str]) -> Bank {
        let mut s = Scene::default();
        let ids: Vec<_> = types.iter().enumerate().filter_map(|(i, t)| s.spawn_puck(t, 100.0 * i as f32, 0.0)).collect();
        let pack = s.pack_pucks(&ids).unwrap();
        Bank { entries: vec![BankEntry { name: default_name(&pack), group: "Drums".into(), pack }] }
    }
    #[test] fn export_und_import_ergeben_denselben_eintrag() {
        let b = bank_with(&["kick", "delay"]);
        let (v, skipped) = export(&b, "2026-11-22T00:00:00Z");
        assert_eq!(skipped, 0);
        assert_eq!(v["patchtable"], "bank");
        assert_eq!(v["items"][0]["tag"], "Drums");
        let mut leer = Bank::default();
        let rep = import(&mut leer, v.to_string().as_bytes()).unwrap();
        assert_eq!(rep, ImportReport { added: 1, skipped: 0 });
        assert_eq!(leer.entries[0].group, "Drums");
        assert_eq!(leer.entries[0].pack.pucks.len(), 2);
        assert_eq!(leer.entries[0].pack.pucks[0].puck.ty, "kick");
    }
    #[test] fn doppelte_werden_uebersprungen() {
        let b = bank_with(&["bass"]);
        let (v, _) = export(&b, "x");
        let mut z = Bank::default();
        import(&mut z, v.to_string().as_bytes()).unwrap();
        let rep = import(&mut z, v.to_string().as_bytes()).unwrap();
        assert_eq!(rep, ImportReport { added: 0, skipped: 1 });
        assert_eq!(z.entries.len(), 1);
    }
    #[test] fn fremdes_wird_abgelehnt() {
        let mut b = Bank::default();
        assert!(import(&mut b, b"{\"hallo\":1}").is_err());
        assert!(import(&mut b, b"kein json").is_err());
        assert!(import(&mut b, &vec![b' '; MAX_BYTES + 1]).is_err());
        let ok = br#"{"patchtable":"bank","v":1,"items":[{"name":"x","pack":{"v":4,"pucks":[{"type":"unbekannt","x":0,"y":0}]}},{"name":"y"}]}"#;
        assert_eq!(import(&mut b, ok).unwrap(), ImportReport { added: 0, skipped: 2 });
    }
    #[test] fn html_datei_mit_festem_kabel() {
        let html = r#"{"patchtable":"bank","v":1,"items":[{"name":"Kette","tag":"Ketten","kind":"chain","pack":{"v":4,"pucks":[{"type":"delay","x":-40,"y":0,"a":0.5,"b":0.4,"level":0.8,"to":1},{"type":"reverb","x":40,"y":0,"a":0.4,"b":0.4,"level":0.8,"to":"m"}]}}]}"#;
        let mut b = Bank::default();
        assert_eq!(import(&mut b, html.as_bytes()).unwrap().added, 1);
        assert_eq!(b.entries[0].pack.pucks.len(), 2);
        assert_eq!(b.entries[0].group, "Ketten");
        let mut s = Scene::default();
        let r = s.spawn_packed(&b.entries[0].pack, 0.0, 200.0);
        assert_eq!(r.made.len(), 2);
        assert_eq!(s.puck(r.made[0]).unwrap().to, pt_core::Target::Puck(r.made[1]));
    }
    #[test] fn grenze_48() {
        let b = bank_with(&["kick"]);
        let mut gross = Bank::default();
        for i in 0..MAX_ITEMS { let mut e = b.entries[0].pack.clone(); e.pucks[0].puck.a = (i as f32) / 100.0; gross.entries.push(BankEntry { name: format!("{i}"), group: String::new(), pack: e }); }
        let (v, _) = export(&bank_with(&["hat"]), "x");
        let rep = import(&mut gross, v.to_string().as_bytes()).unwrap();
        assert_eq!(rep, ImportReport { added: 0, skipped: 1 });
    }
}
