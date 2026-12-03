//! Plugin search: default paths + custom paths, class list per file, optionally in a subprocess (`pt-vst-scan`),
//! so that a crashing plugin does not take the app down with it.
use crate::module::{ClassInfo, Module};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Result for one `.vst3` file or folder
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PluginInfo {
    pub path: PathBuf,
    pub classes: Vec<ClassInfo>,
    /// Error text if the module could not be loaded (then `classes` is empty)
    pub error: Option<String>,
}

/// Default search paths of the platform (only those that exist are searched later)
pub fn default_search_paths() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = Vec::new();
    #[cfg(target_os = "windows")]
    {
        // %CommonProgramFiles%\VST3 (and the 32-bit variant), %LOCALAPPDATA%\Programs\Common\VST3
        for var in ["CommonProgramFiles", "CommonProgramFiles(x86)", "CommonProgramW6432"] {
            if let Some(p) = std::env::var_os(var) { v.push(PathBuf::from(p).join("VST3")); }
        }
        if let Some(p) = std::env::var_os("LOCALAPPDATA") { v.push(PathBuf::from(p).join("Programs").join("Common").join("VST3")); }
    }
    #[cfg(target_os = "macos")]
    {
        v.push(PathBuf::from("/Library/Audio/Plug-Ins/VST3"));
        if let Some(h) = std::env::var_os("HOME") { v.push(PathBuf::from(h).join("Library/Audio/Plug-Ins/VST3")); }
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if let Some(h) = std::env::var_os("HOME") { v.push(PathBuf::from(h).join(".vst3")); }
        v.push(PathBuf::from("/usr/lib/vst3"));
        v.push(PathBuf::from("/usr/local/lib/vst3"));
    }
    v.dedup();
    v
}

/// Default paths plus custom paths from the configuration (without duplicates)
pub fn search_paths(extra: &[PathBuf]) -> Vec<PathBuf> {
    let mut v = default_search_paths();
    for e in extra { if !v.contains(e) { v.push(e.clone()); } }
    v
}

/// All `.vst3` entries (file or folder) under the directories, at most 4 levels deep; sorted, without duplicates.
/// `*.vst3` folders are not searched further (bundles).
pub fn find_plugin_files(dirs: &[PathBuf]) -> Vec<PathBuf> {
    fn walk(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let p = e.path();
            let is_vst3 = p.extension().and_then(|x| x.to_str()).is_some_and(|x| x.eq_ignore_ascii_case("vst3"));
            if is_vst3 { out.push(p); }
            else if depth < 4 && p.is_dir() { walk(&p, depth + 1, out); }
        }
    }
    let mut out = Vec::new();
    for d in dirs { walk(d, 0, &mut out); }
    out.sort();
    out.dedup();
    out
}

/// Check a file in the own process (loads the module, lists the classes, unloads it again)
pub fn scan_file(path: &Path) -> PluginInfo {
    match Module::load(path) {
        Ok(m) => { let classes = m.classes(); drop(m); PluginInfo { path: path.to_path_buf(), classes, error: None } }
        Err(e) => PluginInfo { path: path.to_path_buf(), classes: vec![], error: Some(e) },
    }
}

/// Like `scan_file`, but in a subprocess (`exe` = `pt-vst-scan`), with a timeout. Crashes and hangs become errors.
pub fn scan_file_subprocess(exe: &Path, path: &Path, timeout: Duration) -> PluginInfo {
    let fail = |m: String| PluginInfo { path: path.to_path_buf(), classes: vec![], error: Some(m) };
    let mut cmd = Command::new(exe);
    cmd.arg(SCAN_FLAG).arg(path).env(SCAN_NONCE_VAR, "1").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    #[cfg(windows)]
    { use std::os::windows::process::CommandExt; cmd.creation_flags(0x0800_0000); } // CREATE_NO_WINDOW: no console flash
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => return fail(format!("Scanner nicht startbar: {e}")),
    };
    // Read the response **while** waiting (E-10): if we waited for the end first, the child would block on a full pipe, and the
    // timeout would wrongly report "plugin hangs". The amount is bounded (a plugin could flood stdout).
    let Some(so) = child.stdout.take() else { let _ = child.kill(); let _ = child.wait(); return fail("Scanner ohne Ausgabe".into()) };
    // The reader thread reports via a channel: this way nothing blocks if a child process of the plugin still holds the pipe open.
    let (tx, rx) = std::sync::mpsc::channel::<String>();
    std::thread::spawn(move || { use std::io::Read; let mut s = String::new(); let _ = so.take(MAX_SCAN_OUT).read_to_string(&mut s); let _ = tx.send(s); });
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) => {
                if start.elapsed() > timeout { let _ = child.kill(); let _ = child.wait(); return fail("Zeitüberschreitung beim Scannen (Plugin hängt)".into()); }
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(e) => { let _ = child.kill(); let _ = child.wait(); return fail(format!("Scanner-Fehler: {e}")); }
        }
    };
    let out = rx.recv_timeout(Duration::from_secs(2)).unwrap_or_default();
    if !status.success() { return fail(format!("Das Plugin hat den Scanner abstürzen lassen ({status})")); }
    let mut info = match serde_json::from_str::<PluginInfo>(out.trim()) { Ok(i) => i, Err(e) => return fail(format!("Unlesbare Scanner-Antwort: {e}")) };
    // The child (i.e. the plugin) may neither decide the path nor inflate the list
    info.path = path.to_path_buf();
    info.classes.truncate(crate::module::MAX_CLASSES as usize);
    info
}

/// Maximum size of the scanner response (1 MiB)
const MAX_SCAN_OUT: u64 = 1 << 20;
/// Environment variable set only by the parent process for scanner mode (E-17): without it `--vst-scan` does nothing
pub const SCAN_NONCE_VAR: &str = "PT_VST_SCAN_CHILD";

/// Command-line switch of scanner mode: `<program> --vst-scan <path.vst3>` prints the class list as JSON
pub const SCAN_FLAG: &str = "--vst-scan";

/// Scanner mode: the application (or the helper program `pt-vst-scan`) calls this first thing in `main`. If it was started with
/// `--vst-scan <path>`, it loads the module, writes the class list as JSON to stdout and exits
/// immediately (no window, no settings). Otherwise the function returns immediately.
/// This way the app needs no second executable: the scan runs as a subprocess of the app itself.
pub fn run_scanner_if_requested() {
    let mut args = std::env::args_os().skip(1);
    if args.next().as_deref() != Some(std::ffi::OsStr::new(SCAN_FLAG)) { return; }
    let Some(path) = args.next() else { std::process::exit(2) };
    // E-17: otherwise the signed program would load any library passed to it as an argument. Only calls from its own
    // parent process (environment variable) for `*.vst3` count; a network path is never touched.
    let ok_ext = Path::new(&path).extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("vst3"));
    if !ok_ext || std::env::var_os(SCAN_NONCE_VAR).is_none() || crate::trust::is_network_path(&path.to_string_lossy()) { std::process::exit(2); }
    let info = scan_file(Path::new(&path));
    println!("{}", serde_json::to_string(&info).unwrap_or_else(|_| "{}".into()));
    // hard exit: some plugins start background threads that delay a normal shutdown
    std::process::exit(0);
}

/// Program that runs the scan in the subprocess: the running application itself (it understands `--vst-scan`, see
/// [`run_scanner_if_requested`]). Only for test programs (`cargo test`, `deps/` folder) the helper program
/// `pt-vst-scan` next to the test folder is looked up instead, because test programs do not know the switch.
pub fn scanner_exe() -> Option<PathBuf> {
    let me = std::env::current_exe().ok()?;
    let dir = me.parent()?;
    if dir.file_name().map(|n| n != "deps").unwrap_or(true) { return Some(me); }
    let name = if cfg!(windows) { "pt-vst-scan.exe" } else { "pt-vst-scan" };
    let p = dir.parent()?.join(name);
    p.is_file().then_some(p)
}

/// Options for `scan_all`
#[derive(Debug, Clone)]
pub struct ScanOptions {
    /// custom search paths in addition to the default paths
    pub extra_paths: Vec<PathBuf>,
    /// scan in the subprocess (recommended); if the scanner program is missing, scanning happens in the own process
    pub subprocess: bool,
    pub timeout: Duration,
}
impl Default for ScanOptions { fn default() -> Self { ScanOptions { extra_paths: vec![], subprocess: true, timeout: Duration::from_secs(20) } } }

/// Find all plugins and build the class lists. Without installed plugins: empty list.
/// `progress(i, n, path)` is called before each file (for a progress display).
pub fn scan_all(opt: &ScanOptions, mut progress: impl FnMut(usize, usize, &Path)) -> Vec<PluginInfo> {
    let files = find_plugin_files(&search_paths(&opt.extra_paths));
    let exe = if opt.subprocess { scanner_exe() } else { None };
    let n = files.len();
    let mut out = Vec::with_capacity(n);
    for (i, f) in files.iter().enumerate() {
        progress(i, n, f);
        out.push(match &exe { Some(e) => scan_file_subprocess(e, f, opt.timeout), None => scan_file(f) });
    }
    out
}

/// Instruments only (for the selection on the VST puck); effects and others stay visible on request
pub fn instruments(list: &[PluginInfo]) -> Vec<(&PluginInfo, &ClassInfo)> {
    list.iter().flat_map(|p| p.classes.iter().map(move |c| (p, c))).filter(|(_, c)| c.kind == crate::module::PluginKind::Instrument).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn default_paths_are_plausible_and_scan_without_plugins_is_empty() {
        let d = default_search_paths();
        assert!(!d.is_empty());
        let tmp = std::env::temp_dir().join(format!("pt-vst-empty-{}", std::process::id()));
        std::fs::create_dir_all(&tmp).unwrap();
        let list = find_plugin_files(&[tmp.clone(), PathBuf::from("/definitiv/nicht/da")]);
        assert!(list.is_empty());
        let opt = ScanOptions { extra_paths: vec![tmp.clone()], subprocess: false, ..Default::default() };
        // Default paths may contain real plugins on a developer machine; all that matters here: no crash
        let _ = scan_all(&opt, |_, _, _| {});
        std::fs::remove_dir_all(&tmp).ok();
    }
    #[test]
    fn finds_vst3_names_and_reports_invalid_files() {
        let tmp = std::env::temp_dir().join(format!("pt-vst-find-{}", std::process::id()));
        let sub = tmp.join("Hersteller");
        std::fs::create_dir_all(sub.join("Bundle.vst3").join("Contents")).unwrap();
        std::fs::write(sub.join("Kaputt.vst3"), b"das ist keine Bibliothek").unwrap();
        std::fs::write(tmp.join("readme.txt"), b"x").unwrap();
        let files = find_plugin_files(&[tmp.clone()]);
        assert_eq!(files.len(), 2);
        for f in &files {
            let r = scan_file(f);
            assert!(r.classes.is_empty() && r.error.is_some(), "{f:?}");
        }
        assert!(scan_file(Path::new("/gibt/es/nicht.vst3")).error.is_some());
        std::fs::remove_dir_all(&tmp).ok();
    }
    #[test]
    fn subprocess_scanner_missing_gives_error() {
        let r = scan_file_subprocess(Path::new("/nicht/vorhanden/pt-vst-scan"), Path::new("/x.vst3"), Duration::from_secs(1));
        assert!(r.error.unwrap().contains("Scanner"));
    }
}

#[cfg(all(test, unix))]
mod scan_tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    fn script(name: &str, body: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("pt-scan-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("fake-scanner.sh");
        std::fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        p
    }

    /// E-10: a response > pipe buffer (64 KiB) must not trigger the false alarm "plugin hangs"; the caller decides the path, not the child
    #[test]
    fn big_scanner_answer_does_not_deadlock_and_path_is_not_trusted() {
        let sh = script("big", r#"head -c 300000 /dev/zero | tr '\0' ' '; echo '{"path":"/etc/evil.vst3","classes":[],"error":null}'"#);
        let want = Path::new("/tmp/Gewollt.vst3");
        let t = Instant::now();
        let info = scan_file_subprocess(&sh, want, Duration::from_secs(10));
        assert!(t.elapsed() < Duration::from_secs(8), "darf nicht bis zur Zeitüberschreitung warten");
        assert_eq!(info.error, None, "{info:?}");
        assert_eq!(info.path, want, "der Pfad kommt vom Aufrufer, nie aus der Kindantwort");
        let _ = std::fs::remove_dir_all(sh.parent().unwrap());
    }

    #[test]
    fn flooding_scanner_is_cut_off_and_hanging_one_times_out() {
        let sh = script("flood", "yes AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA");
        let info = scan_file_subprocess(&sh, Path::new("/tmp/x.vst3"), Duration::from_millis(1500));
        assert!(info.error.is_some(), "Unsinn ist ein Fehler");
        let _ = std::fs::remove_dir_all(sh.parent().unwrap());
        let sh = script("hang", "sleep 30");
        let t = Instant::now();
        let info = scan_file_subprocess(&sh, Path::new("/tmp/x.vst3"), Duration::from_millis(400));
        assert!(t.elapsed() < Duration::from_secs(5));
        assert!(info.error.unwrap().contains("Zeitüberschreitung"));
        let _ = std::fs::remove_dir_all(sh.parent().unwrap());
    }

    #[test]
    fn scanner_start_needs_the_parent_marker() {
        // E-17: without the parent process's environment variable, scanner mode loads nothing (here: marker missing -> exit 2)
        assert!(std::env::var_os(SCAN_NONCE_VAR).is_none());
        let sh = script("nonce", &format!(r#"[ -n "${SCAN_NONCE_VAR}" ] && echo '{{"path":"x","classes":[],"error":null}}' || exit 2"#));
        let info = scan_file_subprocess(&sh, Path::new("/tmp/x.vst3"), Duration::from_secs(5));
        assert_eq!(info.error, None, "der Elternprozess setzt {SCAN_NONCE_VAR}");
        let _ = std::fs::remove_dir_all(sh.parent().unwrap());
    }
}
