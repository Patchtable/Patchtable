//! Display of the control values per puck type (port of the `fmt` functions from js/types.js).
use crate::i18n::{num, tr, trf, trn};
use crate::scene_ext::pat_len;
use pt_core::music::exp_map;
use pt_core::Puck;

pub const FM_RATIOS: [f32; 8] = [0.5, 1.0, 1.5, 2.0, 3.0, 4.0, 5.0, 7.0];
pub const DELAY_DIVS: [&str; 6] = ["1/16", "1/8", "1/8.", "1/4", "1/4.", "1/2"];
pub const SLICES: [&str; 4] = ["1/4", "1/8", "1/16", "1/32"];
pub const STUT_LEN: [u32; 6] = [1, 2, 3, 4, 6, 8];
pub const RANDOM_RATES: [&str; 6] = ["1/16", "1/8", "1/4", "1/2", "1 Takt", "2 Takte"];
pub const GATE_DIVS: [(&str, u32); 6] = [("alle", 1), ("jeder 2.", 2), ("jeder 3.", 3), ("jeder 4.", 4), ("jeder 6.", 6), ("jeder 8.", 8)];

pub fn pick(n: usize, t: f32) -> usize { ((t * n as f32).floor().max(0.0) as usize).min(n - 1) }
fn pct(v: f32) -> String { format!("{} %", (v * 100.0).round() as i32) }
fn bip(v: f32) -> String {
    let x = ((v * 2.0 - 1.0) * 100.0).round() as i32;
    format!("{}{} %", if x > 0 { "+" } else if x < 0 { "−" } else { "" }, x.abs())
}
fn ms(s: f32) -> String { if s < 1.0 { format!("{} ms", (s * 1000.0).round() as i32) } else { format!("{} s", num(s, 2)) } }
fn stufe(n: i32) -> String { trf("Stufe {n}", &[("n", &n.to_string())]) }
fn hits(k: i32, p: &Puck) -> String { let n = pat_len(p) as i32; format!("{} / {}", k.min(n), n) }
fn semis(n: i32) -> String { format!("{}{} {}", if n > 0 { "+" } else if n < 0 { "−" } else { "" }, n.abs(), tr("Halbtöne")) }
fn r(x: f32) -> i32 { x.round() as i32 }

pub fn shift_hz(a: f32) -> f32 {
    let x = (a - 0.5) * 2.0;
    if x.abs() < 0.03 { 0.0 } else { x.signum() * 10.0 * 100f32.powf(x.abs()) }
}
pub fn chords() -> [String; 6] {
    [tr("Dreiklang").into_owned(), tr("Septakkord").into_owned(), tr("Sus2").into_owned(), tr("Sus4").into_owned(), tr("Add9").into_owned(), tr("Quinte").into_owned()]
}
pub fn dist_types() -> [String; 4] { [tr("Weich (Tanh)").into_owned(), tr("Hart (Clip)").into_owned(), "Wavefolder".into(), "Chebyshev".into()] }
pub fn ring_waves() -> [String; 4] { [tr("Sinus").into_owned(), tr("Dreieck").into_owned(), tr("Rechteck").into_owned(), tr("Sägezahn").into_owned()] }
pub fn lpg_modes() -> [String; 3] { [tr("nur Lautstärke").into_owned(), tr("beides").into_owned(), tr("nur Filter").into_owned()] }
pub fn wave_tables() -> Vec<(String, [String; 4])> {
    pt_audio::voices::wave::TABLES.iter().map(|(n, fr)| (tr(n).into_owned(), [tr(fr[0]).into_owned(), tr(fr[1]).into_owned(), tr(fr[2]).into_owned(), tr(fr[3]).into_owned()])).collect()
}
/// sample modes of the engine (`pt_audio::voices::sample::SAMPLE_MODES`, 6 bands of c)
pub fn sample_modes() -> Vec<String> { pt_audio::voices::sample::SAMPLE_MODES.iter().map(|m| tr(m).into_owned()).collect() }
/// current mode: `ex.sm_mode` (0–5) overrides c (like the engine)
pub fn sample_mode_index(p: &Puck) -> usize { pt_audio::voices::sample::mode_of(p, p.c) }
/// the six filter types of the engine (SVF and ladder, each low/high/band pass)
pub fn filter_kinds() -> Vec<String> { pt_audio::fx::filter::FILTER_KINDS.iter().map(|m| tr(m).into_owned()).collect() }

/// value of the control `which` ('a' | 'b' | 'c') as text
pub fn fmt(p: &Puck, which: char) -> String {
    let v = match which { 'a' => p.a, 'b' => p.b, _ => p.c };
    let (a, b, c) = (p.a, p.b, p.c);
    match (p.ty.as_str(), which) {
        (ty, 'c') if crate::variants::c_selects(ty) => crate::variants::current_name(p, ty, c).map(|n| tr(n).into_owned()).unwrap_or_default(),
        ("master", 'a') => format!("{} BPM", r(70.0 + v * 110.0)),
        ("master", 'b') => pct(v),
        ("master", _) => format!("{} %", r(50.0 + v * 25.0)),
        ("kick", 'a') | ("noise", 'a') | ("sample", 'a') => hits(1 + r(v * 15.0), p),
        ("snare", 'a') | ("perc", 'a') => hits(1 + r(v * 7.0), p),
        ("hat", 'a') => hits(2 + r(v * 14.0), p),
        ("bass", 'a') => hits(2 + r(v * 10.0), p),
        ("arp", 'a') | ("fm", 'a') | ("pad", 'a') | ("fat", 'a') | ("pluck", 'a') | ("modal", 'a') | ("reso", 'a') | ("wave", 'a') | ("vst", 'a') => stufe(1 + r(v * 14.0)),
        ("arp", 'b') | ("vst", 'b') => hits(4 + r(v * 12.0), p),
        ("filter", 'a') => format!("{} Hz", r(exp_map(v, 80.0, 14000.0))),
        ("filter", 'c') => filter_kinds()[pt_audio::fx::filter::filter_kind(v)].clone(),
        ("delay", 'a') | ("pingpong", 'a') | ("tape", 'a') => DELAY_DIVS[((v * 6.0).floor() as usize).min(5)].to_string(),
        ("dist", 'a') => if pick(4, c) == 3 { trf("Obertöne {v}", &[("v", &pct(a))]) } else { format!("×{}", num(1.0 + (30.0 - 1.0) * a * a, 1)) },
        ("dist", 'c') => dist_types()[pick(4, v)].clone(),
        ("lfo", 'a') => format!("{} Hz", num(exp_map(v, 0.05, 15.0), 2)),
        ("perc", 'b') => format!("×{}", num(0.6 + v, 2)),
        ("pluck", 'b') => ms(exp_map(v, 0.2, 3.0)),
        ("modal", 'b') => ms(exp_map(v, 0.15, 4.0)),
        ("reso", 'b') => format!("Q {}", r(exp_map(v, 15.0, 400.0))),
        ("ring", 'a') => format!("{} Hz", r(exp_map(v, 20.0, 4000.0))),
        ("ring", 'c') => ring_waves()[pick(4, v)].clone(),
        ("lpg", 'a') => format!("×{}", num(exp_map(v, 1.0, 16.0), 1)),
        ("lpg", 'b') => ms(exp_map(v, 0.03, 1.2)),
        ("lpg", 'c') => lpg_modes()[pick(3, v)].clone(),
        ("fshift", 'a') => { let h = r(shift_hz(v)); if h == 0 { tr("aus").into_owned() } else { format!("{}{} Hz", if h > 0 { "+" } else { "" }, h) } }
        ("fshift", 'c') => format!("{} %", r(v * 70.0)),
        ("tape", 'b') => format!("{} %", r(v * 95.0)),
        ("shimmer", 'b') => format!("{} %", r(v * 80.0)),
        ("shimmer", 'c') => { let l = ["+12", "+19", "+24", "−12"]; trf("{n} Halbtöne", &[("n", l[pick(4, v)])]) }
        ("formant", 'a') => ["A", "E", "I", "O", "U"][((v * 4.0).round() as usize).min(4)].to_string(),
        ("formant", 'b') => format!("Q {}", r(exp_map(v, 4.0, 25.0))),
        ("env", 'a') => ms(exp_map(v, 0.02, 2.0)),
        ("env", 'b') | ("follow", 'b') | ("touch", 'a') => bip(v),
        ("env", 'c') => ms(0.002 + (0.3 - 0.002) * v * v),
        ("random", 'a') => tr(RANDOM_RATES[pick(6, v)]).into_owned(),
        ("random", 'c') | ("stepcv", 'b') => pct(v),
        ("stepcv", 'c') => [tr("Bipolar"), tr("Unipolar")][pick(2, v)].to_string(),
        ("follow", 'a') => ms(exp_map(v, 0.005, 0.4)),
        ("follow", 'c') => format!("×{}", num(exp_map(v, 1.0, 16.0), 1)),
        ("gate", 'b') => tr(GATE_DIVS[pick(6, v)].0).into_owned(),
        ("gate", 'c') => format!("{}", r(v * (GATE_DIVS[pick(6, b)].1 as f32 - 1.0))),
        ("touch", 'b') => ms(exp_map(v, 0.005, 0.5)),
        ("touch", 'c') => [tr("Druck (Aftertouch)"), tr("Slide (CC 74)")][pick(2, v)].to_string(),
        ("slicer", 'a') => trn((2 + r(v * 14.0)) as i64, "{n} Teil|{n} Teile"),
        ("slicer", 'b') => semis(r((v - 0.5) * 24.0)),
        ("sample", 'b') => if crate::variants::ex_get(p, "sm_bmode", 0.0) >= 0.5 { pct(v) } else { semis(r((v - 0.5) * 48.0)) },
        ("bus", 'a') => pct(v),
        ("bus", 'b') => { let s = r((v - 0.5) * 200.0); if s.abs() < 4 { tr("Mitte").into_owned() } else if s < 0 { trf("Links {n} %", &[("n", &(-s).to_string())]) } else { trf("Rechts {n} %", &[("n", &s.to_string())]) } }
        ("granular", 'a') => pct(v),
        ("granular", 'b') => format!("{} ms", r(exp_map(v, 15.0, 400.0))),
        ("granular", 'c') => trf("{n} Körner/s", &[("n", &r(exp_map(v, 2.0, 60.0)).to_string())]),
        ("fm", 'b') => num(v * 10.0, 1),
        ("fm", 'c') => format!("1 : {}", FM_RATIOS[pick(8, v)]),
        ("chord", 'a') => stufe(1 + r(v * 6.0)),
        ("chord", 'b') => chords()[pick(6, v)].clone(),
        ("chord", 'c') => hits(2 + r(v * 6.0), p),
        ("crush", 'a') => format!("{} Bit", r(16.0 - v * 14.0)),
        ("crush", 'b') => format!("1/{}", r(1.0 + v * v * 40.0)),
        ("stutter", 'a') => SLICES[pick(4, v)].to_string(),
        ("stutter", 'b') => trf("{n} / Takt", &[("n", &r(v * 4.0).to_string())]),
        ("stutter", 'c') => trf("{n} Steps", &[("n", &STUT_LEN[pick(6, v)].to_string())]),
        ("sidechain", 'b') => format!("{} ms", r(60.0 + (450.0 - 60.0) * v)),
        ("chorus", 'a') => format!("{} Hz", num(exp_map(v, 0.05, 8.0), 2)),
        ("phaser", 'a') => format!("{} Hz", num(exp_map(v, 0.1, 6.0), 2)),
        ("tremolo", 'a') => format!("{} Hz", num(exp_map(v, 0.5, 16.0), 1)),
        ("noise", 'b') => format!("{} Hz", r(exp_map(v, 250.0, 9000.0))),
        ("noise", 'c') => format!("{} ms", r(30.0 + (550.0 - 30.0) * v * v)),
        ("flanger", 'a') => format!("{} Hz", num(exp_map(v, 0.05, 5.0), 2)),
        ("autofilter", 'a') => format!("{} Hz", num(exp_map(v, 0.1, 12.0), 2)),
        ("autofilter", 'c') => format!("{} Hz", r(exp_map(v, 150.0, 3500.0))),
        ("comp", 'a') => format!("{} dB", r(-6.0 - v * 42.0)),
        ("comp", 'b') => format!("{} : 1", num(1.0 + v * v * 19.0, 1)),
        ("comp", 'c') => format!("+{} dB", r(v * 12.0)),
        ("fat", 'b') => format!("±{} ct", r(v * 45.0)),
        ("fat", 'c') => format!("{} Hz", r(exp_map(v, 300.0, 9000.0))),
        ("wave", 'b') => {
            let tabs = wave_tables();
            let t = tabs[crate::variants::index(p, "wave", c).unwrap_or(0).min(tabs.len() - 1)].1.clone();
            let x = v * 3.0; let k = x.round();
            if (x - k).abs() < 0.08 { t[k as usize].clone() } else { pct(v) }
        }
        ("wave", 'c') => wave_tables()[crate::variants::index(p, "wave", v).unwrap_or(0)].0.clone(),
        ("pitch", 'a') => { let s = r((v - 0.5) * 24.0); if s == 0 { tr("aus").into_owned() } else { trf("{n} Halbtöne", &[("n", &format!("{}{}", if s > 0 { "+" } else { "" }, s))]) } }
        ("pitch", 'c') => { let ct = r((v - 0.5) * 100.0); format!("{}{} ct", if ct > 0 { "+" } else { "" }, ct) }
        ("sample", 'c') => sample_modes()[sample_mode_index(p)].clone(),
        _ => pct(v),
    }
}

/// control names of the type (translated): (a, b, c)
pub fn names(ty: &str) -> (String, String, Option<String>) {
    match pt_core::catalog::info(ty) {
        Some(i) => (tr(i.a.as_deref().unwrap_or("A")).into_owned(), tr(i.b.as_deref().unwrap_or("B")).into_owned(), i.c.as_ref().map(|c| tr(c).into_owned())),
        None => ("A".into(), "B".into(), None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn some_values() {
        let _g = crate::i18n::lang_lock();
        crate::i18n::set_language("de");
        let mut p = Puck::new(2, "filter", 0.0, 0.0);
        p.a = 0.0;
        assert_eq!(fmt(&p, 'a'), "80 Hz");
        p.c = 0.0; assert_eq!(fmt(&p, 'c'), "SVF Tiefpass");
        p.c = 0.5; assert_eq!(fmt(&p, 'c'), "Leiter Tiefpass");
        p.c = 1.0; assert_eq!(fmt(&p, 'c'), "Leiter Bandpass");
        let k = Puck::new(3, "kick", 0.0, 0.0);
        assert!(fmt(&k, 'a').ends_with("/ 16"));
        let m = Puck::new(1, "master", 0.0, 0.0);
        assert!(fmt(&m, 'a').ends_with("BPM"));
    }
    #[test] fn every_catalog_type_formats() {
        let _g = crate::i18n::lang_lock();
        crate::i18n::set_language("de");
        for (ty, _) in pt_core::catalog::all() {
            let p = Puck::new(2, ty, 0.0, 0.0);
            for w in ['a', 'b', 'c'] { assert!(!fmt(&p, w).is_empty(), "{ty} {w}"); }
        }
    }
    #[test] fn variant_names_replace_old_texts() {
        let _g = crate::i18n::lang_lock();
        crate::i18n::set_language("de");
        for (ty, c, want) in [("bass", 0.0, pt_audio::voices::bass::VARIANTS[0]), ("bass", 0.55, pt_audio::voices::bass::VARIANTS[4]), ("arp", 0.99, pt_audio::voices::arp::VARIANTS[7]), ("perc", 0.0, pt_audio::voices::perc::PERC_NAMES[0]), ("modal", 0.99, pt_audio::voices::modal::VARIANTS[7])] {
            let mut p = Puck::new(2, ty, 0.0, 0.0); p.c = c;
            assert_eq!(fmt(&p, 'c'), tr(want).into_owned(), "{ty}");
        }
    }
    #[test] fn sample_has_six_modes_and_pm24() {
        let _g = crate::i18n::lang_lock();
        crate::i18n::set_language("de");
        assert_eq!(sample_modes().len(), 6);
        let mut p = Puck::new(2, "sample", 0.0, 0.0);
        p.c = 0.99; assert_eq!(fmt(&p, 'c'), "Zufallsstart");
        p.ex.insert("sm_mode".into(), serde_json::json!(2)); assert_eq!(fmt(&p, 'c'), "Gate");
        p.b = 1.0; assert!(fmt(&p, 'b').contains("24"), "{}", fmt(&p, 'b'));
        p.b = 0.0; assert!(fmt(&p, 'b').contains("24"));
        p.ex.insert("sm_bmode".into(), serde_json::json!(1)); p.b = 0.5; assert_eq!(fmt(&p, 'b'), "50 %");
    }
    #[test] fn wave_shows_table_and_frame_names_for_appended_tables() {
        let _g = crate::i18n::lang_lock();
        crate::i18n::set_language("de");
        let mut p = Puck::new(2, "wave", 0.0, 0.0);
        p.c = 0.3; assert_eq!(fmt(&p, 'c'), "Orgel"); p.b = 1.0; assert_eq!(fmt(&p, 'b'), "Schnarre");
        p.ex.insert("var".into(), serde_json::json!(8));
        assert_eq!(fmt(&p, 'c'), "Rohrblatt"); p.b = 0.0; assert_eq!(fmt(&p, 'b'), "Klarinette"); p.b = 1.0; assert_eq!(fmt(&p, 'b'), "Akkordeon");
        assert_eq!(wave_tables().len(), 9);
    }
    #[test] fn pick_bounds() { assert_eq!(pick(4, 1.0), 3); assert_eq!(pick(4, 0.0), 0); assert_eq!(pick(4, 0.5), 2); }
}
