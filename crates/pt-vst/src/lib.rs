//! pt-vst: VST3 hosting for Patchtable's VST puck.
//!
//! Layout
//! - [`scan`]      find plugins (default paths + custom ones), class list per file, optionally in the `pt-vst-scan` subprocess
//! - [`trust`]     trust boundary: which plugin paths (from foreign scenes!) may be loaded at all
//! - [`module`]    load `.vst3` (Windows/Linux/macOS), factory, classes
//! - [`plugin`]    load and run a plugin: audio side (`VstAudio`) and control side (`VstControl`) for pt-audio
//! - [`hostobjs`]  host-side COM objects (events, parameters, streams ...)
//! - `editor`      editor embedding (feature `editor`)
//!
//! Binding to the engine: pt-audio does **not** depend on pt-vst. The app calls [`register`] once at startup; after that
//! `pt_audio::voices::vst::sync_scene` loads the scene's plugins in the background, and the `vst` source (`VstSource`) plays them.
//!
//! Notes: Hosting foreign code can crash. That is why the scan runs in a subprocess; loading for playback
//! happens in the app's process (a plugin crash during playback cannot be caught).
pub mod hostobjs;
pub mod module;
pub mod plugin;
pub mod scan;
pub mod trust;
pub mod util;
#[cfg(feature = "editor")]
pub(crate) mod editor;
#[cfg(test)]
mod testplug;

use base64::Engine as _;
use pt_core::{PuckId, VstState};
use std::sync::Arc;

pub use module::{ClassInfo, Module, PluginKind};
pub use scan::{default_search_paths, scan_all, scan_file, PluginInfo, ScanOptions};

/// Plugin state (bytes) -> base64 for `VstState::state_b64`
pub fn state_to_b64(bytes: &[u8]) -> String { base64::engine::general_purpose::STANDARD.encode(bytes) }
/// base64 -> bytes
pub fn state_from_b64(s: &str) -> Result<Vec<u8>, String> {
    if s.len() > VstState::MAX_STATE_B64 { return Err("Zustand ist zu groß".into()); }
    base64::engine::general_purpose::STANDARD.decode(s.trim()).map_err(|e| format!("base64: {e}"))
}

/// Register hosting with the engine (once at program start)
pub fn register() {
    pt_audio::voices::vst::register_vst_factory(Arc::new(plugin::load));
}

/// `VstState` for a selection from the plugin list (no state yet)
pub fn state_for(info: &PluginInfo, class: &ClassInfo) -> VstState {
    VstState { path: info.path.to_string_lossy().into_owned(), class_id: class.class_id.clone(), name: class.name.clone(), ..Default::default() }
}

/// Copy the state of a puck's running plugin into the model (call when saving the table):
/// `state_b64` and the parameter values; path/class/name stay from `base`.
pub fn snapshot_state(puck: PuckId, base: &VstState) -> Result<VstState, String> {
    let c = pt_audio::voices::vst::control(puck).ok_or_else(|| "Kein Plugin geladen".to_string())?;
    let mut st = base.clone();
    st.state_b64 = state_to_b64(&c.save_state()?);
    st.params.clear();
    for p in c.params() { if !p.read_only { st.params.insert(p.id, c.param_value(p.id)); } }
    Ok(st)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn b64_roundtrip_and_errors() {
        let b = vec![0u8, 1, 2, 250, 255];
        assert_eq!(state_from_b64(&state_to_b64(&b)).unwrap(), b);
        assert!(state_from_b64("!!!").is_err());
    }
    /// E-01: paths from foreign scenes must never lead to loading an arbitrary library
    #[test]
    fn foreign_scene_paths_are_not_loaded() {
        trust::reset();
        let dir = std::env::temp_dir().join(format!("pt-e01-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // a real, existing file with a .vst3 extension outside all search folders: must not even be touched
        let outside = dir.join("Fremd.vst3");
        std::fs::write(&outside, b"kein echtes Plugin").unwrap();
        let bundle_ohne_endung = dir.join("Bundle");
        std::fs::create_dir_all(&bundle_ohne_endung).unwrap();
        for bad in [
            "\\\\angreifer\\share\\x.vst3", "//angreifer/share/x.vst3", "relativ/x.vst3", "x.vst3", "/etc/passwd", "/lib/x86_64-linux-gnu/libc.so.6",
            outside.to_str().unwrap(), bundle_ohne_endung.to_str().unwrap(), "C:\\Users\\x\\evil.vst3",
        ] {
            let st = VstState { path: bad.into(), ..Default::default() };
            let e = plugin::load(&st, 48000.0, 512).err().unwrap_or_else(|| panic!("{bad:?} wurde geladen!"));
            assert!(!e.contains("Bibliothek nicht ladbar") && !e.contains("DLL nicht ladbar"), "{bad:?} erreichte dlopen/LoadLibrary: {e}");
        }
        // the user explicitly picks the file: now it reaches the loader (fails there on the dummy, but only there)
        trust::trust_path(&outside);
        let e = plugin::load(&VstState { path: outside.to_string_lossy().into(), ..Default::default() }, 48000.0, 512).err().unwrap();
        assert!(e.contains("Plugin-Bibliothek") || e.contains("nicht ladbar") || e.contains("Keine"), "{e}");
        trust::reset();
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn oversized_state_is_refused_before_anything_loads() {
        let st = VstState { path: "/x/y.vst3".into(), state_b64: "A".repeat(VstState::MAX_STATE_B64 + 1), ..Default::default() };
        assert!(plugin::load(&st, 48000.0, 512).err().unwrap().contains("zu groß"));
        assert!(state_from_b64(&"A".repeat(VstState::MAX_STATE_B64 + 1)).is_err());
    }
    #[test]
    fn invalid_path_gives_error_not_panic() {
        assert!(Module::load(std::path::Path::new("/gibt/es/nicht.vst3")).is_err());
        let st = VstState { path: "/gibt/es/nicht.vst3".into(), ..Default::default() };
        assert!(plugin::load(&st, 48000.0, 512).is_err());
        assert!(plugin::load(&VstState::default(), 48000.0, 512).is_err());
        assert!(snapshot_state(999_999, &st).is_err());
    }
}
