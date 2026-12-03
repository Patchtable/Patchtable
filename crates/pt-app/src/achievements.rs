//! Badges of the app (independent of the lessons): list, rules and counters.
//!
//! Three sources of unlocks:
//! 1. **table state** – `scene_hits` checks a table read-only (testable without a UI);
//! 2. **counters** – `Settings::stats` (events `ev:<name>`, play time, days …) against the table `COUNTS`;
//! 3. **single events** (tour, language, colour scheme …) that `App::unlock` calls directly.
//! Unlocked identifiers live in `Settings::achievements` and stay on this computer.
use pt_core::{catalog, Scene};
use std::collections::BTreeMap;

pub use crate::achievements_defs::DEFS;

pub const GROUPS: &[&str] = &["Tisch", "Rhythmus", "Harmonie und Tempo", "Klang und Modulation", "Szenen und Song", "Bedienung", "Ausdauer", "Lernen", "Sonstiges", "Geheim"];

/// (counter, minimum value, badge)
pub const COUNTS: &[(&str, u64, &str)] = &[
    ("ev:play", 1, "play_first"), ("ev:play", 25, "play_25"),
    ("ev:undo", 1, "undo_first"), ("ev:undo", 25, "undo_25"), ("ev:redo", 1, "redo_first"),
    ("ev:duplicate", 1, "duplicate_first"), ("ev:duplicate", 10, "clone_army"), ("ev:paste", 1, "copy_paste"),
    ("ev:delete", 1, "delete_first"), ("ev:delete", 25, "delete_25"),
    ("ev:zoom", 1, "zoom"), ("ev:fit", 1, "fit"), ("ev:tap_tempo", 4, "tap_tempo"), ("ev:open_inspector", 1, "inspector"),
    ("ev:stage", 1, "stage"), ("ev:commands", 1, "commands"), ("ev:cable_mode", 1, "cable_mode"), ("ev:bank_add", 1, "bank_add"),
    ("ev:midi_map", 1, "midi_map"), ("ev:rec_wav", 1, "rec_wav"), ("ev:export", 1, "export_first"), ("ev:export_midi", 1, "export_midi"),
    ("ev:song_play", 1, "song_play"), ("ev:scene_switch", 10, "scene_switch_10"), ("ev:bank_add", 10, "secret_big_bank"), ("ev:rewind", 20, "secret_rewind"),
    ("saves", 10, "saves_10"),
    ("play_s", 600, "play_10m"), ("play_s", 3600, "play_1h"), ("play_s", 36000, "play_10h"), ("play_s", 180000, "play_50h"),
    ("days", 3, "days_3"), ("days", 7, "days_7"), ("days", 30, "days_30"), ("streak", 3, "streak_3"), ("streak", 7, "streak_7"),
    ("scales", 3, "scales_3"), ("scales", 6, "scales_6"), ("keys", 12, "keys_all"),
    ("types", 5, "types_5"), ("types", 10, "types_10"), ("types", 20, "types_20"), ("types", 30, "types_30"),
];

/// side bar tabs that must have been visited for "tabs_all" (event `tab_<id>`)
pub const TAB_EVENTS: &[&str] = &["inspector", "mixer", "scenes", "motion", "midi", "lessons", "history"];

pub fn def(id: &str) -> Option<&'static (&'static str, &'static str, &'static str, &'static str, bool)> { DEFS.iter().find(|d| d.0 == id) }

/// running state of the badge check (not saved)
#[derive(Default)]
pub struct AchState {
    /// document version at which the table was last checked
    pub rev: Option<u64>,
    /// fraction of a second of play time that has not yet gone into the counters
    pub play_acc: f64,
    pub day_done: bool,
    /// largest number of pucks (without the master) on the current table since loading
    pub peak: usize,
    pub stats_dirty: bool,
    pub lessons_seen: Option<usize>,
    /// `false` until the table was recorded as the starting point after loading (loading never counts as an achievement of its own)
    pub settled: bool,
    /// badges that the table already fulfilled in the last state: only what is newly fulfilled counts
    pub prev_hits: Vec<&'static str>,
    /// types, scale and root of the last state (`type:…`, `scale:…`, `key:…`)
    pub prev_keys: std::collections::BTreeSet<String>,
}

/// learning badges from the progress: (identifier) for all levels reached
pub fn lesson_hits(done: &dyn Fn(&str) -> bool, total_done: usize, lib: &crate::lessons::Library) -> Vec<String> {
    let mut v: Vec<String> = vec![];
    for (min, id) in [(1, "first_lesson"), (5, "five_lessons"), (10, "ten_lessons"), (25, "lessons_25")] { if total_done >= min { v.push(id.into()); } }
    // optional chapters (sampler, VST, MIDI) do not count for "all lessons" and the level badges; a completed optional chapter does count as a chapter
    let opt = lib.optional_ids();
    let required: Vec<&String> = lib.lessons.keys().filter(|k| !opt.contains(k.as_str())).collect();
    if !required.is_empty() && required.iter().all(|k| done(k)) { v.push("lessons_all".into()); }
    let mut chapters = 0;
    for lv in &lib.curriculum.levels {
        let mut all = lv.chapters.iter().any(|c| !c.optional);
        for ch in &lv.chapters {
            let full = !ch.lessons.is_empty() && ch.lessons.iter().all(|l| done(l));
            if full { chapters += 1; } else if !ch.optional { all = false; }
        }
        if all { match lv.id.as_str() { "beginner" => v.push("level_beginner".into()), "advanced" => v.push("level_advanced".into()), "expert" => v.push("level_expert".into()), _ => {} } }
    }
    if chapters >= 1 { v.push("chapter_first".into()); }
    if chapters >= 6 { v.push("chapters_6".into()); }
    v
}

/// increase a counter
pub fn bump(stats: &mut BTreeMap<String, u64>, key: &str, by: u64) { *stats.entry(key.to_string()).or_insert(0) += by; }
pub fn stat(stats: &BTreeMap<String, u64>, key: &str) -> u64 { stats.get(key).copied().unwrap_or(0) }
fn count_prefix(stats: &BTreeMap<String, u64>, prefix: &str) -> u64 { stats.range(prefix.to_string()..).take_while(|(k, _)| k.starts_with(prefix)).count() as u64 }

/// write derived counters (number of different types/scales/roots) into the counter table
pub fn refresh_derived(stats: &mut BTreeMap<String, u64>) {
    let (t, s, k) = (count_prefix(stats, "type:"), count_prefix(stats, "scale:"), count_prefix(stats, "key:"));
    stats.insert("types".into(), t); stats.insert("scales".into(), s); stats.insert("keys".into(), k);
}

/// add new types, scales and roots of the table to the counters; `true` if something changed
pub fn note_scene(stats: &mut BTreeMap<String, u64>, s: &Scene) -> bool {
    let mut changed = false;
    let mut put = |k: String| { if !stats.contains_key(&k) { stats.insert(k, 1); changed = true; } };
    for p in &s.pucks { if p.ty != "master" { put(format!("type:{}", p.ty)); } }
    put(format!("scale:{}", s.scale)); put(format!("key:{}", s.key.rem_euclid(12)));
    if changed { refresh_derived(stats); }
    changed
}

/// keys (types, scale, root) of a table
pub fn scene_keys(s: &Scene) -> std::collections::BTreeSet<String> {
    let mut k: std::collections::BTreeSet<String> = s.pucks.iter().filter(|p| p.ty != "master").map(|p| format!("type:{}", p.ty)).collect();
    k.insert(format!("scale:{}", s.scale)); k.insert(format!("key:{}", s.key.rem_euclid(12)));
    k
}

/// add only what is NEW on the table since the last state to the counters (a loaded table brings nothing); `true` if something changed
pub fn note_scene_new(stats: &mut BTreeMap<String, u64>, s: &Scene, prev: &mut std::collections::BTreeSet<String>) -> bool {
    let now = scene_keys(s);
    let mut changed = false;
    for k in now.iter().filter(|k| !prev.contains(*k)) { if !stats.contains_key(k) { stats.insert(k.clone(), 1); changed = true; } }
    *prev = now;
    if changed { refresh_derived(stats); }
    changed
}

/// badges reached by counters alone
pub fn count_hits(stats: &BTreeMap<String, u64>) -> Vec<&'static str> {
    let mut v: Vec<&'static str> = COUNTS.iter().filter(|(k, min, _)| stat(stats, k) >= *min).map(|c| c.2).collect();
    if TAB_EVENTS.iter().all(|t| stat(stats, &format!("ev:tab_{t}")) >= 1) { v.push("tabs_all"); }
    let seen = |kind: catalog::Kind, skip: &[&str]| { let ids: Vec<&str> = catalog::type_ids().into_iter().filter(|t| catalog::kind(t) == Some(kind) && !skip.contains(t)).collect(); !ids.is_empty() && ids.iter().all(|t| stats.contains_key(&format!("type:{t}"))) };
    if seen(catalog::Kind::Source, &["vst"]) { v.push("all_sources"); }
    if seen(catalog::Kind::Fx, &[]) { v.push("all_fx"); }
    if seen(catalog::Kind::Mod, &[]) { v.push("all_mods"); }
    v
}

fn some_true(v: &Option<Vec<bool>>) -> bool { v.as_ref().is_some_and(|x| x.iter().any(|b| *b)) }

/// badges that the current table fulfils (read-only)
pub fn scene_hits(s: &Scene) -> Vec<&'static str> {
    let mut v: Vec<&'static str> = vec![];
    let ps: Vec<&pt_core::Puck> = s.pucks.iter().filter(|p| p.ty != "master").collect();
    let n = ps.len();
    for (min, id) in [(1, "first_puck"), (5, "five_pucks"), (10, "ten_pucks"), (20, "twenty_pucks"), (30, "thirty_pucks")] { if n >= min { v.push(id); } }
    let has = |t: &str| ps.iter().any(|p| p.ty == t);
    if has("kick") && has("snare") && has("hat") { v.push("drumkit"); }
    let voice = ["arp", "pad", "chord", "pluck", "fm", "wave", "modal", "fat"].iter().any(|t| has(t));
    if has("kick") && (has("snare") || has("hat")) && has("bass") && voice { v.push("full_band"); }
    if ps.iter().any(|p| p.mute) { v.push("mute_puck"); }
    if ps.iter().any(|p| p.bypass) { v.push("bypass_puck"); }
    if has("vst") { v.push("vst_puck"); }
    if !s.samples.is_empty() || ps.iter().any(|p| p.sample.as_deref().is_some_and(|r| !catalog::is_builtin_sample(r))) { v.push("own_sample"); }

    // Rhythmus
    let pat: Vec<&pt_core::Puck> = ps.iter().copied().filter(|p| catalog::has_pattern(&p.ty)).collect();
    let stepped: Vec<&pt_core::Puck> = pat.iter().copied().filter(|p| p.steps.is_some()).collect();
    let on = |p: &pt_core::Puck| p.steps.as_ref().map_or(0, |x| x.iter().filter(|b| **b).count());
    if ps.iter().any(|p| p.steps.is_some()) { v.push("first_steps"); }
    if pat.iter().any(|p| on(p) >= 12) { v.push("pattern_dense"); }
    let floor = |p: &pt_core::Puck| p.ty == "kick" && catalog::pat_len(p) == 16 && p.steps.as_ref().is_some_and(|x| x.len() >= 16 && [0usize, 4, 8, 12].iter().all(|i| x[*i]));
    let four = ps.iter().any(|p| floor(p));
    if four { v.push("four_floor"); }
    if pat.iter().any(|p| some_true(&p.acc)) { v.push("accent"); }
    if pat.iter().any(|p| some_true(&p.slide)) { v.push("slide"); }
    if pat.iter().any(|p| p.prob.as_ref().is_some_and(|x| x.iter().any(|q| *q < 100))) { v.push("prob"); }
    if pat.iter().any(|p| p.rat.as_ref().is_some_and(|x| x.iter().any(|q| *q > 1))) { v.push("ratchet"); }
    if pat.iter().any(|p| p.shf.as_ref().is_some_and(|x| x.iter().any(|q| *q != 0))) { v.push("microtiming"); }
    if ps.iter().any(|p| p.swing.is_some_and(|x| x > 0.0)) { v.push("swing"); }
    if pat.iter().any(|p| p.hold.as_ref().is_some_and(|x| x.iter().any(|q| *q > 1))) { v.push("hold"); }
    if stepped.iter().any(|p| !catalog::pat_len(p).is_power_of_two()) { v.push("odd_len"); }
    if stepped.iter().any(|p| catalog::pat_len(p) >= 32) { v.push("long_pat"); }
    if stepped.iter().any(|p| catalog::pat_len(p) <= 4) { v.push("short_pat"); }
    let mut lens: Vec<usize> = stepped.iter().filter(|p| on(p) > 0).map(|p| catalog::pat_len(p)).collect(); lens.sort_unstable(); lens.dedup();
    if lens.len() >= 2 { v.push("polyrhythm"); }
    if ps.iter().any(|p| p.notes.as_ref().is_some_and(|x| x.iter().any(|q| q.is_some()))) { v.push("custom_notes"); }
    if s.groove.is_some() { v.push("groove"); }

    // harmony and tempo
    let d = Scene::default();
    if s.key != d.key || s.scale != d.scale { v.push("key_set"); }
    if s.prog != "off" { v.push("chord_prog"); }
    if s.prog == "custom" { v.push("custom_prog"); }
    let bpm = s.bpm();
    if bpm >= 160.0 { v.push("bpm_fast"); }
    if bpm >= 178.0 { v.push("bpm_max"); }
    if bpm <= 80.0 { v.push("bpm_slow"); }
    if bpm <= 72.0 { v.push("bpm_min"); }
    if n > 0 && bpm.round() as i32 == 174 { v.push("secret_dnb"); }
    if four && bpm.round() as i32 == 128 { v.push("secret_house"); }

    // sound and modulation
    let mods = ps.iter().filter(|p| catalog::is_mod(&p.ty)).count();
    if mods >= 1 { v.push("first_mod"); }
    if mods >= 3 { v.push("mods_3"); }
    let ex = |p: &pt_core::Puck, k: &str| p.ex.get(k).is_some_and(|x| !x.is_null());
    if ps.iter().any(|p| ex(p, "sc")) { v.push("sidechain"); }
    if ps.iter().any(|p| ex(p, "dk")) { v.push("duck"); }
    if ps.iter().any(|p| p.env.is_some()) { v.push("custom_env"); }
    if ps.iter().filter(|p| catalog::is_fx(&p.ty)).count() >= 3 { v.push("fx_chain"); }
    if has("bus") { v.push("bus_used"); }
    if !s.auto.0.is_empty() { v.push("first_motion"); }
    if s.auto.0.len() >= 3 { v.push("motion_3"); }
    let cables: usize = ps.iter().map(|p| usize::from(p.to != pt_core::Target::Auto) + p.also.len()).sum();
    if cables >= 1 { v.push("first_cable"); }
    if cables >= 5 { v.push("cables_5"); }
    if ps.iter().any(|p| !p.also.is_empty()) { v.push("multi_cable"); }
    if s.manual_cables { v.push("manual_mode"); }

    // scenes and song
    let used = s.scenes.used();
    if used >= 1 { v.push("first_scene"); }
    if used >= 4 { v.push("scenes_4"); }
    if used >= 8 { v.push("scenes_8"); }
    if s.scenes.song.steps.len() >= 2 { v.push("song_built"); }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test] fn defs_are_unique_and_grouped() {
        let mut ids: Vec<&str> = DEFS.iter().map(|d| d.0).collect(); ids.sort_unstable();
        let n = ids.len(); ids.dedup();
        assert_eq!(n, ids.len(), "doppelte Kennung");
        assert!(n >= 120, "{n}");
        for d in DEFS { assert!(GROUPS.contains(&d.1), "{}: unbekannte Gruppe {}", d.0, d.1); assert!(!d.2.is_empty() && !d.3.is_empty()); }
    }
    #[test] fn loaded_scene_counts_nothing_but_new_types_do() {
        let mut s = Scene::default();
        s.spawn_puck("kick", 100.0, 0.0); s.spawn_puck("bass", 120.0, 0.0);
        let mut stats = BTreeMap::new();
        let mut prev = scene_keys(&s); // starting point after loading
        assert!(!note_scene_new(&mut stats, &s, &mut prev));
        assert_eq!(stat(&stats, "types"), 0);
        s.spawn_puck("snare", 140.0, 0.0);
        assert!(note_scene_new(&mut stats, &s, &mut prev));
        assert_eq!(stat(&stats, "types"), 1);
    }
    #[test] fn every_rule_targets_a_defined_badge() {
        for (_, _, id) in COUNTS { assert!(def(id).is_some(), "{id}"); }
        let mut s = Scene::default();
        s.spawn_puck("kick", 100.0, 0.0);
        for id in scene_hits(&s).into_iter().chain(count_hits(&BTreeMap::new())) { assert!(def(id).is_some(), "{id}"); }
        // conditions that the app triggers itself
        for id in ["theme_light", "language", "tour_done", "view_advanced", "expert",
                   "first_lesson", "five_lessons", "ten_lessons", "lessons_25", "lessons_all", "chapter_first", "chapters_6", "level_beginner", "level_advanced", "level_expert",
                   "ach_10", "ach_25", "ach_50", "ach_all", "secret_silence", "secret_tabula_rasa", "secret_all_mute", "first_save"] { assert!(def(id).is_some(), "{id}"); }
    }
    #[test] fn every_badge_has_a_rule_somewhere() {
        // every badge appears either in scene_hits/COUNTS or in this list of those triggered by app code
        let app: &[&str] = &["theme_light", "language", "tour_done", "view_advanced", "expert",
            "first_lesson", "five_lessons", "ten_lessons", "lessons_25", "lessons_all", "chapter_first", "chapters_6", "level_beginner", "level_advanced", "level_expert",
            "ach_10", "ach_25", "ach_50", "ach_all", "secret_silence", "secret_tabula_rasa", "secret_all_mute", "first_save",
            "tabs_all", "all_sources", "all_fx", "all_mods"];
        let src = include_str!("achievements.rs").split("#[cfg(test)]").next().unwrap();
        for d in DEFS { assert!(app.contains(&d.0) || src.contains(&format!("\"{}\"", d.0)), "{} hat keine Regel", d.0); }
    }
    #[test] fn scene_rules() {
        let mut s = Scene::default();
        assert!(scene_hits(&s).is_empty());
        let k = s.spawn_puck("kick", 100.0, 0.0).unwrap();
        s.spawn_puck("snare", 150.0, 0.0); s.spawn_puck("hat", 200.0, 0.0);
        s.clear_steps(k);
        for i in [0usize, 4, 8, 12] { s.toggle_step(k, i, Some(true)); }
        let h = scene_hits(&s);
        for id in ["first_puck", "first_steps", "drumkit", "four_floor"] { assert!(h.contains(&id), "{id}: {h:?}"); }
        assert!(!h.contains(&"ten_pucks") && !h.contains(&"full_band"));
    }
    #[test] fn counters_and_derived() {
        let mut st = BTreeMap::new();
        bump(&mut st, "ev:play", 1);
        assert!(count_hits(&st).contains(&"play_first") && !count_hits(&st).contains(&"play_25"));
        bump(&mut st, "ev:play", 24);
        assert!(count_hits(&st).contains(&"play_25"));
        let mut s = Scene::default();
        for t in ["kick", "snare", "hat", "perc", "bass"] { s.spawn_puck(t, 0.0, 0.0); }
        assert!(note_scene(&mut st, &s));
        assert!(!note_scene(&mut st, &s), "zweiter Aufruf ändert nichts");
        assert_eq!(stat(&st, "types"), 5);
        assert!(count_hits(&st).contains(&"types_5"));
    }
    #[test] fn lesson_rules_follow_progress() {
        let lib = crate::lessons::Library::builtin();
        let none = |_: &str| false;
        assert!(lesson_hits(&none, 0, &lib).is_empty());
        let all = |_: &str| true;
        let h = lesson_hits(&all, lib.lessons.len(), &lib);
        for id in ["first_lesson", "lessons_25", "lessons_all", "chapter_first", "chapters_6", "level_beginner", "level_advanced", "level_expert"] { assert!(h.iter().any(|x| x == id), "{id}: {h:?}"); }
        // without the optional chapters there are still "all lessons" and all levels
        let opt = lib.optional_ids();
        assert!(!opt.is_empty());
        let req = |l: &str| !opt.contains(l);
        let h = lesson_hits(&req, lib.lessons.len() - opt.len(), &lib);
        for id in ["lessons_all", "level_beginner", "level_advanced", "level_expert"] { assert!(h.iter().any(|x| x == id), "{id}: {h:?}"); }
        let first = lib.curriculum.levels[0].chapters[0].lessons[0].clone();
        let one = move |l: &str| l == first;
        let h = lesson_hits(&one, 1, &lib);
        assert!(h == vec!["first_lesson".to_string()], "{h:?}");
    }
    #[test] fn tabs_all_needs_every_tab() {
        let mut st = BTreeMap::new();
        for t in TAB_EVENTS.iter().skip(1) { bump(&mut st, &format!("ev:tab_{t}"), 1); }
        assert!(!count_hits(&st).contains(&"tabs_all"));
        bump(&mut st, &format!("ev:tab_{}", TAB_EVENTS[0]), 1);
        assert!(count_hits(&st).contains(&"tabs_all"));
    }
    #[test] fn all_sources_counts_only_catalog_sources() {
        let mut st = BTreeMap::new();
        for t in catalog::type_ids() { if catalog::is_source(t) && t != "vst" { st.insert(format!("type:{t}"), 1); } }
        assert!(count_hits(&st).contains(&"all_sources"));
    }
}
