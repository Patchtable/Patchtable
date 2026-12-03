//! Sequencer building blocks: pattern data per source (precomputed on the interface side), step time with swing/groove,
//! probability, gate (GATE), note calculation. Pure functions without allocation as far as they run in the audio thread.
use pt_core::catalog::{self, NoteUnit};
use pt_core::{music, Puck};

/// after `GATE_DIVS` of the HTML version
pub const GATE_DIVS: [i64; 6] = [1, 2, 3, 4, 6, 8];
/// monophonic types (a note ends at the latest when the next one starts)
pub fn is_mono(ty: &str) -> bool { matches!(ty, "bass" | "arp" | "fm" | "fat" | "wave") }
/// types that are triggered once per bar (not per step)
pub fn is_bar_source(ty: &str) -> bool { ty == "pad" }

/// precomputed data of a step ring (allocations only here, on the interface side)
#[derive(Debug, Clone, PartialEq)]
pub struct SeqData {
    pub len: usize,
    pub pat: Vec<bool>,
    /// note degree per step (None = no note); empty for types without notes
    pub notes: Vec<Option<i32>>,
    /// (hold length in steps, tie) per step; only for types with hold
    pub span: Vec<(u16, bool)>,
    pub unit: Option<NoteUnit>,
    pub base: i32,
    pub root: i32,
    pub mono: bool,
    pub has_hold: bool,
    pub has_slide: bool,
    pub has_acc: bool,
}

/// pattern data of a puck (`None` without a step ring)
pub fn build_seq(p: &Puck) -> Option<SeqData> {
    let pat = catalog::active_pattern(p)?;
    let len = pat.len();
    let cfg = catalog::note_cfg(&p.ty);
    let notes = catalog::note_table(p).unwrap_or_default();
    let fx = catalog::step_fx(&p.ty);
    let mono = is_mono(&p.ty);
    let mut span = Vec::new();
    if fx.is_some_and(|f| f.hold) && !notes.is_empty() {
        for i in 0..len {
            let (h, tie, _) = catalog::note_span(&pat, &notes, p.hold.as_deref(), p.slide.as_deref(), i, mono);
            span.push((h.max(1) as u16, tie));
        }
    }
    Some(SeqData {
        len, pat, notes, span,
        unit: cfg.map(|c| c.unit), base: cfg.map_or(60, |c| c.base), root: cfg.map_or(0, |c| c.root_of(p)),
        mono, has_hold: fx.is_some_and(|f| f.hold), has_slide: fx.is_some_and(|f| f.slide), has_acc: fx.is_some_and(|f| f.acc),
    })
}

/// Does step `gs` drop out because of the probability? (deterministic from puck id and running step, like `probBlocks`)
pub fn prob_blocks(p: &Puck, gs: i64, len: usize) -> bool {
    if p.prob.is_none() || len == 0 { return false; }
    let pr = catalog::prob_at(p, (gs.rem_euclid(len as i64)) as usize);
    if pr >= 100 { return false; }
    crate::dsp::rand01((p.id as i32).wrapping_mul(7).wrapping_add(104729), gs as i32) * 100.0 >= pr as f64
}

/// Does a GATE puck (controls a, b, c) let step `gs` through? (`allow`)
pub fn gate_allows(id: u32, a: f32, b: f32, c: f32, gs: i64) -> bool {
    let n = GATE_DIVS[((b * GATE_DIVS.len() as f32).floor().max(0.0) as usize).min(GATE_DIVS.len() - 1)];
    let off = (c * (n - 1) as f32).round() as i64;
    if gs.rem_euclid(n) != off { return false; }
    a >= 0.999 || crate::dsp::rand01(id as i32, gs as i32) < a as f64
}

/// groove table (percent of a step per 16th) of a template
pub fn groove_table(id: &str) -> [i8; 16] {
    if id == "human" { return music::humanize_offsets(); }
    music::GROOVES.iter().find(|g| g.id == id).map_or([0; 16], |g| g.off)
}

/// time shift of the step in step fractions: swing (odd 16ths) + groove template (only without own swing) + step offset
pub fn step_shift(p: &Puck, s: i64, gs: i64, master_swing: f32, groove: &[i8; 16], groove_amt: f32) -> f64 {
    let sw = p.swing.unwrap_or(master_swing).clamp(0.0, 1.0);
    let mut f = if s.rem_euclid(2) == 1 { sw as f64 * 0.5 } else { 0.0 };
    if p.swing.is_none() { f += groove[s.rem_euclid(16) as usize] as f64 * groove_amt as f64 / 100.0; }
    if let Some(shf) = p.shf.as_ref() { if !shf.is_empty() { f += shf[gs.rem_euclid(shf.len() as i64) as usize] as f64 / 100.0; } }
    f
}

/// MIDI note (with fractions) or value for step `i`; `None` = no note
pub fn step_note(sd: &SeqData, ty: &str, i: usize, key: i32, scale: &str, shift: i32) -> f32 {
    let n = sd.notes.get(i).copied().flatten();
    match (sd.unit, n) {
        (Some(NoteUnit::Deg), Some(d)) => music::degree_to_midi(sd.root + d, sd.base, key, scale, shift) as f32,
        (Some(NoteUnit::Slice), Some(d)) => d as f32,
        (Some(NoteUnit::Val), Some(d)) => d as f32,
        (Some(NoteUnit::Semi), Some(d)) => (sd.base + d) as f32,
        _ => if ty == "kick" { 36.0 } else { 60.0 },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pt_core::Scene;
    #[test]
    fn gate_teiler() {
        // b = 0.17 → divider 2 (index 1), off = 0: even steps only
        assert!(gate_allows(1, 1.0, 0.17, 0.0, 4));
        assert!(!gate_allows(1, 1.0, 0.17, 0.0, 3));
        // c = 1 → Versatz 1
        assert!(gate_allows(1, 1.0, 0.17, 1.0, 3));
    }
    #[test]
    fn prob_deterministisch() {
        let mut s = Scene::default();
        let id = s.add_puck("kick", 0.0, 0.0);
        let p = s.puck_mut(id).unwrap();
        p.prob = Some(vec![50; 16]);
        let a: Vec<bool> = (0..64).map(|g| prob_blocks(p, g, 16)).collect();
        let b: Vec<bool> = (0..64).map(|g| prob_blocks(p, g, 16)).collect();
        assert_eq!(a, b);
        let n = a.iter().filter(|x| **x).count();
        assert!(n > 15 && n < 49, "{n}");
        p.prob = None;
        assert!(!prob_blocks(p, 3, 16));
    }
    #[test]
    fn swing_und_groove() {
        let mut s = Scene::default();
        let id = s.add_puck("hat", 0.0, 0.0);
        let p = s.puck(id).unwrap().clone();
        let g0 = [0i8; 16];
        assert_eq!(step_shift(&p, 0, 0, 1.0, &g0, 1.0), 0.0);
        assert!((step_shift(&p, 1, 1, 1.0, &g0, 1.0) - 0.5).abs() < 1e-9);
        let gm = groove_table("mpc62");
        assert!((step_shift(&p, 1, 1, 0.0, &gm, 1.0) - 0.24).abs() < 1e-9);
        assert!((step_shift(&p, 1, 1, 0.0, &gm, 0.5) - 0.12).abs() < 1e-9);
        let mut q = p.clone();
        q.swing = Some(0.0); // own swing: the groove template does not count
        assert_eq!(step_shift(&q, 1, 1, 1.0, &gm, 1.0), 0.0);
        q.shf = Some(vec![0, 25, 0, 0]);
        assert!((step_shift(&q, 1, 1, 1.0, &gm, 1.0) - 0.25).abs() < 1e-9);
    }
    #[test]
    fn muster_daten() {
        let mut s = Scene::default();
        let b = s.add_puck("bass", 0.0, 0.0);
        let sd = build_seq(s.puck(b).unwrap()).unwrap();
        assert_eq!(sd.len, 16);
        assert!(sd.mono && sd.has_hold);
        assert_eq!(sd.span.len(), 16);
        let pad = s.add_puck("pad", 0.0, 0.0);
        assert!(build_seq(s.puck(pad).unwrap()).is_none());
        let n = step_note(&sd, "bass", 0, 0, "minor", 0);
        assert_eq!(n, 36.0);
    }
}
