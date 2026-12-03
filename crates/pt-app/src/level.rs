//! View by experience: Beginner · Advanced · Expert (port of js/level.js).
//! The level only changes what the interface offers, never the data.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Default, Hash)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    #[default]
    Beginner,
    Advanced,
    Expert,
}

impl Level {
    pub const ALL: [Level; 3] = [Level::Beginner, Level::Advanced, Level::Expert];
    pub fn name(self) -> String {
        match self {
            Level::Beginner => crate::i18n::tr("Einsteiger"),
            Level::Advanced => crate::i18n::tr("Fortgeschritten"),
            Level::Expert => crate::i18n::tr("Experte"),
        }
        .into_owned()
    }
    pub fn desc(self) -> String {
        match self {
            Level::Beginner => crate::i18n::tr("Wenige Pucks und nur die Grundfunktionen – zum Reinkommen."),
            Level::Advanced => crate::i18n::tr("Alle klassischen Pucks, Mixer, Bank, Kabel, Noten-Editor, MIDI und Bewegungen."),
            Level::Expert => crate::i18n::tr("Alles: Eurorack-Module, Mod-Matrix, Ducking, MIDI-Aktionen, Projektordner."),
        }
        .into_owned()
    }
    pub fn from_code(s: &str) -> Level {
        match s { "advanced" => Level::Advanced, "expert" => Level::Expert, _ => Level::Beginner }
    }
}

/// minimum level of a puck type
pub fn type_level(ty: &str) -> Level {
    match ty {
        "noise" | "fat" | "fm" | "wave" | "granular" | "pluck" | "modal" | "perc" | "slicer" | "sample" | "vst" | "autofilter"
        | "pingpong" | "pitch" | "chorus" | "flanger" | "phaser" | "tremolo" | "crush" | "stutter" | "sidechain" | "comp" | "env"
        | "random" | "bus" => Level::Advanced,
        "reso" | "ring" | "lpg" | "fshift" | "tape" | "shimmer" | "formant" | "stepcv" | "follow" | "gate" | "touch" => Level::Expert,
        _ => Level::Beginner,
    }
}

/// highest level a table needs: puck types, expert properties (channel, target, references, ducking, tuning),
/// names/colours/groups (Advanced) and the manual cable mode (Advanced). Port of `needed()` in js/level.js.
pub fn scene_needs(scene: &pt_core::Scene) -> Level {
    let mut r = Level::Beginner;
    for p in &scene.pucks {
        r = r.max(type_level(&p.ty));
        let has = |k: &str| p.ex.get(k).is_some_and(|v| !v.is_null());
        if has("ch") || has("tp") || has("sc") || has("dk") || has("un") { r = Level::Expert; }
        else if has("name") || has("col") || has("grp") { r = r.max(Level::Advanced); }
    }
    if scene.manual_cables { r = r.max(Level::Advanced); }
    r
}

/// decision for the notice "This scene uses features from …": `Some(level)` if the table needs a higher view than `cur`
/// and this content has not been reported yet. Each content (level + types + cable mode) is reported only once (`told`).
/// `announce = false` for tables loaded by the system (gallery templates): the content counts as reported, but no notice appears.
pub fn level_hint_for(scene: &pt_core::Scene, cur: Level, told: &mut std::collections::HashSet<String>, announce: bool) -> Option<Level> {
    let need = scene_needs(scene);
    if need <= cur { return None; }
    let mut types: Vec<&str> = scene.pucks.iter().filter(|p| type_level(&p.ty) > cur).map(|p| p.ty.as_str()).collect();
    types.sort(); types.dedup();
    let key = format!("{:?}:{}:{}", need, types.join(","), scene.manual_cables);
    (told.insert(key) && announce).then_some(need)
}

/// functions of the interface with a minimum level
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Feature {
    Cables, Bank, Prog, Pattern, Groove, Notes, Env, Props, Mixer, Limiter, LatencyView, Automation, Midi, MidiChord, MidiKey,
    Stems, RecoverList, Commands, Song, Curves, History,
    PropsExpert, StemsPro, AutoEdit, StepShift, Duck, MidiExpert, MidiMpe, Smf, Project, SceneNotes, LatencySetting,
}
impl Feature {
    pub fn min_level(self) -> Level {
        use Feature::*;
        match self {
            Cables | Bank | Prog | Pattern | Groove | Notes | Env | Props | Mixer | Limiter | LatencyView | Automation | Midi
            | MidiChord | MidiKey | Stems | RecoverList | Commands | Song | Curves | History => Level::Advanced,
            PropsExpert | StemsPro | AutoEdit | StepShift | Duck | MidiExpert | MidiMpe | Smf | Project | SceneNotes
            | LatencySetting => Level::Expert,
        }
    }
    pub fn allowed(self, level: Level) -> bool { level >= self.min_level() }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn levels() {
        assert_eq!(type_level("kick"), Level::Beginner);
        assert_eq!(type_level("fm"), Level::Advanced);
        assert_eq!(type_level("tape"), Level::Expert);
        assert!(Feature::Cables.allowed(Level::Advanced));
        assert!(!Feature::Project.allowed(Level::Advanced));
        assert!(Level::Expert > Level::Beginner);
    }
    /// QA A9: gallery templates never trigger the notice "uses features from …" in Beginner mode
    #[test] fn system_templates_do_not_announce_level_hint() {
        for id in pt_core::templates::ids() {
            let sc = pt_core::templates::build(id).unwrap();
            let mut told = std::collections::HashSet::new();
            assert_eq!(level_hint_for(&sc, Level::Beginner, &mut told, false), None, "{id}");
            // later (editing without a type change) it stays quiet; the same content is not reported afterwards
            assert_eq!(level_hint_for(&sc, Level::Beginner, &mut told, true), None, "{id}");
        }
        // files loaded by the user with higher features still report once
        let mut s = pt_core::Scene::default();
        crate::scene_ext::add_puck(&mut s, "fm", 100.0, 80.0).unwrap();
        let mut told = std::collections::HashSet::new();
        assert_eq!(level_hint_for(&s, Level::Beginner, &mut told, true), Some(Level::Advanced));
        assert_eq!(level_hint_for(&s, Level::Beginner, &mut told, true), None);
        assert_eq!(level_hint_for(&s, Level::Advanced, &mut told, true), None);
    }
    #[test] fn scene_needs_levels() {
        let mut s = pt_core::Scene::default();
        assert_eq!(scene_needs(&s), Level::Beginner);
        crate::scene_ext::add_puck(&mut s, "kick", 100.0, 0.0);
        assert_eq!(scene_needs(&s), Level::Beginner);
        let f = crate::scene_ext::add_puck(&mut s, "fm", 100.0, 80.0).unwrap();
        assert_eq!(scene_needs(&s), Level::Advanced);
        s.puck_mut(f).unwrap().ex.insert("dk".into(), serde_json::json!(2));
        assert_eq!(scene_needs(&s), Level::Expert);
        let mut t = pt_core::Scene::default();
        t.manual_cables = true;
        assert_eq!(scene_needs(&t), Level::Advanced);
    }
    /// the level of every template is exactly the one its content needs – then the app never asks "Switch view?" on loading
    #[test] fn template_levels_match_their_content() {
        for t in pt_core::templates::gallery() {
            let sc = pt_core::templates::build(&t.id).unwrap();
            assert_eq!(scene_needs(&sc), Level::from_code(&t.level), "{}", t.id);
        }
    }
    /// beginner templates sound only with the original sound variants (those reached by control c), extra keys only `var`
    #[test] fn beginner_templates_use_original_sound_variants() {
        for t in pt_core::templates::gallery().into_iter().filter(|t| t.level == "beginner") {
            let sc = pt_core::templates::build(&t.id).unwrap();
            for p in sc.pucks.iter().filter(|p| p.ty != "master") {
                assert!(type_level(&p.ty) == Level::Beginner, "{}: {}", t.id, p.ty);
                if let Some(i) = crate::variants::index(p, &p.ty, p.c) { assert!(i < crate::variants::legacy(&p.ty), "{}: {} Variante {i}", t.id, p.ty); }
            }
        }
    }
}
