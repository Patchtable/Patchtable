//! Load notice (port of `js/perf.js`): "Many pucks (n)" as an early warning, "Load too high" only on sustained
//! dropouts (underruns of the audio callback). Pure logic, tested; the display lives in `panels/transport.rs`.
//! The browser's power-saving mode corresponds to "Sound quality" in Settings → Audio (simpler reverb; default on Android:
//! Balanced) and the frame-rate cap on Android (30 frames/s, `app::repaint_delay`); under overload a larger buffer also helps.
use pt_core::world::compute_links;
use pt_core::{catalog, Scene};
use std::collections::VecDeque;

/// Weight of a puck for the early warning: reverb, pitch and granular count more than a hi-hat.
pub fn weight(ty: &str) -> f32 {
    match ty {
        "reverb" | "shimmer" | "pitch" | "granular" | "tape" => 3.0,
        "fat" | "pluck" | "modal" | "delay" | "pingpong" | "chorus" | "flanger" | "phaser" | "slice" | "wave" | "fm" => 1.6,
        "master" => 0.0,
        _ => 1.0,
    }
}

/// (audible pucks, total weight). Muted pucks barely count (10 %).
pub fn load_of(scene: &Scene) -> (usize, f32) {
    let l = compute_links(scene);
    let mut n = 0usize;
    let mut w = 0.0f32;
    for p in &scene.pucks {
        if p.ty == "master" { continue; }
        if l.silenced(scene, None, p.id) { w += weight(&p.ty) * 0.1; continue; }
        if catalog::kind(&p.ty).is_some() { n += 1; w += weight(&p.ty); }
    }
    (n, w)
}

/// Early warning from 32 audible pucks or a correspondingly high weight (48).
pub fn many_pucks(scene: &Scene) -> Option<usize> {
    let (n, w) = load_of(scene);
    if n >= 32 || w >= 48.0 { Some(n) } else { None }
}

/// Remembers the underruns of the last 10 s. "Too high" if there were at least six while playing.
#[derive(Debug, Default)]
pub struct Overload { seen: VecDeque<(f64, u32)>, pub high: bool }
impl Overload {
    pub fn update(&mut self, now: f64, xruns: u32, playing: bool) -> bool {
        if !playing { self.seen.clear(); self.high = false; return false; }
        self.seen.push_back((now, xruns));
        while self.seen.front().is_some_and(|(t, _)| now - t > 10.0) { self.seen.pop_front(); }
        let first = self.seen.front().map(|(_, x)| *x).unwrap_or(xruns);
        self.high = xruns.saturating_sub(first) >= 6;
        self.high
    }
}

/// "Bar.Beat" display (1-based). `step` counts 16th notes within the bar.
pub fn bar_beat(bar: i64, step: i64) -> String { format!("{}.{}", bar.max(0) + 1, step.rem_euclid(16) / 4 + 1) }

/// Text of the polyrhythm display "5:7 → 35 steps"; `None` for equal lengths. `wide`: include the lengths.
pub fn poly_text(lens: &[usize], steps: u64, seconds: f32, wide: bool) -> Option<String> {
    if lens.len() < 2 { return None; }
    let dur = if seconds >= 90.0 { format!("{:.0} min", seconds / 60.0) } else { format!("{:.0} s", seconds) };
    Some(if wide { format!("{} → {} {} ({})", lens.iter().map(|n| n.to_string()).collect::<Vec<_>>().join(":"), steps, crate::i18n::tr("Schritte"), dur) } else { dur })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene_ext::add_puck;
    #[test] fn wenige_pucks_keine_warnung() {
        let mut s = Scene::default();
        for _ in 0..5 { add_puck(&mut s, "kick", 100.0, 0.0); }
        assert_eq!(many_pucks(&s), None);
    }
    #[test] fn viele_pucks_warnen() {
        let mut s = Scene::default();
        for i in 0..40 { add_puck(&mut s, "hat", 50.0 + i as f32 * 5.0, 0.0); }
        assert!(many_pucks(&s).is_some());
    }
    #[test] fn schwere_pucks_zaehlen_mehr() {
        let mut s = Scene::default();
        for i in 0..20 { add_puck(&mut s, "reverb", 50.0 + i as f32 * 5.0, 0.0); }
        let (n, w) = load_of(&s);
        assert!(n < 32 && w >= 48.0);
        assert!(many_pucks(&s).is_some());
    }
    #[test] fn ueberlast_nur_bei_anhaltenden_aussetzern() {
        let mut o = Overload::default();
        assert!(!o.update(0.0, 0, true));
        assert!(!o.update(1.0, 3, true));
        assert!(o.update(2.0, 7, true), "sechs Unterläufe binnen 10 s");
        assert!(!o.update(30.0, 7, true), "Fenster ist weitergewandert");
        assert!(!o.update(31.0, 99, false), "ohne Wiedergabe nie");
    }
    #[test] fn takt_schlag() {
        assert_eq!(bar_beat(0, 0), "1.1");
        assert_eq!(bar_beat(2, 5), "3.2");
        assert_eq!(bar_beat(0, 15), "1.4");
    }
    #[test] fn poly_anzeige() {
        assert_eq!(poly_text(&[16], 16, 8.0, true), None);
        let t = poly_text(&[5, 7], 35, 17.5, true).unwrap();
        assert!(t.starts_with("5:7 → 35"));
        assert_eq!(poly_text(&[5, 7], 35, 17.5, false).unwrap(), "18 s");
    }
}
