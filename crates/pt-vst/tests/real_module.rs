//! Integration test with a real `.vst3` bundle from disk (load library, scan in subprocess, play).
//! Only runs if `PT_VST_TEST_MODULE` points to a bundle (e.g. the `gain` example of the vst3 crate); otherwise it is skipped.
//! Local procedure: build the example as a cdylib, copy it to `Gain.vst3/Contents/x86_64-linux/Gain.so`, set the variable, `cargo test -p pt-vst`.
use pt_core::VstState;
use pt_vst::{plugin, scan, state_for, Module};
use std::path::PathBuf;
use std::time::Duration;

fn module_path() -> Option<PathBuf> { std::env::var_os("PT_VST_TEST_MODULE").map(PathBuf::from).filter(|p| p.exists()) }

#[test]
fn real_bundle_scan_load_process() {
    let Some(path) = module_path() else { eprintln!("PT_VST_TEST_MODULE nicht gesetzt – übersprungen"); return };
    // scan in the own process
    let info = scan::scan_file(&path);
    assert!(info.error.is_none(), "{:?}", info.error);
    assert!(!info.classes.is_empty());
    let class = &info.classes[0];
    println!("Klasse: {} ({}) von {}", class.name, class.class_id, class.vendor);
    // scan in the subprocess (if the scanner program is built)
    if let Some(exe) = scan::scanner_exe() {
        let sub = scan::scan_file_subprocess(&exe, &path, Duration::from_secs(10));
        assert_eq!(sub.classes, info.classes, "{:?}", sub.error);
    }
    // load, parameters, process, state
    let st = state_for(&info, class);
    let mut loaded = plugin::load(&st, 48000.0, 512).expect("laden");
    let params = loaded.control.params();
    println!("Parameter: {params:?}");
    let (mut l, mut r) = (vec![0.5f32; 256], vec![0.5f32; 256]);
    loaded.audio.process(&[], &mut l, &mut r);
    assert!(l.iter().chain(r.iter()).all(|x| x.is_finite()));
    if let Some(p) = params.first() {
        loaded.control.set_param(p.id, 0.3);
        loaded.audio.process(&[], &mut l, &mut r);
    }
    let bytes = loaded.control.save_state().expect("Zustand");
    assert!(loaded.control.load_state(&bytes).is_ok());
    // load and unload twice (module exit must not crash)
    drop(loaded);
    let again = plugin::load(&VstState { state_b64: pt_vst::state_to_b64(&bytes), ..st }, 44100.0, 1024).expect("erneut laden");
    drop(again);
    drop(Module::load(&path).unwrap());
}
