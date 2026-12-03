//! Play aids for MIDI and computer keyboard (port from js/midi.js): chord mode, arpeggio, hold, chord detection and
//! note recording (converting note → degree of the puck). Pure logic without a device, so it stays testable.
use pt_core::{catalog, music, Puck};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum PlayMode { #[default] Normal, Latch, Arp }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ArpDir { #[default] Up, Down, UpDown, Random }

/// Arpeggio grid as a fraction of a step (one step = 1/16)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ArpRate { #[serde(rename = "1/8")] Eighth, #[default] #[serde(rename = "1/16")] Sixteenth, #[serde(rename = "1/32")] ThirtySecond }
impl ArpRate {
    pub const ALL: [ArpRate; 3] = [ArpRate::Eighth, ArpRate::Sixteenth, ArpRate::ThirtySecond];
    pub fn steps(self) -> f64 { match self { ArpRate::Eighth => 2.0, ArpRate::Sixteenth => 1.0, ArpRate::ThirtySecond => 0.5 } }
    pub fn name(self) -> &'static str { match self { ArpRate::Eighth => "1/8", ArpRate::Sixteenth => "1/16", ArpRate::ThirtySecond => "1/32" } }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ChordShape { #[default] Off, Triad, Seventh, Sus2, Sus4, Fifth, Octave }
impl ChordShape {
    pub const ALL: [ChordShape; 7] = [ChordShape::Off, ChordShape::Triad, ChordShape::Seventh, ChordShape::Sus2, ChordShape::Sus4, ChordShape::Fifth, ChordShape::Octave];
    /// Degrees above the played note (counted in a seven-degree scale)
    pub fn degrees(self) -> &'static [i32] {
        match self { ChordShape::Off => &[0], ChordShape::Triad => &[0, 2, 4], ChordShape::Seventh => &[0, 2, 4, 6], ChordShape::Sus2 => &[0, 1, 4], ChordShape::Sus4 => &[0, 3, 4], ChordShape::Fifth => &[0, 4], ChordShape::Octave => &[0, 7] }
    }
    pub fn name(self) -> &'static str {
        match self { ChordShape::Off => "Aus", ChordShape::Triad => "Dreiklang", ChordShape::Seventh => "Septakkord", ChordShape::Sus2 => "Sus2", ChordShape::Sus4 => "Sus4", ChordShape::Fifth => "Quinte", ChordShape::Octave => "Oktave" }
    }
}

/// Next scale degree (key and scale, without chord progression) for a MIDI note; degree 0 = root in octave −1
pub fn scale_deg(midi: i32, key: i32, scale: &str) -> i32 {
    let n = music::scale(scale).steps.len() as i32;
    let near = (((midi - key) as f32 / 12.0) * n as f32).round() as i32;
    let (mut best, mut bd) = (near, i32::MAX);
    for d in (near - n)..=(near + n) {
        let diff = (music::degree_to_midi(d, 0, key, scale, 0) - midi).abs();
        if diff < bd { bd = diff; best = d; }
    }
    best
}

/// Notes of the chord on this note (ascending, the played one comes first in the result only if it is in the scale) – in-scale
pub fn chord_notes(note: u8, shape: ChordShape, key: i32, scale: &str) -> Vec<u8> {
    let shp = shape.degrees();
    if shp.len() < 2 { return vec![note]; }
    let n = music::scale(scale).steps.len() as i32;
    let d = scale_deg(note as i32, key, scale);
    let mut out: Vec<u8> = vec![];
    for k in shp {
        let m = music::degree_to_midi(d + ((*k * n) as f32 / 7.0).round() as i32, 0, key, scale, 0);
        if (0..=127).contains(&m) && !out.contains(&(m as u8)) { out.push(m as u8); }
    }
    out.sort();
    out
}

/// The n-th note of the arpeggio from the (ascending sorted) notes
pub fn arp_pick(notes: &[u8], dir: ArpDir, count: u64) -> Option<u8> {
    let n = notes.len();
    if n == 0 { return None; }
    let c = count as usize;
    let i = match dir {
        ArpDir::Up => c % n,
        ArpDir::Down => n - 1 - (c % n),
        ArpDir::UpDown => { let per = (2 * n).saturating_sub(2).max(1); let k = c % per; if k < n { k } else { per - k } }
        ArpDir::Random => (rand01(7919, count) * n as f32) as usize % n,
    };
    notes.get(i).copied()
}
fn rand01(a: u64, b: u64) -> f32 {
    let mut x = a.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ b.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 30; x = x.wrapping_mul(0x94D0_49BB_1331_11EB); x ^= x >> 27;
    ((x >> 40) as f32) / (1u64 << 24) as f32
}

const CHORD_TYPES: &[(&[i32], &str)] = &[
    (&[0, 4, 7], ""), (&[0, 3, 7], "m"), (&[0, 3, 6], "dim"), (&[0, 4, 8], "aug"), (&[0, 2, 7], "sus2"), (&[0, 5, 7], "sus4"),
    (&[0, 4, 7, 10], "7"), (&[0, 4, 7, 11], "maj7"), (&[0, 3, 7, 10], "m7"), (&[0, 3, 6, 10], "m7b5"), (&[0, 3, 6, 9], "dim7"),
    (&[0, 3, 7, 11], "m(maj7)"), (&[0, 4, 7, 9], "6"), (&[0, 3, 7, 9], "m6"), (&[0, 5, 7, 10], "7sus4"), (&[0, 4, 8, 10], "aug7"),
    (&[0, 2, 4, 7], "add9"), (&[0, 2, 3, 7], "m(add9)"), (&[0, 2, 4, 7, 10], "9"), (&[0, 2, 4, 7, 11], "maj9"), (&[0, 2, 3, 7, 10], "m9"), (&[0, 7], "5"),
];

/// Chord name from MIDI notes, e.g. [57, 60, 64, 67] → "Am7", [64, 67, 72] → "C/E"; `None` if nothing matches
pub fn chord_name(notes: &[u8], names: &[&str; 12]) -> Option<String> {
    if notes.len() < 2 { return None; }
    let mut pcs: Vec<i32> = notes.iter().map(|n| (*n % 12) as i32).collect();
    pcs.sort(); pcs.dedup();
    if pcs.len() < 2 { return None; }
    let bass = (*notes.iter().min()? % 12) as i32;
    let sig = |root: i32| -> Vec<i32> { let mut v: Vec<i32> = pcs.iter().map(|x| (x - root + 12) % 12).collect(); v.sort(); v };
    if let Some((_, s)) = CHORD_TYPES.iter().find(|(iv, _)| **iv == sig(bass)[..]) { return Some(format!("{}{}", names[bass as usize], s)); }
    for (iv, s) in CHORD_TYPES { for root in &pcs { if **iv == sig(*root)[..] { return Some(format!("{}{}/{}", names[*root as usize], s, names[bass as usize])); } } }
    None
}

/// Does this puck type play notes as degrees (chord mode only there, not on the chord puck)?
pub fn chordable(ty: &str) -> bool { ty != "chord" && catalog::note_cfg(ty).is_some_and(|c| matches!(c.unit, catalog::NoteUnit::Deg)) }
/// Drum puck (a hit switches the step on)
pub fn is_drum(ty: &str) -> bool { matches!(ty, "kick" | "snare" | "hat" | "noise" | "perc") }

/// Degree the puck gets for this MIDI note during note recording: closest to the note, then folded octave-wise into the range of the
/// puck (instead of sticking to the edge). For slicer: slice; for Step CV: value near the middle.
pub fn degree_for(p: &Puck, midi: i32, key: i32, scale: &str) -> Option<i32> {
    let cfg = catalog::note_cfg(&p.ty)?;
    match cfg.unit {
        catalog::NoteUnit::Slice => Some((midi - 36).clamp(cfg.min, cfg.max)),
        catalog::NoteUnit::Val => Some((midi - 60).clamp(cfg.min, cfg.max)),
        _ => {
            let root = cfg.root_of(p);
            let n = music::scale(scale).steps.len() as i32;
            let (mut best, mut bd) = (0, i32::MAX);
            for d in -4 * n..=4 * n {
                let diff = (music::degree_to_midi(root + d, cfg.base, key, scale, 0) - midi).abs();
                if diff < bd { bd = diff; best = d; }
            }
            Some(fold(best, cfg.min, cfg.max, n))
        }
    }
}
pub fn fold(mut d: i32, min: i32, max: i32, n: i32) -> i32 {
    if n <= 0 { return d.clamp(min, max); }
    while d > max { d -= n; }
    while d < min { d += n; }
    d.clamp(min, max)
}

#[cfg(test)]
mod tests {
    use super::*;
    const N: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
    #[test] fn triad_in_c_major() {
        assert_eq!(chord_notes(60, ChordShape::Triad, 0, "major"), vec![60, 64, 67]);
        assert_eq!(chord_notes(62, ChordShape::Triad, 0, "major"), vec![62, 65, 69]);
        assert_eq!(chord_notes(60, ChordShape::Off, 0, "major"), vec![60]);
        assert_eq!(chord_notes(60, ChordShape::Octave, 0, "major"), vec![60, 72]);
    }
    #[test] fn arp_orders() {
        let v = [60u8, 64, 67];
        let seq = |d| (0..6).map(|i| arp_pick(&v, d, i).unwrap()).collect::<Vec<_>>();
        assert_eq!(seq(ArpDir::Up), vec![60, 64, 67, 60, 64, 67]);
        assert_eq!(seq(ArpDir::Down), vec![67, 64, 60, 67, 64, 60]);
        assert_eq!(seq(ArpDir::UpDown), vec![60, 64, 67, 64, 60, 64]);
        assert!(seq(ArpDir::Random).iter().all(|n| v.contains(n)));
        assert_eq!(arp_pick(&[], ArpDir::Up, 3), None);
        assert_eq!(arp_pick(&[60], ArpDir::UpDown, 5), Some(60));
    }
    #[test] fn chord_names() {
        assert_eq!(chord_name(&[57, 60, 64, 67], &N).as_deref(), Some("Am7"));
        assert_eq!(chord_name(&[60, 64, 67], &N).as_deref(), Some("C"));
        assert_eq!(chord_name(&[64, 67, 72], &N).as_deref(), Some("C/E"));
        assert_eq!(chord_name(&[60], &N), None);
        assert_eq!(chord_name(&[60, 61, 62], &N), None);
    }
    #[test] fn degree_roundtrip_for_bass() {
        let mut p = Puck::new(2, "bass", 0.0, 0.0);
        p.a = 0.5;
        let cfg = catalog::note_cfg("bass").unwrap();
        for d in cfg.min..=cfg.max {
            let m = music::degree_to_midi(cfg.root_of(&p) + d, cfg.base, 2, "minor", 0);
            assert_eq!(degree_for(&p, m, 2, "minor"), Some(d), "deg {d}");
        }
    }
    #[test] fn folding_into_range() {
        assert_eq!(fold(20, -7, 7, 7), 6);
        assert_eq!(fold(-20, -7, 7, 7), -6);
        assert_eq!(fold(3, -7, 7, 7), 3);
    }
    #[test] fn slicer_and_drum_helpers() {
        let p = Puck::new(2, "slicer", 0.0, 0.0);
        assert_eq!(degree_for(&p, 38, 0, "minor"), Some(2));
        assert!(is_drum("kick") && !is_drum("bass"));
        assert!(chordable("bass") && !chordable("chord") && !chordable("kick"));
    }
    #[test] fn rates() { assert_eq!(ArpRate::Eighth.steps(), 2.0); assert_eq!(ArpRate::ALL.len(), 3); }
}
