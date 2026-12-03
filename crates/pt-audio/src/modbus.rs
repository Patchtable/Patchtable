//! Playing-expression store of a source: pitch bend (semitones), pressure and slide – global (channel) and per note (MPE, poly aftertouch).
//! Values are set by the audio thread between blocks (`set`), smoothed per block (`advance`) and read by the voices
//! (`semis(note)` or `ratio(note)`). Everything fixed-size, without allocation; deterministic (depends only on the call stream).
//!
//! Rest state: without bending, `semis` returns exactly 0.0 and `ratio` exactly 1.0, so that old sounds stay bit-identical.
use crate::api::ModKind;

/// Number of individual notes that can be bent simultaneously (MPE: one note per channel, at most 15)
pub const MOD_KEYS: usize = 16;
/// Smoothing time of the pitch in seconds (fast enough for the wheel, slow enough to avoid stair-stepping)
pub const BEND_TAU: f32 = 0.005;
/// Smoothing time for pressure and slide
pub const EXPR_TAU: f32 = 0.025;

#[derive(Debug, Clone, Copy, Default)]
struct Chan { bend_t: f32, bend: f32, press_t: f32, press: f32, slide_t: f32, slide: f32 }
impl Chan {
    fn settled(&self) -> bool {
        self.bend_t == 0.0 && self.press_t == 0.0 && self.slide_t == 0.0
            && self.bend.abs() < 1e-4 && self.press.abs() < 1e-4 && self.slide.abs() < 1e-4
    }
}
#[derive(Debug, Clone, Copy)]
struct KeyChan { used: bool, key: f32, c: Chan }

#[derive(Debug, Clone)]
pub struct ModBus {
    g: Chan,
    k: [KeyChan; MOD_KEYS],
    next: usize,
    any_bend: bool,
}

impl ModBus {
    pub fn new() -> Self {
        ModBus { g: Chan::default(), k: [KeyChan { used: false, key: 0.0, c: Chan::default() }; MOD_KEYS], next: 0, any_bend: false }
    }

    /// Set value. `key` = note of the voice (matched to ±0.5 semitone); `None` = all voices.
    pub fn set(&mut self, key: Option<f32>, kind: ModKind, value: f32) {
        let v = if value.is_finite() { value } else { 0.0 };
        let c: &mut Chan = match key {
            None => &mut self.g,
            Some(k) => {
                let idx = match self.k.iter().position(|e| e.used && (e.key - k).abs() < 0.5) {
                    Some(i) => i,
                    None => {
                        // 0 values need no new entry
                        if v == 0.0 { return; }
                        let i = match self.k.iter().position(|e| !e.used) {
                            Some(i) => i,
                            None => { let i = self.next % MOD_KEYS; self.next = self.next.wrapping_add(1); i }
                        };
                        self.k[i] = KeyChan { used: true, key: k, c: Chan::default() };
                        i
                    }
                };
                &mut self.k[idx].c
            }
        };
        match kind {
            ModKind::Bend => c.bend_t = v.clamp(-96.0, 96.0),
            ModKind::Pressure => c.press_t = v.clamp(0.0, 1.0),
            ModKind::Slide => c.slide_t = v.clamp(0.0, 1.0),
        }
        self.refresh();
    }

    /// Jump to the target values immediately (source is silent: no sliding on the first note)
    pub fn snap(&mut self) {
        let f = |c: &mut Chan| { c.bend = c.bend_t; c.press = c.press_t; c.slide = c.slide_t; };
        f(&mut self.g);
        for e in self.k.iter_mut().filter(|e| e.used) { f(&mut e.c); }
        self.free_settled();
        self.refresh();
    }

    /// Discard individual-note values (silence, scene change); the channel value (wheel) stays
    pub fn clear_keyed(&mut self) {
        for e in self.k.iter_mut() { e.used = false; }
        self.refresh();
    }
    /// everything to neutral
    pub fn reset(&mut self) { *self = ModBus::new(); }

    /// Advance `n` frames: one-pole smoothing (time constants `BEND_TAU`/`EXPR_TAU`)
    pub fn advance(&mut self, n: usize, sr: f32) {
        if !self.any_bend && !self.any_expr() { return; }
        let a_b = 1.0 - (-(n as f32) / (BEND_TAU * sr.max(8000.0))).exp();
        let a_e = 1.0 - (-(n as f32) / (EXPR_TAU * sr.max(8000.0))).exp();
        let step = |c: &mut Chan| {
            c.bend += (c.bend_t - c.bend) * a_b;
            if (c.bend_t - c.bend).abs() < 1e-4 { c.bend = c.bend_t; }
            c.press += (c.press_t - c.press) * a_e;
            if (c.press_t - c.press).abs() < 1e-4 { c.press = c.press_t; }
            c.slide += (c.slide_t - c.slide) * a_e;
            if (c.slide_t - c.slide).abs() < 1e-4 { c.slide = c.slide_t; }
        };
        step(&mut self.g);
        for e in self.k.iter_mut().filter(|e| e.used) { step(&mut e.c); }
        self.free_settled();
        self.refresh();
    }

    fn free_settled(&mut self) { for e in self.k.iter_mut() { if e.used && e.c.settled() { e.used = false; } } }
    fn refresh(&mut self) {
        self.any_bend = self.g.bend != 0.0 || self.g.bend_t != 0.0 || self.k.iter().any(|e| e.used && (e.c.bend != 0.0 || e.c.bend_t != 0.0));
    }
    fn any_expr(&self) -> bool {
        self.g.press != 0.0 || self.g.slide != 0.0 || self.g.press_t != 0.0 || self.g.slide_t != 0.0
            || self.k.iter().any(|e| e.used && (e.c.press != 0.0 || e.c.slide != 0.0 || e.c.press_t != 0.0 || e.c.slide_t != 0.0))
    }

    /// any bend active? (otherwise voices may skip the frequency computation)
    #[inline] pub fn bending(&self) -> bool { self.any_bend }
    /// Bend of the voice with this note in semitones (channel + individual note)
    #[inline] pub fn semis(&self, note: f32) -> f32 {
        if !self.any_bend { return 0.0; }
        let mut s = self.g.bend;
        for e in self.k.iter() { if e.used && (e.key - note).abs() < 0.5 { s += e.c.bend; break; } }
        s
    }
    /// like `semis`, with optional note (channel value only if `None`)
    #[inline] pub fn semis_opt(&self, note: Option<f32>) -> f32 { match note { Some(n) => self.semis(n), None => if self.any_bend { self.g.bend } else { 0.0 } } }
    /// Frequency factor of the voice (exactly 1.0 without bend)
    #[inline] pub fn ratio(&self, note: f32) -> f32 { let s = self.semis(note); if s == 0.0 { 1.0 } else { (s * (1.0 / 12.0)).exp2() } }
    /// Channel value of the bend (for sources without individual notes, e.g. VST)
    #[inline] pub fn channel_bend(&self) -> f32 { self.g.bend }
    pub fn channel_bend_target(&self) -> f32 { self.g.bend_t }
    /// greatest pressure across channel and notes (0..1)
    pub fn pressure(&self) -> f32 { self.k.iter().filter(|e| e.used).fold(self.g.press, |m, e| m.max(e.c.press)) }
    /// greatest slide across channel and notes (0..1)
    pub fn slide(&self) -> f32 { self.k.iter().filter(|e| e.used).fold(self.g.slide, |m, e| m.max(e.c.slide)) }
}
impl Default for ModBus { fn default() -> Self { ModBus::new() } }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neutral_is_exact() {
        let b = ModBus::new();
        assert_eq!(b.semis(60.0), 0.0);
        assert_eq!(b.ratio(60.0), 1.0);
        assert!(!b.bending());
    }
    #[test]
    fn global_and_keyed_bend_glide_and_return() {
        let mut b = ModBus::new();
        b.set(None, ModKind::Bend, 2.0);
        b.set(Some(60.0), ModKind::Bend, 5.0);
        assert_eq!(b.semis(60.0), 0.0, "Glättung: noch nichts erreicht");
        for _ in 0..200 { b.advance(64, 48000.0); }
        assert!((b.semis(60.0) - 7.0).abs() < 1e-3, "{}", b.semis(60.0));
        assert!((b.semis(61.0) - 2.0).abs() < 1e-3, "andere Note nur Kanalwert");
        b.set(None, ModKind::Bend, 0.0);
        b.set(Some(60.0), ModKind::Bend, 0.0);
        for _ in 0..400 { b.advance(64, 48000.0); }
        assert_eq!(b.semis(60.0), 0.0);
        assert!(!b.bending());
    }
    #[test]
    fn snap_jumps_and_slots_are_recycled() {
        let mut b = ModBus::new();
        b.set(Some(50.0), ModKind::Bend, 3.0);
        b.snap();
        assert_eq!(b.semis(50.0), 3.0);
        for k in 0..40 { b.set(Some(k as f32), ModKind::Bend, 1.0); }
        assert!(b.bending());
        b.clear_keyed();
        assert_eq!(b.semis(5.0), 0.0);
    }
    #[test]
    fn pressure_and_slide_take_the_maximum() {
        let mut b = ModBus::new();
        b.set(None, ModKind::Pressure, 0.3);
        b.set(Some(64.0), ModKind::Pressure, 0.8);
        b.set(Some(64.0), ModKind::Slide, 0.5);
        b.snap();
        assert!((b.pressure() - 0.8).abs() < 1e-6);
        assert!((b.slide() - 0.5).abs() < 1e-6);
    }
}
