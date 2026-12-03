//! Version check and verified download of a new version – **always through the latest GitHub release** of the project
//! (`release_source`): manifest `releases.json` from the release, files under `releases/download/v<version>/<name>`.
//!
//! **Security:** that a file is genuine is proven not by GitHub (nor by the checksum, which comes from the same release),
//! but by an **Ed25519 signature** per file (`DownloadFile::sig`), created offline when publishing and checked against the public
//! keys compiled into the app (`update_keys`). The signature covers version, platform, architecture, name, SHA-256
//! and size – a taken-over GitHub account can neither pass off an old file as a new one nor swap hash or size.
//! Without an entered key nothing is downloaded. The app builds download addresses itself from repository, version and file name;
//! a `url` field in the manifest is never used. Only `github.com` and the GitHub delivery servers (HTTPS) are allowed.
//! Replacing the executable is handled by `pt-app` (`selfupdate`); see `docs/SICHERHEIT.md`.
use crate::http::NetClient;
use crate::manifest::{DownloadFile, ReleaseInfo, Releases};
use crate::release_source as rs;
use crate::config::Platform;
use crate::error::{NetError, Result};
use base64::Engine;
use sha2::{Digest, Sha256};
use std::cmp::Ordering;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering as AtomicOrdering};
use std::time::Duration;

pub fn sha256_hex(data: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(data);
    hex(&h.finalize())
}

pub fn sha256_file(path: &Path) -> Result<String> {
    let mut f = std::fs::File::open(path)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(hex(&h.finalize()))
}

fn hex(b: &[u8]) -> String {
    let mut s = String::with_capacity(b.len() * 2);
    for x in b {
        s.push_str(&format!("{x:02x}"));
    }
    s
}

/// version number `major.minor.patch[-prerelease]` (a leading `v` is allowed).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    pub pre: Option<String>,
}

impl Version {
    pub fn parse(s: &str) -> Option<Version> {
        let s = s.trim().trim_start_matches('v');
        let s = s.split('+').next()?; // build metadata does not count
        let (core, pre) = match s.split_once('-') {
            Some((c, p)) if !p.is_empty() => (c, Some(p.to_string())),
            Some(_) => return None,
            None => (s, None),
        };
        let mut it = core.split('.');
        let major = it.next()?.parse().ok()?;
        let minor = it.next().map(|x| x.parse().ok()).unwrap_or(Some(0))?;
        let patch = it.next().map(|x| x.parse().ok()).unwrap_or(Some(0))?;
        if it.next().is_some() {
            return None;
        }
        Some(Version { major, minor, patch, pre })
    }
    pub fn is_prerelease(&self) -> bool {
        self.pre.is_some()
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

impl Ord for Version {
    fn cmp(&self, o: &Self) -> Ordering {
        (self.major, self.minor, self.patch).cmp(&(o.major, o.minor, o.patch)).then_with(|| match (&self.pre, &o.pre) {
            (None, None) => Ordering::Equal,
            (None, Some(_)) => Ordering::Greater, // 1.0.0 > 1.0.0-beta
            (Some(_), None) => Ordering::Less,
            (Some(a), Some(b)) => cmp_pre(a, b),
        })
    }
}

fn cmp_pre(a: &str, b: &str) -> Ordering {
    let (mut x, mut y) = (a.split('.'), b.split('.'));
    loop {
        match (x.next(), y.next()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(p), Some(q)) => {
                let o = match (p.parse::<u64>(), q.parse::<u64>()) {
                    (Ok(m), Ok(n)) => m.cmp(&n),
                    (Ok(_), Err(_)) => Ordering::Less,
                    (Err(_), Ok(_)) => Ordering::Greater,
                    (Err(_), Err(_)) => p.cmp(q),
                };
                if o != Ordering::Equal {
                    return o;
                }
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct UpdateInfo {
    pub current: String,
    pub latest: String,
    /// There is a newer version **with a file for this platform**.
    pub available: bool,
    /// The running version is older than the minimum version demanded by the server (e.g. because of a changed interface).
    pub required: bool,
    pub date: String,
    pub notes: String,
    pub file: Option<DownloadFile>,
    /// the single executable of this version (portable exe) with which the app can replace itself – see [`pick_portable`].
    /// `None` if the version offers only archives or installers for this platform.
    pub portable: Option<DownloadFile>,
}

/// where manifest and files come from
#[derive(Debug, Clone)]
enum Source {
    /// Latest release of this GitHub repository (`owner/name`)
    Github(String),
    /// local development server (loopback only; for tests)
    Dev(url::Url),
    /// No repository configured (`release_source::RELEASE_REPO` is empty)
    None,
}

pub struct UpdateChecker<'a> {
    client: &'a NetClient,
    pub include_prerelease: bool,
    source: Source,
}

impl<'a> UpdateChecker<'a> {
    /// the source is the compiled-in GitHub repository (`release_source::RELEASE_REPO`). If none is entered, `check` and
    /// `download` report a configuration error (see [`is_configured`](Self::is_configured)).
    pub fn new(client: &'a NetClient) -> Self {
        UpdateChecker { client, include_prerelease: false, source: rs::repo().map(|r| Source::Github(r.to_string())).unwrap_or(Source::None) }
    }

    /// own GitHub repository (`owner/name`), e.g. for tests of the selection or a fork.
    pub fn with_repo(client: &'a NetClient, repo: &str) -> Result<Self> {
        if !rs::valid_repo(repo) {
            return Err(NetError::Config("GitHub-Repository ungültig (erwartet Besitzer/Name)".into()));
        }
        Ok(UpdateChecker { client, include_prerelease: false, source: Source::Github(repo.to_string()) })
    }

    /// local development server instead of GitHub: `<base>/releases.json`, files under `<base>/<name>`. `base` must be `localhost`,
    /// `127.0.0.1` or `[::1]` – a remote address is rejected.
    pub fn with_dev_base(client: &'a NetClient, base: &str) -> Result<Self> {
        let mut u = url::Url::parse(base).map_err(|e| NetError::Config(e.to_string()))?;
        if !rs::is_loopback(&u) {
            return Err(NetError::Config("Entwicklungsquelle muss localhost sein".into()));
        }
        if !u.path().ends_with('/') {
            u.set_path(&format!("{}/", u.path()));
        }
        Ok(UpdateChecker { client, include_prerelease: false, source: Source::Dev(u) })
    }

    /// Is a source entered? (`false`: no GitHub repository is stored in this program version.)
    pub fn is_configured(&self) -> bool {
        !matches!(self.source, Source::None)
    }

    fn no_source() -> NetError {
        NetError::Config("Updates sind in dieser Fassung nicht eingerichtet (kein GitHub-Repository eingetragen: release_source::RELEASE_REPO).".into())
    }

    /// asks for the latest GitHub release. `current` is the running version (e.g. `env!("CARGO_PKG_VERSION")`).
    pub fn check(&self, current: &str, platform: Platform, arch: &str) -> Result<UpdateInfo> {
        let cfg = self.client.config();
        let (connect, read) = (Duration::from_secs(cfg.connect_timeout_secs), Duration::from_secs(cfg.timeout_secs));
        let ua = self.client.user_agent().to_string();
        let rel = match &self.source {
            Source::Github(repo) => rs::fetch(repo, &cfg.language, connect, read, &ua)?,
            Source::Dev(base) => rs::fetch_dev(base, &cfg.language, connect, read, &ua)?,
            Source::None => return Err(Self::no_source()),
        };
        Self::evaluate_with(&rel, current, platform, arch, self.include_prerelease, PackageKind::detect())
    }

    /// the actual selection (without network, so that it can be tested) for the default package kind (archive/installer).
    pub fn evaluate(rel: &Releases, current: &str, platform: Platform, arch: &str, include_pre: bool) -> Result<UpdateInfo> {
        Self::evaluate_with(rel, current, platform, arch, include_pre, PackageKind::Standard)
    }

    /// like [`evaluate`](Self::evaluate), but with the package kind of the running app: an AppImage is offered the new `.AppImage`, a Flatpak
    /// the new `.flatpak` (if the matching file is missing, the default choice applies). Such packages never replace themselves.
    pub fn evaluate_with(rel: &Releases, current: &str, platform: Platform, arch: &str, include_pre: bool, kind: PackageKind) -> Result<UpdateInfo> {
        let cur = Version::parse(current).ok_or_else(|| NetError::Config(format!("eigene Version „{current}“ ist keine Versionsnummer")))?;
        let mut all: Vec<&ReleaseInfo> = rel.releases.iter().collect();
        if let Some(l) = &rel.latest {
            if !all.iter().any(|r| r.version == l.version) {
                all.push(l);
            }
        }
        let mut best: Option<(Version, &ReleaseInfo, &DownloadFile)> = None;
        for r in all {
            let Some(v) = Version::parse(&r.version) else { continue };
            if v.is_prerelease() && !include_pre {
                continue;
            }
            let Some(f) = pick_file_kind(&r.files, platform, arch, kind) else { continue };
            if best.as_ref().map(|(bv, _, _)| &v > bv).unwrap_or(true) {
                best = Some((v, r, f));
            }
        }
        let required = rel.min_app_version.as_deref().and_then(Version::parse).map(|m| cur < m).unwrap_or(false);
        Ok(match best {
            Some((v, r, f)) if v > cur => UpdateInfo { current: current.into(), latest: r.version.clone(), available: true, required, date: r.date.clone(), notes: r.notes.clone(), file: Some(f.clone()), portable: if kind == PackageKind::Standard { pick_portable(&r.files, platform, arch).cloned() } else { None } },
            Some((_, r, _)) => UpdateInfo { current: current.into(), latest: r.version.clone(), available: false, required, date: r.date.clone(), notes: r.notes.clone(), file: None, portable: None },
            None => UpdateInfo { current: current.into(), latest: current.into(), available: false, required, date: String::new(), notes: String::new(), file: None, portable: None },
        })
    }

    /// load the file (from GitHub only), check **signature** (Ed25519), SHA-256 and size, only then put it under the final
    /// name. `version` is the version from the manifest (`UpdateInfo::latest`); it is part of the signature and must be newer
    /// than the running one. `progress(loaded, total)`; `cancel` aborts. Returns: path of the finished file.
    pub fn download(&self, version: &str, file: &DownloadFile, dest_dir: &Path, cancel: &AtomicBool, progress: impl FnMut(u64, u64)) -> Result<PathBuf> {
        let keys = crate::update_keys::keys().map_err(NetError::Signature)?;
        self.download_with_keys(&keys, version, env!("CARGO_PKG_VERSION"), file, dest_dir, cancel, progress)
    }

    /// like [`download`](Self::download) with freely selectable keys and running version (for tests).
    #[allow(clippy::too_many_arguments)]
    pub fn download_with_keys(&self, keys: &[[u8; 32]], version: &str, current: &str, file: &DownloadFile, dest_dir: &Path, cancel: &AtomicBool, mut progress: impl FnMut(u64, u64)) -> Result<PathBuf> {
        let name = vet_file(keys, version, current, file)?;
        // the app builds the address itself (repository + version + checked file name); `file.url` from the manifest does not count.
        let (abs, loopback_ok) = match &self.source {
            Source::Github(repo) => (rs::file_url(repo, version, &name), false),
            Source::Dev(base) => (rs::dev_file_url(base, &name), true),
            Source::None => return Err(Self::no_source()),
        };
        let cfg = self.client.config();
        std::fs::create_dir_all(dest_dir)?;
        let final_path = dest_dir.join(&name);
        let part = dest_dir.join(format!("{name}.part"));
        let agent = ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(cfg.connect_timeout_secs)).timeout_read(Duration::from_secs(cfg.timeout_secs)).redirects(0).user_agent(self.client.user_agent()).build();
        // redirects (GitHub redirects to its delivery server) are followed by hand by `get_following`, which checks every target
        let resp = rs::get_following(&agent, &abs, loopback_ok)?;
        let declared: u64 = resp.header("Content-Length").and_then(|v| v.parse().ok()).unwrap_or(file.bytes);
        let cap = file.bytes.max(declared).max(1).saturating_add(1024);
        if file.bytes > 0 && declared > file.bytes.saturating_add(1024) {
            return Err(NetError::BadResponse("Dateigröße weicht vom Manifest ab".into()));
        }
        let mut reader = resp.into_reader();
        // always create `.part` anew (a symlink planted beforehand is not followed)
        let _ = std::fs::remove_file(&part);
        let mut out = std::fs::OpenOptions::new().write(true).create_new(true).open(&part)?;
        let mut h = Sha256::new();
        let mut buf = vec![0u8; 64 * 1024];
        let mut total = 0u64;
        let res: Result<()> = (|| {
            loop {
                if cancel.load(AtomicOrdering::Relaxed) {
                    return Err(NetError::Cancelled);
                }
                let n = reader.read(&mut buf).map_err(|e| NetError::Offline(e.to_string()))?;
                if n == 0 {
                    break;
                }
                total += n as u64;
                if total > cap {
                    return Err(NetError::BadResponse("Download ist größer als im Manifest angegeben".into()));
                }
                h.update(&buf[..n]);
                out.write_all(&buf[..n])?;
                progress(total, file.bytes.max(declared));
            }
            out.flush()?;
            Ok(())
        })();
        drop(out);
        if let Err(e) = res {
            let _ = std::fs::remove_file(&part);
            return Err(e);
        }
        if !hex(&h.finalize()).eq_ignore_ascii_case(&file.sha256) || (file.bytes > 0 && total != file.bytes) {
            let _ = std::fs::remove_file(&part);
            return Err(NetError::ChecksumMismatch);
        }
        std::fs::rename(&part, &final_path)?;
        Ok(final_path)
    }
}

/// the bytes that are signed (contract with `tools/sign-release.js` of the website; no line break at the end).
pub fn signed_message(version: &str, f: &DownloadFile) -> Vec<u8> {
    format!("patchtable-update-v1\n{}\n{}\n{}\n{}\n{}\n{}", version, f.platform, f.arch, f.name, f.sha256.to_ascii_lowercase(), f.bytes).into_bytes()
}

/// check the signature of the file against the compiled-in keys.
pub fn verify_file_signature(version: &str, f: &DownloadFile) -> Result<()> {
    let keys = crate::update_keys::keys().map_err(NetError::Signature)?;
    verify_with_keys(&keys, version, f)
}

/// like [`verify_file_signature`], but with freely selectable keys (for tests).
pub fn verify_with_keys(keys: &[[u8; 32]], version: &str, f: &DownloadFile) -> Result<()> {
    use ring::signature::{UnparsedPublicKey, ED25519};
    if keys.is_empty() {
        return Err(NetError::Signature("in dieser Programmfassung ist kein Update-Schlüssel eingetragen (no update key configured)".into()));
    }
    if f.sig.trim().is_empty() {
        return Err(NetError::Signature("der Server liefert keine Signatur (no signature)".into()));
    }
    let raw = base64::engine::general_purpose::STANDARD.decode(f.sig.trim()).map_err(|_| NetError::Signature("Signatur ist kein Base64".into()))?;
    if raw.len() != 64 {
        return Err(NetError::Signature("Signatur hat nicht 64 Byte".into()));
    }
    let msg = signed_message(version, f);
    for k in keys {
        if UnparsedPublicKey::new(&ED25519, k).verify(&msg, &raw).is_ok() {
            return Ok(());
        }
    }
    Err(NetError::Signature("stimmt mit keinem bekannten Schlüssel überein (no matching key)".into()))
}

/// everything that must be settled before the first byte of the download: version really newer than the running one (no downgrade),
/// file name harmless, hash well-formed and signature valid.
pub fn vet_file(keys: &[[u8; 32]], version: &str, current: &str, f: &DownloadFile) -> Result<String> {
    let (Some(v), Some(c)) = (Version::parse(version), Version::parse(current)) else {
        return Err(NetError::BadResponse("Versionsnummer des Updates ist ungültig".into()));
    };
    if v <= c {
        return Err(NetError::BadResponse("Das Update ist nicht neuer als die laufende Fassung – abgelehnt.".into()));
    }
    let name = safe_file_name(&f.name).ok_or_else(|| NetError::BadResponse("Dateiname im Manifest ungültig".into()))?;
    if f.sha256.len() != 64 || !f.sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(NetError::BadResponse("Prüfsumme im Manifest fehlt oder ist ungültig".into()));
    }
    verify_with_keys(keys, version, f)?;
    Ok(name)
}

/// As which package does the app run? Determines which Linux file the "New version" notice offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackageKind {
    /// single file, archive, `.deb`/`.rpm` or another system package
    Standard,
    /// `….AppImage` (the environment sets `APPIMAGE`)
    AppImage,
    /// Flatpak (the environment sets `FLATPAK_ID`, in the sandbox there is `/.flatpak-info`)
    Flatpak,
}

impl PackageKind {
    /// from the two features of the environment (testable without changing the environment). A Flatpak wins if both apply.
    pub fn from_flags(appimage: bool, flatpak: bool) -> PackageKind {
        if flatpak { PackageKind::Flatpak } else if appimage { PackageKind::AppImage } else { PackageKind::Standard }
    }
    /// detects the package kind of the running app. Linux only; otherwise always [`PackageKind::Standard`].
    pub fn detect() -> PackageKind {
        if !cfg!(target_os = "linux") { return PackageKind::Standard; }
        let appimage = std::env::var_os("APPIMAGE").is_some_and(|v| !v.is_empty());
        let flatpak = std::env::var_os("FLATPAK_ID").is_some_and(|v| !v.is_empty()) || std::path::Path::new("/.flatpak-info").exists();
        Self::from_flags(appimage, flatpak)
    }
}

/// like [`pick_file`], but an AppImage prefers the `.AppImage` and a Flatpak the `.flatpak` of the same architecture.
/// If the matching file does not exist, the default choice stays (on Linux the archive).
pub fn pick_file_kind<'a>(files: &'a [DownloadFile], platform: Platform, arch: &str, kind: PackageKind) -> Option<&'a DownloadFile> {
    let ext = match (platform, kind) {
        (Platform::Linux, PackageKind::AppImage) => Some(".appimage"),
        (Platform::Linux, PackageKind::Flatpak) => Some(".flatpak"),
        _ => None,
    };
    if let Some(ext) = ext {
        let p = platform.as_str();
        if let Some(f) = files.iter().find(|f| f.platform == p && f.arch == arch && f.name.to_ascii_lowercase().ends_with(ext)) {
            return Some(f);
        }
    }
    pick_file(files, platform, arch)
}

fn pick_file<'a>(files: &'a [DownloadFile], platform: Platform, arch: &str) -> Option<&'a DownloadFile> {
    let p = platform.as_str();
    // On Linux there are several files per architecture (.deb, .rpm, Arch package, tar.gz). The app does not know the distribution
    // and installs nothing itself; it offers the archive with install.sh, which runs on every distribution.
    let best = |cands: Vec<&'a DownloadFile>| -> Option<&'a DownloadFile> { cands.iter().copied().find(|f| f.name.ends_with(".tar.gz")).or_else(|| cands.first().copied()) };
    best(files.iter().filter(|f| f.platform == p && f.arch == arch).collect()).or_else(|| best(files.iter().filter(|f| f.platform == p && (f.arch.is_empty() || f.arch == "universal")).collect()))
}

/// the file with which the app may replace itself: **a single executable** (no archive, no installer).
/// Windows: `….exe`, as long as `setup`/`install` is not in the name; Linux: `….bin` or a name that ends in `-portable`.
/// macOS: none (the signature of the app bundle would break), Android: update through the system route. Examples (matching the scheme
/// `patchtable-<version>-<platform>-<architecture>.<extension>` of the website): `patchtable-0.3.0-windows-x86_64.exe`,
/// `patchtable-0.3.0-linux-x86_64.bin`. The name is part of the Ed25519 signature, so it cannot redirect the selection.
pub fn pick_portable<'a>(files: &'a [DownloadFile], platform: Platform, arch: &str) -> Option<&'a DownloadFile> {
    let p = platform.as_str();
    let is_portable = |f: &DownloadFile| {
        let n = f.name.to_ascii_lowercase();
        match platform {
            Platform::Windows => n.ends_with(".exe") && !n.contains("setup") && !n.contains("install"),
            Platform::Linux => n.ends_with(".bin") || n.ends_with("-portable"),
            Platform::MacOs => false,
        }
    };
    files.iter().find(|f| f.platform == p && f.arch == arch && is_portable(f))
}

/// only harmless file names (letters, digits, `._-`), never with a path, never with a dot at the start or end
/// and never a reserved Windows device name (`NUL`, `CON.zip`, `COM1` …).
pub fn safe_file_name(n: &str) -> Option<String> {
    let ok = !n.is_empty() && n.len() <= 120 && !n.starts_with('.') && !n.ends_with('.') && n.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'));
    let stem = n.split('.').next().unwrap_or("").to_ascii_uppercase();
    let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL") || (stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")) && stem.as_bytes()[3].is_ascii_digit());
    (ok && !reserved).then(|| n.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rel(version: &str, files: &[(&str, &str)]) -> ReleaseInfo {
        ReleaseInfo { version: version.into(), date: "2026-11-21".into(), notes: format!("Notizen {version}"), files: files.iter().map(|(p, a)| DownloadFile { platform: (*p).into(), arch: (*a).into(), name: format!("pt-{version}-{p}-{a}.zip"), url: format!("/downloads/pt-{version}-{p}-{a}.zip"), sha256: "0".repeat(64), bytes: 10, sig: String::new() }).collect() }
    }

    fn df(platform: &str, arch: &str, name: &str) -> DownloadFile {
        DownloadFile { platform: platform.into(), arch: arch.into(), name: name.into(), url: format!("/downloads/{name}"), sha256: "0".repeat(64), bytes: 10, sig: String::new() }
    }

    #[test]
    fn einzeldatei_fuers_selbstupdate() {
        let files = vec![
            df("windows", "x86_64", "patchtable-0.3.0-windows-x86_64-setup.exe"),
            df("windows", "x86_64", "patchtable-0.3.0-windows-x86_64.zip"),
            df("windows", "x86_64", "patchtable-0.3.0-windows-x86_64.exe"),
            df("windows", "aarch64", "patchtable-0.3.0-windows-aarch64.exe"),
            df("linux", "x86_64", "patchtable-0.3.0-linux-x86_64.tar.gz"),
            df("linux", "x86_64", "patchtable-0.3.0-linux-x86_64.bin"),
            df("macos", "aarch64", "patchtable-0.3.0-macos-aarch64-portable.bin"),
        ];
        assert_eq!(pick_portable(&files, Platform::Windows, "x86_64").unwrap().name, "patchtable-0.3.0-windows-x86_64.exe");
        assert_eq!(pick_portable(&files, Platform::Windows, "aarch64").unwrap().arch, "aarch64");
        assert_eq!(pick_portable(&files, Platform::Linux, "x86_64").unwrap().name, "patchtable-0.3.0-linux-x86_64.bin");
        assert_eq!(pick_portable(&[df("linux", "x86_64", "patchtable-0.3.0-linux-x86_64-portable")], Platform::Linux, "x86_64").map(|f| f.name.as_str()), Some("patchtable-0.3.0-linux-x86_64-portable"));
        assert!(pick_portable(&files, Platform::Linux, "aarch64").is_none(), "falsche Architektur");
        assert!(pick_portable(&files, Platform::MacOs, "aarch64").is_none(), "macOS ersetzt sich nie selbst");
        // installers and archives are never the single file
        let nur_installer = vec![df("windows", "x86_64", "patchtable-0.3.0-windows-x86_64-setup.exe"), df("windows", "x86_64", "patchtable-0.3.0-Installer.exe"), df("windows", "x86_64", "patchtable-0.3.0-windows-x86_64.msi"), df("windows", "x86_64", "patchtable-0.3.0-portable.zip")];
        assert!(pick_portable(&nur_installer, Platform::Windows, "x86_64").is_none());
        // Linux: a package "portable.deb" does not count
        assert!(pick_portable(&[df("linux", "x86_64", "patchtable-portable.deb")], Platform::Linux, "x86_64").is_none());
    }

    #[test]
    fn auswahl_gibt_die_einzeldatei_der_neuesten_fassung_mit() {
        let mut r = rel("0.3.0", &[("windows", "x86_64")]);
        r.files.push(df("windows", "x86_64", "patchtable-0.3.0-windows-x86_64.exe"));
        let rels = Releases { latest: Some(r.clone()), releases: vec![r], min_app_version: None };
        let u = UpdateChecker::evaluate(&rels, "0.2.0", Platform::Windows, "x86_64", false).unwrap();
        assert!(u.available);
        assert_eq!(u.portable.as_ref().map(|f| f.name.as_str()), Some("patchtable-0.3.0-windows-x86_64.exe"));
        let gleich = UpdateChecker::evaluate(&rels, "0.3.0", Platform::Windows, "x86_64", false).unwrap();
        assert!(!gleich.available && gleich.portable.is_none());
        let nur_zip = Releases { latest: Some(rel("0.3.0", &[("windows", "x86_64")])), releases: vec![], min_app_version: None };
        assert!(UpdateChecker::evaluate(&nur_zip, "0.2.0", Platform::Windows, "x86_64", false).unwrap().portable.is_none());
    }

    #[test]
    fn versionen_vergleichen() {
        let v = |s: &str| Version::parse(s).unwrap();
        assert!(v("0.2.0") > v("0.1.9"));
        assert!(v("1.0.0") > v("1.0.0-beta.2"));
        assert!(v("1.0.0-beta.10") > v("1.0.0-beta.2"));
        assert!(v("1.0.0-beta") < v("1.0.0-beta.1"));
        assert!(v("1.0.0-alpha") < v("1.0.0-beta"));
        assert_eq!(v("v1.2"), v("1.2.0"));
        assert_eq!(v("1.2.3+build5"), v("1.2.3"));
        assert!(Version::parse("1.x").is_none());
        assert!(Version::parse("1.2.3.4").is_none());
        assert!(Version::parse("").is_none());
        assert!(Version::parse("1.0.0-").is_none());
    }

    #[test]
    fn neueste_mit_passender_datei() {
        let r = Releases {
            latest: None,
            min_app_version: None,
            releases: vec![rel("0.1.0", &[("linux", "x86_64"), ("windows", "x86_64")]), rel("0.2.0", &[("windows", "x86_64")]), rel("0.3.0-beta.1", &[("linux", "x86_64")])],
        };
        let u = UpdateChecker::evaluate(&r, "0.1.0", Platform::Linux, "x86_64", false).unwrap();
        assert!(!u.available, "0.2.0 hat keine Linux-Datei, die Vorabversion zählt nicht");
        let u = UpdateChecker::evaluate(&r, "0.1.0", Platform::Windows, "x86_64", false).unwrap();
        assert!(u.available);
        assert_eq!(u.latest, "0.2.0");
        assert!(u.file.is_some());
        let u = UpdateChecker::evaluate(&r, "0.1.0", Platform::Linux, "x86_64", true).unwrap();
        assert!(u.available && u.latest == "0.3.0-beta.1");
        let u = UpdateChecker::evaluate(&r, "0.2.0", Platform::Windows, "x86_64", false).unwrap();
        assert!(!u.available && u.file.is_none());
        let u = UpdateChecker::evaluate(&r, "0.1.0", Platform::MacOs, "aarch64", false).unwrap();
        assert!(!u.available);
    }

    #[test]
    fn pflicht_update_und_fehler() {
        let r = Releases { latest: Some(rel("1.0.0", &[("linux", "x86_64")])), releases: vec![], min_app_version: Some("0.5.0".into()) };
        let u = UpdateChecker::evaluate(&r, "0.4.0", Platform::Linux, "x86_64", false).unwrap();
        assert!(u.available && u.required);
        let u = UpdateChecker::evaluate(&r, "0.9.0", Platform::Linux, "x86_64", false).unwrap();
        assert!(u.available && !u.required);
        assert!(UpdateChecker::evaluate(&r, "kaputt", Platform::Linux, "x86_64", false).is_err());
    }

    #[test]
    fn dateinamen() {
        assert!(safe_file_name("patchtable-0.1.0-linux-x86_64.tar.gz").is_some());
        assert!(safe_file_name("../evil").is_none());
        assert!(safe_file_name("a/b").is_none());
        assert!(safe_file_name(".hidden").is_none());
        assert!(safe_file_name("").is_none());
        assert!(safe_file_name("a b").is_none());
        assert!(safe_file_name("NUL").is_none());
        assert!(safe_file_name("con.zip").is_none());
        assert!(safe_file_name("COM1.exe").is_none());
        assert!(safe_file_name("lpt9").is_none());
        assert!(safe_file_name("name.").is_none());
        assert!(safe_file_name("console.zip").is_some());
        assert!(safe_file_name("COM10.zip").is_some());
    }

    #[test]
    fn linux_bietet_das_archiv_an() {
        let f = |name: &str| DownloadFile { platform: "linux".into(), arch: "x86_64".into(), name: name.into(), url: format!("/d/{name}"), sha256: "0".repeat(64), bytes: 1, sig: String::new() };
        // order as on the website: the packages first, the archive last
        let files = vec![f("patchtable-0.2.0-linux-x86_64.deb"), f("patchtable-0.2.0-linux-x86_64.rpm"), f("patchtable-0.2.0-linux-x86_64.pkg.tar.zst"), f("patchtable-0.2.0-linux-x86_64.tar.gz")];
        assert_eq!(pick_file(&files, Platform::Linux, "x86_64").unwrap().name, "patchtable-0.2.0-linux-x86_64.tar.gz");
        // without an archive: the first matching file
        assert_eq!(pick_file(&files[..2], Platform::Linux, "x86_64").unwrap().name, "patchtable-0.2.0-linux-x86_64.deb");
        assert!(pick_file(&files, Platform::Linux, "aarch64").is_none());
    }

    #[test]
    fn appimage_und_flatpak_bekommen_ihre_eigene_datei() {
        let f = |arch: &str, name: &str| DownloadFile { platform: "linux".into(), arch: arch.into(), name: name.into(), url: format!("/d/{name}"), sha256: "0".repeat(64), bytes: 1, sig: String::new() };
        let files = vec![
            f("x86_64", "patchtable-0.2.0-linux-x86_64.deb"), f("x86_64", "patchtable-0.2.0-linux-x86_64.AppImage"), f("x86_64", "patchtable-0.2.0-linux-x86_64.flatpak"), f("x86_64", "patchtable-0.2.0-linux-x86_64.tar.gz"),
            f("aarch64", "patchtable-0.2.0-linux-aarch64.AppImage"), f("aarch64", "patchtable-0.2.0-linux-aarch64.tar.gz"),
        ];
        assert_eq!(pick_file_kind(&files, Platform::Linux, "x86_64", PackageKind::Standard).unwrap().name, "patchtable-0.2.0-linux-x86_64.tar.gz");
        assert_eq!(pick_file_kind(&files, Platform::Linux, "x86_64", PackageKind::AppImage).unwrap().name, "patchtable-0.2.0-linux-x86_64.AppImage");
        assert_eq!(pick_file_kind(&files, Platform::Linux, "x86_64", PackageKind::Flatpak).unwrap().name, "patchtable-0.2.0-linux-x86_64.flatpak");
        // the architecture stays decisive: no x86_64 AppImage for an ARM machine
        assert_eq!(pick_file_kind(&files, Platform::Linux, "aarch64", PackageKind::AppImage).unwrap().name, "patchtable-0.2.0-linux-aarch64.AppImage");
        // ARM without a Flatpak file: fall back to the archive of the same architecture
        assert_eq!(pick_file_kind(&files, Platform::Linux, "aarch64", PackageKind::Flatpak).unwrap().name, "patchtable-0.2.0-linux-aarch64.tar.gz");
        // only Linux knows the package kinds
        let win = vec![DownloadFile { platform: "windows".into(), arch: "x86_64".into(), name: "patchtable-0.2.0-windows-x86_64.exe".into(), url: "/d/x".into(), sha256: "0".repeat(64), bytes: 1, sig: String::new() }];
        assert_eq!(pick_file_kind(&win, Platform::Windows, "x86_64", PackageKind::AppImage).unwrap().name, "patchtable-0.2.0-windows-x86_64.exe");
    }

    #[test]
    fn paketart_aus_den_merkmalen() {
        assert_eq!(PackageKind::from_flags(false, false), PackageKind::Standard);
        assert_eq!(PackageKind::from_flags(true, false), PackageKind::AppImage);
        assert_eq!(PackageKind::from_flags(false, true), PackageKind::Flatpak);
        assert_eq!(PackageKind::from_flags(true, true), PackageKind::Flatpak, "im Flatpak-Sandkasten gewinnt Flatpak");
    }

    #[test]
    fn appimage_ersetzt_sich_nie_selbst() {
        let df = |name: &str, plat: &str| DownloadFile { platform: plat.into(), arch: "x86_64".into(), name: name.into(), url: format!("/d/{name}"), sha256: "0".repeat(64), bytes: 1, sig: String::new() };
        let rel = Releases { latest: Some(ReleaseInfo { version: "0.3.0".into(), date: String::new(), notes: String::new(), files: vec![df("patchtable-0.3.0-linux-x86_64.bin", "linux"), df("patchtable-0.3.0-linux-x86_64.AppImage", "linux"), df("patchtable-0.3.0-linux-x86_64.tar.gz", "linux")] }), ..Default::default() };
        let std_ = UpdateChecker::evaluate_with(&rel, "0.2.0", Platform::Linux, "x86_64", false, PackageKind::Standard).unwrap();
        assert_eq!(std_.portable.as_ref().map(|f| f.name.as_str()), Some("patchtable-0.3.0-linux-x86_64.bin"));
        let ai = UpdateChecker::evaluate_with(&rel, "0.2.0", Platform::Linux, "x86_64", false, PackageKind::AppImage).unwrap();
        assert_eq!(ai.file.as_ref().map(|f| f.name.as_str()), Some("patchtable-0.3.0-linux-x86_64.AppImage"));
        assert!(ai.portable.is_none(), "ein AppImage wird nicht von der Einzeldatei überschrieben");
    }

    #[test]
    fn pruefsumme() {
        assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }

    // ---- signature (audit report 2026-12-01, M-1) ----
    use ring::signature::{Ed25519KeyPair, KeyPair};

    fn test_key(seed: u8) -> (Ed25519KeyPair, [u8; 32]) {
        let sk = Ed25519KeyPair::from_seed_unchecked(&[seed; 32]).unwrap();
        let mut pk = [0u8; 32];
        pk.copy_from_slice(sk.public_key().as_ref());
        (sk, pk)
    }

    fn signed(sk: &Ed25519KeyPair, version: &str) -> DownloadFile {
        let mut f = DownloadFile { platform: "linux".into(), arch: "x86_64".into(), name: format!("patchtable-{version}-linux-x86_64.tar.gz"), url: "/d/x".into(), sha256: "ab".repeat(32), bytes: 1234, sig: String::new() };
        f.sig = base64::engine::general_purpose::STANDARD.encode(sk.sign(&signed_message(version, &f)).as_ref());
        f
    }

    #[test]
    fn signierte_nachricht_ist_der_vertrag_mit_der_website() {
        let f = DownloadFile { platform: "windows".into(), arch: "x86_64".into(), name: "a.zip".into(), url: String::new(), sha256: "AB".repeat(32), bytes: 7, sig: String::new() };
        let want = format!("patchtable-update-v1\n0.2.0\nwindows\nx86_64\na.zip\n{}\n7", "ab".repeat(32));
        assert_eq!(String::from_utf8(signed_message("0.2.0", &f)).unwrap(), want, "kein Zeilenumbruch am Ende, SHA klein");
    }

    #[test]
    fn gueltige_signatur_wird_akzeptiert() {
        let (sk, pk) = test_key(7);
        let f = signed(&sk, "0.2.0");
        assert!(verify_with_keys(&[pk], "0.2.0", &f).is_ok());
        // key change: the second key in the list is enough
        let (_, other) = test_key(9);
        assert!(verify_with_keys(&[other, pk], "0.2.0", &f).is_ok());
    }

    #[test]
    fn manipulierte_oder_fehlende_signatur_wird_abgelehnt() {
        let (sk, pk) = test_key(7);
        let (_, other) = test_key(9);
        let f = signed(&sk, "0.2.0");
        assert!(matches!(verify_with_keys(&[pk], "0.2.1", &f), Err(NetError::Signature(_))), "andere Version");
        let mut g = f.clone();
        g.sha256 = "cd".repeat(32);
        assert!(matches!(verify_with_keys(&[pk], "0.2.0", &g), Err(NetError::Signature(_))), "anderer Hash");
        let mut g = f.clone();
        g.bytes += 1;
        assert!(verify_with_keys(&[pk], "0.2.0", &g).is_err(), "andere Größe");
        let mut g = f.clone();
        g.name = "patchtable-0.2.0-linux-x86_64.deb".into();
        assert!(verify_with_keys(&[pk], "0.2.0", &g).is_err(), "anderer Name");
        let mut g = f.clone();
        g.platform = "windows".into();
        assert!(verify_with_keys(&[pk], "0.2.0", &g).is_err(), "andere Plattform");
        assert!(verify_with_keys(&[other], "0.2.0", &f).is_err(), "fremder Schlüssel");
        let mut g = f.clone();
        g.sig = String::new();
        assert!(verify_with_keys(&[pk], "0.2.0", &g).is_err(), "keine Signatur");
        g.sig = "!!!".into();
        assert!(verify_with_keys(&[pk], "0.2.0", &g).is_err(), "kein Base64");
        g.sig = base64::engine::general_purpose::STANDARD.encode([1u8; 10]);
        assert!(verify_with_keys(&[pk], "0.2.0", &g).is_err(), "falsche Länge");
        assert!(verify_with_keys(&[], "0.2.0", &f).is_err(), "ohne Schlüsselliste wird nichts akzeptiert");
    }

    #[test]
    fn ohne_eingetragenen_schluessel_laedt_die_app_nichts() {
        // default in the source: list empty → verify_file_signature always fails (until a key is entered).
        if crate::update_keys::UPDATE_PUBKEYS_HEX.is_empty() {
            let (sk, _) = test_key(7);
            assert!(matches!(verify_file_signature("0.2.0", &signed(&sk, "0.2.0")), Err(NetError::Signature(_))));
        }
    }

    #[test]
    fn vet_file_verweigert_downgrade_und_schlechte_namen() {
        let (sk, pk) = test_key(7);
        let f = signed(&sk, "0.2.0");
        assert_eq!(vet_file(&[pk], "0.2.0", "0.1.0", &f).unwrap(), "patchtable-0.2.0-linux-x86_64.tar.gz");
        assert!(vet_file(&[pk], "0.2.0", "0.2.0", &f).is_err(), "gleiche Fassung");
        assert!(vet_file(&[pk], "0.2.0", "0.3.0", &f).is_err(), "Downgrade");
        assert!(vet_file(&[pk], "0.2.0-beta.1", "0.2.0", &signed(&sk, "0.2.0-beta.1")).is_err(), "Vorabversion ist älter als die Fassung");
        assert!(vet_file(&[pk], "kaputt", "0.1.0", &f).is_err());
        let mut g = signed(&sk, "0.2.0");
        g.name = "../evil".into();
        assert!(vet_file(&[pk], "0.2.0", "0.1.0", &g).is_err());
        let mut g = signed(&sk, "0.2.0");
        g.sha256 = "xyz".into();
        assert!(vet_file(&[pk], "0.2.0", "0.1.0", &g).is_err());
    }
}
