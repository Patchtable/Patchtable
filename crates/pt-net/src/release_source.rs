//! Where the app gets its program versions from: **always from the latest GitHub release** of the project.
//!
//! There is exactly one source for version, notes and files:
//! - manifest: the release asset `releases.json` at `https://github.com/<repo>/releases/latest/download/releases.json`
//!   (created and signed by `tools/release.js` of the website, uploaded when publishing).
//! - Files: `https://github.com/<repo>/releases/download/v<version>/<name>`.
//!
//! **Security:** addresses of the files are **built here by ourselves** from repo, version and file name; a `url` field in the manifest
//! is ignored. Loading happens only from `github.com` and – through redirects – from the GitHub delivery servers
//! (`*.githubusercontent.com`), only over HTTPS, at most five redirects, never with a login token. That the file is genuine
//! is proven not by GitHub but by the Ed25519 signature (`update::verify_with_keys`) – even a taken-over GitHub account
//! cannot slip anything in, as long as the secret signing key stays offline.
use crate::manifest::{DownloadFile, ReleaseInfo, Releases};
use crate::error::{NetError, Result};
use crate::update::{safe_file_name, Version};
use std::io::Read;
use std::time::Duration;

/// **to be entered once by the maintainer:** `"<owner>/<repository>"` of the public GitHub project, e.g. `"scarala/patchtable"`.
/// empty = no version check and no update (the app reports this).
pub const RELEASE_REPO: &str = "Patchtable/Patchtable";

/// largest allowed manifest file
pub const MAX_MANIFEST_BYTES: u64 = 1024 * 1024;

/// compiled-in repository, if entered and well-formed
pub fn repo() -> Option<&'static str> {
    valid_repo(RELEASE_REPO).then_some(RELEASE_REPO)
}

/// `owner/repository`: each part 1–100 characters of letters, digits, `.`, `_`, `-`; no part consisting only of dots
pub fn valid_repo(s: &str) -> bool {
    let mut it = s.split('/');
    let (Some(a), Some(b), None) = (it.next(), it.next(), it.next()) else { return false };
    let part = |p: &str| !p.is_empty() && p.len() <= 100 && p.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_' | b'-')) && !p.bytes().all(|c| c == b'.');
    part(a) && part(b)
}

/// address of the manifest in the latest release
pub fn manifest_url(repo: &str) -> String {
    format!("https://github.com/{repo}/releases/latest/download/releases.json")
}

/// address of a file of a specific version (tag `v<version>`)
pub fn file_url(repo: &str, version: &str, name: &str) -> String {
    format!("https://github.com/{repo}/releases/download/v{version}/{name}")
}

/// May this address (after redirects) be requested? `loopback_ok` only for development and tests.
pub fn host_allowed(url: &url::Url, loopback_ok: bool) -> bool {
    let Some(host) = url.host_str() else { return false };
    let host = host.to_ascii_lowercase();
    if loopback_ok && matches!(host.as_str(), "localhost" | "127.0.0.1" | "[::1]") { return matches!(url.scheme(), "http" | "https"); }
    url.scheme() == "https" && url.port().is_none() && (host == "github.com" || host.ends_with(".githubusercontent.com")) && url.username().is_empty() && url.password().is_none()
}

/// Is this the expected download address of a release file of this repository?
pub fn download_url_ok(url: &url::Url, repo: &str) -> bool {
    url.scheme() == "https" && url.host_str() == Some("github.com") && url.port().is_none() && url.username().is_empty()
        && url.path().to_ascii_lowercase().starts_with(&format!("/{}/releases/download/", repo.to_ascii_lowercase()))
}

/// Is `base` the address of a local development server (then files may come from there – for tests only)?
pub fn is_loopback(base: &url::Url) -> bool { matches!(base.host_str(), Some("localhost" | "127.0.0.1" | "[::1]")) }

/// GET with hand-driven redirects (at most five), every target address is checked. Never sends a token.
pub fn get_following(agent: &ureq::Agent, url: &str, loopback_ok: bool) -> Result<ureq::Response> {
    let mut cur = url::Url::parse(url).map_err(|_| NetError::BadResponse("Adresse ungültig".into()))?;
    for _ in 0..=5 {
        if !host_allowed(&cur, loopback_ok) {
            return Err(NetError::BadResponse("Adresse nicht erlaubt (nur github.com) – abgelehnt.".into()));
        }
        let resp = agent.get(cur.as_str()).call().map_err(|e| match e {
            ureq::Error::Status(s, _) => NetError::Api { status: s, code: "http".into(), message: format!("Anfrage fehlgeschlagen (Status {s})"), field: None },
            other => other.into(),
        })?;
        if (300..400).contains(&resp.status()) {
            let loc = resp.header("Location").ok_or_else(|| NetError::BadResponse("Weiterleitung ohne Ziel".into()))?;
            cur = cur.join(loc).map_err(|_| NetError::BadResponse("Weiterleitungsziel ungültig".into()))?;
            continue;
        }
        return Ok(resp);
    }
    Err(NetError::BadResponse("Zu viele Weiterleitungen".into()))
}

/// load an address (with checked redirects) and read at most `max` bytes as text.
fn get_text(url: &str, loopback_ok: bool, connect: Duration, read: Duration, user_agent: &str, max: u64) -> Result<String> {
    let agent = ureq::AgentBuilder::new().timeout_connect(connect).timeout_read(read).redirects(0).user_agent(user_agent).build();
    let resp = get_following(&agent, url, loopback_ok).map_err(|e| match e {
        NetError::Api { status: 404, .. } => NetError::BadResponse("Im neuesten Release liegt keine releases.json (noch nichts veröffentlicht?)".into()),
        other => other,
    })?;
    let mut text = String::new();
    resp.into_reader().take(max + 1).read_to_string(&mut text).map_err(|e| NetError::Offline(e.to_string()))?;
    if text.len() as u64 > max { return Err(NetError::BadResponse("Manifest ist zu groß".into())); }
    Ok(text)
}

/// fetch the manifest from GitHub and check it. `lang`: language of the notes (`de`/`en`).
pub fn fetch(repo: &str, lang: &str, connect: Duration, read: Duration, user_agent: &str) -> Result<Releases> {
    if !valid_repo(repo) { return Err(NetError::Config("Das GitHub-Repository für Updates ist ungültig eingetragen (Besitzer/Name).".into())); }
    let text = get_text(&manifest_url(repo), false, connect, read, user_agent, MAX_MANIFEST_BYTES)?;
    parse_manifest(&text, repo, lang)
}

/// like [`fetch`], but from a local development server (`<base>/releases.json`, files under `<base>/<name>`). For tests only
/// and development; `base` must be loopback (see [`is_loopback`]).
pub fn fetch_dev(base: &url::Url, lang: &str, connect: Duration, read: Duration, user_agent: &str) -> Result<Releases> {
    if !is_loopback(base) { return Err(NetError::Config("Entwicklungsquelle muss localhost sein".into())); }
    let text = get_text(base.join("releases.json").map_err(|e| NetError::Config(e.to_string()))?.as_str(), true, connect, read, user_agent, MAX_MANIFEST_BYTES)?;
    parse_manifest_with(&text, lang, &|_, name| dev_file_url(base, name))
}

/// file address on the local development server
pub fn dev_file_url(base: &url::Url, name: &str) -> String {
    base.join(name).map(|u| u.to_string()).unwrap_or_default()
}

fn version_ok(v: &str) -> bool { v.len() <= 40 && v.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'-')) && Version::parse(v).is_some() }

fn pick_notes(v: &serde_json::Value, lang: &str) -> String {
    let s = match v {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Object(m) => m.get(lang).or_else(|| m.get("de")).or_else(|| m.values().next()).and_then(|x| x.as_str()).unwrap_or("").to_string(),
        _ => String::new(),
    };
    s.chars().take(4000).collect()
}

/// read the signed manifest (`releases.json`). Invalid entries are skipped (the whole file is never rejected as long as
/// it is JSON); this function builds the addresses itself (`file_url`). Signatures are **not** checked here, only
/// before the download.
pub fn parse_manifest(text: &str, repo: &str, lang: &str) -> Result<Releases> {
    parse_manifest_with(text, lang, &|version, name| file_url(repo, version, name))
}

/// like [`parse_manifest`] with a freely selectable address builder `(version, name) → address`.
pub fn parse_manifest_with(text: &str, lang: &str, url_for: &dyn Fn(&str, &str) -> String) -> Result<Releases> {
    let root: serde_json::Value = serde_json::from_str(text).map_err(|_| NetError::BadResponse("Manifest ist kein gültiges JSON".into()))?;
    let mut out = Releases::default();
    let empty = vec![];
    for r in root.get("releases").and_then(|x| x.as_array()).unwrap_or(&empty).iter().take(50) {
        let Some(version) = r.get("version").and_then(|x| x.as_str()).filter(|v| version_ok(v)) else { continue };
        let mut files = vec![];
        for f in r.get("files").and_then(|x| x.as_array()).unwrap_or(&empty).iter().take(200) {
            let s = |k: &str| f.get(k).and_then(|x| x.as_str()).unwrap_or("");
            let (platform, arch) = (s("platform"), s("arch"));
            let Some(name) = safe_file_name(s("name")) else { continue };
            let sha = s("sha256").to_ascii_lowercase();
            if !matches!(platform, "windows" | "linux" | "macos" | "android") || !matches!(arch, "x86_64" | "aarch64" | "x86" | "universal") || sha.len() != 64 || !sha.bytes().all(|b| b.is_ascii_hexdigit()) { continue }
            files.push(DownloadFile { platform: platform.into(), arch: arch.into(), url: url_for(version, &name), name, sha256: sha, bytes: f.get("bytes").and_then(|x| x.as_u64()).unwrap_or(0), sig: s("sig").chars().take(100).collect() });
        }
        out.releases.push(ReleaseInfo { version: version.into(), date: r.get("date").and_then(|x| x.as_str()).unwrap_or("").chars().take(10).collect(), notes: r.get("notes").map(|n| pick_notes(n, lang)).unwrap_or_default(), files });
    }
    out.min_app_version = root.get("min_app_version").and_then(|x| x.as_str()).filter(|v| version_ok(v)).map(String::from);
    // "latest" = highest stable version (without a pre-release tag)
    out.latest = out.releases.iter().filter(|r| Version::parse(&r.version).is_some_and(|v| !v.is_prerelease())).max_by(|a, b| Version::parse(&a.version).cmp(&Version::parse(&b.version))).cloned();
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHA: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    fn manifest(extra_file: &str) -> String {
        format!(r#"{{"generated":"2026-12-02T08:00:00Z","min_app_version":"0.2.0","releases":[
            {{"version":"0.3.0","date":"2026-12-02","notes":{{"de":"Neu: Updater","en":"New: updater"}},"files":[
              {{"platform":"windows","arch":"x86_64","name":"patchtable-0.3.0-windows-x86_64.exe","sha256":"{SHA}","bytes":123,"kind":"exe","sig":"abc","url":"https://evil.example/x.exe"}}{extra_file}]}},
            {{"version":"0.2.0","date":"2026-11-20","notes":"alt","files":[]}},
            {{"version":"0.4.0-beta.1","date":"2026-12-01","notes":"","files":[]}}]}}"#)
    }

    #[test]
    fn repo_wird_geprueft() {
        assert!(valid_repo("scarala/patchtable"));
        assert!(valid_repo("a-b.c_d/e.f"));
        for bad in ["", "x", "a/b/c", "/b", "a/", "a b/c", "a/b?x=1", "a/../b", "../b", "a/..", "ä/b", "a/b#", "a\\b"] { assert!(!valid_repo(bad), "{bad:?}"); }
        assert!(repo().is_none() || valid_repo(RELEASE_REPO));
    }

    #[test]
    fn adressen_werden_selbst_gebaut() {
        assert_eq!(manifest_url("o/r"), "https://github.com/o/r/releases/latest/download/releases.json");
        assert_eq!(file_url("o/r", "0.3.0", "patchtable-0.3.0-linux-x86_64.bin"), "https://github.com/o/r/releases/download/v0.3.0/patchtable-0.3.0-linux-x86_64.bin");
    }

    #[test]
    fn manifest_wird_gelesen_und_fremde_adressen_ignoriert() {
        let r = parse_manifest(&manifest(""), "o/r", "en").unwrap();
        assert_eq!(r.releases.len(), 3);
        assert_eq!(r.latest.as_ref().unwrap().version, "0.3.0", "Vorabversion zählt nicht als neueste");
        assert_eq!(r.min_app_version.as_deref(), Some("0.2.0"));
        let f = &r.releases[0].files[0];
        assert_eq!(f.url, "https://github.com/o/r/releases/download/v0.3.0/patchtable-0.3.0-windows-x86_64.exe", "das url-Feld des Manifests wird ignoriert");
        assert_eq!((f.sha256.as_str(), f.bytes, f.sig.as_str()), (SHA, 123, "abc"));
        assert_eq!(r.releases[0].notes, "New: updater");
        assert_eq!(parse_manifest(&manifest(""), "o/r", "de").unwrap().releases[0].notes, "Neu: Updater");
        assert_eq!(parse_manifest(&manifest(""), "o/r", "fr").unwrap().releases[0].notes, "Neu: Updater", "unbekannte Sprache → Deutsch");
        assert_eq!(r.releases[1].notes, "alt", "Hinweis als einfacher Text");
    }

    #[test]
    fn ungueltige_eintraege_werden_uebersprungen() {
        let schlecht = format!(r#",{{"platform":"windows","arch":"x86_64","name":"../evil.exe","sha256":"{SHA}"}},{{"platform":"plan9","arch":"x86_64","name":"a.exe","sha256":"{SHA}"}},{{"platform":"linux","arch":"x86_64","name":"b.bin","sha256":"zz"}},{{"platform":"linux","arch":"x86_64","name":"NUL.bin","sha256":"{SHA}"}}"#);
        let r = parse_manifest(&manifest(&schlecht), "o/r", "de").unwrap();
        assert_eq!(r.releases[0].files.len(), 1, "nur die gute Datei bleibt");
        let r = parse_manifest(r#"{"releases":[{"version":"x.y","files":[]},{"version":"1.2.3; rm","files":[]},{"files":[]},{"version":"1.0.0","files":[]}]}"#, "o/r", "de").unwrap();
        assert_eq!(r.releases.len(), 1);
        assert!(parse_manifest("<html>404</html>", "o/r", "de").is_err());
        assert!(parse_manifest("{}", "o/r", "de").unwrap().releases.is_empty());
    }

    #[test]
    fn nur_github_ist_erlaubt() {
        let u = |s: &str| url::Url::parse(s).unwrap();
        for ok in ["https://github.com/o/r/releases/download/v1.0.0/a.exe", "https://objects.githubusercontent.com/x/y", "https://release-assets.githubusercontent.com/z"] { assert!(host_allowed(&u(ok), false), "{ok}"); }
        for bad in ["http://github.com/o/r", "https://github.com.evil.example/o", "https://evil.example/github.com", "https://githubusercontent.com.evil.io/x", "https://user:pw@github.com/o", "https://github.com:444/o", "ftp://github.com/o", "https://127.0.0.1/x", "https://notgithub.com/x"] { assert!(!host_allowed(&u(bad), false), "{bad}"); }
        assert!(host_allowed(&u("http://127.0.0.1:8080/x"), true) && !host_allowed(&u("http://127.0.0.1:8080/x"), false));
    }

    #[test]
    fn download_adresse_muss_zum_repo_passen() {
        let u = |s: &str| url::Url::parse(s).unwrap();
        assert!(download_url_ok(&u("https://github.com/o/r/releases/download/v1.0.0/a.exe"), "o/r"));
        assert!(download_url_ok(&u("https://github.com/O/R/releases/download/v1.0.0/a.exe"), "o/r"), "GitHub unterscheidet Groß-/Kleinschreibung nicht");
        for bad in ["https://github.com/o/other/releases/download/v1/a.exe", "https://github.com/o/r/archive/main.zip", "https://github.com/o/r/releases/latest/download/a.exe", "http://github.com/o/r/releases/download/v1/a", "https://evil.example/o/r/releases/download/v1/a"] { assert!(!download_url_ok(&u(bad), "o/r"), "{bad}"); }
    }

    #[test]
    fn lokaler_entwicklungsserver() {
        assert!(is_loopback(&url::Url::parse("http://127.0.0.1:3000").unwrap()));
        assert!(is_loopback(&url::Url::parse("http://localhost").unwrap()));
        assert!(!is_loopback(&url::Url::parse("https://patchtable.net").unwrap()));
    }
}
