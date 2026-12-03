//! Start from outside: a `.ptbl` file as a command-line argument (file association) and a simple single instance
//! (a second start passes its arguments on to the running window and exits).
//!
//! There are no links (`patchtable://`) any more – the software works completely offline. Only a
//! `.ptbl` path is forwarded. The local channel is **authenticated** (audit report E-17): `instance.port` contains `<port> <token>` and is readable
//! only by the user; every message begins with the token. Without the token nothing happens – another local process cannot
//! slip files to the first instance. An outdated port file without a token (earlier versions) is not used.
//! Network paths (`\\server\…`, `//server/…`) are never opened through this channel.
use parking_lot::Mutex;
use std::io::Write;
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

/// what the app should do after starting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LaunchAction {
    OpenFile(PathBuf),
    /// only bring the window to the front (second start without arguments)
    Focus,
}

/// first `.ptbl` file (also the old extension `.ptable`) among the program arguments (without the program name).
pub fn parse_launch_args<I: IntoIterator<Item = String>>(args: I) -> Option<PathBuf> {
    args.into_iter().find_map(|a| {
        if a.starts_with('-') { return None; }
        let p = PathBuf::from(&a);
        p.extension().is_some_and(|e| e.eq_ignore_ascii_case("ptbl") || e.eq_ignore_ascii_case("ptable")).then_some(p)
    })
}

impl LaunchAction {
    pub fn from_args<I: IntoIterator<Item = String>>(args: I) -> Option<LaunchAction> { parse_launch_args(args).map(LaunchAction::OpenFile) }
}

/// random token for the local channel (128 bits from the keys of `RandomState` set randomly by the operating system)
fn make_token() -> String {
    use std::hash::{BuildHasher, Hasher};
    let mut out = String::with_capacity(32);
    for i in 0..2u64 {
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u64(i);
        h.write_u32(std::process::id());
        h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos()));
        out.push_str(&format!("{:016x}", h.finish()));
    }
    out
}

/// read the content of the port file: `<port> <token>`. Old files without a token (earlier versions) count as outdated.
fn parse_port_file(s: &str) -> Option<(u16, String)> {
    let mut it = s.split_whitespace();
    let port = it.next()?.parse::<u16>().ok()?;
    let token = it.next()?.to_string();
    (token.len() == 32 && token.bytes().all(|b| b.is_ascii_hexdigit()) && it.next().is_none()).then_some((port, token))
}

/// pack a message for the channel: `<token> <payload>\n`
fn frame(token: &str, payload: &str) -> String { format!("{token} {payload}\n") }

/// payload of a message if the token matches (without a shortcut in the comparison)
fn unframe<'a>(line: &'a str, token: &str) -> Option<&'a str> {
    let (t, rest) = line.split_once(' ')?;
    let same = t.len() == token.len() && t.bytes().zip(token.bytes()).fold(0u8, |a, (x, y)| a | (x ^ y)) == 0;
    same.then_some(rest.trim())
}

/// a network path (UNC) – must never be opened through the local channel
fn is_network_path(p: &std::path::Path) -> bool { let s = p.to_string_lossy(); s.starts_with("\\\\") || s.starts_with("//") }

/// read a line (at most 1 KiB), but never longer than `limit` in total: a sender that is too slow does not hold the instance up
fn read_line_limited(conn: &mut TcpStream, limit: Duration) -> Option<String> {
    use std::io::Read;
    let start = std::time::Instant::now();
    let _ = conn.set_read_timeout(Some(Duration::from_millis(200)));
    let mut buf = Vec::with_capacity(128);
    let mut b = [0u8; 128];
    while start.elapsed() < limit && buf.len() < 1024 {
        match conn.read(&mut b) {
            Ok(0) => break,
            Ok(n) => { buf.extend_from_slice(&b[..n]); if buf.contains(&b'\n') { break; } }
            Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => continue,
            Err(_) => return None,
        }
    }
    let end = buf.iter().position(|&c| c == b'\n').unwrap_or(buf.len());
    String::from_utf8(buf[..end.min(1024)].to_vec()).ok()
}

/// one line per message: the first file name from the arguments (line breaks are rejected).
pub fn encode_message(args: &[String]) -> Option<String> {
    let first = args.iter().find(|a| parse_launch_args([(*a).clone()]).is_some())?;
    if first.contains(['\n', '\r']) { return None; }
    Some(format!("{first}\n"))
}

/// create a file that only the user may read (Unix: 0600; on Windows the protection of the profile folder applies)
fn write_private(p: &std::path::Path, text: &str) -> std::io::Result<()> {
    let _ = std::fs::remove_file(p);
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    { use std::os::unix::fs::OpenOptionsExt; o.mode(0o600); }
    o.open(p)?.write_all(text.as_bytes())
}

fn port_file() -> PathBuf { crate::settings::Settings::data_dir().join("instance.port") }

/// runs in the first instance; holds the receiving thread and the port file.
pub struct Instance {
    pub inbox: Arc<Mutex<Vec<LaunchAction>>>,
    port_file: PathBuf,
}

impl Drop for Instance { fn drop(&mut self) { let _ = std::fs::remove_file(&self.port_file); } }

pub enum Acquire { Primary(Option<Instance>), Forwarded }

/// tries to reach a running instance (then `Forwarded`), otherwise this instance becomes the first.
/// With `PATCHTABLE_MULTI=1` or if `enabled` is false, there is no single instance.
pub fn acquire(args: &[String], enabled: bool) -> Acquire { acquire_at(port_file(), args, enabled) }

fn acquire_at(pf: PathBuf, args: &[String], enabled: bool) -> Acquire {
    if !enabled || std::env::var_os("PATCHTABLE_MULTI").is_some() { return Acquire::Primary(None); }
    if let Some((port, token)) = std::fs::read_to_string(&pf).ok().and_then(|s| parse_port_file(&s)) {
        if let Ok(mut s) = TcpStream::connect_timeout(&std::net::SocketAddr::from(([127, 0, 0, 1], port)), Duration::from_millis(400)) {
            let _ = s.set_write_timeout(Some(Duration::from_millis(400)));
            let payload = encode_message(args).map(|m| m.trim().to_string()).unwrap_or_else(|| "focus".to_string());
            if s.write_all(frame(&token, &payload).as_bytes()).is_ok() { return Acquire::Forwarded; }
        }
    }
    // no running instance reachable (or outdated file): listen ourselves.
    let Ok(l) = TcpListener::bind(("127.0.0.1", 0)) else { return Acquire::Primary(None) };
    let Ok(port) = l.local_addr().map(|a| a.port()) else { return Acquire::Primary(None) };
    if let Some(d) = pf.parent() { let _ = std::fs::create_dir_all(d); }
    let token = make_token();
    if write_private(&pf, &format!("{port} {token}")).is_err() { return Acquire::Primary(None); }
    let inbox: Arc<Mutex<Vec<LaunchAction>>> = Arc::new(Mutex::new(vec![]));
    let ib = inbox.clone();
    let _ = std::thread::Builder::new().name("pt-instance".into()).spawn(move || {
        let busy = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        for mut conn in l.incoming().flatten() {
            // a short thread per connection (at most 8 at once): a slow sender does not block the others
            if busy.fetch_add(1, std::sync::atomic::Ordering::AcqRel) >= 8 { busy.fetch_sub(1, std::sync::atomic::Ordering::AcqRel); continue; }
            let (ib, token, busy2) = (ib.clone(), token.clone(), busy.clone());
            let spawned = std::thread::Builder::new().name("pt-instance-conn".into()).spawn(move || {
                // a faulty input must never end the receiver (audit report E-02/E-17)
                let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    if let Some(line) = read_line_limited(&mut conn, Duration::from_secs(1)) {
                        if let Some(payload) = unframe(&line, &token) {
                            let act = if payload == "focus" { Some(LaunchAction::Focus) } else { LaunchAction::from_args([payload.to_string()]) };
                            match act { Some(LaunchAction::OpenFile(p)) if is_network_path(&p) => {} Some(a) => ib.lock().push(a), None => {} }
                        }
                    }
                }));
                busy2.fetch_sub(1, std::sync::atomic::Ordering::AcqRel);
            });
            if spawned.is_err() { busy.fetch_sub(1, std::sync::atomic::Ordering::AcqRel); }
        }
    });
    Acquire::Primary(Some(Instance { inbox, port_file: pf }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    fn s(x: &str) -> String { x.to_string() }

    #[test]
    fn datei_erkannt_links_nicht() {
        assert_eq!(LaunchAction::from_args([s("/tmp/a.ptbl")]), Some(LaunchAction::OpenFile("/tmp/a.ptbl".into())));
        assert_eq!(LaunchAction::from_args([s("C:\\Users\\Jürgen\\a.PTBL")]), Some(LaunchAction::OpenFile("C:\\Users\\Jürgen\\a.PTBL".into())));
        assert_eq!(LaunchAction::from_args([s("--foo"), s("x.txt"), s("y.ptable")]), Some(LaunchAction::OpenFile("y.ptable".into())));
        assert_eq!(LaunchAction::from_args([s("--foo"), s("x.txt")]), None);
        assert_eq!(LaunchAction::from_args([s("-a.ptbl")]), None);
        // addresses with a scheme are not start arguments
        assert_eq!(LaunchAction::from_args([s("patchtable://open?table=abcd234567")]), None);
        assert_eq!(LaunchAction::from_args([s("patchtable://exec?cmd=rm")]), None);
    }

    #[test]
    fn nachricht_nur_fuer_gueltiges() {
        assert_eq!(encode_message(&[s("x.txt")]), None);
        assert_eq!(encode_message(&[s("-v"), s("a.ptbl")]).as_deref(), Some("a.ptbl\n"));
        assert_eq!(encode_message(&[s("a\n.ptbl")]), None);
    }

    #[test]
    fn portdatei_und_nachrichten_sind_beglaubigt() {
        let t = make_token();
        assert_eq!(t.len(), 32);
        assert_ne!(t, make_token(), "jedes Token ist neu");
        assert_eq!(parse_port_file(&format!("4711 {t}\n")), Some((4711, t.clone())));
        for bad in ["4711", "4711 abc", "x y", "", "4711 zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz", &format!("4711 {t} extra")] { assert_eq!(parse_port_file(bad), None, "{bad:?}"); }
        let m = frame(&t, "a.ptbl");
        assert_eq!(unframe(m.trim_end(), &t), Some("a.ptbl"));
        assert_eq!(unframe(m.trim_end(), &make_token()), None, "fremdes Token");
        assert_eq!(unframe("a.ptbl", &t), None, "ohne Token");
        assert_eq!(unframe("", &t), None);
    }

    #[test]
    fn netzwerkpfade_werden_nicht_geoeffnet() {
        assert!(is_network_path(std::path::Path::new("\\\\server\\share\\a.ptbl")));
        assert!(is_network_path(std::path::Path::new("//server/share/a.ptbl")));
        assert!(!is_network_path(std::path::Path::new("C:\\Users\\a.ptbl")));
        assert!(!is_network_path(std::path::Path::new("/home/a/a.ptbl")));
    }

    #[test]
    fn instanz_nimmt_nur_nachrichten_mit_token_an() {
        let dir = std::env::temp_dir().join(format!("pt-inst-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let pf = dir.join("instance.port");
        let Acquire::Primary(Some(inst)) = acquire_at(pf.clone(), &[], true) else { panic!("keine erste Instanz") };
        let (port, token) = parse_port_file(&std::fs::read_to_string(&pf).unwrap()).unwrap();
        let send = |msg: &str| { let mut c = TcpStream::connect(("127.0.0.1", port)).unwrap(); c.write_all(msg.as_bytes()).unwrap(); };
        send("a.ptbl\n");                                        // without a token
        send(&frame(&make_token(), "a.ptbl"));                   // falsches Token
        send(&frame(&token, "\\\\angreifer\\share\\x.ptbl"));   // Netzwerkpfad
        send(&frame(&token, "b.ptbl"));                          // valid
        std::thread::sleep(Duration::from_millis(700));
        let got = inst.inbox.lock().clone();
        assert_eq!(got, vec![LaunchAction::OpenFile("b.ptbl".into())], "{got:?}");
        drop(inst);
        assert!(!pf.exists(), "die Portdatei verschwindet mit der Instanz");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn weiterleitung_ueber_loopback() {
        let l = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = l.local_addr().unwrap().port();
        let h = std::thread::spawn(move || { let (c, _) = l.accept().unwrap(); let mut line = String::new(); BufReader::new(c).read_line(&mut line).unwrap(); line });
        let mut c = TcpStream::connect(("127.0.0.1", port)).unwrap();
        c.write_all(encode_message(&[s("a.ptbl")]).unwrap().as_bytes()).unwrap();
        assert_eq!(LaunchAction::from_args([h.join().unwrap().trim().to_string()]), Some(LaunchAction::OpenFile("a.ptbl".into())));
    }
}
