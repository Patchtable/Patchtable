//! Sharing as JSON v4 (export to the format of the old HTML version, scenes embedded in WAV, bank files): tables with
//! sample or VST pucks cannot be shared this way, because third-party samples (copyright) and plugin states (license,
//! paths) do not belong in a file meant for distribution. This applies equally to JSON v4, bank and embedded scenes.
//!
//! * [`Scene::shareable`] checks and lists all reasons.
//! * [`Scene::strip_unshareable`] returns a shareable copy (sample/VST pucks removed, cables rerouted).
//! * The JSON v4 export ([`crate::legacy::export_v4`]) rejects tables that cannot be shared.
//!
//! Saving locally as `.ptbl` is not affected; samples and VST state are fully preserved there.
use crate::catalog;
use crate::edit::Toggled;
use crate::world::Dest;
use crate::model::*;
use std::fmt;

/// Reason why a table may not be shared
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShareBlocker {
    /// Puck of type "sample" (own sound file)
    SamplePuck { id: PuckId },
    /// Puck of type "vst" (plugin state)
    VstPuck { id: PuckId },
    /// Slicer or granular with its own (non-built-in) sample
    OwnSample { id: PuckId, ty: String, sample: String },
    /// The table embeds samples (number of entries, total size of the float values)
    EmbeddedSamples { count: usize, values: usize },
}

impl fmt::Display for ShareBlocker {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ShareBlocker::SamplePuck { id } => write!(f, "Sample-Puck #{id}: eigene Samples dürfen nicht geteilt werden"),
            ShareBlocker::VstPuck { id } => write!(f, "VST-Puck #{id}: Plugin-Zustände dürfen nicht geteilt werden"),
            ShareBlocker::OwnSample { id, ty, sample } => write!(f, "{} #{id} nutzt ein eigenes Sample ({sample})", catalog::info(ty).map_or(ty.as_str(), |i| i.label.as_str())),
            ShareBlocker::EmbeddedSamples { count, .. } => write!(f, "{count} eingebettete{} Sample{}", if *count == 1 { "s" } else { "" }, if *count == 1 { "" } else { "s" }),
        }
    }
}

/// Result of [`Scene::strip_for_sharing`]
#[derive(Debug, Clone)]
pub struct StripReport {
    pub scene: Scene,
    /// removed sample/VST pucks
    pub removed_pucks: usize,
    /// slicer/granular pucks reset from their own sample to the built-in one
    pub reset_samples: usize,
    /// removed embedded samples
    pub dropped_samples: usize,
}

fn own_sample(p: &Puck) -> Option<&str> {
    if !matches!(p.ty.as_str(), "slicer" | "granular") { return None; }
    p.sample.as_deref().filter(|s| !catalog::is_builtin_sample(s))
}

impl Scene {
    /// May this table be shared as JSON v4? `Err` lists all reasons (never empty).
    pub fn shareable(&self) -> Result<(), Vec<ShareBlocker>> {
        let mut out = Vec::new();
        for p in &self.pucks {
            match p.ty.as_str() {
                "sample" => out.push(ShareBlocker::SamplePuck { id: p.id }),
                "vst" => out.push(ShareBlocker::VstPuck { id: p.id }),
                _ => {
                    if let Some(s) = own_sample(p) { out.push(ShareBlocker::OwnSample { id: p.id, ty: p.ty.clone(), sample: s.to_string() }); }
                    else if p.vst.is_some() { out.push(ShareBlocker::VstPuck { id: p.id }); }
                }
            }
        }
        if !self.samples.is_empty() {
            out.push(ShareBlocker::EmbeddedSamples { count: self.samples.len(), values: self.samples.values().map(|s| s.data.len()).sum() });
        }
        if out.is_empty() { Ok(()) } else { Err(out) }
    }

    /// Shareable copy: sample and VST pucks are removed (cables leading into them continue to their target,
    /// where permitted, otherwise back to automatic), slicer/granular pucks with their own sample fall back to the
    /// built-in sample, embedded samples and VST states are dropped, scenes/movements/MIDI lose
    /// references to removed pucks. Returns the copy and the number of removed pucks.
    pub fn strip_unshareable(&self) -> (Scene, usize) {
        let r = self.strip_for_sharing();
        (r.scene, r.removed_pucks)
    }

    /// Like [`Scene::strip_unshareable`], with a detailed report.
    pub fn strip_for_sharing(&self) -> StripReport {
        let mut s = self.clone();
        let doomed: Vec<PuckId> = s.pucks.iter().filter(|p| matches!(p.ty.as_str(), "sample" | "vst")).map(|p| p.id).collect();
        for &id in &doomed {
            let Some(gone) = s.puck(id).cloned() else { continue };
            // Who pointed at the puck? (main cable / extra cables)
            let mut main: Vec<PuckId> = vec![];
            let mut extra: Vec<PuckId> = vec![];
            for q in &s.pucks {
                if q.id == id || catalog::is_mod(&q.ty) { continue; } // Modulators fall back to "automatic"
                if q.to == Target::Puck(id) { main.push(q.id); }
                if q.also.contains(&Target::Puck(id)) { extra.push(q.id); }
            }
            s.remove_puck(id);
            let next = match gone.to { Target::Master => Some(Dest::Master), Target::Puck(t) if t != id => Some(Dest::Puck(t)), _ => None };
            if let Some(d) = next {
                for q in main { if s.can_cable(q, d) { s.set_cable(q, d.to_target()); } }
                for q in extra { if s.can_cable(q, d) && s.puck(q).is_some_and(|p| p.to != d.to_target()) { let _ = s.toggle_cable(q, d) == Toggled::Added; } }
            }
        }
        let mut reset = 0;
        for p in s.pucks.iter_mut() {
            if own_sample(p).is_some() {
                p.sample = catalog::default_sample(&p.ty).map(|x| x.to_string());
                reset += 1;
            }
            p.vst = None;
        }
        let dropped = s.samples.len();
        s.samples.clear();
        s.prune_refs();
        s.fix_next_id();
        StripReport { scene: s, removed_pucks: doomed.len(), reset_samples: reset, dropped_samples: dropped }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> Scene { Scene::default() }

    #[test]
    fn leerer_tisch_ist_teilbar() {
        assert!(base().shareable().is_ok());
    }

    #[test]
    fn normale_pucks_sind_teilbar() {
        let mut s = base();
        s.spawn_puck("kick", 100.0, 0.0);
        s.spawn_puck("delay", 0.0, 100.0);
        s.spawn_puck("granular", -100.0, 0.0); // built-in clap
        s.spawn_puck("slicer", 0.0, -100.0); // built-in kit
        assert!(s.shareable().is_ok());
    }

    #[test]
    fn sample_und_vst_blockieren() {
        let mut s = base();
        let a = s.spawn_puck("sample", 100.0, 0.0).unwrap();
        let b = s.spawn_puck("vst", 200.0, 0.0).unwrap();
        let err = s.shareable().unwrap_err();
        assert!(err.contains(&ShareBlocker::SamplePuck { id: a }));
        assert!(err.contains(&ShareBlocker::VstPuck { id: b }));
        assert!(err.iter().all(|e| !e.to_string().is_empty()));
    }

    #[test]
    fn eigenes_sample_bei_slicer_und_granular() {
        let mut s = base();
        let g = s.spawn_puck("granular", 100.0, 0.0).unwrap();
        s.samples.insert("mein".into(), SampleData { name: "mein".into(), sample_rate: 44100, channels: 1, data: vec![0.0; 10] });
        assert!(s.set_sample(g, "mein"));
        let err = s.shareable().unwrap_err();
        assert!(err.iter().any(|e| matches!(e, ShareBlocker::OwnSample { id, .. } if *id == g)));
        assert!(err.iter().any(|e| matches!(e, ShareBlocker::EmbeddedSamples { count: 1, .. })));
    }

    #[test]
    fn strip_entfernt_und_lenkt_kabel_um() {
        let mut s = base();
        s.set_cable_mode(true);
        let rev = s.spawn_puck("reverb", 0.0, 120.0).unwrap();
        let smp = s.spawn_puck("sample", 100.0, 0.0).unwrap();
        let lfo = s.spawn_puck("lfo", 150.0, 50.0).unwrap();
        assert!(s.set_cable(smp, Target::Puck(rev)));
        let kick = s.spawn_puck("kick", -100.0, 0.0).unwrap();
        s.set_cable(kick, Target::Puck(rev));
        // Modulator aimed at the sample puck
        s.puck_mut(lfo).unwrap().to = Target::Puck(smp);
        let (out, n) = s.strip_unshareable();
        assert_eq!(n, 1);
        assert!(out.puck(smp).is_none());
        assert!(out.shareable().is_ok());
        assert_eq!(out.puck(lfo).unwrap().to, Target::Auto);
        assert_eq!(out.puck(kick).unwrap().to, Target::Puck(rev));
        // Original unchanged
        assert!(s.puck(smp).is_some());
    }

    #[test]
    fn strip_lenkt_durch_den_entfernten_puck_hindurch() {
        // delay -> sample(vst placeholder) -> reverb:  cables into the removed puck go to its target
        let mut s = base();
        s.set_cable_mode(true);
        let rev = s.spawn_puck("reverb", 0.0, 120.0).unwrap();
        let vst = s.spawn_puck("vst", 100.0, 0.0).unwrap();
        s.puck_mut(vst).unwrap().to = Target::Puck(rev);
        let src = s.spawn_puck("kick", 0.0, -100.0).unwrap();
        s.puck_mut(src).unwrap().to = Target::Puck(vst);
        let (out, n) = s.strip_unshareable();
        assert_eq!(n, 1);
        assert_eq!(out.puck(src).unwrap().to, Target::Puck(rev));
        assert!(out.pucks.iter().all(|p| p.to != Target::Puck(vst)));
    }

    #[test]
    fn strip_setzt_samples_zurueck_und_raeumt_auf() {
        let mut s = base();
        let g = s.spawn_puck("granular", 100.0, 0.0).unwrap();
        let sm = s.spawn_puck("sample", 200.0, 0.0).unwrap();
        s.samples.insert("mein".into(), SampleData { name: "mein".into(), sample_rate: 44100, channels: 1, data: vec![0.0; 10] });
        s.set_sample(g, "mein");
        let sl = s.scenes.slots.len(); let _ = sl; s.scenes.store(0, &s.clone());
        let (out, n) = s.strip_unshareable();
        assert_eq!(n, 1);
        assert!(out.samples.is_empty());
        assert_eq!(out.puck(g).unwrap().sample.as_deref(), Some("builtin:clap"));
        assert!(out.puck(sm).is_none());
        assert!(out.shareable().is_ok());
        let rep = s.strip_for_sharing();
        assert_eq!((rep.removed_pucks, rep.reset_samples, rep.dropped_samples), (1, 1, 1));
    }

    #[test]
    fn export_v4_prueft_teilbarkeit() {
        let mut s = base();
        s.spawn_puck("kick", 100.0, 0.0);
        assert!(crate::legacy::export_v4(&s).is_ok());
        s.spawn_puck("sample", 200.0, 0.0);
        let e = crate::legacy::export_v4(&s).unwrap_err();
        assert!(matches!(e, crate::legacy::LegacyError::NotShareable(_)));
        let (v, n) = crate::legacy::export_v4_stripped(&s);
        assert_eq!(n, 1);
        assert!(v.get("pucks").is_some());
    }
}
