//! Self-update of the single program file (Windows and Linux).
//!
//! Patchtable stays **one** exe without installation. The flow:
//! 1. The latest GitHub release names a single program file in the signed manifest `releases.json` (`pt_net::update::pick_portable`, e.g. `patchtable-<version>-windows-x86_64.exe`).
//! 2. `pt-net` downloads it, checks size, SHA-256 and the **Ed25519 signature** (nothing happens without a configured key) –
//!    into a dedicated subfolder next to the exe, never under the name of the running file.
//! 3. Here: the file is checked once more (checksum, size, file header `MZ` or `\x7fELF`), then
//!    `exe → exe.old` and `new → exe` are renamed. If the second step fails, the first is rolled back. Renaming also works while
//!    the exe is running (Windows: renaming yes, overwriting no; Linux: the running file keeps its contents).
//! 4. The program keeps running; on the next exit, if desired ("Restart now"), it restarts itself.
//!    The backup `exe.old` stays for 30 seconds after the new version starts and is then deleted. If the new
//!    version crashes immediately, the old one is still there.
//!
//! Not supported (the app then only shows "Download"): macOS (the app bundle's signature would break), Android (system path),
//! AppImage (the file is a container), a development build under `target/debug|release` and a folder without write permission.

use pt_net::config::Platform;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// Name of the subfolder next to the exe that downloads go into
pub const STAGING_DIR: &str = ".patchtable-update";
/// From this size a file counts as a program at all (protects against empty or truncated files)
pub const MIN_BYTES: u64 = 100_000;
/// How long the backup of the old version stays after the new one starts
pub const KEEP_BACKUP_SECS: u64 = 30;

/// Download progress, read by the UI
#[derive(Default)]
pub struct Progress {
    pub done: AtomicU64,
    pub total: AtomicU64,
    pub cancel: AtomicBool,
}

impl Progress {
    pub fn percent(&self) -> u32 {
        let (d, t) = (self.done.load(Ordering::Relaxed), self.total.load(Ordering::Relaxed));
        if t == 0 { 0 } else { ((d.min(t) * 100) / t) as u32 }
    }
}

/// Result of a finished update
#[derive(Debug, Clone, PartialEq)]
pub struct Installed {
    pub version: String,
    /// Path of the program file that now holds the new version (for the restart; not `current_exe()`, which on
    /// Windows points to the backup after the rename)
    pub target: PathBuf,
}

/// Does this operating system support self-update?
pub fn platform_supported() -> bool { cfg!(any(target_os = "windows", target_os = "linux")) }

/// The program file that would be replaced. Error = not updatable (with a reason for the UI).
pub fn target_exe() -> Result<PathBuf, String> {
    if !platform_supported() { return Err("Auf diesem System ersetzt sich Patchtable nicht selbst.".into()); }
    if std::env::var_os("APPIMAGE").is_some() || std::env::var_os("APPDIR").is_some() { return Err("Als AppImage bitte die neue AppImage-Datei laden.".into()); }
    // Flatpak: the program file is read-only under /app, the whole package is replaced (download new .flatpak file)
    if std::env::var_os("FLATPAK_ID").is_some_and(|v| !v.is_empty()) || Path::new("/.flatpak-info").exists() { return Err("Als Flatpak bitte die neue .flatpak-Datei laden.".into()); }
    let exe = std::env::current_exe().map_err(|e| format!("Pfad der Programmdatei unbekannt: {e}"))?;
    if exe.to_string_lossy().ends_with(" (deleted)") { return Err("Die laufende Programmdatei wurde schon ersetzt – bitte neu starten.".into()); }
    exe.canonicalize().map_err(|e| format!("Pfad der Programmdatei nicht lesbar: {e}"))
}

/// May this file be replaced? (development build, write permission in the folder, file name)
pub fn check_supported(target: &Path) -> Result<(), String> {
    if !platform_supported() { return Err("Auf diesem System ersetzt sich Patchtable nicht selbst.".into()); }
    let dir = target.parent().ok_or("Programmdatei hat keinen Ordner.")?;
    if target.file_name().and_then(|n| n.to_str()).is_none() { return Err("Name der Programmdatei ist unlesbar.".into()); }
    let in_target = dir.file_name().is_some_and(|n| n == "debug" || n == "release" || n == "deps") && dir.ancestors().any(|a| a.file_name().is_some_and(|n| n == "target"));
    if in_target { return Err("Entwicklungsbau (target/…) – wird nicht ersetzt.".into()); }
    let probe = dir.join(format!(".pt-write-test-{}", std::process::id()));
    match std::fs::OpenOptions::new().write(true).create_new(true).open(&probe) {
        Ok(_) => { let _ = std::fs::remove_file(&probe); Ok(()) }
        Err(_) => Err("Im Ordner der Programmdatei darf Patchtable nicht schreiben (z. B. Programme-Ordner oder schreibgeschützt).".into()),
    }
}

/// Can this running file replace itself? Checked once and remembered (the check briefly creates a test file), so the
/// UI may safely ask it every frame.
pub fn available() -> bool {
    static OK: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *OK.get_or_init(|| target_exe().and_then(|t| check_supported(&t)).is_ok())
}

/// `Name.old` next to the program file
pub fn backup_path(target: &Path) -> PathBuf {
    let mut n = target.file_name().map(|n| n.to_os_string()).unwrap_or_default();
    n.push(".old");
    target.with_file_name(n)
}

/// Folder the new file is downloaded into (next to the exe, so the rename stays on the same volume)
pub fn staging_dir(target: &Path) -> PathBuf { target.with_file_name(STAGING_DIR) }

/// Clears and recreates the download folder
pub fn fresh_staging(target: &Path) -> Result<PathBuf, String> {
    let d = staging_dir(target);
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).map_err(|e| format!("Ordner für das Update nicht anlegbar: {e}"))?;
    Ok(d)
}

/// Check file header and size: `MZ` (Windows) or `\x7fELF` (Linux), at least [`MIN_BYTES`].
pub fn check_binary_header(path: &Path, platform: Platform) -> Result<(), String> {
    use std::io::Read;
    let len = std::fs::metadata(path).map_err(|e| format!("Datei nicht lesbar: {e}"))?.len();
    if len < MIN_BYTES { return Err("Die geladene Datei ist zu klein für ein Programm.".into()); }
    let mut head = [0u8; 4];
    std::fs::File::open(path).and_then(|mut f| f.read_exact(&mut head)).map_err(|e| format!("Datei nicht lesbar: {e}"))?;
    let ok = match platform {
        Platform::Windows => &head[..2] == b"MZ",
        Platform::Linux => &head == b"\x7fELF",
        Platform::MacOs => false,
    };
    if ok { Ok(()) } else { Err("Die geladene Datei ist kein Programm für dieses System.".into()) }
}

/// Checksum and size against the (signed) manifest, then file header
pub fn verify_download(path: &Path, sha256: &str, bytes: u64, platform: Platform) -> Result<(), String> {
    let len = std::fs::metadata(path).map_err(|e| format!("Datei nicht lesbar: {e}"))?.len();
    if bytes > 0 && len != bytes { return Err("Die geladene Datei hat nicht die angegebene Größe.".into()); }
    let h = pt_net::update::sha256_file(path).map_err(|e| e.to_string())?;
    if !h.eq_ignore_ascii_case(sha256) { return Err("Die Prüfsumme der geladenen Datei stimmt nicht.".into()); }
    check_binary_header(path, platform)
}

/// `target → target.old`, `new → target`; if the second step goes wrong, the first is undone. Returns: path of the backup.
pub fn swap_in(target: &Path, new: &Path) -> Result<PathBuf, String> {
    let backup = backup_path(target);
    if backup.exists() && std::fs::remove_file(&backup).is_err() {
        return Err("Eine ältere Sicherung (.old) lässt sich nicht löschen – läuft noch eine alte Fassung?".into());
    }
    #[cfg(unix)]
    {
        // Take over the execute permission and ownership bits of the old file (never less than 0755 for the owner)
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(target).map(|m| m.permissions().mode() & 0o7777).unwrap_or(0o755) | 0o700;
        std::fs::set_permissions(new, std::fs::Permissions::from_mode(mode)).map_err(|e| format!("Rechte der neuen Datei: {e}"))?;
    }
    std::fs::rename(target, &backup).map_err(|e| format!("Die alte Programmdatei lässt sich nicht beiseite legen: {e}"))?;
    if let Err(e) = std::fs::rename(new, target) {
        let _ = std::fs::rename(&backup, target);
        return Err(format!("Die neue Programmdatei lässt sich nicht einsetzen: {e}"));
    }
    Ok(backup)
}

/// After downloading: check and install. The downloaded file is deleted on error.
pub fn install_downloaded(target: &Path, downloaded: &Path, sha256: &str, bytes: u64, platform: Platform) -> Result<PathBuf, String> {
    let res = verify_download(downloaded, sha256, bytes, platform).and_then(|_| swap_in(target, downloaded));
    if res.is_err() { let _ = std::fs::remove_file(downloaded); }
    let _ = std::fs::remove_dir(staging_dir(target));
    res
}

/// Cleans up leftovers: download folder and – after [`KEEP_BACKUP_SECS`] – the `.old` backup. Runs in the background, does not block startup.
pub fn cleanup_in_background() {
    let Ok(target) = target_exe() else { return };
    let backup = backup_path(&target);
    let staging = staging_dir(&target);
    if !backup.exists() && !staging.exists() { return; }
    let _ = std::thread::Builder::new().name("pt-cleanup".into()).spawn(move || {
        let _ = std::fs::remove_dir_all(&staging);
        std::thread::sleep(std::time::Duration::from_secs(KEEP_BACKUP_SECS));
        // On Windows the old version may still be running; try again later
        for _ in 0..10 {
            if !backup.exists() || std::fs::remove_file(&backup).is_ok() { return; }
            std::thread::sleep(std::time::Duration::from_secs(3));
        }
    });
}

/// Restarts the program file (without arguments), detached from this process. Release the single instance beforehand.
pub fn spawn_restart(target: &Path) -> std::io::Result<()> {
    let mut c = std::process::Command::new(target);
    c.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0000_0008 | 0x0000_0200); // DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP
    }
    c.spawn().map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("pt-selfupdate-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }
    /// A file with a matching header, large enough
    fn fake_bin(path: &Path, platform: Platform, fill: u8) {
        let mut v = match platform { Platform::Windows => b"MZ".to_vec(), _ => b"\x7fELF".to_vec() };
        v.resize(MIN_BYTES as usize + 10, fill);
        std::fs::write(path, v).unwrap();
    }
    const HEAD: Platform = Platform::Linux;

    #[test]
    fn sicherungsname() {
        assert_eq!(backup_path(Path::new("/a/b/patchtable.exe")), Path::new("/a/b/patchtable.exe.old"));
        assert_eq!(backup_path(Path::new("/a/Patchtable")), Path::new("/a/Patchtable.old"));
    }

    #[test]
    fn dateikopf_und_groesse() {
        let d = tmp("kopf");
        let p = d.join("x");
        fake_bin(&p, Platform::Windows, 1);
        assert!(check_binary_header(&p, Platform::Windows).is_ok());
        assert!(check_binary_header(&p, Platform::Linux).is_err(), "MZ ist kein ELF");
        fake_bin(&p, Platform::Linux, 1);
        assert!(check_binary_header(&p, Platform::Linux).is_ok());
        assert!(check_binary_header(&p, Platform::Windows).is_err());
        assert!(check_binary_header(&p, Platform::MacOs).is_err(), "macOS ersetzt sich nie selbst");
        std::fs::write(&p, b"\x7fELF kurz").unwrap();
        assert!(check_binary_header(&p, Platform::Linux).is_err(), "zu klein");
        std::fs::write(&p, vec![b'a'; MIN_BYTES as usize + 5]).unwrap();
        assert!(check_binary_header(&p, Platform::Linux).is_err(), "kein Programmkopf (z. B. HTML-Fehlerseite)");
        assert!(check_binary_header(&d.join("fehlt"), Platform::Linux).is_err());
    }

    #[test]
    fn pruefsumme_und_groesse_muessen_stimmen() {
        let d = tmp("pruef");
        let p = d.join("neu");
        fake_bin(&p, HEAD, 7);
        let sha = pt_net::update::sha256_file(&p).unwrap();
        let len = std::fs::metadata(&p).unwrap().len();
        assert!(verify_download(&p, &sha, len, HEAD).is_ok());
        assert!(verify_download(&p, &sha.to_uppercase(), len, HEAD).is_ok(), "Groß-/Kleinschreibung egal");
        assert!(verify_download(&p, &"0".repeat(64), len, HEAD).is_err(), "falsche Prüfsumme");
        assert!(verify_download(&p, &sha, len + 1, HEAD).is_err(), "falsche Größe");
    }

    #[test]
    fn austausch_legt_sicherung_an() {
        let d = tmp("tausch");
        let (t, n) = (d.join("patchtable"), d.join("neu"));
        fake_bin(&t, HEAD, 1);
        fake_bin(&n, HEAD, 2);
        let b = swap_in(&t, &n).unwrap();
        assert_eq!(b, d.join("patchtable.old"));
        assert_eq!(std::fs::read(&t).unwrap()[10], 2, "neue Fassung liegt am alten Platz");
        assert_eq!(std::fs::read(&b).unwrap()[10], 1, "alte Fassung ist gesichert");
        assert!(!n.exists());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert!(std::fs::metadata(&t).unwrap().permissions().mode() & 0o100 != 0, "ausführbar");
        }
    }

    #[test]
    fn austausch_nimmt_den_ersten_schritt_zurueck() {
        let d = tmp("zurueck");
        let t = d.join("patchtable");
        fake_bin(&t, HEAD, 1);
        // the new file is missing → the second step fails
        let err = swap_in(&t, &d.join("gibt-es-nicht"));
        assert!(err.is_err());
        assert!(t.exists(), "die alte Datei steht wieder an ihrem Platz");
        assert_eq!(std::fs::read(&t).unwrap()[10], 1);
        assert!(!backup_path(&t).exists());
    }

    #[test]
    fn altes_backup_wird_ersetzt() {
        let d = tmp("altbackup");
        let (t, n) = (d.join("p"), d.join("neu"));
        fake_bin(&t, HEAD, 1);
        fake_bin(&n, HEAD, 2);
        std::fs::write(backup_path(&t), b"uralt").unwrap();
        swap_in(&t, &n).unwrap();
        assert_eq!(std::fs::read(backup_path(&t)).unwrap()[10], 1);
    }

    #[test]
    fn fehlerhafte_datei_wird_nicht_eingesetzt_und_geloescht() {
        let d = tmp("schlecht");
        let t = d.join("patchtable");
        fake_bin(&t, HEAD, 1);
        let stage = fresh_staging(&t).unwrap();
        let n = stage.join("neu");
        std::fs::write(&n, b"<html>404</html>").unwrap();
        let sha = pt_net::update::sha256_file(&n).unwrap();
        assert!(install_downloaded(&t, &n, &sha, 16, HEAD).is_err());
        assert!(!n.exists(), "die schlechte Datei ist weg");
        assert_eq!(std::fs::read(&t).unwrap()[10], 1, "das Programm blieb unverändert");
        assert!(!backup_path(&t).exists());
    }

    #[test]
    fn komplette_installation() {
        let d = tmp("komplett");
        let t = d.join("patchtable");
        fake_bin(&t, HEAD, 1);
        let stage = fresh_staging(&t).unwrap();
        let n = stage.join("patchtable-9.9.9-linux-x86_64-portable");
        fake_bin(&n, HEAD, 9);
        let sha = pt_net::update::sha256_file(&n).unwrap();
        let len = std::fs::metadata(&n).unwrap().len();
        let b = install_downloaded(&t, &n, &sha, len, HEAD).unwrap();
        assert_eq!(std::fs::read(&t).unwrap()[10], 9);
        assert!(b.exists());
        assert!(!staging_dir(&t).exists(), "der leere Ladeordner wird entfernt");
    }

    #[test]
    fn ladeordner_wird_frisch_angelegt() {
        let d = tmp("staging");
        let t = d.join("patchtable");
        let s = fresh_staging(&t).unwrap();
        std::fs::write(s.join("rest"), b"x").unwrap();
        let s2 = fresh_staging(&t).unwrap();
        assert_eq!(s, s2);
        assert!(!s2.join("rest").exists());
    }

    #[test]
    fn entwicklungsbau_und_schreibrecht() {
        let d = tmp("pruefen");
        if platform_supported() {
            let ok = d.join("patchtable");
            assert!(check_supported(&ok).is_ok());
            assert!(!d.read_dir().unwrap().any(|e| e.unwrap().file_name().to_string_lossy().starts_with(".pt-write-test")), "Testdatei aufgeräumt");
            let dev = d.join("target").join("release");
            std::fs::create_dir_all(&dev).unwrap();
            assert!(check_supported(&dev.join("patchtable")).is_err(), "Entwicklungsbau");
            assert!(check_supported(&d.join("gibt-es-nicht").join("patchtable")).is_err(), "kein Schreibrecht/kein Ordner");
        } else {
            assert!(check_supported(&d.join("patchtable")).is_err());
        }
    }

    #[test]
    fn fortschritt_in_prozent() {
        let p = Progress::default();
        assert_eq!(p.percent(), 0);
        p.total.store(200, Ordering::Relaxed);
        p.done.store(50, Ordering::Relaxed);
        assert_eq!(p.percent(), 25);
        p.done.store(999, Ordering::Relaxed);
        assert_eq!(p.percent(), 100, "nie über 100");
    }
}
