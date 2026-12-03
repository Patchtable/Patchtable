//! Sound variants and additional `ex` controls of the sources (display in the inspector).
//! The names come straight from `pt-audio` (a single source of truth, see STATUS.md "Sound variants").
//! Control `c` divides 0…1 into bands of equal width; `ex.var` (integer) overrides `c`.
//! Exceptions `fat` (c = cutoff) and `chord` (c = rhythm): the variant comes only through `ex.var`.
use pt_audio::voices as v;
use pt_core::Puck;

/// names of the sound variants of a type (empty if the type has none)
pub fn names(ty: &str) -> Vec<&'static str> {
    match ty {
        "kick" => v::drums::KICK_NAMES.to_vec(),
        "snare" => v::drums::SNARE_NAMES.to_vec(),
        "hat" => v::drums::HAT_NAMES.to_vec(),
        "perc" => v::perc::PERC_NAMES.to_vec(),
        "noise" => v::noise::NOISE_NAMES.to_vec(),
        "bass" => v::bass::VARIANTS.to_vec(),
        "arp" => v::arp::VARIANTS.to_vec(),
        "pad" => v::pad::VARIANTS.to_vec(),
        "fm" => v::fm::VARIANTS.to_vec(),
        "wave" => v::wave::TABLE_NAMES.to_vec(),
        "fat" => v::fat::VARIANTS.to_vec(),
        "pluck" => v::pluck::VARIANTS.to_vec(),
        "modal" => v::modal::VARIANTS.to_vec(),
        "chord" => v::chord::VARIANTS.to_vec(),
        _ => vec![],
    }
}

/// for these types `c` chooses the variant (bands); otherwise only `ex.var`
/// (fat: c = cutoff, chord: c = rhythm – there only `ex.var` chooses)
pub fn c_selects(ty: &str) -> bool { !names(ty).is_empty() && !matches!(ty, "fat" | "chord") }

/// number of original variants (that many bands does `c` have); everything after chooses only through `ex.var` (see `pt_audio::voices::legacy_variants`)
pub fn legacy(ty: &str) -> usize { v::legacy_variants::count(ty).min(names(ty).len()) }

/// index of the variant from `c` and `ex.var` (like `variant_l()` in pt-audio)
pub fn index(p: &Puck, ty: &str, c: f32) -> Option<usize> {
    let n = names(ty).len();
    if n == 0 { return None; }
    if let Some(x) = p.ex.get("var").and_then(|x| x.as_f64()).filter(|x| x.is_finite()) {
        return Some((x.round().max(0.0) as usize).min(n - 1));
    }
    if !c_selects(ty) { return Some(0); }
    let l = legacy(ty).max(1);
    Some(((c.clamp(0.0, 1.0) * l as f32).floor() as usize).min(l - 1))
}

/// how a choice of variant `i` is stored in the puck: original variants through `c` (band centre, `ex.var` removed – so motion
/// tracks on `c` and old scenes stay valid), appended ones through `ex.var` (`c` stays the character control)
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Pick { C(f32), Var(usize) }
pub fn pick(ty: &str, i: usize) -> Pick {
    let l = legacy(ty);
    if i < l { Pick::C(band_center(i, l)) } else { Pick::Var(i) }
}

/// centre of band i of n (value for `c` to choose variant i)
pub fn band_center(i: usize, n: usize) -> f32 { (i as f32 + 0.5) / n.max(1) as f32 }

/// name of the current variant
pub fn current_name(p: &Puck, ty: &str, c: f32) -> Option<&'static str> {
    let i = index(p, ty, c)?;
    names(ty).get(i).copied()
}

/// remainder of c within the variant (0…1), like `util_b::variant` of the engine; `ex.var` leaves c unchanged
pub fn rest_of(p: &Puck, ty: &str, c: f32) -> f32 {
    let n = names(ty).len();
    if n == 0 { return c.clamp(0.0, 1.0); }
    if p.ex.get("var").and_then(|x| x.as_f64()).is_some() { return c.clamp(0.0, 1.0); }
    let l = legacy(ty).max(1);
    let x = c.clamp(0.0, 1.0) * l as f32;
    (x - x.floor().min((l - 1) as f32)).clamp(0.0, 1.0)
}
/// c value for variant i with remainder r (inverse of `index`/`rest_of`)
pub fn c_from(i: usize, n: usize, rest: f32) -> f32 { ((i as f32 + rest.clamp(0.0, 0.999)) / n.max(1) as f32).clamp(0.0, 1.0) }

/// what the remainder of c does for variant i (table "Sound variants" in STATUS.md); `None` = no effect
pub fn rest_label(ty: &str, i: usize) -> Option<&'static str> {
    match (ty, i) {
        ("kick", 8) => Some("Verzerrung"),
        ("kick", 9) => Some("Gleitzeit"),
        ("kick", 10) => Some("Knock und Helligkeit"),
        ("kick", 11) => Some("Klickanteil"),
        ("kick", 12) => Some("Länge"),
        ("kick", 13) => Some("Rumpel-Menge"),
        ("snare", 8) => Some("Helligkeit"),
        ("snare", 9) => Some("Streichdauer"),
        ("snare", 10) => Some("Tonhöhe"),
        ("snare", 11) => Some("Anlauflänge"),
        ("snare", 12) => Some("Verzerrung"),
        ("snare", 13) => Some("Spannung"),
        ("hat", 8) => Some("Helligkeit"),
        ("hat", 9) => Some("Schimmer"),
        ("hat", 10) => Some("Schärfe"),
        ("hat", 11) => Some("Tonhöhe"),
        ("hat", 12) => Some("Gate-Länge"),
        ("perc", 9) => Some("Länge"),
        ("perc", 10) => Some("Dämpfung"),
        ("perc", 11) => Some("Rillendichte"),
        ("perc", 12) => Some("Schlägelhärte"),
        ("perc", 13) => Some("Ringanteil"),
        ("perc", 14) => Some("Körper"),
        ("perc", 15) => Some("Gleittiefe"),
        ("noise", 9) => Some("Helligkeit"),
        ("noise", 10) => Some("Sweep-Tiefe"),
        ("noise", 11) => Some("Verzerrung"),
        ("noise", 12) => Some("Pulsieren"),
        ("noise", 13) => Some("Dichte"),
        ("bass", 0) => Some("Obertonanteil"),
        ("bass", 2) => Some("Pulsbreite"),
        ("bass", 3) => Some("Verstimmung"),
        ("bass", 4) => Some("Resonanz"),
        ("bass", 5) => Some("FM-Index"),
        ("bass", 6) => Some("Breite"),
        ("bass", 7) => Some("Länge"),
        ("bass", 8) => Some("Schwebung"),
        ("bass", 9) => Some("Wobble-Tempo"),
        ("bass", 10) => Some("Resonanzlage"),
        ("bass", 11) => Some("Filterhub"),
        ("bass", 12) => Some("Schlagstärke"),
        ("bass", 13) => Some("Verstimmung"),
        ("arp", 8) => Some("FM-Index"),
        ("arp", 9) => Some("Zugriegel (Höhen)"),
        ("arp", 10) => Some("Sync-Sweep"),
        ("arp", 11) => Some("Schlägelhärte"),
        ("arp", 12) => Some("Vokal (a–u)"),
        ("arp", 13) => Some("Anschlagshärte"),
        ("pad", 5) => Some("Tiefenschnitt"),
        ("pad", 6) => Some("Verstimmung"),
        ("pad", 7) => Some("Sweep-Tempo"),
        ("pad", 8) => Some("Leiern"),
        ("pad", 9) => Some("Morph-Tempo"),
        ("arp", 2) => Some("Verstimmung"),
        ("arp", 3) => Some("Breite"),
        ("pluck", _) => Some("Helligkeit"),
        ("modal", 1) => Some("Tremolotiefe"),
        ("modal", 2 | 3 | 5 | 10 | 11) => Some("Schwebung"),
        ("modal", 8 | 9 | 12 | 13) => Some("Breite"),
        ("fm", 8..=13) => Some("Zerfall des Klangs"),
        _ => None,
    }
}

/// description of an additional `ex` control
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ExKnob { pub key: &'static str, pub label: &'static str, pub min: f32, pub max: f32, pub def: f32, pub int: bool }

const fn k(key: &'static str, label: &'static str, min: f32, max: f32, def: f32, int: bool) -> ExKnob { ExKnob { key, label, min, max, def, int } }

/// Fat, Pad: unison width
pub const UNISON_KNOBS: [ExKnob; 1] = [k("un", "Unisono-Breite", 0.0, 1.0, 0.5, false)];
/// chord: voice leading and fixed chord type (without a key: the chord comes from control b)
pub const CHORD_KNOBS: [ExKnob; 2] = [k("voicing", "Stimmlage (Führung / Drop 2 / weit)", 0.0, 2.0, 0.0, true), k("chord", "Akkord fest (sonst über b)", 0.0, 5.0, 0.0, true)];

/// additional controls of the drum sources (Advanced area of the inspector)
pub const DRUM_KNOBS: [ExKnob; 8] = [
    k("kit", "Kit (sauber / klar / warm / Lo-Fi)", 0.0, 3.0, 0.0, true),
    k("sat", "Sättigung", 0.0, 1.0, 0.0, false),
    k("hum", "Humanize", 0.0, 1.0, 0.5, false),
    k("dec", "Abklingen", 0.0, 1.0, 0.5, false),
    k("wid", "Stereobreite", 0.0, 1.0, 0.5, false),
    k("tune", "Stimmung (Halbtöne)", -12.0, 12.0, 0.0, false),
    k("pan", "Panorama", -1.0, 1.0, 0.0, false),
    k("len", "Länge", 0.0, 1.0, 0.5, false),
];


/// selection field of an effect/modulator property (entry in `ex`, integer): `values[i]` is the stored value for `names[i]`.
/// value 0 (or the first value) means "as before": without the key the effect sounds as in older scenes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FxChoice { pub key: &'static str, pub label: &'static str, pub names: &'static [&'static str], pub values: &'static [i64] }
const fn ch(key: &'static str, label: &'static str, names: &'static [&'static str], values: &'static [i64]) -> FxChoice { FxChoice { key, label, names, values } }

const V01: &[i64] = &[0, 1];
const V012: &[i64] = &[0, 1, 2];
const V0123: &[i64] = &[0, 1, 2, 3];
const V01234: &[i64] = &[0, 1, 2, 3, 4];
const V012345: &[i64] = &[0, 1, 2, 3, 4, 5];
const V0123456: &[i64] = &[0, 1, 2, 3, 4, 5, 6];
const V01234567: &[i64] = &[0, 1, 2, 3, 4, 5, 6, 7];
const V012345678: &[i64] = &[0, 1, 2, 3, 4, 5, 6, 7, 8];

const FILTER_CH: [FxChoice; 1] = [ch("fkind", "Zusatzart", &["Nach Regler c", "Kerbe", "Spitze", "Kamm (+)", "Kamm (−)", "Tiefpass 24 dB"], V012345)];
const DELAY_CH: [FxChoice; 1] = [ch("mode", "Echo-Modus", &["Stereo", "Kreuz", "Breit", "Tape-Echo", "Dub", "Ducked", "Punktiert"], V0123456)];
const REVERB_CH: [FxChoice; 1] = [ch("room", "Raum", &["Hall", "Raum", "Platte", "Kathedrale", "Studio", "Ambient", "Dunkler Saal", "Tunnel"], V01234567)];
const SHIMMER_CH: [FxChoice; 2] = [
    ch("ival", "Intervall", &["Nach Regler c", "+7 (Quinte)", "+17 (Oktave + Quinte)", "−5 (Quarte abwärts)", "−24 (zwei Oktaven abwärts)"], V01234),
    ch("room", "Raum", &["Hall", "Raum", "Platte", "Kathedrale", "Studio", "Ambient", "Dunkler Saal", "Tunnel"], V01234567),
];
const DIST_CH: [FxChoice; 1] = [ch("dkind", "Zusatzkennlinie", &["Nach Regler c", "Röhre", "Gleichrichter", "Band-Sättigung", "Dreieck-Faltung"], V01234)];
const RESO_CH: [FxChoice; 1] = [ch("mode", "Teiltöne", &["Harmonisch", "Ungerade", "Glocke", "Quinten", "Dur", "Moll", "Trommelfell"], V0123456)];
const RING_CH: [FxChoice; 1] = [ch("mode", "Modulation", &["Ring", "Amplitude (AM)", "Diode"], V012)];
const FORMANT_CH: [FxChoice; 1] = [ch("voice", "Stimme", &["Mann", "Frau", "Kind", "Bass", "Zwerg"], V01234)];
const PHASER_CH: [FxChoice; 1] = [ch("stages", "Stufen", &["4", "6", "8", "10", "12"], &[4, 6, 8, 10, 12])];
const CHORUS_CH: [FxChoice; 1] = [ch("voices", "Stimmen", &["2", "4", "6 (Ensemble)"], &[2, 4, 6])];
const TREMOLO_CH: [FxChoice; 1] = [ch("shape", "Form", &["Sinus", "Dreieck", "Rechteck", "Säge ab", "Säge auf", "Puls", "Zufall"], V0123456)];
const FLANGER_CH: [FxChoice; 1] = [ch("fwave", "LFO-Form", &["Sinus", "Dreieck"], V01)];
const AUTOFILTER_CH: [FxChoice; 1] = [ch("type", "Filterart", &["Tiefpass", "Bandpass", "Hochpass", "Kerbe", "Spitze"], V01234)];
const CRUSH_CH: [FxChoice; 1] = [ch("cmode", "Rundung", &["Hart", "Dither", "Weich", "µ-Law"], V0123)];
const SIDECHAIN_CH: [FxChoice; 1] = [ch("band", "Band", &["Alles", "Tiefen", "Höhen"], V012)];
const LFO_CH: [FxChoice; 1] = [ch("shape", "Form", &["Sinus", "Dreieck", "Säge", "Rechteck", "Sample & Hold", "Zufall weich", "Treppe", "Exponential", "Dreieck schief"], V012345678)];

/// selection fields of the effects and modulators (empty if the type has none)
pub fn fx_choices(ty: &str) -> &'static [FxChoice] {
    match ty {
        "filter" => &FILTER_CH, "delay" => &DELAY_CH, "reverb" => &REVERB_CH, "shimmer" => &SHIMMER_CH, "dist" => &DIST_CH, "reso" => &RESO_CH,
        "ring" => &RING_CH, "formant" => &FORMANT_CH, "phaser" => &PHASER_CH, "chorus" => &CHORUS_CH, "tremolo" => &TREMOLO_CH, "flanger" => &FLANGER_CH,
        "autofilter" => &AUTOFILTER_CH, "crush" => &CRUSH_CH, "sidechain" => &SIDECHAIN_CH, "lfo" => &LFO_CH,
        _ => &[],
    }
}
/// which entry of `c.names` currently applies (for reverb also the room as text, `ex.room = "plate"`)
pub fn fx_choice_index(p: &Puck, c: &FxChoice) -> usize {
    if c.key == "room" { return pt_audio::fx::reverb::room_index(p).min(c.names.len() - 1); }
    let v = p.ex.get(c.key).and_then(|x| x.as_f64()).filter(|x| x.is_finite()).map(|x| x.round() as i64).unwrap_or(c.values[0]);
    c.values.iter().rposition(|x| *x <= v).unwrap_or(0)
}

/// additional controls of the effects (numeric values, so far adjustable only via file); defaults as in the effects
const FX_DELAY: [ExKnob; 2] = [k("damp", "Dämpfung (Höhen der Wiederholungen)", 0.0, 1.0, 0.45, false), k("mix", "Echo-Anteil", 0.0, 1.0, 0.6, false)];
const FX_REVERB: [ExKnob; 2] = [k("decay", "Nachhall-Länge", 0.0, 1.0, 0.35, false), k("mod", "Modulation", 0.0, 1.0, 0.5, false)];
const FX_SHIMMER: [ExKnob; 1] = [k("decay", "Nachhall-Länge", 0.0, 1.0, 0.55, false)];
const FX_DIST: [ExKnob; 2] = [k("bias", "Asymmetrie (gerade Obertöne)", 0.0, 1.0, 0.0, false), k("mix", "Anteil (Original / verzerrt)", 0.0, 1.0, 1.0, false)];
const FX_TAPE: [ExKnob; 1] = [k("hiss", "Bandrauschen", 0.0, 1.0, 0.5, false)];
const FX_PHASER: [ExKnob; 2] = [k("fb", "Rückkopplung", -0.9, 0.9, 0.3, false), k("stereo", "Stereo-Versatz", 0.0, 1.0, 0.25, false)];
const FX_FLANGER: [ExKnob; 2] = [k("depth", "Tiefe des Durchlaufs", 0.0, 1.5, 1.0, false), k("stereo", "Stereo-Versatz", 0.0, 1.0, 0.25, false)];
const FX_AUTOFILTER: [ExKnob; 2] = [k("env", "Anteil der Lautstärke-Folge", 0.0, 1.0, 0.4, false), k("q", "Resonanz", 0.5, 20.0, 3.0, false)];

/// which additional controls belong to a type (without `var`, which the inspector builds from `names`)
pub fn ex_knobs(ty: &str) -> &'static [ExKnob] {
    match ty {
        "kick" | "snare" | "hat" | "perc" | "noise" => &DRUM_KNOBS,
        "fat" | "pad" => &UNISON_KNOBS,
        "chord" => &CHORD_KNOBS,
        "delay" => &FX_DELAY, "reverb" => &FX_REVERB, "shimmer" => &FX_SHIMMER, "dist" => &FX_DIST, "tape" => &FX_TAPE,
        "phaser" => &FX_PHASER, "flanger" => &FX_FLANGER, "autofilter" => &FX_AUTOFILTER,
        _ => &[],
    }
}

pub fn var_knob(ty: &str) -> Option<ExKnob> {
    let n = names(ty).len();
    (n > 0).then(|| k("var", "Klangvariante", 0.0, (n - 1) as f32, 0.0, true))
}

/// Current value of an extra control
pub fn ex_get(p: &Puck, key: &str, def: f32) -> f32 {
    p.ex.get(key).and_then(|x| x.as_f64()).map(|x| x as f32).filter(|x| x.is_finite()).unwrap_or(def)
}

/// set a value; the default value (and `None`) removes the key, so that files stay small
pub fn ex_set(p: &mut Puck, kn: &ExKnob, v: Option<f32>) {
    match v {
        Some(x) => {
            let x = x.clamp(kn.min, kn.max);
            let x = if kn.int { x.round() } else { (x * 1000.0).round() / 1000.0 };
            if kn.int { p.ex.insert(kn.key.into(), serde_json::json!(x as i64)); } else { p.ex.insert(kn.key.into(), serde_json::json!(x)); }
        }
        None => { p.ex.remove(kn.key); }
    }
}

/// label of the c control: for types with variants it is called "Sound variant" plus the name
pub fn c_label(p: &Puck, ty: &str, base: &str, c: f32) -> String {
    match (c_selects(ty), current_name(p, ty, c)) {
        (true, Some(n)) => format!("{} · {}", crate::i18n::tr("Klangvariante"), n),
        _ => base.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn pk(ty: &str) -> Puck { Puck::new(1, ty, 0.0, 0.0) }

    #[test] fn names_match_audio_counts() {
        assert_eq!(names("kick").len(), 14);
        assert_eq!(names("snare").len(), 14);
        assert_eq!(names("hat").len(), 13);
        assert_eq!(names("perc").len(), 16);
        assert_eq!(names("noise").len(), 14);
        assert!(names("lpg").is_empty());
    }
    #[test] fn c_bands_select_variant() {
        let p = pk("kick");
        assert_eq!(index(&p, "kick", 0.0), Some(0));
        assert_eq!(index(&p, "kick", 0.99), Some(7));
        for i in 0..8 { assert_eq!(index(&p, "kick", band_center(i, 8)), Some(i)); }
    }
    #[test] fn rest_and_c_roundtrip() {
        let p = pk("bass");
        for i in 0..8 { for r in [0.0f32, 0.3, 0.9] {
            let c = c_from(i, 8, r);
            assert_eq!(index(&p, "bass", c), Some(i));
            assert!((rest_of(&p, "bass", c) - r).abs() < 0.01, "{i} {r}");
        } }
        assert_eq!(rest_label("bass", 1), None);
        assert_eq!(rest_label("pluck", 3), Some("Helligkeit"));
    }
    #[test] fn c_bands_use_legacy_count_only() {
        // even when lists get longer: c still chooses only among the original variants (old scenes sound the same)
        for (ty, l) in [("kick", 8), ("snare", 8), ("hat", 8), ("perc", 9), ("noise", 9), ("bass", 8), ("arp", 8), ("pad", 5), ("fm", 8), ("pluck", 6), ("modal", 8)] {
            assert_eq!(legacy(ty), l, "{ty}");
            assert!(names(ty).len() >= l, "{ty}: Liste kürzer als ursprünglich");
            let p = pk(ty);
            for i in 0..l { assert_eq!(index(&p, ty, band_center(i, l)), Some(i), "{ty} {i}"); }
            assert_eq!(index(&p, ty, 0.999), Some(l - 1), "{ty}");
        }
    }
    #[test] fn pick_stores_legacy_in_c_and_new_in_var() {
        for ty in ["kick", "snare", "hat", "perc", "noise", "bass", "arp", "pad", "fm", "pluck", "modal"] {
            let n = names(ty).len();
            for i in 0..n {
                let mut p = pk(ty);
                match pick(ty, i) { Pick::C(c) => p.c = c, Pick::Var(v) => { p.ex.insert("var".into(), serde_json::json!(v)); } }
                assert_eq!(index(&p, ty, p.c), Some(i), "{ty} {i}");
                assert_eq!(matches!(pick(ty, i), Pick::Var(_)), i >= legacy(ty), "{ty} {i}");
            }
        }
    }
    #[test] fn wave_tables_are_variants_selected_by_c_then_var() {
        // wave: c chooses as before among the five original tables, the appended ones (vowel 2, sync, resonance, reed) only through ex.var
        assert_eq!(names("wave").len(), 9);
        assert_eq!(legacy("wave"), 5);
        assert!(c_selects("wave"));
        let mut p = pk("wave");
        for i in 0..5 { assert_eq!(index(&p, "wave", band_center(i, 5)), Some(i)); }
        assert_eq!(current_name(&p, "wave", band_center(2, 5)), Some("Vokal"));
        for i in 5..9 {
            match pick("wave", i) { Pick::Var(v) => { p.ex.insert("var".into(), serde_json::json!(v)); } Pick::C(_) => panic!("Tabelle {i} muss über ex.var laufen") }
            assert_eq!(index(&p, "wave", 0.1), Some(i));
        }
        assert_eq!(current_name(&p, "wave", 0.1), Some("Rohrblatt"));
    }
    #[test] fn appended_variants_have_names_and_rest_labels() {
        assert_eq!(names("fm").len(), 14);
        assert_eq!(names("modal").len(), 14);
        assert_eq!(names("pluck").len(), 10);
        assert_eq!(names("chord").len(), 8);
        assert_eq!(rest_label("fm", 12), Some("Zerfall des Klangs"));
        assert_eq!(rest_label("fm", 3), None);
        assert_eq!(rest_label("modal", 10), Some("Schwebung"));
        assert_eq!(rest_label("modal", 12), Some("Breite"));
        assert_eq!(rest_label("pluck", 9), Some("Helligkeit"));
    }
    #[test] fn ex_var_overrides_c() {
        let mut p = pk("snare");
        p.ex.insert("var".into(), serde_json::json!(3));
        assert_eq!(index(&p, "snare", 0.0), Some(3));
        assert_eq!(current_name(&p, "snare", 0.0), Some("Clap"));
        p.ex.insert("var".into(), serde_json::json!(99));
        assert_eq!(index(&p, "snare", 0.0), Some(13));
    }
    #[test] fn fat_and_chord_use_only_var() {
        let p = pk("fat");
        assert!(!c_selects("fat") && !c_selects("chord"));
        assert_eq!(index(&p, "fat", 0.9), Some(0));
        assert!(c_selects("pad") && c_selects("bass") && c_selects("pluck"));
    }
    #[test] fn fx_choices_match_the_audio_lists() {
        use pt_audio::fx;
        assert_eq!(fx_choices("filter")[0].names.len() - 1, fx::filter::EXTRA_KINDS.len());
        assert_eq!(fx_choices("delay")[0].names, &fx::delay::DELAY_MODES);
        assert_eq!(fx_choices("reverb")[0].names, &fx::reverb::ROOM_NAMES);
        assert_eq!(fx_choices("dist")[0].names.len() - 1, fx::dist::EXTRA_TYPES.len());
        assert_eq!(fx_choices("reso")[0].names, &fx::reso::RESO_NAMES);
        assert_eq!(fx_choices("tremolo")[0].names, &fx::tremolo::TREMOLO_SHAPES);
        assert_eq!(fx_choices("lfo")[0].names, &pt_audio::modulators::lfo::Lfo::SHAPES);
        assert_eq!(fx_choices("crush")[0].names.len() as i64, pt_core::catalog::EX_INT_KEYS.iter().find(|k| k.0 == "cmode").unwrap().2 + 1);
        for ty in pt_audio::fx::TYPES.iter().chain(pt_audio::modulators::TYPES.iter()) {
            for c in fx_choices(ty) {
                assert_eq!(c.names.len(), c.values.len(), "{ty} {}", c.key);
                let (lo, hi) = pt_core::catalog::EX_INT_KEYS.iter().find(|k| k.0 == c.key).map(|k| (k.1, k.2)).unwrap_or_else(|| panic!("{ty}: Schlüssel {} nicht erlaubt", c.key));
                assert!(c.values.iter().all(|v| (lo..=hi).contains(v)), "{ty} {}", c.key);
            }
            for kn in ex_knobs(ty) { assert!(pt_core::catalog::EX_FLOAT_KEYS.iter().any(|k| k.0 == kn.key), "{ty}: {} nicht erlaubt", kn.key); }
        }
    }
    #[test] fn fx_choice_index_reads_old_and_new_values() {
        let mut p = pk("phaser");
        let c = fx_choices("phaser")[0];
        assert_eq!(fx_choice_index(&p, &c), 0);
        p.ex.insert("stages".into(), serde_json::json!(7)); assert_eq!(fx_choice_index(&p, &c), 1);
        p.ex.insert("stages".into(), serde_json::json!(12)); assert_eq!(fx_choice_index(&p, &c), 4);
        let mut r = pk("reverb");
        r.ex.insert("room".into(), serde_json::json!("plate")); assert_eq!(fx_choice_index(&r, &fx_choices("reverb")[0]), 2);
        r.ex.insert("room".into(), serde_json::json!("tunnel")); assert_eq!(fx_choice_index(&r, &fx_choices("reverb")[0]), 7);
    }
    #[test] fn extra_knobs_per_type() {
        assert_eq!(ex_knobs("chord").len(), 2);
        assert_eq!(ex_knobs("fat")[0].key, "un");
        assert_eq!(ex_knobs("pad")[0].key, "un");
        assert!(ex_knobs("lpg").is_empty());
        assert_eq!(ex_knobs("delay").len(), 2);
        assert_eq!(names("pad").len(), 10);
    }
    #[test] fn ex_set_clamps_and_removes() {
        let mut p = pk("kick");
        let kn = DRUM_KNOBS.iter().find(|x| x.key == "tune").unwrap();
        ex_set(&mut p, kn, Some(40.0));
        assert_eq!(ex_get(&p, "tune", 0.0), 12.0);
        ex_set(&mut p, kn, None);
        assert!(!p.ex.contains_key("tune"));
        let kit = DRUM_KNOBS.iter().find(|x| x.key == "kit").unwrap();
        ex_set(&mut p, kit, Some(2.4));
        assert_eq!(p.ex["kit"], serde_json::json!(2));
    }
}
