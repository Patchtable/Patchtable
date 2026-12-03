//! Puck catalog (metadata per type) and the type-dependent rules from `js/types.js`:
//! kind (`kind`), step ring (`has_pattern`, auto pattern), notes per step, hold/slide/accent (`step_fx`),
//! envelopes, mod matrix (`mod_in`), cable rules and cleanup of the extra values (`clean_ex`).
//! Source of the metadata: `assets/puck-catalog.json` (generated from `js/types.js`, extended with `sample` and `vst`).
use crate::model::{Env, Puck};
use crate::music;
use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::sync::OnceLock;

#[derive(Debug, Clone, Deserialize)]
pub struct TypeInfo {
    pub label: String,
    pub kind: String, // master | source | fx | mod | bus
    pub color: String,
    pub glyph: Option<String>,
    pub hint: Option<String>,
    #[serde(rename = "defA")]
    pub def_a: Option<f32>,
    #[serde(rename = "defB")]
    pub def_b: Option<f32>,
    #[serde(rename = "defC")]
    pub def_c: Option<f32>,
    pub fresh: Option<u32>,
    pub a: Option<String>,
    pub b: Option<String>,
    pub c: Option<String>,
}

static RAW: &str = include_str!("../../../assets/puck-catalog.json");
static CAT: OnceLock<HashMap<String, TypeInfo>> = OnceLock::new();

pub fn all() -> &'static HashMap<String, TypeInfo> {
    CAT.get_or_init(|| serde_json::from_str(RAW).expect("puck-catalog.json"))
}
pub fn info(ty: &str) -> Option<&'static TypeInfo> { all().get(ty) }
pub fn is_known(ty: &str) -> bool { all().contains_key(ty) }
/// All type identifiers in fixed (alphabetical) order
pub fn type_ids() -> Vec<&'static str> {
    let mut v: Vec<&'static str> = all().keys().map(|s| s.as_str()).collect();
    v.sort_unstable();
    v
}

// ------------------------------------------------------------------------------------------------ Art
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind { Master, Source, Fx, Mod, Bus }

/// Kind of a type (`None` for an unknown type)
pub fn kind(ty: &str) -> Option<Kind> {
    match info(ty)?.kind.as_str() {
        "master" => Some(Kind::Master),
        "source" => Some(Kind::Source),
        "fx" => Some(Kind::Fx),
        "mod" => Some(Kind::Mod),
        "bus" => Some(Kind::Bus),
        _ => None,
    }
}
pub fn is_source(ty: &str) -> bool { kind(ty) == Some(Kind::Source) }
pub fn is_fx(ty: &str) -> bool { kind(ty) == Some(Kind::Fx) }
pub fn is_mod(ty: &str) -> bool { kind(ty) == Some(Kind::Mod) }
pub fn is_bus(ty: &str) -> bool { kind(ty) == Some(Kind::Bus) }
pub fn is_master(ty: &str) -> bool { ty == "master" }
/// Does the type have a third control (name present in the catalog)?
pub fn has_c(ty: &str) -> bool { info(ty).is_some_and(|i| i.c.is_some()) }

/// Maximum number of slaves; key 1 belongs to the master, slaves use keys 2–9
pub const BUS_MAX: usize = 8;
pub const BUS_KEYS: [u8; 8] = [2, 3, 4, 5, 6, 7, 8, 9];
pub const MAX_EXTRA_CABLES: usize = 24;
pub const HOLD_MAX: u8 = 8;
pub const RAT_MAX: u8 = 4;
pub const SHIFT_MAX: i8 = 50;
pub const SHIFT_CYCLE: [i8; 5] = [0, 10, 25, -10, -25];
pub const PROB_CYCLE: [u8; 4] = [100, 75, 50, 25];
pub const ACCENT_GAIN: f32 = 1.5;
pub const QUANT_RANGE: i32 = 7;
/// Modulators that can move the pitch of their target as scale quantizers
pub const QUANT_MODS: [&str; 2] = ["random", "stepcv"];
pub const PAT_LEN_MIN: usize = 2;
pub const PAT_LEN_MAX: usize = 64;
/// Extra values that point to another puck (sidechain trigger, ducking trigger)
pub const EX_REFS: [&str; 2] = ["sc", "dk"];

// ------------------------------------------------------------------------------------------------ Hilfstabellen
pub const FM_RATIOS: [f32; 8] = [0.5, 1.0, 1.5, 2.0, 3.0, 4.0, 5.0, 7.0];
pub struct ChordDef { pub name: &'static str, pub deg: &'static [i32] }
pub const CHORDS: [ChordDef; 6] = [
    ChordDef { name: "Dreiklang", deg: &[0, 2, 4] },
    ChordDef { name: "Septakkord", deg: &[0, 2, 4, 6] },
    ChordDef { name: "Sus2", deg: &[0, 1, 4] },
    ChordDef { name: "Sus4", deg: &[0, 3, 4] },
    ChordDef { name: "Add9", deg: &[0, 2, 4, 8] },
    ChordDef { name: "Quinte", deg: &[0, 4, 7] },
];
/// Slicer: (steps per part, label)
pub const SLICES: [(f32, &str); 4] = [(4.0, "1/4"), (2.0, "1/8"), (1.0, "1/16"), (0.5, "1/32")];
pub const STUT_LEN: [u32; 6] = [1, 2, 3, 4, 6, 8];
pub const FILTER_TYPES: [&str; 3] = ["lowpass", "highpass", "bandpass"];
pub const DIST_TYPES: [&str; 4] = ["Weich (Tanh)", "Hart (Clip)", "Wavefolder", "Chebyshev"];
pub const BASS_WAVES: [&str; 4] = ["sawtooth", "square", "triangle", "sine"];
pub const ARP_WAVES: [(&str, &str); 4] = [("square", "sawtooth"), ("sawtooth", "sawtooth"), ("triangle", "triangle"), ("sine", "sine")];
pub const DELAY_DIVS: [(u32, &str); 6] = [(1, "1/16"), (2, "1/8"), (3, "1/8."), (4, "1/4"), (6, "1/4."), (8, "1/2")];
pub const RANDOM_RATES: [(u32, &str); 6] = [(1, "1/16"), (2, "1/8"), (4, "1/4"), (8, "1/2"), (16, "1 Takt"), (32, "2 Takte")];
pub const GATE_DIVS: [(u32, &str); 6] = [(1, "alle"), (2, "jeder 2."), (3, "jeder 3."), (4, "jeder 4."), (6, "jeder 6."), (8, "jeder 8.")];
pub const RING_WAVES: [&str; 4] = ["sine", "triangle", "square", "sawtooth"];
pub const LPG_MODES: [&str; 3] = ["nur Lautstärke", "beides", "nur Filter"];
pub const SHIMMER_INTERVALS: [i32; 4] = [12, 19, 24, -12];
pub const PERC_KINDS: [&str; 5] = ["Tom", "Rimshot", "Cowbell", "Offenes Hat", "Clave"];
pub const MODAL_MATERIALS: [&str; 4] = ["Marimba", "Glocke", "Glas", "Röhre"];
pub const WAVE_TABLES: [(&str, [&str; 4]); 5] = [
    ("Klassik", ["Sinus", "Dreieck", "Sägezahn", "Rechteck"]),
    ("Orgel", ["Flöte", "Register 8′ 4′", "Volles Werk", "Schnarre"]),
    ("Vokal", ["U", "O", "A", "I"]),
    ("Glas", ["Grundton", "Glocke", "Glas", "Funkeln"]),
    ("Digital", ["Puls 50 %", "Puls 25 %", "Puls 12 %", "Puls 6 %"]),
];
/// Sample puck, third control: playback mode
pub const SAMPLE_MODES: [&str; 5] = ["Einzelschlag", "Gehalten (Gate)", "Schleife", "Rückwärts", "Ping-Pong"];

/// Index into a list of length `len` from a control value 0..1 (`pick` from types.js)
pub fn pick(len: usize, t: f32) -> usize {
    if len == 0 { return 0; }
    (((t as f64) * len as f64).floor().max(0.0) as usize).min(len - 1)
}
/// Frequency shift of the SHIFT puck: center = off, exponential towards the edges (10 … 1000 Hz)
pub fn shift_hz(a: f32) -> f32 {
    let x = (a - 0.5) * 2.0;
    if x.abs() < 0.03 { 0.0 } else { x.signum() * 10.0 * 100f32.powf(x.abs()) }
}
/// Parts of the slicer (2…16) from control a
pub fn slices_of(a: f32) -> u32 { 2 + js_round(a as f64 * 14.0) as u32 }
pub fn wave_table_index(c: f32) -> usize { pick(WAVE_TABLES.len(), c) }

/// `Math.round` as in JavaScript (halves round up)
pub fn js_round(x: f64) -> i64 { (x + 0.5).floor() as i64 }

// ------------------------------------------------------------------------------------------------ Typ-Gruppen
/// Palette: tabs → groups (a divider sits between the groups), order of the bar
pub const PALETTE_TABS: [(&str, &[&[&str]]); 4] = [
    ("source", &[
        &["kick", "snare", "hat", "perc"],
        &["noise", "bass", "fat", "arp", "pad", "chord", "fm", "wave", "pluck", "modal", "granular", "slicer", "sample", "vst"],
    ]),
    ("tone", &[
        &["filter", "autofilter", "formant", "lpg", "reso"],
        &["dist", "crush", "ring", "fshift", "pitch"],
        &["comp", "sidechain", "bus"],
    ]),
    ("space", &[
        &["delay", "pingpong", "tape", "stutter"],
        &["reverb", "shimmer"],
        &["chorus", "flanger", "phaser", "tremolo"],
    ]),
    ("mod", &[&["lfo", "env", "random", "stepcv", "follow", "gate", "touch"]]),
];
/// All palette types in bar order
pub fn palette() -> Vec<&'static str> {
    PALETTE_TABS.iter().flat_map(|(_, g)| g.iter().flat_map(|x| x.iter().copied())).collect()
}

/// Types that can follow the chord progression (melody and pad voices)
pub fn follows_prog(ty: &str) -> bool {
    matches!(ty, "bass" | "arp" | "fm" | "fat" | "wave" | "chord" | "pad" | "pluck" | "modal" | "reso" | "vst")
}
/// Sources that play a sample
pub fn uses_sample(ty: &str) -> bool { matches!(ty, "granular" | "slicer" | "sample") }
/// Default sample of a type: slicer starts with the drum kit, granular and sample puck with "clap"
pub fn default_sample(ty: &str) -> Option<&'static str> {
    match ty { "slicer" => Some("builtin:kit"), "granular" | "sample" => Some("builtin:clap"), _ => None }
}
/// Built-in samples of the engine (names as in samples.js)
pub const BUILTIN_SAMPLES: [&str; 5] = ["clap", "rim", "tom", "chime", "kit"];
pub fn is_builtin_sample(r: &str) -> bool { r.starts_with("builtin:") }
/// `builtin:<id>`-Referenz bilden (unbekannte Namen → clap)
pub fn builtin_ref(id: &str) -> String {
    format!("builtin:{}", if BUILTIN_SAMPLES.contains(&id) { id } else { "clap" })
}

// ------------------------------------------------------------------------------------------------ Muster (Step-Ring)
/// Pattern length of a puck in steps (2–64, default 16)
pub fn pat_len(p: &Puck) -> usize {
    let l = p.len as usize;
    if (PAT_LEN_MIN..=PAT_LEN_MAX).contains(&l) { l } else { 16 }
}
/// Does this puck type have an editable step ring?
pub fn has_pattern(ty: &str) -> bool { auto_kind(ty).is_some() }
/// Which control generates the auto pattern (`"a"`, `"b"`, `"c"`); turning it discards custom steps when the pattern changes
pub fn pattern_param(ty: &str) -> Option<&'static str> {
    match ty {
        "kick" | "snare" | "hat" | "bass" | "noise" | "perc" | "sample" => Some("a"),
        "arp" | "stutter" | "vst" => Some("b"),
        "chord" => Some("c"),
        _ => None,
    }
}
fn auto_kind(ty: &str) -> Option<()> {
    match ty {
        "slicer" | "kick" | "snare" | "hat" | "bass" | "arp" | "noise" | "fm" | "chord" | "fat" | "wave" | "perc" | "pluck" | "modal"
        | "stepcv" | "stutter" | "sample" | "vst" | "granular" => Some(()),
        _ => None,
    }
}
fn eu(k: i64, n: usize, rot: i64) -> Vec<bool> {
    let k = k.clamp(1, n as i64) as usize;
    let r = (js_round(rot as f64 * n as f64 / 16.0)) % n as i64;
    music::euclid(k, n, r as i32)
}
fn r(x: f32, mul: f64) -> i64 { js_round(x as f64 * mul) }
/// Auto pattern (Euclidean from a control) in the puck's pattern length; `None` without a step ring
pub fn auto_pattern(p: &Puck) -> Option<Vec<bool>> {
    let n = pat_len(p);
    Some(match p.ty.as_str() {
        "slicer" => eu(8, n, 0),
        "kick" => eu(1 + r(p.a, 15.0), n, 0),
        "snare" => eu(1 + r(p.a, 7.0), n, 4),
        "hat" => eu(2 + r(p.a, 14.0), n, 2),
        "bass" => eu(2 + r(p.a, 10.0), n, 0),
        "arp" => eu(4 + r(p.b, 12.0), n, 0),
        "noise" => eu(1 + r(p.a, 15.0), n, 2),
        "fm" => eu(5, n, 0),
        "chord" => eu(2 + r(p.c, 6.0), n, 2),
        "fat" => eu(6, n, 2),
        "wave" => eu(4, n, 0),
        // neun Instrumente (Tom, Rimshot, Cowbell, offenes Hat, Clave, Conga, Bongo, Tamburin, Woodblock)
        "perc" => eu(1 + r(p.a, 7.0), n, [4, 4, 2, 6, 10, 3, 5, 1, 7, 5, 8, 11, 3, 6, 2, 9][variant_of_l(p, 9, 16)]),
        "pluck" => eu(5, n, 2),
        "modal" => eu(4, n, 0),
        "stepcv" => vec![true; n],
        // Granular: every step starts the cloud (as in the HTML version, where every step was played); steps can be switched off
        "granular" => vec![true; n],
        "sample" => eu(1 + r(p.a, 15.0), n, 0),
        "vst" => eu(4 + r(p.b, 12.0), n, 0),
        "stutter" => {
            let e = music::euclid(r(p.b, 4.0).max(0) as usize, 4, 3);
            let mut out = vec![false; n];
            for j in 0..4 { if e[j] { out[(j * n) / 4] = true; } }
            out
        }
        _ => return None,
    })
}
/// Custom steps if they match the length, otherwise the auto pattern
pub fn active_pattern(p: &Puck) -> Option<Vec<bool>> {
    match &p.steps {
        Some(s) if s.len() == pat_len(p) && has_pattern(&p.ty) => Some(s.clone()),
        _ => auto_pattern(p),
    }
}

// ------------------------------------------------------------------------------------------------ Notes per step
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoteUnit {
    /// Scale degrees relative to the puck's root note (follow key and scale)
    Deg,
    /// Number of the part (slicer)
    Slice,
    /// Value instead of a note (Step CV)
    Val,
    /// Semitones (sample puck)
    Semi,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RootFn { Zero, A14, A6 }
#[derive(Debug, Clone, Copy)]
pub struct NoteCfg {
    pub unit: NoteUnit,
    pub min: i32,
    pub max: i32,
    /// MIDI note of C in the reference octave
    pub base: i32,
    pub root: RootFn,
    /// automatic melody (by hit count)
    pub seq: &'static [i32],
}
impl NoteCfg {
    /// Root note of the puck in scale degrees (from control a)
    pub fn root_of(&self, p: &Puck) -> i32 {
        match self.root { RootFn::Zero => 0, RootFn::A14 => r(p.a, 14.0) as i32, RootFn::A6 => r(p.a, 6.0) as i32 }
    }
}
pub fn note_cfg(ty: &str) -> Option<&'static NoteCfg> {
    const BASS: NoteCfg = NoteCfg { unit: NoteUnit::Deg, min: -7, max: 7, base: 36, root: RootFn::Zero, seq: &[0, 0, 3, 0, 2, 0, 3, 1] };
    const ARP: NoteCfg = NoteCfg { unit: NoteUnit::Deg, min: -7, max: 12, base: 48, root: RootFn::A14, seq: &[0, 2, 4, 2, 5, 4, 2, 1] };
    const FM: NoteCfg = NoteCfg { unit: NoteUnit::Deg, min: -7, max: 12, base: 48, root: RootFn::A14, seq: &[0, 2, 4, 2, 5, 3, 1, 4] };
    const FAT: NoteCfg = NoteCfg { unit: NoteUnit::Deg, min: -7, max: 12, base: 36, root: RootFn::A14, seq: &[0, 0, 2, 0, 3, 0, 4, 2] };
    const WAVE: NoteCfg = NoteCfg { unit: NoteUnit::Deg, min: -7, max: 12, base: 48, root: RootFn::A14, seq: &[0, 4, 2, 5, 0, 7, 4, 2] };
    const CHORD: NoteCfg = NoteCfg { unit: NoteUnit::Deg, min: -7, max: 7, base: 48, root: RootFn::A6, seq: &[0] };
    const PLUCK: NoteCfg = NoteCfg { unit: NoteUnit::Deg, min: -7, max: 12, base: 48, root: RootFn::A14, seq: &[0, 2, 4, 2, 5, 3, 1, 4] };
    const MODAL: NoteCfg = NoteCfg { unit: NoteUnit::Deg, min: -7, max: 12, base: 60, root: RootFn::A14, seq: &[0, 4, 2, 5, 3, 1, 4, 2] };
    const SLICER: NoteCfg = NoteCfg { unit: NoteUnit::Slice, min: 0, max: 15, base: 0, root: RootFn::Zero, seq: &[0, 1, 2, 3, 4, 5, 6, 7] };
    const STEPCV: NoteCfg = NoteCfg { unit: NoteUnit::Val, min: -7, max: 7, base: 48, root: RootFn::Zero, seq: &[0, 3, -2, 5, 1, -4, 2, 6] };
    const SAMPLE: NoteCfg = NoteCfg { unit: NoteUnit::Semi, min: -12, max: 12, base: 60, root: RootFn::Zero, seq: &[0] };
    const VST: NoteCfg = NoteCfg { unit: NoteUnit::Deg, min: -7, max: 12, base: 48, root: RootFn::A14, seq: &[0, 2, 4, 2, 5, 4, 2, 1] };
    Some(match ty {
        "bass" => &BASS, "arp" => &ARP, "fm" => &FM, "fat" => &FAT, "wave" => &WAVE, "chord" => &CHORD, "pluck" => &PLUCK,
        "modal" => &MODAL, "slicer" => &SLICER, "stepcv" => &STEPCV, "sample" => &SAMPLE, "vst" => &VST,
        _ => return None,
    })
}
pub fn has_notes(ty: &str) -> bool { note_cfg(ty).is_some() }
/// Scale quantizer target: pucks with notes in degrees (not slice, not Step CV, not semitones)
pub fn pitchable(ty: &str) -> bool { note_cfg(ty).is_some_and(|c| c.unit == NoteUnit::Deg) }
/// Pitch per step (`pat_len` entries): `Some` for an active step, otherwise `None`; `None` entirely without notes
pub fn note_table(p: &Puck) -> Option<Vec<Option<i32>>> {
    let cfg = note_cfg(&p.ty)?;
    let pat = active_pattern(p)?;
    let mut hit = 0usize;
    Some(pat.iter().enumerate().map(|(i, &on)| {
        if !on { return None; }
        let auto = cfg.seq[hit % cfg.seq.len()];
        hit += 1;
        let own = p.notes.as_ref().and_then(|n| n.get(i).copied().flatten());
        Some(own.map_or(auto, |o| o.clamp(cfg.min, cfg.max)))
    }).collect())
}

// ------------------------------------------------------------------------------------------------ Haltedauer, Slide, Akzent
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct StepFx { pub hold: bool, pub slide: bool, pub acc: bool }
pub fn step_fx(ty: &str) -> Option<StepFx> {
    let f = |hold, slide, acc| Some(StepFx { hold, slide, acc });
    match ty {
        "bass" | "arp" | "fm" | "fat" | "wave" => f(true, true, true),
        "chord" => f(true, false, true),
        "pluck" | "modal" | "slicer" | "sample" => f(false, false, true),
        "vst" => f(true, true, true),
        _ => None,
    }
}
/// Hold length of step i (1…HOLD_MAX)
pub fn hold_at(p: &Puck, i: usize) -> u8 {
    match p.hold.as_ref().and_then(|h| h.get(i)) { Some(&h) if h >= 1 => h.min(HOLD_MAX), _ => 1 }
}
pub fn slide_at(p: &Puck, i: usize) -> bool { p.slide.as_ref().and_then(|s| s.get(i)).copied().unwrap_or(false) }
pub fn acc_at(p: &Puck, i: usize) -> bool { p.acc.as_ref().and_then(|s| s.get(i)).copied().unwrap_or(false) }
pub fn prob_at(p: &Puck, i: usize) -> u8 { match p.prob.as_ref().and_then(|s| s.get(i)) { Some(&v) if v < 100 => v, _ => 100 } }
pub fn rat_at(p: &Puck, i: usize) -> u8 { match p.rat.as_ref().and_then(|s| s.get(i)) { Some(&v) if v > 1 => v.min(RAT_MAX), _ => 1 } }
pub fn shf_at(p: &Puck, i: usize) -> i8 { p.shf.as_ref().and_then(|s| s.get(i)).copied().unwrap_or(0) }

/// How long step i sounds (`noteSpan`): `(hold, tie, d)`; `mono` = monophonic voice
pub fn note_span(pat: &[bool], note: &[Option<i32>], hold: Option<&[u8]>, slide: Option<&[bool]>, i: usize, mono: bool) -> (usize, bool, usize) {
    let n = pat.len();
    let mut d = n;
    for k in 1..n {
        let j = (i + k) % n;
        if pat[j] && note.get(j).copied().flatten().is_some() { d = k; break; }
    }
    let h = match hold.and_then(|h| h.get(i)) { Some(&h) if h >= 1 => h.min(HOLD_MAX) as usize, _ => 1 };
    let tie = mono && slide.is_some_and(|s| d < n && s.get((i + d) % n).copied().unwrap_or(false));
    (if tie { d } else if mono { h.min(d) } else { h }, tie, d)
}

// ------------------------------------------------------------------------------------------------ Envelope (ADSR)
/// Default envelope of the type (a, d, s, r in 0..1); `None` = the type has none
pub fn env_defaults(ty: &str) -> Option<Env> {
    let e = |a, d, s, r| Some(Env { a, d, s, r });
    match ty {
        "bass" => e(0.17, 0.62, 0.0, 0.3),
        "arp" => e(0.1, 0.52, 0.0, 0.25),
        "fm" => e(0.05, 0.7, 0.0, 0.4),
        "chord" => e(0.17, 0.65, 0.0, 0.35),
        "fat" => e(0.2, 0.6, 0.3, 0.35),
        "wave" => e(0.12, 0.6, 0.45, 0.4),
        "pad" => e(0.55, 0.6, 0.85, 0.55),
        // Sample sources: default matches the engine without its own envelope (A 2 ms, D ≈ 50 ms, S 1, R 30 ms, see `AdsrTimes::DEFAULT`)
        "sample" | "slicer" | "granular" => e(0.0, 0.14, 1.0, 0.0),
        _ => None,
    }
}
pub fn env_has(ty: &str) -> bool { env_defaults(ty).is_some() }
/// Envelope in seconds `(A, D, S, R)`; pad has times four times as long
pub fn env_times(e: &Env, ty: &str) -> (f32, f32, f32, f32) {
    let k = if ty == "pad" { 4.0 } else { 1.0 };
    (music::exp_map(e.a, 0.002, 0.4) * k, music::exp_map(e.d, 0.03, 1.2) * k, e.s, music::exp_map(e.r, 0.03, 1.5) * k)
}

// ------------------------------------------------------------------------------------------------ Mod matrix and cable rules
/// What a modulator can move on a puck: `d` = default target (`"a"|"b"|"c"` = this control, `"vol"`, `"filter"`),
/// `k` = controls with their own input
#[derive(Debug, Clone, Copy)]
pub struct ModIn { pub d: &'static str, pub k: &'static str }
pub fn mod_in(ty: &str) -> Option<ModIn> {
    let m = |d, k| Some(ModIn { d, k });
    match ty {
        "kick" | "snare" | "hat" | "granular" => m("vol", ""),
        "noise" | "bass" => m("b", "b"),
        // F3 (QA 24.11.): Arp, Chord and FM have no filter cutoff input (control a is only the root note read by the sequencer):
        // the default target is the level or, for FM, the index (b, acts live) – that is where a modulator is actually audible
        "arp" => m("vol", ""),
        "pad" => m("b", "ab"),
        "fm" => m("b", "b"),
        "chord" => m("vol", ""),
        "fat" => m("c", "abc"),
        "wave" => m("b", "ab"),
        "perc" => m("vol", "b"),
        "pluck" | "modal" => m("vol", "a"),
        "slicer" | "sample" => m("vol", "b"),
        "vst" => m("vol", ""),
        "bus" => m("a", "ab"),
        "filter" | "delay" | "reverb" | "dist" | "ring" | "lpg" | "shimmer" => m("a", "ab"),
        "phaser" | "chorus" | "crush" | "flanger" | "autofilter" | "comp" | "reso" => m("c", "abc"),
        "tremolo" => m("vol", "abc"),
        "sidechain" => m("vol", ""),
        "pingpong" | "pitch" | "tape" => m("b", "abc"),
        "fshift" | "formant" => m("a", "abc"),
        _ => None,
    }
}
/// Inputs a puck type offers to a modulator (`tp` values; `""` = default, then controls, then `"level"`)
pub fn tp_choices(ty: &str, mod_ty: &str) -> Vec<&'static str> {
    let pitch = QUANT_MODS.contains(&mod_ty) && pitchable(ty);
    let mut out = vec![""];
    if let Some(mi) = mod_in(ty) {
        for c in mi.k.chars() {
            if mi.d.len() == 1 && mi.d.starts_with(c) { continue; }
            out.push(match c { 'a' => "a", 'b' => "b", _ => "c" });
        }
    }
    if pitch { out.push("pitch"); }
    out.push("level");
    out
}
/// May a GATE modulator take this type as a target? (only sources with a step ring)
pub fn gate_target(ty: &str) -> bool { is_source(ty) && has_pattern(ty) }
/// May a modulator of type `mod_ty` modulate a puck of type `target_ty`?
pub fn mod_target_ok(mod_ty: &str, target_ty: &str) -> bool {
    match kind(target_ty) { None | Some(Kind::Mod) | Some(Kind::Master) => false, _ => mod_ty != "gate" || gate_target(target_ty) }
}
/// May a signal run from `from` to `to`? Sources/effects → effects and slaves; slaves → effects only
pub fn audio_target_ok(from_ty: &str, to_ty: &str) -> bool {
    match (kind(from_ty), kind(to_ty)) {
        (Some(Kind::Bus), Some(Kind::Fx)) => true,
        (Some(Kind::Source) | Some(Kind::Fx), Some(Kind::Fx) | Some(Kind::Bus)) => true,
        _ => false,
    }
}
/// Does the puck have an output jack? (sources, effects, slaves, modulators – not the master)
pub fn has_socket(ty: &str) -> bool { matches!(kind(ty), Some(Kind::Source | Kind::Fx | Kind::Bus | Kind::Mod)) }
/// Does the puck carry an audio signal (source, effect, slave)?
pub fn is_audio_node(ty: &str) -> bool { matches!(kind(ty), Some(Kind::Source | Kind::Fx | Kind::Bus)) }

// ------------------------------------------------------------------------------------------------ Zusatzwerte
fn int_of(v: &Value) -> Option<i64> {
    match v {
        Value::Number(n) => n.as_i64().or_else(|| n.as_f64().filter(|f| f.is_finite() && f.fract() == 0.0 && f.abs() < 9e15).map(|f| f as i64)),
        _ => None,
    }
}
/// Integer `ex` keys with their allowed range (sound variants, sampler, VST), see STATUS.md in the sources
pub const EX_INT_KEYS: &[(&str, i64, i64)] = &[
    ("var", 0, 63), ("kit", 0, 3), ("voicing", 0, 2), ("chord", 0, 5),
    ("sm_mode", 0, 5), ("sm_bmode", 0, 1), ("sm_dir", 0, 2), ("sm_root", 0, 127), ("sm_key", 0, 2), ("sm_rr", 0, 8),
    ("sl_mode", 0, 1),
    ("gr_win", 0, 9), ("gr_dir", 0, 2), ("gr_key", 0, 2), ("gr_mode", 0, 1),
    ("vst_a", 0, 4_294_967_295), ("vst_b", 0, 4_294_967_295), ("vst_c", 0, 4_294_967_295),
    // Effects and modulators
    ("mode", 0, 6), ("room", 0, 7), ("voice", 0, 4), ("band", 0, 2), ("type", 0, 4),
    ("fkind", 0, 5), ("dkind", 0, 4), ("cmode", 0, 3), ("ival", 0, 4), ("fwave", 0, 1), ("stages", 4, 12), ("voices", 2, 6), ("shape", 0, 8),
];
/// Numeric `ex` keys (clamped)
pub const EX_FLOAT_KEYS: &[(&str, f64, f64)] = &[
    ("sat", 0.0, 1.0), ("hum", 0.0, 1.0), ("dec", 0.0, 1.0), ("wid", 0.0, 1.0), ("len", 0.0, 1.0), ("tune", -12.0, 12.0), ("pan", -1.0, 1.0),
    ("sm_start", 0.0, 1.0), ("sm_end", 0.0, 1.0), ("sm_lstart", 0.0, 1.0), ("sm_lend", 0.0, 1.0), ("sm_xf", 0.0, 500.0), ("sm_fine", -1200.0, 1200.0),
    ("sm_vel", 0.0, 1.0), ("sm_gain", -60.0, 24.0), ("sm_pan", -1.0, 1.0), ("sm_rnd", 0.0, 1.0),
    ("sl_start", 0.0, 1.0), ("sl_end", 0.0, 1.0), ("sl_vel", 0.0, 1.0), ("sl_pan", -1.0, 1.0),
    ("gr_scan", -2.0, 2.0), ("gr_start", 0.0, 1.0), ("gr_end", 0.0, 1.0), ("gr_gain", -60.0, 24.0),
    ("vst_gain", -60.0, 24.0), ("vst_vel", 0.0, 1.0), ("vst_hold", 0.05, 4.0),
    // Effects (see STATUS.md "Effektvarianten") and modulators
    ("damp", 0.0, 1.0), ("mix", 0.0, 1.0), ("width", 0.0, 1.0), ("decay", 0.0, 1.0), ("predelay", 0.0, 0.2), ("mod", 0.0, 1.0), ("bias", 0.0, 1.0),
    ("open", 0.0, 7.0), ("spread", 0.0, 1.0), ("hiss", 0.0, 1.0), ("fb", -0.9, 0.9), ("stereo", 0.0, 1.0), ("depth", 0.0, 1.5), ("env", 0.0, 1.0),
    ("sens", 0.5, 32.0), ("q", 0.5, 20.0), ("knee", 0.0, 24.0), ("attack", 0.1, 200.0), ("release", 5.0, 2000.0), ("grain", 20.0, 100.0),
    ("phase", 0.0, 1.0), ("sus", 0.0, 1.0), ("rel", 0.005, 10.0),
];
/// Yes/no `ex` keys (0/1 are also accepted)
pub const EX_BOOL_KEYS: &[&str] = &["sm_mono", "sm_loop", "sl_rev", "sl_mono", "aa", "rev", "neg", "auto", "ext", "sync", "uni"];
/// Bool keys where "off" is a value (default on): `false` must not be deleted as "not set"
pub const EX_BOOL_DEFAULT_ON: &[&str] = &["auto"];

/// Clean up the extra values of a puck (`cleanEx`): known keys, bounded values; anything unknown is dropped.
/// name (≤ 24 characters, no control characters) · col (#rrggbb) · grp 1–8 · ch 1–16 · tp · sc/dk (puck ID) · un 0…1 · dd 0…1 (only with dk)
///
/// Sound variants of the drum sources (sources A, see STATUS.md): `var` (integer 0–63, overrides `c`) · `kit` 0–3 ·
/// `sat`/`hum`/`dec`/`wid`/`len` each 0…1 · `tune` ±12 semitones · `pan` −1…1 · (sources B) `voicing` 0–2 · `chord` 0–5 (`var`, `un` see above) ·
/// Sampler `sm_*`, `sl_*`, `gr_*` and VST `vst_*`: see [`EX_INT_KEYS`], [`EX_FLOAT_KEYS`], [`EX_BOOL_KEYS`].
pub fn clean_ex(ex: &BTreeMap<String, Value>) -> BTreeMap<String, Value> {
    let mut o = BTreeMap::new();
    if let Some(Value::String(s)) = ex.get("name") {
        let n: String = s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect::<String>().trim().chars().take(24).collect();
        if !n.is_empty() { o.insert("name".into(), Value::String(n)); }
    }
    if let Some(Value::String(s)) = ex.get("col") {
        let b = s.as_bytes();
        if b.len() == 7 && b[0] == b'#' && b[1..].iter().all(|c| c.is_ascii_hexdigit()) { o.insert("col".into(), Value::String(s.to_lowercase())); }
    }
    if let Some(g) = ex.get("grp").and_then(int_of) { if (1..=8).contains(&g) { o.insert("grp".into(), g.into()); } }
    if let Some(g) = ex.get("ch").and_then(int_of) { if (1..=16).contains(&g) { o.insert("ch".into(), g.into()); } }
    if let Some(Value::String(s)) = ex.get("tp") { if matches!(s.as_str(), "level" | "a" | "b" | "c" | "pitch") { o.insert("tp".into(), Value::String(s.clone())); } }
    if let Some(g) = ex.get("sc").and_then(int_of) { if (0..=1_000_000_000).contains(&g) { o.insert("sc".into(), g.into()); } }
    if let Some(u) = ex.get("un").and_then(|v| v.as_f64()) { if u.is_finite() { o.insert("un".into(), serde_json::json!(u.clamp(0.0, 1.0))); } }
    if let Some(g) = ex.get("dk").and_then(int_of) {
        if (0..=1_000_000_000).contains(&g) {
            o.insert("dk".into(), g.into());
            if let Some(d) = ex.get("dd").and_then(|v| v.as_f64()) { if d.is_finite() { o.insert("dd".into(), serde_json::json!(d.clamp(0.0, 1.0))); } }
        }
    }
    // Sound variants, sampler and VST: tables of the allowed keys
    for (k, lo, hi) in EX_INT_KEYS {
        if let Some(g) = ex.get(*k).and_then(int_of) { if (*lo..=*hi).contains(&g) { o.insert((*k).into(), g.into()); } }
    }
    for (k, lo, hi) in EX_FLOAT_KEYS {
        if let Some(v) = ex.get(*k).and_then(|v| v.as_f64()) { if v.is_finite() { o.insert((*k).into(), serde_json::json!(v.clamp(*lo, *hi))); } }
    }
    for k in EX_BOOL_KEYS {
        match ex.get(*k) { Some(Value::Bool(b)) => { o.insert((*k).into(), Value::Bool(*b)); } Some(v) if int_of(v).is_some_and(|i| i == 0 || i == 1) => { o.insert((*k).into(), Value::Bool(int_of(v) == Some(1))); } _ => {} }
    }
    // Texts: reverb room and quantizer scale
    if let Some(Value::String(r)) = ex.get("room") { if matches!(r.as_str(), "hall" | "room" | "plate" | "cathedral" | "studio" | "ambient" | "dark" | "tunnel") { o.insert("room".into(), Value::String(r.clone())); } }
    if let Some(Value::String(q)) = ex.get("quant") { if q == "off" || crate::music::SCALES.iter().any(|x| x.id == q) { o.insert("quant".into(), Value::String(q.clone())); } }
    o
}
/// Sound variant of a puck with `count` variants: `ex.var` (integer) or the band of `c` (`floor(c · count)`)
pub fn variant_of(p: &Puck, count: usize) -> usize {
    let count = count.max(1);
    if let Some(v) = p.ex.get("var").and_then(int_of) { return (v.max(0) as usize).min(count - 1); }
    ((p.c.max(0.0) as f64 * count as f64).floor() as usize).min(count - 1)
}
/// Like `variant_of`, with appended variants: the bands of `c` only choose among the original `legacy` variants, `ex.var` among all `total`
pub fn variant_of_l(p: &Puck, legacy: usize, total: usize) -> usize {
    let total = total.max(1);
    if let Some(v) = p.ex.get("var").and_then(int_of) { return (v.max(0) as usize).min(total - 1); }
    variant_of(p, legacy.min(total))
}
/// Custom name of a puck (`ex.name`)
pub fn ex_name(p: &Puck) -> Option<&str> { p.ex.get("name").and_then(|v| v.as_str()) }
/// ID-Verweis in `ex` (`sc`, `dk`)
pub fn ex_ref(p: &Puck, key: &str) -> Option<u32> { p.ex.get(key).and_then(int_of).and_then(|v| u32::try_from(v).ok()) }
/// Display name: custom name (uppercase) or the type's label; slaves with their key ("SLAVE 3")
pub fn display_name(p: &Puck) -> String {
    if let Some(n) = ex_name(p) { return n.to_uppercase(); }
    let label = info(&p.ty).map_or(p.ty.to_uppercase(), |i| i.label.clone());
    match (p.ty.as_str(), p.slot) { ("bus", Some(s)) => format!("{} {}", label, s), _ => label }
}

// ------------------------------------------------------------------------------------------------ Granular
pub const GRAN_DEFAULT: (f32, f32) = (0.0, 0.25);
/// Granular values (pitch in semitones −24…24 integer, spread 0…1) from the puck or the default
pub fn gran_of(p: &Puck) -> (f32, f32) {
    match p.gr {
        Some((pitch, spread)) => (
            if pitch.is_finite() { (js_round(pitch as f64).clamp(-24, 24)) as f32 } else { GRAN_DEFAULT.0 },
            if spread.is_finite() { spread.clamp(0.0, 1.0) } else { GRAN_DEFAULT.1 },
        ),
        None => GRAN_DEFAULT,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(ty: &str) -> Puck { Puck::new(1, ty, 0.0, 0.0) }

    #[test]
    fn katalog_vollstaendig() {
        assert_eq!(all().len(), 49);
        for t in ["sample", "vst", "master", "kick", "slicer", "bus"] { assert!(is_known(t), "{t}"); }
        assert_eq!(kind("sample"), Some(Kind::Source));
        assert_eq!(kind("vst"), Some(Kind::Source));
        assert_eq!(info("vst").unwrap().label, "VST");
        assert_eq!(info("sample").unwrap().a.as_deref(), Some("Schläge"));
        assert_eq!(info("sample").unwrap().b.as_deref(), Some("Start/Tonhöhe"));
        assert_eq!(info("sample").unwrap().c.as_deref(), Some("Modus"));
        assert_eq!(kind("lfo"), Some(Kind::Mod));
        assert_eq!(kind("filter"), Some(Kind::Fx));
        assert_eq!(kind("nix"), None);
    }
    #[test]
    fn jeder_typ_hat_art_und_palette_deckt_alles_ausser_master() {
        for (id, _) in all() { assert!(kind(id).is_some(), "{id}"); }
        let pal = palette();
        let mut sorted = pal.clone(); sorted.sort(); sorted.dedup();
        assert_eq!(sorted.len(), pal.len(), "Doppelte in der Palette");
        for (id, _) in all() { if id != "master" { assert!(pal.contains(&id.as_str()), "{id} fehlt in der Palette"); } }
        assert_eq!(pal.len(), 48);
    }
    #[test]
    fn muster_und_noten() {
        for t in ["kick", "snare", "hat", "bass", "arp", "noise", "fm", "chord", "fat", "wave", "perc", "pluck", "modal", "stepcv", "slicer", "stutter", "sample", "vst", "granular"] {
            assert!(has_pattern(t), "{t}");
            assert_eq!(auto_pattern(&p(t)).unwrap().len(), 16);
        }
        // F1 (QA 24.11.): Granular needs a step ring, otherwise it never gets a trigger
        assert!(!has_pattern("pad") && !has_pattern("filter"));
        assert!(auto_pattern(&p("granular")).unwrap().iter().all(|x| *x));
        // Kick with a = 0.2: 1 + round(3) = 4 hits
        assert_eq!(auto_pattern(&p("kick")).unwrap().iter().filter(|x| **x).count(), 4);
        assert!(has_notes("bass") && has_notes("sample") && has_notes("vst") && !has_notes("kick"));
        assert!(pitchable("bass") && !pitchable("slicer") && !pitchable("stepcv") && !pitchable("sample"));
    }
    #[test]
    fn eigene_laenge() {
        let mut k = p("kick"); k.len = 32;
        assert_eq!(pat_len(&k), 32);
        assert_eq!(auto_pattern(&k).unwrap().len(), 32);
        k.len = 1; assert_eq!(pat_len(&k), 16);
        k.len = 65; assert_eq!(pat_len(&k), 16);
        k.len = 64; assert_eq!(pat_len(&k), 64);
        // custom steps with the wrong length → auto pattern
        k.len = 16; k.steps = Some(vec![true; 8]);
        assert_eq!(active_pattern(&k).unwrap().len(), 16);
        k.steps = Some(vec![true; 16]);
        assert!(active_pattern(&k).unwrap().iter().all(|x| *x));
    }
    #[test]
    fn stutter_muster() {
        let mut s = p("stutter"); s.b = 0.5; // round(2) = 2 out of 4
        let pat = auto_pattern(&s).unwrap();
        assert_eq!(pat.iter().filter(|x| **x).count(), 2);
        s.len = 32;
        let pat = auto_pattern(&s).unwrap();
        assert_eq!(pat.len(), 32);
        assert!(pat.iter().enumerate().all(|(i, on)| !*on || i % 8 == 0));
    }
    #[test]
    fn notentabelle() {
        let mut b = p("bass"); b.a = 0.4;
        let t = note_table(&b).unwrap();
        let hits = t.iter().filter(|x| x.is_some()).count();
        assert_eq!(hits, 2 + js_round(0.4 * 10.0) as usize);
        // first active note = seq[0] = 0, custom note overrides (with clamping)
        let first = t.iter().position(|x| x.is_some()).unwrap();
        assert_eq!(t[first], Some(0));
        let mut notes = vec![None; 16]; notes[first] = Some(99);
        b.notes = Some(notes);
        assert_eq!(note_table(&b).unwrap()[first], Some(7));
        assert!(note_table(&p("kick")).is_none());
    }
    #[test]
    fn kabelregeln() {
        assert!(audio_target_ok("kick", "reverb"));
        assert!(audio_target_ok("kick", "bus"));
        assert!(audio_target_ok("reverb", "bus"));
        assert!(audio_target_ok("bus", "reverb"));
        assert!(!audio_target_ok("bus", "bus"));
        assert!(!audio_target_ok("bus", "kick"));
        assert!(!audio_target_ok("kick", "kick"));
        assert!(!audio_target_ok("lfo", "reverb"));
        assert!(mod_target_ok("lfo", "kick") && mod_target_ok("lfo", "bus") && mod_target_ok("lfo", "reverb"));
        assert!(!mod_target_ok("lfo", "lfo") && !mod_target_ok("lfo", "master"));
        assert!(mod_target_ok("gate", "kick") && !mod_target_ok("gate", "reverb") && !mod_target_ok("gate", "pad"));
        assert!(has_socket("kick") && has_socket("lfo") && !has_socket("master"));
    }
    #[test]
    fn mod_matrix() {
        assert_eq!(mod_in("kick").unwrap().d, "vol");
        assert_eq!(tp_choices("kick", "lfo"), vec!["", "level"]);
        // bass: d = b, k = b → no further controls; random offers pitch
        assert_eq!(tp_choices("bass", "lfo"), vec!["", "level"]);
        assert_eq!(tp_choices("bass", "random"), vec!["", "pitch", "level"]);
        assert_eq!(tp_choices("fat", "lfo"), vec!["", "a", "b", "level"]);
        assert_eq!(tp_choices("slicer", "stepcv"), vec!["", "b", "level"]);
        assert_eq!(tp_choices("lfo", "lfo"), vec!["", "level"]);
    }
    #[test]
    fn extras_bereinigen() {
        let mut ex = BTreeMap::new();
        ex.insert("name".into(), Value::String("  Mein\nPuck mit einem sehr langen Namen  ".into()));
        ex.insert("col".into(), Value::String("#FF00aa".into()));
        ex.insert("grp".into(), serde_json::json!(3));
        ex.insert("ch".into(), serde_json::json!(17));
        ex.insert("tp".into(), serde_json::json!("pitch"));
        ex.insert("un".into(), serde_json::json!(4.0));
        ex.insert("dd".into(), serde_json::json!(0.5));
        ex.insert("muell".into(), serde_json::json!(1));
        let c = clean_ex(&ex);
        assert_eq!(c["name"].as_str().unwrap().chars().count(), 24);
        assert!(!c["name"].as_str().unwrap().contains('\n'));
        assert_eq!(c["col"], "#ff00aa");
        assert_eq!(c["grp"], 3);
        assert!(!c.contains_key("ch") && !c.contains_key("muell") && !c.contains_key("dd"));
        assert_eq!(c["un"].as_f64(), Some(1.0));
        ex.insert("dk".into(), serde_json::json!(5));
        assert_eq!(clean_ex(&ex)["dd"].as_f64(), Some(0.5));
        ex.insert("col".into(), Value::String("rot".into()));
        assert!(!clean_ex(&ex).contains_key("col"));
    }
    #[test]
    fn typ_gruppen() {
        assert!(follows_prog("bass") && follows_prog("vst") && !follows_prog("kick"));
        assert!(uses_sample("granular") && uses_sample("slicer") && uses_sample("sample") && !uses_sample("kick"));
        assert_eq!(default_sample("slicer"), Some("builtin:kit"));
        assert_eq!(p("sample").sample.as_deref(), Some("builtin:clap"));
        assert_eq!(p("kick").sample, None);
        assert_eq!(builtin_ref("nope"), "builtin:clap");
        assert_eq!(BUS_KEYS.len(), BUS_MAX);
        assert!(step_fx("bass").unwrap().slide && !step_fx("chord").unwrap().slide && step_fx("kick").is_none());
        assert!(env_has("pad") && !env_has("kick"));
        let (a, _, _, _) = env_times(&env_defaults("pad").unwrap(), "pad");
        let (a2, _, _, _) = env_times(&env_defaults("pad").unwrap(), "bass");
        assert!((a / a2 - 4.0).abs() < 1e-5);
    }
    #[test]
    fn note_span_tie() {
        let pat = [true, false, true, false];
        let note = [Some(0), None, Some(2), None];
        let slide = [false, false, true, false];
        assert_eq!(note_span(&pat, &note, None, Some(&slide), 0, true), (2, true, 2));
        assert_eq!(note_span(&pat, &note, None, None, 0, true), (1, false, 2));
        let hold = [5u8, 1, 1, 1];
        assert_eq!(note_span(&pat, &note, Some(&hold), None, 0, true).0, 2);
        assert_eq!(note_span(&pat, &note, Some(&hold), None, 0, false).0, 5);
    }
    #[test]
    fn gran() {
        let mut g = p("granular");
        assert_eq!(gran_of(&g), (0.0, 0.25));
        g.gr = Some((99.4, 3.0));
        assert_eq!(gran_of(&g), (24.0, 1.0));
    }
    #[test]
    fn js_runden() {
        assert_eq!(js_round(2.5), 3);
        assert_eq!(js_round(-2.5), -2);
        assert_eq!(pick(4, 1.0), 3);
        assert_eq!(pick(4, 0.5), 2);
        assert_eq!(slices_of(0.4286), 2 + 6);
    }
}

#[cfg(test)]
mod env_sample_tests {
    use super::*;
    #[test]
    fn sample_quellen_haben_huellkurve_wie_die_engine() {
        for ty in ["sample", "slicer", "granular"] {
            assert!(env_has(ty), "{ty}");
            let (a, d, s, r) = env_times(&env_defaults(ty).unwrap(), ty);
            // AdsrTimes::DEFAULT of the engine: A 1 ms (lower limit 2 ms), D 50 ms, S 1, R 15 ms (lower limit 30 ms)
            assert!((a - 0.002).abs() < 1e-4 && (d - 0.05).abs() < 0.003 && s == 1.0 && (r - 0.03).abs() < 1e-4, "{ty}: {a} {d} {s} {r}");
        }
        assert!(!env_has("kick") && !env_has("vst"));
    }
}
