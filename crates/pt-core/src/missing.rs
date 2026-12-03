//! Missing files of a loaded table: sample pucks whose sound data is missing, and VST3 pucks whose plugin file
//! is not found on this machine.
//!
//! The core knows neither the file system nor the plugin host. Whether a plugin is present is therefore decided by the caller
//! (`vst_found`); for samples, [`crate::Scene::sanitize`] replaces missing data with a built-in sound on load
//! and remembers the name in [`crate::Puck::missing`] so the user can choose a replacement file.
use crate::{catalog, PuckId, Scene};

/// Kind of missing file
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MissingKind {
    /// Audio file of a sampler puck (sampler, slicer, granular)
    Sample,
    /// VST3 plugin
    Vst,
}

/// A puck that is missing a file
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissingFile {
    pub puck: PuckId,
    pub kind: MissingKind,
    /// Name of the sample or file name of the plugin (for display)
    pub name: String,
    /// Stored reference: sample name or full plugin path, as recorded in the table
    pub stored: String,
}

/// All pucks of a table that are missing files (in table order).
/// `vst_found` receives the stored plugin path and reports whether the plugin is present here and loadable/trusted.
pub fn collect(scene: &Scene, vst_found: &dyn Fn(&str) -> bool) -> Vec<MissingFile> {
    let mut out = Vec::new();
    for p in &scene.pucks {
        if catalog::uses_sample(&p.ty) {
            let key = p.sample.as_deref().unwrap_or("");
            let absent = !key.is_empty() && !key.starts_with("builtin:") && !scene.samples.contains_key(key);
            if let Some(name) = p.missing.clone().filter(|n| !n.trim().is_empty()).or_else(|| absent.then(|| key.to_string())) {
                out.push(MissingFile { puck: p.id, kind: MissingKind::Sample, stored: name.clone(), name });
            }
        } else if p.ty == "vst" {
            if let Some(v) = p.vst.as_ref().filter(|v| !v.path.is_empty()) {
                if !vst_found(&v.path) {
                    let file = v.path.rsplit(['/', '\\']).next().unwrap_or(&v.path);
                    let name = if v.name.is_empty() { file.to_string() } else { format!("{} ({})", v.name, file) };
                    out.push(MissingFile { puck: p.id, kind: MissingKind::Vst, name, stored: v.path.clone() });
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Puck, VstState};

    fn scene_with(pucks: Vec<Puck>) -> Scene { let mut s = Scene::default(); s.pucks.extend(pucks); s }

    #[test]
    fn healthy_scene_has_nothing_missing() {
        let mut p = Puck::new(2, "sample", 0.0, 0.0); p.sample = Some("builtin:kick".into());
        assert!(collect(&scene_with(vec![p]), &|_| true).is_empty());
        assert!(collect(&Scene::default(), &|_| false).is_empty());
    }

    #[test]
    fn sample_with_lost_data_is_reported_by_name() {
        let mut p = Puck::new(2, "sample", 0.0, 0.0); p.missing = Some("Snare 7".into());
        let r = collect(&scene_with(vec![p]), &|_| true);
        assert_eq!(r.len(), 1);
        assert_eq!((r[0].kind, r[0].name.as_str(), r[0].puck), (MissingKind::Sample, "Snare 7", 2));
    }

    #[test]
    fn sample_key_without_data_is_reported_even_without_marker() {
        let mut p = Puck::new(3, "granular", 0.0, 0.0); p.sample = Some("Pad".into());
        assert_eq!(collect(&scene_with(vec![p]), &|_| true).len(), 1);
    }

    #[test]
    fn vst_missing_depends_on_the_finder() {
        let mut p = Puck::new(4, "vst", 0.0, 0.0);
        p.vst = Some(VstState { path: "C:\\Plugins\\Synth.vst3".into(), name: "Synth".into(), ..Default::default() });
        let s = scene_with(vec![p]);
        assert!(collect(&s, &|_| true).is_empty());
        let r = collect(&s, &|_| false);
        assert_eq!(r.len(), 1);
        assert_eq!((r[0].kind, r[0].name.as_str(), r[0].stored.as_str()), (MissingKind::Vst, "Synth (Synth.vst3)", "C:\\Plugins\\Synth.vst3"));
    }

    #[test]
    fn vst_puck_without_plugin_is_not_a_missing_file() {
        let p = Puck::new(5, "vst", 0.0, 0.0);
        assert!(collect(&scene_with(vec![p]), &|_| false).is_empty());
    }

    #[test]
    fn non_sample_puck_never_reports_samples() {
        let mut p = Puck::new(6, "kick", 0.0, 0.0); p.missing = Some("x".into());
        assert!(collect(&scene_with(vec![p]), &|_| true).is_empty());
    }

    #[test]
    fn sanitize_remembers_the_name_of_a_lost_sample() {
        let mut p = Puck::new(2, "sample", 0.0, 0.0); p.sample = Some("Verloren".into());
        let mut s = scene_with(vec![p]);
        s.sanitize();
        let q = s.puck(2).unwrap();
        assert!(q.sample.as_deref().unwrap_or("").starts_with("builtin:"), "Ersatzklang eingebaut");
        assert_eq!(q.missing.as_deref(), Some("Verloren"));
        assert_eq!(collect(&s, &|_| true).len(), 1);
        // Choosing a replacement clears the marker
        assert!(s.set_sample(2, "builtin:rim"));
        assert!(s.puck(2).unwrap().missing.is_none() && collect(&s, &|_| true).is_empty());
    }
}
