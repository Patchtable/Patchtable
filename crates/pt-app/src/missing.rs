//! Missing files when loading a table: check, marker on the puck and replacement choice.
//!
//! Sample pucks carry their sounds in the table (`.ptbl`); if data is missing, the core replaces it with a built-in sound and remembers
//! the name. VST3 pucks only point to the plugin file; it is resolved against the trusted locations
//! (`pt_vst::trust::resolve_trusted`, security check E-01) and must really exist there. A replacement file
//! is always chosen by the user ("Choose file …"): only that makes it trusted. No folder is ever searched automatically.
use pt_core::missing::MissingFile;
use pt_core::PuckId;
use std::collections::BTreeSet;
use std::sync::RwLock;

static MARKS: RwLock<BTreeSet<PuckId>> = RwLock::new(BTreeSet::new());

/// remember pucks that should be drawn with a warning sign
pub fn set_marks(list: &[MissingFile]) {
    if let Ok(mut m) = MARKS.write() { *m = list.iter().map(|f| f.puck).collect(); }
}
/// Is a file missing for this puck?
pub fn is_marked(id: PuckId) -> bool { MARKS.read().map(|m| m.contains(&id)).unwrap_or(false) }

/// Is the plugin present here and findable in a trusted location? (Android: there is no VST3 there, so never "missing".)
pub fn vst_found(stored: &str) -> bool {
    if cfg!(target_os = "android") { return true; }
    pt_vst::trust::resolve_trusted(stored).map(|p| p.exists()).unwrap_or(false)
}

/// All missing files of the table (set up the trust boundary first so custom plugin folders apply)
pub fn check(scene: &pt_core::Scene, paths: &crate::settings::Paths) -> Vec<MissingFile> {
    if scene.pucks.iter().any(|p| p.ty == "vst") { crate::adapters::sync_vst_trust(paths); }
    pt_core::missing::collect(scene, &vst_found)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn marks_follow_the_list() {
        let f = |id| MissingFile { puck: id, kind: pt_core::missing::MissingKind::Sample, name: "x".into(), stored: "x".into() };
        set_marks(&[f(901), f(902)]);
        assert!(is_marked(901) && is_marked(902) && !is_marked(903));
        set_marks(&[]);
        assert!(!is_marked(901));
    }
    #[test]
    fn unknown_or_foreign_plugin_is_not_found() {
        if cfg!(target_os = "android") { return; }
        assert!(!vst_found("/gibt/es/nicht/Nope.vst3"));
        assert!(!vst_found("\\\\server\\share\\x.vst3"));
        assert!(!vst_found(""));
    }
}
