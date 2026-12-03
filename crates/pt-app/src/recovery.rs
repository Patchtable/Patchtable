//! Crash recovery: a snapshot is kept in the data folder continuously, a lock file marks "session running".
//! At startup, a leftover lock file plus a newer recovery point means: the last session did not end cleanly.
use crate::adapters::{load_scene, save_scene};
use pt_core::Scene;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub struct Recovery { dir: PathBuf, pub keep: usize }
#[derive(Debug, Clone)]
pub struct Point { pub path: PathBuf, pub modified: SystemTime, pub name: String }

impl Recovery {
    pub fn new(dir: PathBuf, keep: usize) -> Self { Recovery { dir, keep: keep.max(1) } }
    fn lock(&self) -> PathBuf { self.dir.join("session.lock") }
    fn latest(&self) -> PathBuf { self.dir.join("letzter-stand.ptbl") }
    /// Snapshot from an older version (extension `.ptable`), in case a session had just crashed during the update
    fn latest_legacy(&self) -> PathBuf { self.dir.join("letzter-stand.ptable") }
    fn latest_existing(&self) -> Option<PathBuf> { [self.latest(), self.latest_legacy()].into_iter().find(|p| p.exists()) }
    /// session begins. Returns true if the last one did not end cleanly and a snapshot to restore is available.
    pub fn begin_session(&self) -> bool {
        let _ = std::fs::create_dir_all(&self.dir);
        let crashed = self.lock().exists() && self.latest_existing().is_some();
        let _ = std::fs::write(self.lock(), std::process::id().to_string());
        crashed
    }
    pub fn end_session(&self) { let _ = std::fs::remove_file(self.lock()); let _ = std::fs::remove_file(self.latest()); let _ = std::fs::remove_file(self.latest_legacy()); }
    /// Save the current snapshot (on every change, throttled by the caller)
    pub fn write_latest(&self, scene: &Scene) -> anyhow::Result<()> {
        let mut s = scene.clone();
        s.samples.clear();
        save_scene(&self.latest(), &s, None, false)
    }
    pub fn load_latest(&self) -> Option<Scene> { self.latest_existing().and_then(|p| load_scene(&p).ok()).map(|l| l.scene) }
    /// Create a recovery point (only if something has changed; the caller decides)
    pub fn add_point(&self, scene: &Scene) -> anyhow::Result<PathBuf> {
        let ts = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let p = self.dir.join(format!("punkt-{ts}.ptbl"));
        save_scene(&p, scene, None, false)?;
        self.prune();
        Ok(p)
    }
    pub fn points(&self) -> Vec<Point> {
        let mut v: Vec<Point> = std::fs::read_dir(&self.dir).into_iter().flatten().flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with("punkt-") && pt_core::format::has_table_extension(&e.path()))
            .map(|e| Point { modified: e.metadata().and_then(|m| m.modified()).unwrap_or(SystemTime::UNIX_EPOCH), name: e.file_name().to_string_lossy().to_string(), path: e.path() })
            .collect();
        v.sort_by(|a, b| b.modified.cmp(&a.modified).then(b.name.cmp(&a.name)));
        v
    }
    fn prune(&self) {
        for p in self.points().into_iter().skip(self.keep) { let _ = std::fs::remove_file(p.path); }
    }
    pub fn dir(&self) -> &Path { &self.dir }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn tmp(n: &str) -> PathBuf { let d = std::env::temp_dir().join(format!("pt-rec-{}-{}", n, std::process::id())); let _ = std::fs::remove_dir_all(&d); d }
    #[test] fn clean_session_no_restore() {
        let r = Recovery::new(tmp("a"), 5);
        assert!(!r.begin_session());
        r.write_latest(&Scene::default()).unwrap();
        r.end_session();
        assert!(!r.begin_session());
    }
    #[test] fn crash_detected() {
        let r = Recovery::new(tmp("b"), 5);
        r.begin_session();
        let mut s = Scene::default(); s.name = "Absturz".into();
        r.write_latest(&s).unwrap();
        // no end_session → crash
        let r2 = Recovery::new(r.dir().to_path_buf(), 5);
        assert!(r2.begin_session());
        assert_eq!(r2.load_latest().unwrap().name, "Absturz");
    }
    #[test] fn old_extension_latest_is_still_restored() {
        let r = Recovery::new(tmp("d"), 5);
        r.begin_session();
        let mut s = Scene::default(); s.name = "Vor dem Update".into();
        r.write_latest(&s).unwrap();
        std::fs::rename(r.latest(), r.latest_legacy()).unwrap();
        let r2 = Recovery::new(r.dir().to_path_buf(), 5);
        assert!(r2.begin_session());
        assert_eq!(r2.load_latest().unwrap().name, "Vor dem Update");
        r2.end_session();
        assert!(!r2.latest_legacy().exists());
    }
    #[test] fn points_are_pruned() {
        let r = Recovery::new(tmp("c"), 2);
        r.begin_session();
        for i in 0..4 {
            let mut s = Scene::default(); s.name = format!("{i}");
            let p = r.add_point(&s).unwrap();
            // timestamp in seconds: make the files artificially distinct
            let q = p.with_file_name(format!("punkt-{}.ptbl", 1000 + i));
            let _ = std::fs::rename(&p, q);
            r.prune();
        }
        assert!(r.points().len() <= 2);
    }
}
