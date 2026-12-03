//! Update check and self-update: thin layer over `pt_net::update` (latest GitHub release, Ed25519-verified).
//! Runs in the background (`jobs`); just one request to GitHub. Android: updates only through the Play Store.
use crate::jobs::{Res, UpdateNotice};
use pt_net::config::{NetConfig, Platform};
use pt_net::http::NetClient;

/// Page with the latest release (manual step when the app cannot replace itself)
pub const DOWNLOAD_URL: &str = "https://github.com/Patchtable/Patchtable/releases/latest";

fn client(lang: &str) -> NetClient {
    NetClient::new(&NetConfig { language: lang.to_string(), ..Default::default() }, env!("CARGO_PKG_VERSION"))
}

fn err(e: pt_net::NetError) -> String { e.user_message() }

/// Is there a newer version? (`None` = up to date)
pub fn check_update(current: &str, lang: &str) -> Res<Option<UpdateNotice>> {
    // Android: updates only through the Play Store, never through GitHub
    if cfg!(target_os = "android") { return Ok(None); }
    let c = client(lang);
    let checker = pt_net::update::UpdateChecker::new(&c);
    if !checker.is_configured() { return Err("Updates sind in dieser Fassung nicht eingerichtet (kein GitHub-Repository eingetragen).".into()); }
    let u = checker.check(current, Platform::current(), Platform::arch()).map_err(err)?;
    // self-update only if everything needed is there: single program file, registered key, replaceable exe
    let self_update = u.available && u.portable.is_some() && pt_net::update_keys::keys().is_ok_and(|k| !k.is_empty()) && crate::selfupdate::available();
    Ok((u.available || u.required).then_some(UpdateNotice { version: u.latest, notes: u.notes, required: u.required, self_update }))
}

/// Download the new version, verify it (signature, checksum) and replace the own program file. Runs in the background; `prog` shows the progress.
pub fn install_update(current: &str, lang: &str, prog: &crate::selfupdate::Progress) -> Res<crate::selfupdate::Installed> {
    use crate::selfupdate as su;
    use std::sync::atomic::Ordering;
    let c = client(lang);
    let platform = Platform::current();
    let target = su::target_exe()?;
    su::check_supported(&target)?;
    let checker = pt_net::update::UpdateChecker::new(&c);
    if !checker.is_configured() { return Err("Updates sind in dieser Fassung nicht eingerichtet (kein GitHub-Repository eingetragen).".into()); }
    let u = checker.check(current, platform, Platform::arch()).map_err(err)?;
    if !u.available { return Err("Es gibt keine neuere Version.".into()); }
    let file = u.portable.clone().ok_or_else(|| "Für diese Version gibt es keine einzelne Programmdatei zum Ersetzen.".to_string())?;
    let stage = su::fresh_staging(&target)?;
    prog.total.store(file.bytes, Ordering::Relaxed);
    prog.done.store(0, Ordering::Relaxed);
    // the download checks version (no downgrade), file name, signature, size and checksum; the file lands in the download folder next to the exe
    let res = checker.download(&u.latest, &file, &stage, &prog.cancel, |d, t| { prog.done.store(d, Ordering::Relaxed); if t > 0 { prog.total.store(t, Ordering::Relaxed); } });
    let downloaded = match res {
        Ok(p) => p,
        Err(e) => { let _ = std::fs::remove_dir_all(&stage); return Err(err(e)); }
    };
    su::install_downloaded(&target, &downloaded, &file.sha256, file.bytes, platform)?;
    Ok(su::Installed { version: u.latest, target })
}
