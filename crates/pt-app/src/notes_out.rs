//! "Output notes": send the patterns of the pucks as MIDI notes to a MIDI output, in time with the engine.
//! The engine reports no individual notes, so the sequence is built from the same calculation as the MIDI export
//! (`pt_audio::midi::export_smf`, including swing, groove, probability, ratchets, gate and mute) and is played at the engine position.
//! The sequence repeats after the bars of the export and is rebuilt on every change of the scene.
use parking_lot::Mutex;
#[cfg(target_os = "android")]
use pt_audio::midi_backend as midir; // Android: no midir
use pt_audio::device::EngineHandle;
use pt_audio::midi::{export_smf, MidiExportOptions};
use pt_core::Scene;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// ticks per step in the export file (480 per quarter, four steps per quarter)
pub const STEP_TICKS: i64 = 120;

#[derive(Debug, Clone, PartialEq)]
pub struct Timeline {
    /// (tick, status, key, value), sorted by tick; note-off before note-on at the same tick
    pub events: Vec<(i64, u8, u8, u8)>,
    pub length: i64,
}

fn read_vlq(b: &[u8], i: &mut usize) -> Option<u32> {
    let mut v = 0u32;
    for _ in 0..4 { let c = *b.get(*i)?; *i += 1; v = (v << 7) | (c & 0x7f) as u32; if c & 0x80 == 0 { return Some(v); } }
    None
}

/// split a Standard MIDI file (type 1, as `export_smf` writes it) into note events
pub fn parse_smf(b: &[u8]) -> Option<Timeline> {
    if b.len() < 14 || &b[..4] != b"MThd" { return None; }
    let ntracks = u16::from_be_bytes([b[10], b[11]]) as usize;
    let mut i = 14;
    let mut events = vec![];
    let mut length = 0i64;
    for ti in 0..ntracks {
        if b.get(i..i + 4)? != b"MTrk" { return None; }
        let len = u32::from_be_bytes([b[i + 4], b[i + 5], b[i + 6], b[i + 7]]) as usize;
        let end = (i + 8 + len).min(b.len());
        let mut p = i + 8;
        let (mut t, mut running) = (0i64, 0u8);
        while p < end {
            t += read_vlq(b, &mut p)? as i64;
            let mut st = *b.get(p)?;
            if st == 0xff { let _kind = *b.get(p + 1)?; p += 2; let l = read_vlq(b, &mut p)? as usize; p += l; if ti == 0 { length = length.max(t); } continue; }
            if st & 0x80 == 0 { st = running; } else { p += 1; running = st; }
            match st & 0xf0 {
                0x80 | 0x90 => { let (k, v) = (*b.get(p)?, *b.get(p + 1)?); p += 2; events.push((t, st, k, v)); }
                0xc0 | 0xd0 => { let v = *b.get(p)?; p += 1; events.push((t, st, v, 0)); }
                _ => { p += 2; }
            }
        }
        length = length.max(t);
        i = end;
    }
    // at the end of the loop there is nothing to ring out: length = whole bars
    let bar = STEP_TICKS * 16;
    let length = ((length + bar - 1) / bar).max(1) * bar;
    events.sort_by_key(|e| (e.0, if e.1 & 0xf0 == 0x90 && e.3 > 0 { 1 } else { 0 }));
    Some(Timeline { events, length })
}

/// Build the playback sequence of a scene
pub fn build(scene: &Scene) -> Option<Timeline> { parse_smf(&export_smf(scene, &MidiExportOptions::default())) }

/// events in the tick window (from, to] of a repeating loop of length `tl.length`; `from`/`to` are absolute and may run past the end
pub fn window(tl: &Timeline, from: i64, to: i64) -> Vec<(u8, u8, u8)> {
    let mut out = vec![];
    if to <= from || tl.length <= 0 { return out; }
    let span = (to - from).min(tl.length);
    let a = from.rem_euclid(tl.length);
    let b = a + span;
    for (t, st, k, v) in &tl.events {
        let hit = (*t > a && *t <= b) || (*t + tl.length > a && *t + tl.length <= b);
        if hit { out.push((*st, *k, *v)); }
    }
    out
}

struct Shared {
    handle: EngineHandle,
    scene: Mutex<Option<Scene>>,
    stop: AtomicBool,
}

pub struct NotesOut { sh: Arc<Shared>, th: Option<std::thread::JoinHandle<()>>, pub port: String }

impl NotesOut {
    pub fn start(port: Option<&str>, handle: EngineHandle, scene: &Scene) -> Result<NotesOut, String> {
        let out = midir::MidiOutput::new("Patchtable-Noten").map_err(|e| format!("MIDI nicht verfügbar: {e}"))?;
        let ports = out.ports();
        let p = match port {
            Some(n) => ports.iter().find(|p| out.port_name(p).is_ok_and(|x| x == n)).ok_or_else(|| format!("MIDI-Ausgang „{n}“ nicht gefunden"))?.clone(),
            None => ports.first().ok_or_else(|| "Kein MIDI-Ausgang vorhanden".to_string())?.clone(),
        };
        let name = out.port_name(&p).unwrap_or_default();
        let mut conn = out.connect(&p, "patchtable-notes").map_err(|e| format!("MIDI-Ausgang lässt sich nicht öffnen: {e}"))?;
        let sh = Arc::new(Shared { handle, scene: Mutex::new(Some(scene.clone())), stop: AtomicBool::new(false) });
        let s2 = sh.clone();
        let th = std::thread::Builder::new().name("pt-midi-notes".into()).spawn(move || {
            let mut tl: Option<Timeline> = None;
            let mut sounding: std::collections::HashSet<(u8, u8)> = Default::default();
            let (mut last_step, mut t_step, mut prev): (i64, Instant, Option<i64>) = (i64::MIN, Instant::now(), None);
            let mut last_build = Instant::now() - Duration::from_secs(1);
            let release = |conn: &mut midir::MidiOutputConnection, sounding: &mut std::collections::HashSet<(u8, u8)>| {
                for (ch, k) in sounding.drain() { let _ = conn.send(&[0x80 | ch, k, 0]); }
            };
            while !s2.stop.load(Relaxed) {
                // changed scene: rebuild the sequence (at most every 0.3 s)
                if last_build.elapsed() > Duration::from_millis(300) {
                    let sc = s2.scene.lock().take();
                    if let Some(sc) = sc { tl = build(&sc); release(&mut conn, &mut sounding); last_build = Instant::now(); }
                }
                let pos = s2.handle.position();
                let Some(t) = tl.as_ref() else { std::thread::sleep(Duration::from_millis(10)); continue };
                if !pos.playing { release(&mut conn, &mut sounding); prev = None; last_step = i64::MIN; std::thread::sleep(Duration::from_millis(5)); continue; }
                if pos.step != last_step { last_step = pos.step; t_step = Instant::now(); }
                let step_secs = 15.0 / pos.bpm.max(30.0) as f64;
                let frac = (t_step.elapsed().as_secs_f64() / step_secs).clamp(0.0, 0.99);
                let now = pos.step * STEP_TICKS + (frac * STEP_TICKS as f64) as i64;
                if let Some(pv) = prev {
                    if now > pv && now - pv < t.length {
                        for (st, k, v) in window(t, pv, now) {
                            let ch = st & 0x0f;
                            match st & 0xf0 {
                                0x90 if v > 0 => { let _ = conn.send(&[st, k, v]); sounding.insert((ch, k)); }
                                0x90 | 0x80 => { let _ = conn.send(&[0x80 | ch, k, 0]); sounding.remove(&(ch, k)); }
                                0xc0 => { let _ = conn.send(&[st, k]); }
                                _ => {}
                            }
                        }
                    } else if now < pv { release(&mut conn, &mut sounding); } // jump back
                }
                prev = Some(now);
                std::thread::sleep(Duration::from_millis(1));
            }
            release(&mut conn, &mut sounding);
        }).map_err(|e| e.to_string())?;
        Ok(NotesOut { sh, th: Some(th), port: name })
    }
    /// the scene has changed
    pub fn set_scene(&self, scene: &Scene) { *self.sh.scene.lock() = Some(scene.clone()); }
}

impl Drop for NotesOut {
    fn drop(&mut self) { self.sh.stop.store(true, Relaxed); if let Some(t) = self.th.take() { let _ = t.join(); } }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn export_roundtrips_into_a_timeline() {
        let s = crate::adapters::template("techno");
        let tl = build(&s).expect("Ablauf");
        assert!(tl.events.iter().filter(|e| e.1 & 0xf0 == 0x90).count() > 8, "das Techno-Muster hat viele Noten");
        assert_eq!(tl.length % (STEP_TICKS * 16), 0);
        // notes lie on steps or just beside them (swing), never outside the loop
        assert!(tl.events.iter().all(|e| e.0 >= 0 && e.0 <= tl.length + STEP_TICKS));
    }
    #[test]
    fn window_wraps_around_the_loop() {
        let tl = Timeline { events: vec![(10, 0x90, 60, 100), (500, 0x80, 60, 0)], length: 1920 };
        assert_eq!(window(&tl, 0, 20), vec![(0x90, 60, 100)]);
        assert_eq!(window(&tl, 1900, 1940), vec![(0x90, 60, 100)], "über das Ende hinaus beginnt die Schleife neu");
        assert!(window(&tl, 20, 400).is_empty());
        assert_eq!(window(&tl, 1920 + 400, 1920 + 600), vec![(0x80, 60, 0)]);
    }
    #[test]
    fn parser_rejects_garbage() { assert!(parse_smf(b"nope").is_none()); assert!(parse_smf(&[]).is_none()); }
}
