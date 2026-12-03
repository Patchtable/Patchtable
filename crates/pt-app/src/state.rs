//! UI state that does not belong to the table: window toggles, notices, confirmation prompts, library.
use crate::actions::Action;
use pt_core::edit::PuckPack;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Default, Clone)]
pub struct Windows {
    pub settings: bool,
    pub help: bool,
    pub shortcuts: bool,
    pub about: bool,
    pub licenses: bool,
    pub missing: bool,
    pub palette: bool,
    pub welcome: bool,
    pub gallery: bool,
    pub history: bool,
    pub notes: bool,
    pub lessons: bool,
    pub achievements: bool,
    pub recover: bool,
    pub export: bool,
    pub prog: bool,
    pub groove: bool,
    pub key: bool,
    pub motion: bool,
    pub midi: bool,
    pub scenes: bool,
    pub stage: bool,
    pub curve: bool,
    pub tour: bool,
    pub tip: bool,
    pub idea_seed: bool,
    pub report: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ToastKind { Info, Ok, Warn, Error }

#[derive(Clone)]
pub struct Toast { pub text: String, pub kind: ToastKind, pub born: f64 }

/// Confirmation prompt with Yes/No buttons
#[derive(Clone)]
pub enum Pending {
    /// Unsaved changes: run this action afterwards
    DiscardThen(Action),
    RestoreSession,
}

/// Library entry: a group of pucks with all settings
#[derive(Clone, Serialize, Deserialize)]
pub struct BankEntry {
    pub name: String,
    #[serde(default)]
    pub group: String,
    pub pack: PuckPack,
}

#[derive(Default, Serialize, Deserialize)]
pub struct Bank { pub entries: Vec<BankEntry> }

impl Bank {
    pub fn file() -> PathBuf { crate::settings::Settings::data_dir().join("bank.json") }
    pub fn load() -> Bank {
        std::fs::read(Self::file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }
    pub fn save(&self) {
        let p = Self::file();
        if let Some(d) = p.parent() { let _ = std::fs::create_dir_all(d); }
        if let Ok(b) = serde_json::to_vec_pretty(self) { let _ = std::fs::write(p, b); }
    }
    pub fn groups(&self) -> Vec<String> {
        let mut g: Vec<String> = self.entries.iter().map(|e| e.group.clone()).filter(|g| !g.is_empty()).collect();
        g.sort(); g.dedup(); g
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pt_core::Scene;
    #[test] fn bank_groups_sorted_unique() {
        let mut s = Scene::default();
        let id = s.spawn_puck("kick", 0.0, 100.0).unwrap();
        let pack = s.pack_pucks(&[id]).unwrap();
        let b = Bank { entries: vec![
            BankEntry { name: "a".into(), group: "Drums".into(), pack: pack.clone() },
            BankEntry { name: "b".into(), group: "Bässe".into(), pack: pack.clone() },
            BankEntry { name: "c".into(), group: "Drums".into(), pack },
        ] };
        assert_eq!(b.groups(), vec!["Bässe".to_string(), "Drums".to_string()]);
        let j = serde_json::to_string(&b).unwrap();
        let back: Bank = serde_json::from_str(&j).unwrap();
        assert_eq!(back.entries.len(), 3);
    }
}
