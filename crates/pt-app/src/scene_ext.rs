//! Small facade over `pt_core` (catalog/edit/world) for the UI: short names, a few display helpers.
//! The actual logic (patterns, cables, duplicating, controls) lives in pt-core; this only holds what the UI additionally needs.
pub use pt_core::catalog::Kind;
pub use pt_core::world::{LINK_RANGE, R, R_BUS, R_MASTER, STEP_RING, ZOOM_MAX, ZOOM_MIN};
use pt_core::automation::Param;
use pt_core::{catalog, Puck, PuckId, Scene};

pub const MAX_PUCKS: usize = 128;

pub fn kind_of_type(ty: &str) -> Kind { catalog::kind(ty).unwrap_or(Kind::Source) }
pub fn kind(p: &Puck) -> Kind { kind_of_type(&p.ty) }
pub fn is_master(p: &Puck) -> bool { p.ty == "master" }
pub fn radius(p: &Puck) -> f32 { pt_core::world::radius(p) }
pub fn master_id(s: &Scene) -> Option<PuckId> { s.master_id() }
pub fn master(s: &Scene) -> Option<&Puck> { s.master_puck() }

pub fn has_pattern(ty: &str) -> bool { catalog::has_pattern(ty) }
pub fn has_notes(ty: &str) -> bool { catalog::has_notes(ty) }
pub fn has_envelope(ty: &str) -> bool { catalog::env_has(ty) }
pub fn has_slide_acc(ty: &str) -> bool { catalog::step_fx(ty).map(|f| f.slide || f.acc).unwrap_or(false) }
pub fn has_socket(p: &Puck) -> bool { catalog::has_socket(&p.ty) }
pub fn uses_sample(ty: &str) -> bool { catalog::uses_sample(ty) }
pub fn pat_len(p: &Puck) -> usize { catalog::pat_len(p) }
pub fn auto_pattern(p: &Puck) -> Option<Vec<bool>> { catalog::auto_pattern(p) }
pub fn active_pattern(p: &Puck) -> Option<Vec<bool>> { catalog::active_pattern(p) }

pub fn param_of_key(key: &str) -> Option<Param> {
    match key { "a" => Some(Param::A), "b" => Some(Param::B), "c" => Some(Param::C), "level" => Some(Param::Level), _ => None }
}
pub fn get_param(s: &Scene, id: PuckId, key: &str) -> Option<f32> {
    let p = s.puck(id)?;
    if is_master(p) {
        return Some(match key { "a" => s.master.a, "b" => s.master.b, "c" => s.master.c, _ => p.level });
    }
    Some(match key { "a" => p.a, "b" => p.b, "c" => p.c, "level" => p.level, _ => return None })
}
/// Set a control (discards custom patterns when the auto pattern changes; master is carried along)
pub fn set_param(s: &mut Scene, id: PuckId, key: &str, v: f32) -> bool {
    match param_of_key(key) { Some(p) => s.set_param(id, p, v), None => false }
}

pub fn bpm_of(s: &Scene) -> f32 { s.bpm() }
pub fn a_from_bpm(bpm: f32) -> f32 { ((bpm - 70.0) / 110.0).clamp(0.0, 1.0) }

pub fn knob_angle(t: f32) -> f32 { pt_core::world::knob_angle(t) }

pub fn bus_count(s: &Scene) -> usize { s.pucks.iter().filter(|p| p.ty == "bus").count() }
pub fn free_slot(s: &Scene) -> Option<u8> { s.free_slot() }

/// Create a puck (slaves get a key). None if not possible
pub fn add_puck(s: &mut Scene, ty: &str, x: f32, y: f32) -> Option<PuckId> {
    if ty == "master" || s.pucks.len() >= MAX_PUCKS { return None; }
    s.spawn_puck(ty, x, y)
}
/// Deletes pucks (the master stays); returns the number deleted
pub fn remove_pucks(s: &mut Scene, ids: &[PuckId]) -> usize { s.remove_group(ids) }

pub fn selection_center(s: &Scene, ids: &[PuckId]) -> Option<(f32, f32)> {
    let v: Vec<&Puck> = ids.iter().filter_map(|i| s.puck(*i)).collect();
    if v.is_empty() { return None; }
    let n = v.len() as f32;
    Some((v.iter().map(|p| p.x).sum::<f32>() / n, v.iter().map(|p| p.y).sum::<f32>() / n))
}

/// Display name of the puck (custom name, otherwise catalog)
pub fn label_of(p: &Puck) -> String { catalog::display_name(p) }
/// Color (custom from `ex.color`, otherwise catalog)
pub fn color_of(p: &Puck) -> [u8; 3] {
    let hex = p.ex.get("col").and_then(|v| v.as_str()).map(|s| s.to_string()).or_else(|| catalog::info(&p.ty).map(|i| i.color.clone()));
    hex.and_then(|h| parse_hex(&h)).unwrap_or([200, 210, 235])
}
pub fn parse_hex(h: &str) -> Option<[u8; 3]> {
    let h = h.trim().trim_start_matches('#');
    if h.len() == 6 {
        let v = u32::from_str_radix(h, 16).ok()?;
        Some([(v >> 16) as u8, (v >> 8) as u8, v as u8])
    } else if h.len() == 3 {
        let v = u32::from_str_radix(h, 16).ok()?;
        Some([(((v >> 8) & 15) * 17) as u8, (((v >> 4) & 15) * 17) as u8, ((v & 15) * 17) as u8])
    } else { None }
}
/// Control value from the pointer position (port in pt-core: needs the puck)
pub fn param_from_pointer(px: f32, py: f32, wx: f32, wy: f32) -> f32 {
    let mut p = Puck::new(0, "kick", px, py);
    p.x = px; p.y = py;
    pt_core::world::param_from_pointer(&p, wx, wy)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn facade_basics() {
        let mut s = Scene::default();
        let k = add_puck(&mut s, "kick", 100.0, 0.0).unwrap();
        assert!(set_param(&mut s, k, "a", 0.9));
        assert_eq!(get_param(&s, k, "a"), Some(0.9));
        assert_eq!(remove_pucks(&mut s, &[k]), 1);
        let m = master_id(&s).unwrap();
        assert_eq!(remove_pucks(&mut s, &[m]), 0, "Master bleibt");
    }
    #[test] fn pointer_to_param_endpoints() {
        assert!((param_from_pointer(0.0, 0.0, 0.0, -50.0) - 0.5).abs() < 1e-3);
        assert!(param_from_pointer(0.0, 0.0, -50.0, 50.0) < 0.02);
        assert!(param_from_pointer(0.0, 0.0, 50.0, 50.0) > 0.98);
    }
    #[test] fn bus_slots_run_out() {
        let mut s = Scene::default();
        for _ in 0..8 { assert!(add_puck(&mut s, "bus", 0.0, 0.0).is_some()); }
        assert!(add_puck(&mut s, "bus", 0.0, 0.0).is_none());
    }
    #[test] fn master_param_mirrors() {
        let mut s = Scene::default();
        let m = master_id(&s).unwrap();
        set_param(&mut s, m, "a", 0.9);
        assert_eq!(s.master.a, 0.9);
        assert!((bpm_of(&s) - 169.0).abs() < 1e-3);
    }
    #[test] fn hex() { assert_eq!(parse_hex("#ff4d6d"), Some([255, 77, 109])); assert_eq!(parse_hex("zz"), None); }
}

/// Display name of a scene slot; the default name "Scene n" follows the UI language
pub fn scene_label(bank: &pt_core::scenes::SceneBank, i: usize) -> String {
    let l = bank.label(i);
    match l.strip_prefix("Szene ") { Some(n) if n.parse::<usize>().is_ok() => format!("{} {}", crate::i18n::tr("Szene"), n), _ => l }
}

/// License of the attribution in tables that come with a provenance note
pub const CREDIT_LICENSE: &str = "CC BY-NC-SA 4.0";

/// Attribution (`Scene::credit`): tables from others can bring it along (e.g. from shared files); it is only displayed, never newly created.
/// Line for display: "Title" by X · license [· Remix of …]
pub fn credit_line(c: &serde_json::Value) -> Option<String> {
    let s = |v: &serde_json::Value, k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
    let (title, by) = (s(c, "title"), s(c, "by"));
    if title.is_empty() && by.is_empty() { return None; }
    let t = crate::i18n::tr;
    let mut line = format!("„{}“ {} {} · {}", if title.is_empty() { t("Tisch").into_owned() } else { title }, t("von"), if by.is_empty() { t("unbekannt").into_owned() } else { by }, CREDIT_LICENSE);
    if let Some(f) = c.get("from") {
        let (ft, fb) = (s(f, "title"), s(f, "by"));
        if !ft.is_empty() || !fb.is_empty() { line.push_str(&format!(" · {} „{}“ ({})", t("Remix von"), if ft.is_empty() { t("Tisch").into_owned() } else { ft }, if fb.is_empty() { t("unbekannt").into_owned() } else { fb })); }
    }
    Some(line)
}

#[cfg(test)]
mod credit_tests {
    use super::*;
    #[test] fn credit_zeile() {
        let c = serde_json::json!({"title":"Mein Tisch","by":"Lena"});
        let l = credit_line(&c).unwrap();
        assert!(l.contains("Lena") && l.contains("CC BY-NC-SA 4.0"));
        assert!(credit_line(&serde_json::json!({})).is_none());
    }
    #[test] fn remix_zeile() {
        let c = serde_json::json!({"title":"A","by":"B","from":{"title":"C","by":"D"}});
        assert!(credit_line(&c).unwrap().contains("Remix von"));
    }
}
