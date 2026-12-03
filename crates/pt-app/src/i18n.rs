//! A small custom translation system. The source texts are in German in the code (`tr("Datei")`), every further language is a
//! catalog `assets/i18n/<code>.json` of the form `{ "German text": "translation" }`. If an entry is missing, the
//! German text appears. Placeholders like `{n}` and `{name}` must be preserved in the translation (test below).
//!
//! Adding more languages: create the file, add it to `LANGS`, done (the HTML version knew eleven languages).
use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::{OnceLock, RwLock};

/// A supported language: code, native name, catalog (None = source text German)
pub struct LangDef {
    pub code: &'static str,
    pub name: &'static str,
    pub catalog: Option<&'static str>,
}

pub const LANGS: &[LangDef] = &[
    LangDef { code: "de", name: "Deutsch", catalog: None },
    LangDef { code: "en", name: "English", catalog: Some(include_str!("../assets/i18n/en.json")) },
];

static CURRENT: RwLock<&'static str> = RwLock::new("de");
static TABLES: OnceLock<RwLock<HashMap<&'static str, HashMap<String, String>>>> = OnceLock::new();

fn tables() -> &'static RwLock<HashMap<&'static str, HashMap<String, String>>> {
    TABLES.get_or_init(|| {
        let mut m = HashMap::new();
        for l in LANGS {
            if let Some(src) = l.catalog {
                let t: HashMap<String, String> = serde_json::from_str(src).unwrap_or_default();
                m.insert(l.code, t);
            }
        }
        RwLock::new(m)
    })
}

/// Code of the effective language for a wish ("auto", "de", "en", "en-US" …). Unknown → English (as in the HTML version)
pub fn resolve(wish: &str) -> &'static str {
    let w = if wish == "auto" || wish.is_empty() { system_language() } else { wish.to_string() };
    let w = w.to_lowercase();
    let base = w.split(['-', '_']).next().unwrap_or("en");
    LANGS.iter().find(|l| l.code == base).map(|l| l.code).unwrap_or("en")
}

/// System language. `PT_LANG` (for trying out) always takes precedence. On Windows and macOS the environment variables `LANG` etc.
/// are usually not set; there the app asks for the system's display language; otherwise the usual environment variables.
pub fn system_language() -> String {
    if let Ok(v) = std::env::var("PT_LANG") { if !v.is_empty() { return v; } }
    if let Some(v) = os_language() { return v; }
    for k in ["LC_ALL", "LC_MESSAGES", "LANG", "LANGUAGE"] {
        if let Ok(v) = std::env::var(k) {
            if !v.is_empty() && v != "C" && v != "POSIX" {
                return v;
            }
        }
    }
    "en".to_string()
}

/// Display language of the operating system (Windows: the user's display language; macOS: first language in the "Preferred Languages" list)
#[cfg(windows)]
fn os_language() -> Option<String> {
    // SAFETY: GetUserDefaultUILanguage has no parameters and returns only a number
    let id = unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() };
    langid_code(id).map(String::from)
}
#[cfg(target_os = "macos")]
fn os_language() -> Option<String> {
    let out = std::process::Command::new("defaults").args(["read", "-g", "AppleLanguages"]).output().ok()?;
    if !out.status.success() { return None; }
    first_apple_language(&String::from_utf8_lossy(&out.stdout))
}
#[cfg(not(any(windows, target_os = "macos")))]
fn os_language() -> Option<String> { None }

/// Windows language identifier (LANGID) → language code. The primary language is in the lower 10 bits (German 0x07, English 0x09).
/// The app does not know other languages; they get English (see `resolve`).
#[allow(dead_code)] // only used on Windows, tested everywhere
fn langid_code(id: u16) -> Option<&'static str> {
    match id & 0x3FF { 0x07 => Some("de"), 0x09 => Some("en"), _ => None }
}
/// First language from the output of `defaults read -g AppleLanguages` (`(\n    "de-DE",\n    "en-US"\n)`)
#[allow(dead_code)] // only used on macOS, tested everywhere
fn first_apple_language(text: &str) -> Option<String> {
    let t = text.trim().trim_start_matches('(').trim_start();
    let t = t.trim_start_matches('"');
    let end = t.find(['"', ',', ')', '\n']).unwrap_or(t.len());
    let v = t[..end].trim();
    if v.is_empty() { None } else { Some(v.to_string()) }
}

pub fn set_language(code: &str) {
    let c = resolve(code);
    *CURRENT.write().unwrap() = c;
}
/// Tests only: the language is global; tests that set it run one after another.
#[cfg(test)]
pub fn lang_lock() -> std::sync::MutexGuard<'static, ()> {
    static L: std::sync::Mutex<()> = std::sync::Mutex::new(());
    L.lock().unwrap_or_else(|e| e.into_inner())
}
pub fn language() -> &'static str { *CURRENT.read().unwrap() }
/// "C4" for MIDI note 60 (as in the rest of Patchtable: 60 = C4)
pub fn note_label(n: u8) -> String { format!("{}{}", note_names()[(n % 12) as usize], n as i32 / 12 - 1) }
/// Key label in the UI language ("Strg+Umschalt+Z" → "Ctrl+Shift+Z")
pub fn key_text(s: &str) -> String { key_text_for(is_german(), s) }
pub fn key_text_for(german: bool, s: &str) -> String {
    if german { return s.to_string(); }
    [("Strg", "Ctrl"), ("Umschalt", "Shift"), ("Leertaste", "Space"), ("Pos1", "Home"), ("Entf", "Del"), ("Bild ↑", "PageUp"), ("Bild ↓", "PageDown"), ("Alt", "Alt")]
        .iter().fold(s.to_string(), |a, (de, en)| a.replace(de, en))
}
pub fn is_german() -> bool { language() == "de" }

/// Show keyboard shortcuts and key hints? Not on Android (tablets without a keyboard): there, neither shortcuts in menus, hints and help
/// nor key instructions appear. The keys themselves keep working with a connected keyboard.
pub const fn key_hints() -> bool { !cfg!(target_os = "android") }
/// Choice of text per platform (for tests without Android)
pub fn pick_k<'a>(hints: bool, desktop: &'a str, touch: &'a str) -> &'a str { if hints { desktop } else { touch } }
/// Translated text with key hint (`desktop`) or without (`touch`, Android). Both versions are in German in the code and in the catalog.
pub fn tr_k<'a>(desktop: &'a str, touch: &'a str) -> Cow<'a, str> { tr(pick_k(key_hints(), desktop, touch)) }
/// Show keyboard shortcuts only when shortcuts are meant to be visible (menu, command list)
pub fn key_hint_text(sc: &str) -> Option<String> { if sc.is_empty() || !key_hints() { None } else { Some(key_text(sc)) } }

/// Translates a German source text
pub fn tr(s: &str) -> Cow<'_, str> {
    let cur = language();
    if cur == "de" { return Cow::Borrowed(s); }
    if let Some(t) = tables().read().unwrap().get(cur).and_then(|t| t.get(s)) {
        if !t.is_empty() { return Cow::Owned(t.clone()); }
    }
    note_miss(s);
    Cow::Borrowed(s)
}
/// Quality tool: with `PT_I18N_MISSES=<Datei>` the app writes every text that has no translation in the chosen language
/// (once per text) to the file – this way you find missing translations while clicking through the UI.
fn note_miss(s: &str) {
    use std::sync::{Mutex, OnceLock};
    static FILE: OnceLock<Option<std::path::PathBuf>> = OnceLock::new();
    static SEEN: OnceLock<Mutex<std::collections::HashSet<String>>> = OnceLock::new();
    let Some(path) = FILE.get_or_init(|| std::env::var_os("PT_I18N_MISSES").map(Into::into)) else { return };
    if !s.chars().any(|c| c.is_alphabetic()) { return; }
    let mut seen = SEEN.get_or_init(Default::default).lock().unwrap();
    if seen.insert(s.to_string()) {
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) { let _ = writeln!(f, "{}", s.replace('\n', "\\n")); }
    }
}
/// Translates and fills in placeholders `{name}`
pub fn trf(s: &str, args: &[(&str, &str)]) -> String {
    let mut out = tr(s).into_owned();
    for (k, v) in args { out = out.replace(&format!("{{{k}}}"), v); }
    out
}
/// Plural: `"1 Schritt|{n} Schritte"` – singular when n == 1
pub fn trn(n: i64, s: &str) -> String {
    let t = tr(s);
    let mut it = t.split('|');
    let one = it.next().unwrap_or("");
    let many = it.next().unwrap_or(one);
    let pick = if n == 1 { one } else { many };
    pick.replace("{n}", &n.to_string())
}
/// Note names follow the language (German H, English B)
pub fn note_names() -> &'static [&'static str; 12] {
    if is_german() { &pt_core::music::NOTE_NAMES_DE } else { &pt_core::music::NOTE_NAMES_EN }
}
/// Number with the language's decimal separator
pub fn num(v: f32, digits: usize) -> String {
    let s = format!("{:.*}", digits, v);
    if is_german() { s.replace('.', ",") } else { s }
}

/// All catalog keys (for checks)
pub fn catalog_keys(code: &str) -> Vec<String> {
    tables().read().unwrap().get(code).map(|t| t.keys().cloned().collect()).unwrap_or_default()
}
pub fn catalog_entry(code: &str, key: &str) -> Option<String> {
    tables().read().unwrap().get(code).and_then(|t| t.get(key).cloned())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn placeholders(s: &str) -> Vec<String> {
        let mut v = vec![]; let mut cur = None;
        for (i, c) in s.char_indices() {
            if c == '{' { cur = Some(i); }
            else if c == '}' { if let Some(a) = cur.take() { v.push(s[a..=i].to_string()); } }
        }
        v.sort(); v
    }
    #[test] fn catalogs_keep_placeholders() {
        for l in LANGS.iter().filter(|l| l.catalog.is_some()) {
            for k in catalog_keys(l.code) {
                let t = catalog_entry(l.code, &k).unwrap();
                assert_eq!(placeholders(&k), placeholders(&t), "Platzhalter in {} / {}", l.code, k);
            }
        }
    }
    #[test] fn resolve_langs() {
        assert_eq!(resolve("de_DE.UTF-8"), "de");
        assert_eq!(resolve("en-US"), "en");
        assert_eq!(resolve("fr"), "en");
    }
    #[test] fn windows_langid() {
        assert_eq!(langid_code(0x0407), Some("de"), "Deutsch (Deutschland)");
        assert_eq!(langid_code(0x0C07), Some("de"), "Deutsch (Österreich)");
        assert_eq!(langid_code(0x0409), Some("en"));
        assert_eq!(langid_code(0x0809), Some("en"), "Englisch (Vereinigtes Königreich)");
        assert_eq!(langid_code(0x040C), None, "Französisch: unbekannt → Englisch über resolve");
        assert_eq!(resolve(langid_code(0x0407).unwrap()), "de");
    }
    #[test] fn macos_language_list() {
        assert_eq!(first_apple_language("(\n    \"de-DE\",\n    \"en-US\"\n)\n").as_deref(), Some("de-DE"));
        assert_eq!(first_apple_language("(\n    en\n)").as_deref(), Some("en"));
        assert_eq!(first_apple_language("").as_deref(), None);
        assert_eq!(resolve("de-DE"), "de");
    }
    #[test] fn plural() {
        let _g = lang_lock();
        set_language("de");
        assert_eq!(trn(1, "{n} Schritt|{n} Schritte"), "1 Schritt");
        assert_eq!(trn(3, "{n} Schritt|{n} Schritte"), "3 Schritte");
    }
}

#[cfg(test)]
mod key_tests {
    #[test] fn android_hides_key_hints() {
        assert_eq!(super::pick_k(true, "Rückgängig (Strg+Z)", "Rückgängig"), "Rückgängig (Strg+Z)");
        assert_eq!(super::pick_k(false, "Rückgängig (Strg+Z)", "Rückgängig"), "Rückgängig");
        // Desktop build (here): shortcuts visible; the Android branch is a cfg constant
        assert_eq!(super::key_hints(), !cfg!(target_os = "android"));
    }
    #[test] fn key_names_follow_language() {
        assert_eq!(super::key_text_for(false, "Strg+Umschalt+Z"), "Ctrl+Shift+Z");
        assert_eq!(super::key_text_for(true, "Strg+Z"), "Strg+Z");
    }
}
