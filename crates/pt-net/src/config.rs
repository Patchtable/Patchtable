//! Default paths per platform (own logic, like the `dirs` package but without the dependency) and the network settings.
//!
//! | | Konfiguration | Daten | Zwischenspeicher |
//! |---|---|---|---|
//! | Linux | `$XDG_CONFIG_HOME/patchtable` (`~/.config/patchtable`) | `$XDG_DATA_HOME/patchtable` (`~/.local/share/patchtable`) | `$XDG_CACHE_HOME/patchtable` (`~/.cache/patchtable`) |
//! | macOS | `~/Library/Application Support/Patchtable/config` | `~/Library/Application Support/Patchtable/data` | `~/Library/Caches/Patchtable` |
//! | Windows | `%APPDATA%\Patchtable` | `%LOCALAPPDATA%\Patchtable\data` | `%LOCALAPPDATA%\Patchtable\cache` |
//!
//! `PATCHTABLE_HOME=<folder>` switches to portable operation (`config/`, `data/`, `cache/` under the folder).
use crate::error::{NetError, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const APP_DIR_NAME_UNIX: &str = "patchtable";
pub const APP_DIR_NAME_CAP: &str = "Patchtable";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Platform {
    Windows,
    Linux,
    MacOs,
}

impl Platform {
    pub fn current() -> Platform {
        if cfg!(target_os = "windows") {
            Platform::Windows
        } else if cfg!(target_os = "macos") {
            Platform::MacOs
        } else {
            Platform::Linux
        }
    }
    /// identifier as the website knows it (`windows`, `linux`, `macos`).
    pub fn as_str(&self) -> &'static str {
        match self {
            Platform::Windows => "windows",
            Platform::Linux => "linux",
            Platform::MacOs => "macos",
        }
    }
    pub fn parse(s: &str) -> Option<Platform> {
        match s.to_ascii_lowercase().as_str() {
            "windows" | "win" | "win32" => Some(Platform::Windows),
            "linux" => Some(Platform::Linux),
            "macos" | "mac" | "darwin" | "osx" => Some(Platform::MacOs),
            _ => None,
        }
    }
    /// processor architecture as on the download page: `x86_64`, `aarch64`.
    pub fn arch() -> &'static str {
        if cfg!(target_arch = "aarch64") {
            "aarch64"
        } else if cfg!(target_arch = "x86_64") {
            "x86_64"
        } else if cfg!(target_arch = "x86") {
            "x86"
        } else {
            std::env::consts::ARCH
        }
    }
}

/// The three folders of the app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppDirs {
    pub config: PathBuf,
    pub data: PathBuf,
    pub cache: PathBuf,
}

impl AppDirs {
    /// From the real environment (current platform).
    pub fn detect() -> Result<AppDirs> {
        Self::resolve(Platform::current(), &|k| std::env::var(k).ok())
    }

    /// Like `detect`, but with its own environment and platform (for tests and the type check of the other platforms).
    pub fn resolve(platform: Platform, env: &dyn Fn(&str) -> Option<String>) -> Result<AppDirs> {
        let get = |k: &str| env(k).filter(|v| !v.trim().is_empty());
        if let Some(home) = get("PATCHTABLE_HOME") {
            return Ok(Self::portable(Path::new(&home)));
        }
        let missing = |what: &str| NetError::Config(format!("{what} ist nicht gesetzt – Ordner der App nicht bestimmbar (PATCHTABLE_HOME setzen)"));
        match platform {
            Platform::Linux => {
                let home = get("HOME");
                let under = |var: &str, rel: &str| -> Result<PathBuf> {
                    match get(var) {
                        Some(v) if unix_absolute(&v) => Ok(PathBuf::from(v).join(APP_DIR_NAME_UNIX)),
                        _ => home.as_ref().map(|h| PathBuf::from(h).join(rel).join(APP_DIR_NAME_UNIX)).ok_or_else(|| missing("HOME")),
                    }
                };
                Ok(AppDirs { config: under("XDG_CONFIG_HOME", ".config")?, data: under("XDG_DATA_HOME", ".local/share")?, cache: under("XDG_CACHE_HOME", ".cache")? })
            }
            Platform::MacOs => {
                let home = get("HOME").ok_or_else(|| missing("HOME"))?;
                let support = PathBuf::from(&home).join("Library/Application Support").join(APP_DIR_NAME_CAP);
                Ok(AppDirs { config: support.join("config"), data: support.join("data"), cache: PathBuf::from(&home).join("Library/Caches").join(APP_DIR_NAME_CAP) })
            }
            Platform::Windows => {
                let roaming = get("APPDATA").map(PathBuf::from).or_else(|| get("USERPROFILE").map(|u| PathBuf::from(u).join("AppData").join("Roaming"))).ok_or_else(|| missing("APPDATA"))?;
                let local = get("LOCALAPPDATA").map(PathBuf::from).or_else(|| get("USERPROFILE").map(|u| PathBuf::from(u).join("AppData").join("Local"))).ok_or_else(|| missing("LOCALAPPDATA"))?;
                let l = local.join(APP_DIR_NAME_CAP);
                Ok(AppDirs { config: roaming.join(APP_DIR_NAME_CAP), data: l.join("data"), cache: l.join("cache") })
            }
        }
    }

    /// portable operation: everything under one folder.
    pub fn portable(root: &Path) -> AppDirs {
        AppDirs { config: root.join("config"), data: root.join("data"), cache: root.join("cache") }
    }

    /// Vorgemerkte Updates.
    pub fn update_dir(&self) -> PathBuf {
        self.cache.join("updates")
    }
    pub fn ensure(&self) -> Result<()> {
        for d in [&self.config, &self.data, &self.cache] {
            std::fs::create_dir_all(d)?;
        }
        Ok(())
    }
}

/// the user's documents folder (default for "Save tables"). Windows: `%USERPROFILE%\Documents` (redirected folders are only known to the interface).
pub fn documents_dir(platform: Platform, env: &dyn Fn(&str) -> Option<String>) -> Option<PathBuf> {
    let get = |k: &str| env(k).filter(|v| !v.trim().is_empty());
    match platform {
        Platform::Windows => get("USERPROFILE").map(|u| PathBuf::from(u).join("Documents")),
        Platform::MacOs => get("HOME").map(|h| PathBuf::from(h).join("Documents")),
        Platform::Linux => {
            let home = get("HOME")?;
            let cfg = get("XDG_CONFIG_HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(&home).join(".config"));
            if let Ok(text) = std::fs::read_to_string(cfg.join("user-dirs.dirs")) {
                if let Some(p) = parse_xdg_documents(&text, &home) {
                    return Some(p);
                }
            }
            Some(PathBuf::from(home).join("Documents"))
        }
    }
}

/// absolute path by Unix rules (starts with `/`). The XDG folders apply only on Linux; `Path::is_absolute` would on Windows
/// reject `/x/cfg` (no drive letter) and make the tests fail there wrongly.
fn unix_absolute(p: &str) -> bool { p.starts_with('/') }

/// reads `XDG_DOCUMENTS_DIR="$HOME/Dokumente"` from `user-dirs.dirs`.
pub fn parse_xdg_documents(text: &str, home: &str) -> Option<PathBuf> {
    for line in text.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("XDG_DOCUMENTS_DIR=") {
            let v = rest.trim().trim_matches('"');
            let v = v.replace("$HOME", home);
            if unix_absolute(&v) {
                return Some(PathBuf::from(v));
            }
        }
    }
    None
}

/// timeouts and language of the few network accesses (update check at GitHub).
#[derive(Debug, Clone, PartialEq)]
pub struct NetConfig {
    pub connect_timeout_secs: u64,
    pub timeout_secs: u64,
    /// language of the messages: `de` or `en`.
    pub language: String,
}

impl Default for NetConfig {
    fn default() -> Self {
        NetConfig { connect_timeout_secs: 8, timeout_secs: 30, language: "de".to_string() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn env_of(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let m: HashMap<String, String> = pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        move |k| m.get(k).cloned()
    }

    #[test]
    fn linux_xdg_und_vorgaben() {
        let d = AppDirs::resolve(Platform::Linux, &env_of(&[("HOME", "/home/user")])).unwrap();
        assert_eq!(d.config, PathBuf::from("/home/user/.config/patchtable"));
        assert_eq!(d.data, PathBuf::from("/home/user/.local/share/patchtable"));
        assert_eq!(d.cache, PathBuf::from("/home/user/.cache/patchtable"));
        let d = AppDirs::resolve(Platform::Linux, &env_of(&[("HOME", "/h"), ("XDG_CONFIG_HOME", "/x/cfg"), ("XDG_DATA_HOME", "relativ"), ("XDG_CACHE_HOME", "/x/cache")])).unwrap();
        assert_eq!(d.config, PathBuf::from("/x/cfg/patchtable"));
        assert_eq!(d.data, PathBuf::from("/h/.local/share/patchtable"), "relative XDG-Werte sind ungültig");
        assert_eq!(d.cache, PathBuf::from("/x/cache/patchtable"));
    }

    #[test]
    fn macos_und_windows() {
        let d = AppDirs::resolve(Platform::MacOs, &env_of(&[("HOME", "/Users/l")])).unwrap();
        assert_eq!(d.config, PathBuf::from("/Users/l/Library/Application Support/Patchtable/config"));
        assert_eq!(d.cache, PathBuf::from("/Users/l/Library/Caches/Patchtable"));
        let d = AppDirs::resolve(Platform::Windows, &env_of(&[("APPDATA", "C:\\Users\\l\\AppData\\Roaming"), ("LOCALAPPDATA", "C:\\Users\\l\\AppData\\Local")])).unwrap();
        assert!(d.config.ends_with("Patchtable"));
        assert!(d.data.ends_with("data") && d.cache.ends_with("cache"));
        let d = AppDirs::resolve(Platform::Windows, &env_of(&[("USERPROFILE", "C:\\Users\\l")])).unwrap();
        assert!(d.config.to_string_lossy().contains("Roaming"));
    }

    #[test]
    fn tragbar_und_fehlende_umgebung() {
        let d = AppDirs::resolve(Platform::Linux, &env_of(&[("PATCHTABLE_HOME", "/opt/pt")])).unwrap();
        assert_eq!(d.config, PathBuf::from("/opt/pt/config"));
        assert!(AppDirs::resolve(Platform::Linux, &env_of(&[])).is_err());
        assert!(AppDirs::resolve(Platform::MacOs, &env_of(&[])).is_err());
        assert!(AppDirs::resolve(Platform::Windows, &env_of(&[])).is_err());
    }

    #[test]
    fn xdg_dokumente() {
        let t = "# Kommentar\nXDG_DESKTOP_DIR=\"$HOME/Desktop\"\nXDG_DOCUMENTS_DIR=\"$HOME/Dokumente\"\n";
        assert_eq!(parse_xdg_documents(t, "/home/l"), Some(PathBuf::from("/home/l/Dokumente")));
        assert_eq!(parse_xdg_documents("XDG_DOCUMENTS_DIR=\"rel\"", "/h"), None);
    }

    #[test]
    fn plattform_kennungen() {
        assert_eq!(Platform::parse("Darwin"), Some(Platform::MacOs));
        assert_eq!(Platform::Windows.as_str(), "windows");
        assert!(Platform::parse("amiga").is_none());
    }
}
