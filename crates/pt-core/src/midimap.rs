//! MIDI mapping (port of the scene parts of js/midi.js): controller knob → control and key actions with a fixed puck.
//! The device settings (input/output, MPE …) do not belong in the scene but in the program settings.
use crate::automation::Param;
use crate::model::PuckId;
use serde::{Deserialize, Serialize};

pub const MAX_MAPS: usize = 64;
pub const MAX_ACTS: usize = 64;

/// Controller knob (CC) → control of a puck. `ch` 0–15, `cc` 0–119.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MidiKnob {
    pub ch: u8,
    pub cc: u8,
    pub puck: PuckId,
    /// `a`, `b`, `c` or `level` (never `xy`)
    pub k: Param,
}

/// kind of message that triggers an action
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MsgKind { Note, Cc }

/// Key actions (see `ACTIONS` in midi.js)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MidiAction {
    Play,
    Rewind,
    /// Recall scene 0–7
    Scene(u8),
    SceneNext,
    ScenePrev,
    /// puck muted (fixed or selected puck)
    Mute,
    Solo,
    /// 1 = master mute, 2–9 = slave key
    Bus(u8),
    Undo,
    Redo,
    Rec,
    Tap,
    /// Tonart 0–11 setzen
    Key(u8),
    Limiter,
}
impl MidiAction {
    /// Does the action need a puck (argument `puck`)?
    pub fn needs_puck(&self) -> bool { matches!(self, MidiAction::Mute | MidiAction::Solo) }
    /// Argument within the valid range?
    pub fn valid(&self) -> bool {
        match *self { MidiAction::Scene(n) => n <= 7, MidiAction::Bus(n) => (1..=9).contains(&n), MidiAction::Key(n) => n <= 11, _ => true }
    }
}

/// key/button → action; only actions with a fixed puck (`puck`) are stored in the scene, the others are program settings
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MidiActBinding {
    pub kind: MsgKind,
    pub ch: u8,
    /// Notennummer 0–127 bzw. CC 0–119
    pub key: u8,
    pub action: MidiAction,
    #[serde(default)]
    pub puck: Option<PuckId>,
}
impl MidiActBinding {
    pub fn valid(&self) -> bool {
        self.ch <= 15 && self.action.valid() && match self.kind { MsgKind::Note => self.key <= 127, MsgKind::Cc => self.key <= 119 }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct MidiMap {
    #[serde(default)]
    pub knobs: Vec<MidiKnob>,
    #[serde(default)]
    pub acts: Vec<MidiActBinding>,
}

impl MidiMap {
    pub fn is_empty(&self) -> bool { self.knobs.is_empty() && self.acts.is_empty() }
    /// Assign a knob: a CC controls only one control, a control has only one CC (the older one is dropped); at most 64
    pub fn bind(&mut self, k: MidiKnob) -> bool {
        if k.ch > 15 || k.cc > 119 || k.k == Param::Xy { return false; }
        self.knobs.retain(|m| !(m.cc == k.cc && m.ch == k.ch) && !(m.puck == k.puck && m.k == k.k));
        self.knobs.push(k);
        if self.knobs.len() > MAX_MAPS { self.knobs.remove(0); }
        true
    }
    /// Assign an action (the same key replaces the previous one); at most 64
    pub fn bind_action(&mut self, a: MidiActBinding) -> bool {
        if !a.valid() { return false; }
        self.acts.retain(|x| !(x.kind == a.kind && x.ch == a.ch && x.key == a.key));
        self.acts.push(a);
        if self.acts.len() > MAX_ACTS { self.acts.remove(0); }
        true
    }
    pub fn knob_for(&self, ch: u8, cc: u8) -> Option<&MidiKnob> { self.knobs.iter().find(|m| m.ch == ch && m.cc == cc) }
    pub fn action_for(&self, kind: MsgKind, ch: u8, key: u8) -> Option<&MidiActBinding> {
        self.acts.iter().find(|a| a.kind == kind && a.ch == ch && a.key == key)
    }
    /// Convert the value 0–127 of a CC to the control range (level up to 1.2)
    pub fn cc_value(k: Param, v: u8) -> f32 { (v.min(127) as f32 / 127.0) * k.hi() }
    /// Remove mappings to pucks that no longer exist
    pub fn prune(&mut self, scene: &crate::model::Scene) {
        self.knobs.retain(|m| scene.puck(m.puck).is_some_and(|p| crate::automation::keys_of(&p.ty).contains(&m.k)));
        self.acts.retain(|a| a.puck.map_or(!a.action.needs_puck(), |id| scene.puck(id).is_some()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Scene;

    #[test]
    fn zuweisen_ersetzt() {
        let mut m = MidiMap::default();
        assert!(m.bind(MidiKnob { ch: 0, cc: 21, puck: 2, k: Param::A }));
        assert!(m.bind(MidiKnob { ch: 0, cc: 22, puck: 2, k: Param::A })); // same control: the new CC replaces
        assert_eq!(m.knobs.len(), 1);
        assert!(m.bind(MidiKnob { ch: 0, cc: 22, puck: 3, k: Param::B })); // same CC: the new control replaces
        assert_eq!(m.knobs.len(), 1);
        assert_eq!(m.knob_for(0, 22).unwrap().puck, 3);
        assert!(!m.bind(MidiKnob { ch: 16, cc: 1, puck: 3, k: Param::B }));
        assert!(!m.bind(MidiKnob { ch: 0, cc: 120, puck: 3, k: Param::B }));
        assert!(!m.bind(MidiKnob { ch: 0, cc: 5, puck: 3, k: Param::Xy }));
        for i in 0..100u8 { m.bind(MidiKnob { ch: 1, cc: i.min(119), puck: 100 + i as u32, k: Param::A }); }
        assert!(m.knobs.len() <= MAX_MAPS);
    }
    #[test]
    fn aktionen() {
        let mut m = MidiMap::default();
        let ok = MidiActBinding { kind: MsgKind::Note, ch: 9, key: 36, action: MidiAction::Scene(3), puck: None };
        assert!(m.bind_action(ok));
        assert!(!m.bind_action(MidiActBinding { action: MidiAction::Scene(8), ..ok }));
        assert!(!m.bind_action(MidiActBinding { kind: MsgKind::Cc, key: 120, ..ok }));
        assert!(!m.bind_action(MidiActBinding { action: MidiAction::Bus(0), ..ok }));
        assert!(!m.bind_action(MidiActBinding { action: MidiAction::Key(12), ..ok }));
        assert!(m.bind_action(MidiActBinding { action: MidiAction::Play, ..ok })); // ersetzt
        assert_eq!(m.acts.len(), 1);
        assert_eq!(m.action_for(MsgKind::Note, 9, 36).unwrap().action, MidiAction::Play);
        assert!(m.action_for(MsgKind::Cc, 9, 36).is_none());
        assert!((MidiMap::cc_value(Param::Level, 127) - 1.2).abs() < 1e-6);
        assert_eq!(MidiMap::cc_value(Param::A, 0), 0.0);
    }
    #[test]
    fn aufraeumen_und_serde() {
        let mut s = Scene::default();
        let k = s.add_puck("reverb", 0.0, 0.0);
        let mut m = MidiMap::default();
        m.bind(MidiKnob { ch: 0, cc: 1, puck: k, k: Param::A });
        m.bind(MidiKnob { ch: 0, cc: 2, puck: k, k: Param::C }); // reverb has no c
        m.bind_action(MidiActBinding { kind: MsgKind::Note, ch: 0, key: 40, action: MidiAction::Mute, puck: Some(k) });
        m.bind_action(MidiActBinding { kind: MsgKind::Note, ch: 0, key: 41, action: MidiAction::Mute, puck: Some(999) });
        m.bind_action(MidiActBinding { kind: MsgKind::Note, ch: 0, key: 42, action: MidiAction::Mute, puck: None });
        m.prune(&s);
        assert_eq!(m.knobs.len(), 1);
        assert_eq!(m.acts.len(), 1);
        let j = serde_json::to_string(&m).unwrap();
        let b: MidiMap = serde_json::from_str(&j).unwrap();
        assert_eq!(m, b);
        assert!(serde_json::to_string(&MidiAction::SceneNext).unwrap().contains("scene-next"));
    }
}
