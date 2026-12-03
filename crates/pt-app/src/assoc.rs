//! Voluntary association with the operating system, without installation.
//!
//! Patchtable is a single, portable file and sets up nothing in the system by itself. So that a double click on
//! `.ptbl` files still opens Patchtable, the user can **switch on** the association in the settings
//! and **remove** it again at any time:
//!
//! * Windows: entries under `HKEY_CURRENT_USER\Software\Classes` (no administrator needed), written via `reg.exe`.
//! * Linux: `~/.local/share/applications/patchtable-portable.desktop` and the MIME description under `~/.local/share/mime/packages`,
//!   plus `xdg-mime default` (helper programs, where available).
//! * macOS and Android: not supported (macOS needs the Apple Events, Android registers the file types through the manifest).
//!
//! Only files are associated, no `patchtable://` address scheme. Leftovers of an older association
//! (Windows key `patchtable`, Linux entry `x-scheme-handler/patchtable`) are still cleaned up by "Remove association".
//!
//! Security: none of this happens by itself, only on click. The path of the running file is checked strictly (no quotation marks,
//! control or special characters) before it is written into a command or an entry. The pure parts (create entries, read outputs, check paths) can be tested without the system.
#![allow(dead_code)]

use std::path::{Path, PathBuf};

/// what the state of the association looks like
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    /// not possible on this system (macOS, Android)
    Unsupported,
    /// Nichts eingetragen
    NotLinked,
    /// registered and points to this file
    Linked,
    /// registered, but points to another location (e.g. after the file was moved)
    OtherLocation(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AssocError {
    /// the path of the running file is not safe for an entry (quotation marks, special characters …)
    UnsafePath,
    /// the path of the running file cannot be determined
    NoExe,
    /// the system does not allow it (helper program missing, write error …); the text is the technical message
    System(String),
    /// not intended on this system
    Unsupported,
}

impl std::fmt::Display for AssocError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AssocError::UnsafePath => write!(f, "unsafe path"),
            AssocError::NoExe => write!(f, "program path unknown"),
            AssocError::System(s) => write!(f, "{s}"),
            AssocError::Unsupported => write!(f, "unsupported"),
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------- path check

/// removes the `\\?\` prefix that `current_exe` sometimes returns on Windows.
pub fn strip_verbatim(p: &str) -> &str {
    p.strip_prefix(r"\\?\").unwrap_or(p)
}

fn has_bad_chars(p: &str, extra: &[char]) -> bool {
    p.chars().any(|c| c.is_control() || extra.contains(&c))
}

/// Windows: absolute path with a drive letter, without quotation marks and control characters, not too long.
pub fn check_windows_exe(p: &str) -> Result<String, AssocError> {
    let p = strip_verbatim(p);
    let b = p.as_bytes();
    let drive = b.len() > 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/');
    if !drive || p.len() > 1000 || has_bad_chars(p, &['"', '%', '\0']) { return Err(AssocError::UnsafePath); }
    Ok(p.replace('/', "\\"))
}

/// Linux: absolute path without characters that would cause trouble in the `.desktop` file.
pub fn check_unix_exe(p: &str) -> Result<String, AssocError> {
    if !p.starts_with('/') || p.len() > 1000 || has_bad_chars(p, &['"', '`', '$', '\\', '%', '\'']) { return Err(AssocError::UnsafePath); }
    Ok(p.to_string())
}

// ---------------------------------------------------------------------------------------------------------------- Windows

/// a registry string under `HKEY_CURRENT_USER\Software\Classes\<key>`; `name` = `None` means the default value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegValue {
    pub key: String,
    pub name: Option<&'static str>,
    pub data: String,
}

/// the keys (under `Software\Classes`) that are deleted on removal. `patchtable` (address scheme) is not
/// written, but removed as well, so that leftovers of older associations disappear.
pub const WINDOWS_KEYS: [&str; 4] = [".ptbl", ".ptable", "Patchtable.Table", "patchtable"];

fn rv(key: &str, name: Option<&'static str>, data: &str) -> RegValue { RegValue { key: key.to_string(), name, data: data.to_string() } }

/// all entries for the file type `.ptbl`/`.ptable` (counterpart of `docs/packaging/patchtable.reg`).
pub fn windows_values(exe: &str) -> Result<Vec<RegValue>, AssocError> {
    let exe = check_windows_exe(exe)?;
    let cmd = format!("\"{exe}\" \"%1\"");
    let icon = format!("\"{exe}\",0");
    Ok(vec![
        rv(".ptbl", None, "Patchtable.Table"),
        rv(".ptbl", Some("Content Type"), "application/x-patchtable"),
        rv(".ptable", None, "Patchtable.Table"),
        rv(".ptable", Some("Content Type"), "application/x-patchtable"),
        rv("Patchtable.Table", None, "Patchtable-Tisch"),
        rv(r"Patchtable.Table\DefaultIcon", None, &icon),
        rv(r"Patchtable.Table\shell\open\command", None, &cmd),
    ])
}

/// get the path of the executable from a start command (`"C:\…\patchtable.exe" "%1"` or without quotation marks).
pub fn exe_from_command(cmd: &str) -> Option<String> {
    let c = cmd.trim();
    if let Some(rest) = c.strip_prefix('"') { return rest.split('"').next().filter(|s| !s.is_empty()).map(str::to_string); }
    c.split_whitespace().next().map(str::to_string)
}

/// read the value of the line with `REG_SZ` from the output of `reg query <key> /ve` (independent of the system language).
pub fn parse_reg_default(output: &str) -> Option<String> {
    for line in output.lines() {
        if let Some(i) = line.find("REG_SZ") {
            let v = line[i + "REG_SZ".len()..].trim();
            if !v.is_empty() { return Some(v.to_string()); }
        }
    }
    None
}

/// same paths (Windows: case-insensitive, `/` and `\` equal, without `\\?\`)?
pub fn same_windows_path(a: &str, b: &str) -> bool {
    let n = |s: &str| strip_verbatim(s).replace('/', "\\").to_lowercase();
    n(a) == n(b)
}

/// determine the state from the start command of the scheme and the path of the running file.
pub fn windows_status(current_command: Option<&str>, my_exe: &str) -> Status {
    match current_command.and_then(exe_from_command) {
        None => Status::NotLinked,
        Some(p) if same_windows_path(&p, my_exe) => Status::Linked,
        Some(p) => Status::OtherLocation(p),
    }
}

// ---------------------------------------------------------------------------------------------------------------- Linux

pub const LINUX_DESKTOP_NAME: &str = "patchtable-portable.desktop";
pub const LINUX_MIME_NAME: &str = "patchtable-portable.xml";
/// MIME description: the same file as for the packages (`docs/packaging`), so that there is only one source.
pub const LINUX_MIME_XML: &str = include_str!("../../../docs/packaging/patchtable-mime.xml");

/// the user's data folder: `$XDG_DATA_HOME` (absolute) or `~/.local/share`.
pub fn linux_data_home(xdg_data_home: Option<&str>, home: Option<&str>) -> Option<PathBuf> {
    if let Some(x) = xdg_data_home.filter(|x| x.starts_with('/')) { return Some(PathBuf::from(x)); }
    home.filter(|h| h.starts_with('/')).map(|h| Path::new(h).join(".local/share"))
}

/// content of the `.desktop` file for the portable file.
pub fn desktop_entry(exe: &str) -> Result<String, AssocError> {
    let exe = check_unix_exe(exe)?;
    Ok(format!(
        "[Desktop Entry]\nType=Application\nVersion=1.0\nName=Patchtable\nGenericName=Virtual music table\nGenericName[de]=Virtueller Musiktisch\n\
         Comment=Place pucks on a table and make music\nComment[de]=Pucks auf den Tisch legen und Musik machen\n\
         Exec=\"{exe}\" %U\nTryExec={exe}\nIcon=patchtable\nTerminal=false\nCategories=AudioVideo;Audio;Midi;Music;\n\
         MimeType=application/x-patchtable;\nKeywords=music;synth;sequencer;reactable;midi;vst;\nStartupWMClass=Patchtable\n"
    ))
}

/// path of the executable from the `Exec=` line of a `.desktop` file (only the form with quotation marks produced by `desktop_entry`).
pub fn exe_from_desktop(text: &str) -> Option<String> {
    let line = text.lines().find_map(|l| l.strip_prefix("Exec="))?;
    exe_from_command(line)
}

pub fn linux_status(desktop_text: Option<&str>, my_exe: &str) -> Status {
    match desktop_text.and_then(exe_from_desktop) {
        None => Status::NotLinked,
        Some(p) if p == my_exe => Status::Linked,
        Some(p) => Status::OtherLocation(p),
    }
}

// ---------------------------------------------------------------------------------------------------------------- Plattformen

#[cfg(windows)]
mod imp {
    use super::*;
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const BASE: &str = r"HKCU\Software\Classes";

    fn reg() -> Command {
        let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        let mut c = Command::new(format!(r"{root}\System32\reg.exe"));
        c.creation_flags(CREATE_NO_WINDOW);
        c
    }

    fn my_exe() -> Result<String, AssocError> {
        let p = std::env::current_exe().map_err(|_| AssocError::NoExe)?;
        check_windows_exe(&p.to_string_lossy())
    }

    pub fn supported() -> bool { true }

    pub fn status() -> Status {
        let Ok(me) = my_exe() else { return Status::NotLinked };
        let out = reg().args(["query", &format!(r"{BASE}\Patchtable.Table\shell\open\command"), "/ve"]).output();
        let cmd = out.ok().filter(|o| o.status.success()).and_then(|o| parse_reg_default(&String::from_utf8_lossy(&o.stdout)));
        windows_status(cmd.as_deref(), &me)
    }

    pub fn link() -> Result<(), AssocError> {
        let values = windows_values(&my_exe()?)?;
        for v in values {
            let mut c = reg();
            c.arg("add").arg(format!(r"{BASE}\{}", v.key));
            match v.name { Some(n) => { c.args(["/v", n]); } None => { c.arg("/ve"); } }
            c.args(["/t", "REG_SZ", "/d"]).arg(&v.data).arg("/f");
            let o = c.output().map_err(|e| AssocError::System(e.to_string()))?;
            if !o.status.success() { return Err(AssocError::System(String::from_utf8_lossy(&o.stderr).trim().to_string())); }
        }
        Ok(())
    }

    pub fn unlink() -> Result<(), AssocError> {
        for k in WINDOWS_KEYS {
            let o = reg().args(["delete", &format!(r"{BASE}\{k}"), "/f"]).output().map_err(|e| AssocError::System(e.to_string()))?;
            // "key not found" is not an error here (already removed)
            if !o.status.success() && reg().args(["query", &format!(r"{BASE}\{k}")]).output().map(|q| q.status.success()).unwrap_or(false) {
                return Err(AssocError::System(String::from_utf8_lossy(&o.stderr).trim().to_string()));
            }
        }
        Ok(())
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use super::*;
    use std::process::Command;

    fn my_exe() -> Result<String, AssocError> {
        let p = std::env::current_exe().map_err(|_| AssocError::NoExe)?;
        check_unix_exe(&p.to_string_lossy())
    }

    fn data_home() -> Result<PathBuf, AssocError> {
        linux_data_home(std::env::var("XDG_DATA_HOME").ok().as_deref(), std::env::var("HOME").ok().as_deref()).ok_or(AssocError::NoExe)
    }

    fn desktop_path() -> Result<PathBuf, AssocError> { Ok(data_home()?.join("applications").join(LINUX_DESKTOP_NAME)) }
    fn mime_path() -> Result<PathBuf, AssocError> { Ok(data_home()?.join("mime/packages").join(LINUX_MIME_NAME)) }

    /// call a helper program; if it is missing or fails, that is an error only if `must` is set.
    fn run(prog: &str, args: &[&str], must: bool) -> Result<(), AssocError> {
        match Command::new(prog).args(args).output() {
            Ok(o) if o.status.success() => Ok(()),
            Ok(o) if must => Err(AssocError::System(format!("{prog}: {}", String::from_utf8_lossy(&o.stderr).trim()))),
            Err(e) if must => Err(AssocError::System(format!("{prog}: {e}"))),
            _ => Ok(()),
        }
    }

    pub fn supported() -> bool { true }

    pub fn status() -> Status {
        let Ok(me) = my_exe() else { return Status::NotLinked };
        let text = desktop_path().ok().and_then(|p| std::fs::read_to_string(p).ok());
        linux_status(text.as_deref(), &me)
    }

    pub fn link() -> Result<(), AssocError> {
        let exe = my_exe()?;
        let desktop = desktop_path()?;
        let mime = mime_path()?;
        let entry = desktop_entry(&exe)?;
        for (p, text) in [(&desktop, entry.as_str()), (&mime, LINUX_MIME_XML)] {
            if let Some(dir) = p.parent() { std::fs::create_dir_all(dir).map_err(|e| AssocError::System(e.to_string()))?; }
            std::fs::write(p, text).map_err(|e| AssocError::System(e.to_string()))?;
        }
        let dh = data_home()?;
        run("update-mime-database", &[&dh.join("mime").to_string_lossy()], false)?;
        run("update-desktop-database", &[&dh.join("applications").to_string_lossy()], false)?;
        // without xdg-mime the system does not know that this is the default: show the error
        run("xdg-mime", &["default", LINUX_DESKTOP_NAME, "application/x-patchtable"], true)
    }

    pub fn unlink() -> Result<(), AssocError> {
        for p in [desktop_path()?, mime_path()?] {
            match std::fs::remove_file(&p) { Ok(()) => {} Err(e) if e.kind() == std::io::ErrorKind::NotFound => {} Err(e) => return Err(AssocError::System(e.to_string())) }
        }
        let dh = data_home()?;
        run("update-mime-database", &[&dh.join("mime").to_string_lossy()], false)?;
        run("update-desktop-database", &[&dh.join("applications").to_string_lossy()], false)?;
        Ok(())
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod imp {
    use super::*;
    pub fn supported() -> bool { false }
    pub fn status() -> Status { Status::Unsupported }
    pub fn link() -> Result<(), AssocError> { Err(AssocError::Unsupported) }
    pub fn unlink() -> Result<(), AssocError> { Err(AssocError::Unsupported) }
}

/// Can the association be offered on this system?
pub fn supported() -> bool { imp::supported() }
/// current state (asks the system; for display better `cached_status`).
pub fn status() -> Status { imp::status() }
/// set up the association for the currently running file.
pub fn link() -> Result<(), AssocError> { let r = imp::link(); refresh(); r }
/// remove the association.
pub fn unlink() -> Result<(), AssocError> { let r = imp::unlink(); refresh(); r }

static CACHE: std::sync::Mutex<Option<Status>> = std::sync::Mutex::new(None);

/// state for the UI: the system is asked only on the first call and after `refresh`/`link`/`unlink`.
pub fn cached_status() -> Status {
    let mut g = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    g.get_or_insert_with(status).clone()
}
/// discard the remembered state (the next call of `cached_status` asks again).
pub fn refresh() { *CACHE.lock().unwrap_or_else(|e| e.into_inner()) = None; }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_pfad_pruefung() {
        assert_eq!(check_windows_exe(r"C:\Users\Alice\Patchtable\patchtable.exe").unwrap(), r"C:\Users\Alice\Patchtable\patchtable.exe");
        assert_eq!(check_windows_exe(r"\\?\E:\Tools\patchtable.exe").unwrap(), r"E:\Tools\patchtable.exe", "verbatim-Präfix wird entfernt");
        assert_eq!(check_windows_exe("D:/Musik/pt.exe").unwrap(), r"D:\Musik\pt.exe", "Schrägstriche werden Rückstriche");
        for bad in ["", "patchtable.exe", r"\\server\share\pt.exe", "C:\\a\"b.exe", "C:\\a%PATH%\\p.exe", "C:\\a\nb.exe", "C:\\a\0b.exe", "/usr/bin/pt"] {
            assert_eq!(check_windows_exe(bad), Err(AssocError::UnsafePath), "{bad:?}");
        }
        assert_eq!(check_windows_exe(&format!("C:\\{}", "a".repeat(1100))), Err(AssocError::UnsafePath), "zu lang");
    }

    #[test]
    fn windows_eintraege() {
        let v = windows_values(r"C:\Program Files\Patchtable\patchtable.exe").unwrap();
        let find = |key: &str, name: Option<&str>| v.iter().find(|x| x.key == key && x.name == name).map(|x| x.data.clone());
        assert_eq!(find(".ptbl", None).as_deref(), Some("Patchtable.Table"));
        assert_eq!(find(".ptable", Some("Content Type")).as_deref(), Some("application/x-patchtable"));
        assert_eq!(find(r"Patchtable.Table\shell\open\command", None).as_deref(), Some(r#""C:\Program Files\Patchtable\patchtable.exe" "%1""#));
        assert_eq!(find(r"Patchtable.Table\DefaultIcon", None).as_deref(), Some(r#""C:\Program Files\Patchtable\patchtable.exe",0"#));
        assert!(!v.iter().any(|x| x.key.starts_with("patchtable")), "kein Adressschema mehr");
        // everything stays under the known roots (so that "Remove" finds everything)
        for x in &v { assert!(WINDOWS_KEYS.iter().any(|k| x.key == *k || x.key.starts_with(&format!("{k}\\"))), "{}", x.key); }
        assert_eq!(windows_values("C:\\x\".exe"), Err(AssocError::UnsafePath));
    }

    #[test]
    fn startbefehl_lesen() {
        assert_eq!(exe_from_command(r#""C:\a b\patchtable.exe" "%1""#).as_deref(), Some(r"C:\a b\patchtable.exe"));
        assert_eq!(exe_from_command(r#"C:\a\patchtable.exe %1"#).as_deref(), Some(r"C:\a\patchtable.exe"));
        assert_eq!(exe_from_command("  ").as_deref(), None);
        assert_eq!(exe_from_command(r#""" "%1""#).as_deref(), None);
    }

    #[test]
    fn reg_ausgabe_lesen() {
        let en = "\r\nHKEY_CURRENT_USER\\Software\\Classes\\patchtable\\shell\\open\\command\r\n    (Default)    REG_SZ    \"C:\\x y\\patchtable.exe\" \"%1\"\r\n\r\n";
        let de = "\nHKEY_CURRENT_USER\\Software\\Classes\\patchtable\\shell\\open\\command\n    (Standard)    REG_SZ    \"C:\\p.exe\" \"%1\"\n";
        assert_eq!(parse_reg_default(en).as_deref(), Some(r#""C:\x y\patchtable.exe" "%1""#));
        assert_eq!(parse_reg_default(de).as_deref(), Some(r#""C:\p.exe" "%1""#), "auch auf deutschem Windows");
        assert_eq!(parse_reg_default("Fehler: Der angegebene Registrierungsschlüssel wurde nicht gefunden."), None);
    }

    #[test]
    fn windows_zustand() {
        let me = r"C:\Tools\patchtable.exe";
        assert_eq!(windows_status(None, me), Status::NotLinked);
        assert_eq!(windows_status(Some(r#""C:\Tools\patchtable.exe" "%1""#), me), Status::Linked);
        assert_eq!(windows_status(Some(r#""c:\tools\PATCHTABLE.EXE" "%1""#), me), Status::Linked, "Groß-/Kleinschreibung egal");
        assert_eq!(windows_status(Some(r#""C:\Alt\patchtable.exe" "%1""#), me), Status::OtherLocation(r"C:\Alt\patchtable.exe".into()));
    }

    #[test]
    fn linux_pfade_und_datei() {
        assert_eq!(linux_data_home(Some("/data"), Some("/home/l")), Some(PathBuf::from("/data")));
        assert_eq!(linux_data_home(None, Some("/home/l")), Some(PathBuf::from("/home/l/.local/share")));
        assert_eq!(linux_data_home(Some("relativ"), Some("/home/l")), Some(PathBuf::from("/home/l/.local/share")), "relatives XDG_DATA_HOME wird ignoriert");
        assert_eq!(linux_data_home(None, Some("home")), None);
        assert_eq!(linux_data_home(None, None), None);
        let d = desktop_entry("/home/l/mein ordner/patchtable").unwrap();
        assert!(d.contains("Exec=\"/home/l/mein ordner/patchtable\" %U\n"), "{d}");
        assert!(d.contains("MimeType=application/x-patchtable;\n") && !d.contains("x-scheme-handler"));
        assert!(d.starts_with("[Desktop Entry]\n"));
        assert_eq!(exe_from_desktop(&d).as_deref(), Some("/home/l/mein ordner/patchtable"));
        for bad in ["relativ/pt", "/a\"b", "/a`b", "/a$b", "/a\\b", "/a%Fb", "/a\nb", "/a'b", ""] {
            assert_eq!(desktop_entry(bad), Err(AssocError::UnsafePath), "{bad:?}");
        }
    }

    #[test]
    fn linux_zustand() {
        let d = desktop_entry("/opt/pt/patchtable").unwrap();
        assert_eq!(linux_status(None, "/opt/pt/patchtable"), Status::NotLinked);
        assert_eq!(linux_status(Some(&d), "/opt/pt/patchtable"), Status::Linked);
        assert_eq!(linux_status(Some(&d), "/neu/patchtable"), Status::OtherLocation("/opt/pt/patchtable".into()));
        assert_eq!(linux_status(Some("Name=X\n"), "/opt/pt/patchtable"), Status::NotLinked);
    }

    #[test]
    fn mime_beschreibung_ist_die_der_pakete() {
        assert!(LINUX_MIME_XML.contains("application/x-patchtable") && LINUX_MIME_XML.contains("*.ptbl"));
    }

    #[test]
    fn zwischenspeicher_wird_geleert() {
        refresh();
        let a = cached_status();
        assert_eq!(a, cached_status());
        refresh();
        assert!(matches!(cached_status(), Status::Unsupported | Status::NotLinked | Status::Linked | Status::OtherLocation(_)));
    }
}
