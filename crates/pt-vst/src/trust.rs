//! Trust boundary for plugin paths (security check E-01).
//!
//! The path of a VST puck is stored in the scene -- and scenes come from outside (mail, chat, download). A foreign path must never
//! simply go to `dlopen`/`LoadLibrary`: that executes foreign code (with `\\server\share\x.vst3` on Windows already when
//! opening, including SMB login). Therefore every reference is resolved **exclusively against locally trusted locations**:
//!
//! 1. The path is a file the user picked themselves (plugin list / "Choose file ...") -> [`trust_path`].
//! 2. The path lies under a search folder (platform default folders plus custom ones from the settings) -> [`set_search_roots`].
//! 3. Otherwise (scene from another machine): a locally installed plugin **with the same file name** from the search folders.
//!
//! Rejected: empty/too long path, NUL, network paths (`\\...`, `//...`, `\\?\UNC`), anything without a `.vst3` extension, and
//! paths with `..`. The check only touches the file system once the path is already considered valid.
use crate::scan::{find_plugin_files, search_paths};
use parking_lot::RwLock;
use std::path::{Component, Path, PathBuf};

const MAX_PATH_LEN: usize = 1024;

static ROOTS: RwLock<Vec<PathBuf>> = RwLock::new(Vec::new());
static FILES: RwLock<Vec<PathBuf>> = RwLock::new(Vec::new());

/// Set custom search folders (from the settings); the platform's default folders always apply
pub fn set_search_roots(extra: &[PathBuf]) { *ROOTS.write() = extra.to_vec(); }
/// Permanently (until program exit) treat a single plugin file chosen by the user as trusted
pub fn trust_path(p: &Path) {
    let mut f = FILES.write();
    if !f.iter().any(|x| same_path(x, p)) { f.push(p.to_path_buf()); }
}
/// Treat the results of a search (or of the stored search result) as trusted
pub fn trust_scanned<'a>(paths: impl IntoIterator<Item = &'a Path>) { for p in paths { trust_path(p); } }
/// Clear all trust entries (tests)
pub fn reset() { ROOTS.write().clear(); FILES.write().clear(); }

/// Windows network/device paths and `//server`
pub fn is_network_path(s: &str) -> bool { s.starts_with("\\\\") || s.starts_with("//") }

/// File name after the last `/` or `\` (also for Windows paths on Linux/macOS and vice versa)
pub fn file_name_of(s: &str) -> &str { s.rsplit(['/', '\\']).next().unwrap_or(s) }

fn has_vst3_ext(name: &str) -> bool {
    name.len() > 5 && name.is_char_boundary(name.len() - 5) && name[name.len() - 5..].eq_ignore_ascii_case(".vst3")
}

/// Path components for comparison (case-insensitive on Windows); `None` for `..`
fn parts(p: &Path) -> Option<Vec<String>> {
    let mut v = Vec::new();
    for c in p.components() {
        match c {
            Component::ParentDir => return None,
            Component::CurDir => {}
            other => {
                let s = other.as_os_str().to_string_lossy().to_string();
                v.push(if cfg!(windows) { s.to_lowercase() } else { s });
            }
        }
    }
    Some(v)
}
fn same_path(a: &Path, b: &Path) -> bool { matches!((parts(a), parts(b)), (Some(x), Some(y)) if x == y) }
fn under(p: &Path, root: &Path) -> bool {
    match (parts(p), parts(root)) { (Some(a), Some(r)) => !r.is_empty() && a.len() > r.len() && a[..r.len()] == r[..], _ => false }
}

/// Resolves a plugin reference from a (possibly foreign) scene against locally trusted plugins.
/// `Err` with German text if the reference is not allowed or the plugin is not installed here.
pub fn resolve_trusted(requested: &str) -> Result<PathBuf, String> {
    if requested.is_empty() || requested.len() > MAX_PATH_LEN || requested.contains('\0') { return Err("Ungültiger Plugin-Pfad".into()); }
    if is_network_path(requested) { return Err("Plugins von Netzwerkpfaden werden aus Sicherheitsgründen nicht geladen".into()); }
    let name = file_name_of(requested);
    if !has_vst3_ext(name) { return Err("Das ist kein VST3-Plugin (Endung .vst3 fehlt)".into()); }
    if requested.split(['/', '\\']).any(|c| c == "..") { return Err("Ungültiger Plugin-Pfad".into()); }
    let req = Path::new(requested);
    // 1. file chosen by the user
    if let Some(p) = FILES.read().iter().find(|p| same_path(p, req)) { return Ok(p.clone()); }
    let roots = search_paths(&ROOTS.read());
    // 2. lies under a search folder
    if req.is_absolute() && roots.iter().any(|r| under(req, r)) { return Ok(req.to_path_buf()); }
    // 3. scene from another machine: plugin with the same name installed here
    let want = name.to_lowercase();
    let mut cands: Vec<PathBuf> = FILES.read().clone();
    cands.extend(find_plugin_files(&roots));
    cands.into_iter()
        .find(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase() == want).unwrap_or(false))
        .ok_or_else(|| format!("Das Plugin „{name}“ ist hier nicht installiert (es wird nur aus den Plugin-Ordnern geladen)"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    static LOCK: Mutex<()> = Mutex::new(());
    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("pt-trust-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn network_and_odd_paths_are_refused() {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        reset();
        for bad in ["", "\\\\angreifer\\share\\x.vst3", "//angreifer/share/x.vst3", "\\\\?\\UNC\\a\\b\\x.vst3", "/tmp/x.vst3\0", "/tmp/evil.so", "/tmp/Bundle", "x.vst3.exe", "/a/../b/x.vst3", ".vst3"] {
            assert!(resolve_trusted(bad).is_err(), "{bad:?} muss abgelehnt werden");
        }
        assert!(resolve_trusted(&format!("/{}/x.vst3", "a".repeat(2000))).is_err());
    }

    #[test]
    fn relative_path_without_install_is_refused() {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        reset();
        assert!(resolve_trusted("evil.vst3").is_err());
        assert!(resolve_trusted("./plug/evil.vst3").is_err());
    }

    #[test]
    fn plugin_under_search_root_is_accepted_and_outside_is_not() {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        reset();
        let root = tmp("root");
        let other = tmp("other");
        std::fs::create_dir_all(root.join("Hersteller")).unwrap();
        let inside = root.join("Hersteller").join("Synth.vst3");
        std::fs::write(&inside, b"x").unwrap();
        let outside = other.join("Evil.vst3");
        std::fs::write(&outside, b"x").unwrap();
        set_search_roots(&[root.clone()]);
        assert_eq!(resolve_trusted(inside.to_str().unwrap()).unwrap(), inside);
        assert!(resolve_trusted(outside.to_str().unwrap()).is_err(), "Pfad außerhalb der Suchordner darf nicht geladen werden");
        // chosen file outside: only after trust_path
        trust_path(&outside);
        assert_eq!(resolve_trusted(outside.to_str().unwrap()).unwrap(), outside);
        reset();
        let _ = std::fs::remove_dir_all(root);
        let _ = std::fs::remove_dir_all(other);
    }

    #[test]
    fn foreign_machine_path_maps_to_local_install_by_name() {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        reset();
        let root = tmp("map");
        let local = root.join("Synth.vst3");
        std::fs::write(&local, b"x").unwrap();
        set_search_roots(&[root.clone()]);
        assert_eq!(resolve_trusted("C:\\Program Files\\Common Files\\VST3\\SYNTH.vst3").unwrap(), local);
        assert!(resolve_trusted("C:\\Program Files\\Common Files\\VST3\\Gibtsnicht.vst3").is_err());
        reset();
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn file_name_of_handles_both_separators() {
        assert_eq!(file_name_of("C:\\a\\b\\x.vst3"), "x.vst3");
        assert_eq!(file_name_of("/a/b/x.vst3"), "x.vst3");
        assert_eq!(file_name_of("x.vst3"), "x.vst3");
    }
}
