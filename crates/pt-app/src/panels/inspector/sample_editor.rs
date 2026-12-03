//! Sample editor in the inspector (sample, slicer and granular puck): waveform with draggable markers (start, end,
//! loop points, slicer parts), editing (normalise, trim, remove silence, reverse, fade in/out,
//! remove DC offset, find loop), envelope, all `sm_*`/`sl_*`/`gr_*` settings from the table in STATUS.md (section
//! Sampler), pre-listening by click (via `Action::Audition` → `EngineHandle::note_on`) and the choice of built-in sounds.
//!
//! The pure logic (range, cuts, edits, settings table) lives in this module without a UI and is tested.
use super::*;
#[cfg(target_os = "android")]
use crate::android::rfd; // Android: replacement for the file dialogs (see android.rs)
use pt_audio::sampler::{self as smp, Pcm};
use serde_json::Value;

/// smallest distance between two markers (fraction of the length)
pub const MIN_GAP: f32 = 0.002;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mark { Start, End, LoopStart, LoopEnd }

/// range and loop of a sample (fractions 0…1). Loop points are `None` as long as they follow the range.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Region { pub start: f32, pub end: f32, pub lstart: Option<f32>, pub lend: Option<f32> }

/// `ex` keys (start, end, loop start/end) per type
pub fn region_keys(ty: &str) -> Option<(&'static str, &'static str, Option<(&'static str, &'static str)>)> {
    match ty {
        "sample" => Some(("sm_start", "sm_end", Some(("sm_lstart", "sm_lend")))),
        "slicer" => Some(("sl_start", "sl_end", None)),
        "granular" => Some(("gr_start", "gr_end", None)),
        _ => None,
    }
}

fn exf(p: &pt_core::Puck, key: &str) -> Option<f32> { p.ex.get(key).and_then(|v| v.as_f64()).map(|v| v as f32) }

impl Region {
    pub fn full() -> Region { Region { start: 0.0, end: 1.0, lstart: None, lend: None } }
    pub fn of(p: &pt_core::Puck) -> Region {
        let Some((ks, ke, kl)) = region_keys(&p.ty) else { return Region::full() };
        let mut r = Region { start: exf(p, ks).unwrap_or(0.0).clamp(0.0, 1.0), end: exf(p, ke).unwrap_or(1.0).clamp(0.0, 1.0), lstart: None, lend: None };
        if r.end < r.start + MIN_GAP { r.end = (r.start + MIN_GAP).min(1.0); r.start = r.start.min(r.end - MIN_GAP).max(0.0); }
        if let Some((a, b)) = kl { r.lstart = exf(p, a).map(|v| v.clamp(r.start, r.end)); r.lend = exf(p, b).map(|v| v.clamp(r.start, r.end)); }
        r
    }
    pub fn loop_start(&self) -> f32 { self.lstart.unwrap_or(self.start) }
    pub fn loop_end(&self) -> f32 { self.lend.unwrap_or(self.end) }
    pub fn get(&self, m: Mark) -> f32 { match m { Mark::Start => self.start, Mark::End => self.end, Mark::LoopStart => self.loop_start(), Mark::LoopEnd => self.loop_end() } }
    /// move a marker; the others stay in a valid order (start < end, loop within)
    pub fn set(&mut self, m: Mark, v: f32) {
        let v = if v.is_finite() { v.clamp(0.0, 1.0) } else { return };
        match m {
            Mark::Start => {
                self.start = v.min(self.end - MIN_GAP).max(0.0);
                if let Some(l) = self.lstart { self.lstart = Some(l.max(self.start)); }
                if let Some(l) = self.lend { self.lend = Some(l.max(self.start + MIN_GAP).min(self.end)); }
            }
            Mark::End => {
                self.end = v.max(self.start + MIN_GAP).min(1.0);
                if let Some(l) = self.lend { self.lend = Some(l.min(self.end)); }
                if let Some(l) = self.lstart { self.lstart = Some(l.min(self.end - MIN_GAP).max(self.start)); }
            }
            Mark::LoopStart => { let hi = (self.loop_end() - MIN_GAP).max(self.start); self.lstart = Some(v.clamp(self.start, hi)); }
            Mark::LoopEnd => { let lo = (self.loop_start() + MIN_GAP).min(self.end); self.lend = Some(v.clamp(lo, self.end)); }
        }
    }
    /// reversed sample: mirror all markers
    pub fn mirrored(&self) -> Region {
        Region { start: 1.0 - self.end, end: 1.0 - self.start, lstart: self.lend.map(|v| 1.0 - v), lend: self.lstart.map(|v| 1.0 - v) }
    }
    /// marker near `frac` (distance at most `tol` fractions), the nearest first
    pub fn nearest(&self, frac: f32, tol: f32, with_loop: bool) -> Option<Mark> {
        let mut c = vec![Mark::Start, Mark::End];
        if with_loop { c.push(Mark::LoopStart); c.push(Mark::LoopEnd); }
        c.into_iter().map(|m| (m, (self.get(m) - frac).abs())).filter(|(_, d)| *d <= tol).min_by(|a, b| a.1.partial_cmp(&b.1).unwrap()).map(|x| x.0)
    }
}

/// cut points of the slicer parts as fractions (n + 1 values: start … end). `onsets` (frames) only for "At onsets".
pub fn slice_edges(total: usize, start: f32, end: f32, n: usize, onsets: Option<&smp::Sample>) -> Vec<f32> {
    let n = n.clamp(1, smp::MAX_SLICES);
    let lo = (start * total as f32) as usize;
    let hi = ((end * total as f32) as usize).max(lo + 16).min(total.max(lo + 16));
    let mut b = [0usize; smp::MAX_SLICES + 1];
    match onsets {
        Some(s) => { s.slice_bounds(lo, hi, n, true, &mut b); }
        None => { for i in 0..=n { b[i] = lo + (hi - lo) * i / n; } }
    }
    (0..=n).map(|i| (b[i] as f32 / total.max(1) as f32).clamp(0.0, 1.0)).collect()
}
/// part number at position `frac` (after the cuts)
pub fn slice_at(edges: &[f32], frac: f32) -> usize {
    if edges.len() < 2 { return 0; }
    (0..edges.len() - 1).find(|&i| frac < edges[i + 1]).unwrap_or(edges.len() - 2)
}

// ---------------------------------------------------------------------------------------------------------------- Bearbeitung
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Edit { Normalize, TrimSelection, TrimSilence, Reverse, Fade, RemoveDc, FindLoop, SnapZero }

#[derive(Debug, Default, PartialEq)]
pub struct EditOut {
    /// data changed (new sample needed)
    pub changed: bool,
    /// length changed: reset range and loop
    pub reset_region: bool,
    /// Markierungen spiegeln
    pub mirror: bool,
    /// new loop points (fractions)
    pub loop_pts: Option<(f32, f32)>,
    /// new range (snapping to zero crossings)
    pub new_region: Option<Region>,
    /// notice text (German source text) if there was nothing to do
    pub note: Option<&'static str>,
}

pub fn apply_edit(pcm: &mut Pcm, e: Edit, region: Region) -> EditOut {
    let n = pcm.frames();
    let mut o = EditOut::default();
    if n == 0 { o.note = Some("Das Sample ist leer."); return o; }
    match e {
        Edit::Normalize => { if pcm.peak() < 1e-6 { o.note = Some("Das Sample ist stumm."); } else { pcm.normalize(-1.0); o.changed = true; } }
        Edit::TrimSelection => {
            let (a, b) = ((region.start * n as f32) as usize, (region.end * n as f32).ceil() as usize);
            if a == 0 && b >= n { o.note = Some("Der Bereich umfasst schon das ganze Sample."); } else { pcm.trim(a, b); o.changed = true; o.reset_region = true; }
        }
        Edit::TrimSilence => match pcm.silence_bounds(-50.0, 5.0) {
            Some((a, b)) if a > 0 || b < n => { pcm.trim(a, b); o.changed = true; o.reset_region = true; }
            Some(_) => o.note = Some("Keine Stille am Anfang oder Ende."),
            None => o.note = Some("Das Sample ist stumm."),
        },
        Edit::Reverse => { pcm.reverse(); o.changed = true; o.mirror = true; }
        Edit::Fade => { let f = (pcm.sr as usize / 100).max(8).min(n / 2); pcm.fade_in(f); pcm.fade_out(f); o.changed = true; }
        Edit::RemoveDc => { pcm.remove_dc(); o.changed = true; }
        Edit::FindLoop => match pcm.find_loop() {
            Some((a, b)) => o.loop_pts = Some((a as f32 / n as f32, b as f32 / n as f32)),
            None => o.note = Some("Keine passende Schleife gefunden."),
        },
        Edit::SnapZero => {
            let d = (pcm.sr as usize / 200).max(8);
            let mut r = region;
            r.start = pcm.snap_to_zero_crossing((region.start * n as f32) as usize, d) as f32 / n as f32;
            r.end = pcm.snap_to_zero_crossing(((region.end * n as f32) as usize).min(n - 1), d) as f32 / n as f32;
            if r.end < r.start + MIN_GAP { r.end = (r.start + MIN_GAP).min(1.0); }
            o.new_region = Some(r);
        }
    }
    o
}

// ---------------------------------------------------------------------------------------------------------------- Einstellungen
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Unit { Percent, Ms, Cents, Db, Pan, Plain, Note, Count }

#[derive(Clone, Copy, Debug)]
pub enum Kind {
    Float { lo: f32, hi: f32, def: f32, unit: Unit },
    Choice { names: &'static [&'static str], def: i32 },
    Flag,
}

#[derive(Clone, Copy, Debug)]
pub struct Setting { pub key: &'static str, pub label: &'static str, pub tip: &'static str, pub kind: Kind }

const fn fl(key: &'static str, label: &'static str, tip: &'static str, lo: f32, hi: f32, def: f32, unit: Unit) -> Setting { Setting { key, label, tip, kind: Kind::Float { lo, hi, def, unit } } }
const fn ch(key: &'static str, label: &'static str, tip: &'static str, names: &'static [&'static str], def: i32) -> Setting { Setting { key, label, tip, kind: Kind::Choice { names, def } } }
const fn flag(key: &'static str, label: &'static str, tip: &'static str) -> Setting { Setting { key, label, tip, kind: Kind::Flag } }

pub const SAMPLE_SETTINGS: &[Setting] = &[
    ch("sm_bmode", "Regler b", "Was der Regler „Start/Tonhöhe“ (b) steuert.", &["Tonhöhe (±24 Halbtöne)", "Startpunkt im Sample"], 0),
    ch("sm_dir", "Richtung", "Abspielrichtung (Modus „Rückwärts“ und „Ping-Pong“ überschreiben sie).", &["Vorwärts", "Rückwärts", "Ping-Pong"], 0),
    ch("sm_key", "Noten folgen", "Ob die Tonhöhe der gespielten Note folgt: nie, automatisch (MIDI-Spiel und gesetzte Notenstufen) oder immer.", &["Nie", "Automatisch", "Immer"], 1),
    fl("sm_root", "Grundton", "Die Note, bei der das Sample unverändert klingt (60 = C4).", 0.0, 127.0, 60.0, Unit::Note),
    fl("sm_fine", "Feinstimmung", "Zusätzliche Verstimmung in Cent.", -100.0, 100.0, 0.0, Unit::Cents),
    fl("sm_gain", "Verstärkung", "Zusätzlicher Pegel dieses Samples in dB.", -24.0, 12.0, 0.0, Unit::Db),
    fl("sm_pan", "Stereo-Lage", "Links … rechts.", -1.0, 1.0, 0.0, Unit::Pan),
    fl("sm_vel", "Anschlagstärke", "Wie stark die Anschlagstärke die Lautstärke beeinflusst.", 0.0, 1.0, 0.7, Unit::Percent),
    fl("sm_xf", "Überblendung", "Überblendung an Schleifenenden in Millisekunden.", 0.0, 100.0, 8.0, Unit::Ms),
    fl("sm_rr", "Round-Robin", "Aufeinanderfolgende Schläge nehmen aufeinanderfolgende Abschnitte (0 = aus, 2–8 Abschnitte).", 0.0, 8.0, 0.0, Unit::Count),
    fl("sm_rnd", "Zufallsstart", "Wie weit der Start zufällig in den Bereich wandert (Modus „Zufallsstart“: immer voll).", 0.0, 1.0, 0.0, Unit::Percent),
    flag("sm_mono", "Monophon", "Ein neuer Schlag würgt den alten ab (Schleifenmodi: Vorgabe an)."),
    flag("sm_loop", "Im Gate-Modus schleifen", "Im Modus „Gate“ zwischen den Schleifenpunkten wiederholen."),
];
pub const SLICER_SETTINGS: &[Setting] = &[
    ch("sl_mode", "Schnitte", "Teile gleich lang oder an den Anschlägen des Samples schneiden.", &["Gleich lang", "An Anschlägen"], 0),
    flag("sl_rev", "Rückwärts", "Alle Teile rückwärts abspielen."),
    fl("sl_vel", "Anschlagstärke", "Wie stark die Anschlagstärke die Lautstärke beeinflusst.", 0.0, 1.0, 0.5, Unit::Percent),
    fl("sl_pan", "Stereo-Lage", "Links … rechts.", -1.0, 1.0, 0.0, Unit::Pan),
    flag("sl_mono", "Monophon", "Ein neuer Teil würgt den vorigen ab."),
];
pub const GRANULAR_WINDOWS: [&str; 10] = ["Hann", "Trapez", "Gauß", "Dreieck", "Perkussiv", "Rückwärts", "Blackman", "Gauß schmal", "Asymmetrisch", "Rechteck"];
pub const GRANULAR_SETTINGS: &[Setting] = &[
    ch("gr_win", "Kornfenster", "Hüllform jedes Korns.", &GRANULAR_WINDOWS, 0),
    ch("gr_dir", "Richtung", "Abspielrichtung der Körner.", &["Vorwärts", "Rückwärts", "Zufällig"], 0),
    fl("gr_scan", "Wandern", "Die Leseposition wandert mit dieser Geschwindigkeit (Bruchteile des Bereichs je Sekunde, 0 = steht).", -2.0, 2.0, 0.0, Unit::Plain),
    ch("gr_key", "Noten folgen", "Ob die Tonhöhe der gespielten Note folgt.", &["Nie", "Automatisch", "Immer"], 1),
    ch("gr_mode", "Auslösung", "Je Schritt eine Wolke oder dauerhaft (Drohne).", &["Je Schritt", "Drohne"], 0),
    fl("gr_gain", "Verstärkung", "Zusätzlicher Pegel in dB.", -24.0, 12.0, 0.0, Unit::Db),
];
pub fn settings_for(ty: &str) -> &'static [Setting] {
    match ty { "sample" => SAMPLE_SETTINGS, "slicer" => SLICER_SETTINGS, "granular" => GRANULAR_SETTINGS, _ => &[] }
}

/// value of a settings key from the puck (with default; `sm_mono` depends on the mode)
pub fn setting_value(p: &pt_core::Puck, s: &Setting) -> f32 {
    match s.kind {
        Kind::Float { def, .. } => smp::ex_f(p, s.key, def),
        Kind::Choice { def, names } => (smp::ex_i(p, s.key, def)).clamp(0, names.len() as i32 - 1) as f32,
        Kind::Flag => {
            let def = s.key == "sm_mono" && matches!(pt_audio::voices::sample::mode_of(p, p.c), 1 | 4);
            if smp::ex_b(p, s.key, def) { 1.0 } else { 0.0 }
        }
    }
}

/// store the value in the puck; the default value deletes the key (the file stays lean). `false` explicitly stays for flags with
/// a mode-dependent default.
pub fn put_setting(p: &mut pt_core::Puck, s: &Setting, v: f32) {
    let mut ex = p.ex.clone();
    match s.kind {
        Kind::Float { def, .. } => {
            if (v - def).abs() < 1e-4 { ex.remove(s.key); } else if s.key == "sm_rr" { ex.insert(s.key.into(), Value::from(v.round() as i64)); } else { ex.insert(s.key.into(), Value::from(v as f64)); }
        }
        Kind::Choice { def, .. } => { let i = v.round() as i32; if i == def { ex.remove(s.key); } else { ex.insert(s.key.into(), Value::from(i as i64)); } }
        Kind::Flag => {
            let on = v >= 0.5;
            let def = s.key == "sm_mono" && matches!(pt_audio::voices::sample::mode_of(p, p.c), 1 | 4);
            if on == def { ex.remove(s.key); } else { ex.insert(s.key.into(), Value::Bool(on)); }
        }
    }
    p.ex = catalog::clean_ex(&ex);
}
/// write region keys (defaults 0 / 1 delete the key)
pub fn put_region(p: &mut pt_core::Puck, old: Region, new: Region) {
    let Some((ks, ke, kl)) = region_keys(&p.ty) else { return };
    let mut ex = p.ex.clone();
    let mut put = |k: &str, v: Option<f32>, def: f32| match v { Some(v) if (v - def).abs() > 1e-5 => { ex.insert(k.into(), Value::from(v as f64)); } _ => { ex.remove(k); } };
    if old.start != new.start { put(ks, Some(new.start), 0.0); }
    if old.end != new.end { put(ke, Some(new.end), 1.0); }
    if let Some((a, b)) = kl {
        if old.lstart != new.lstart { put(a, new.lstart, -1.0); }
        if old.lend != new.lend { put(b, new.lend, -1.0); }
    }
    p.ex = catalog::clean_ex(&ex);
}
pub fn clear_region(p: &mut pt_core::Puck) {
    if let Some((ks, ke, kl)) = region_keys(&p.ty) {
        p.ex.remove(ks); p.ex.remove(ke);
        if let Some((a, b)) = kl { p.ex.remove(a); p.ex.remove(b); }
    }
}

pub fn format_unit(v: f32, u: Unit) -> String {
    match u {
        Unit::Percent => format!("{} %", (v * 100.0).round()),
        Unit::Ms => format!("{} ms", v.round()),
        Unit::Cents => format!("{:+} ct", v.round()),
        Unit::Db => format!("{:+.1} dB", v),
        Unit::Pan => { let p = (v * 100.0).round() as i32; if p == 0 { tr("Mitte").into_owned() } else if p < 0 { format!("{} {}", tr("L"), -p) } else { format!("{} {}", tr("R"), p) } }
        Unit::Plain => crate::i18n::num(v, 2),
        Unit::Note => crate::i18n::note_label(v.round().clamp(0.0, 127.0) as u8),
        Unit::Count => if v.round() < 2.0 { tr("aus").into_owned() } else { format!("{}", v.round()) },
    }
}

pub fn builtin_label(id: &str) -> String {
    match id { "clap" => tr("Clap"), "rim" => tr("Rimshot"), "tom" => tr("Tom"), "chime" => tr("Glocke"), "kit" => tr("Drum-Kit (8 Schläge)"), o => std::borrow::Cow::Owned(o.to_string()) }.into_owned()
}

/// default envelope of the sampler pucks (A short, S full): sounds as without an envelope until it is changed
pub fn default_env() -> pt_core::Env { pt_core::catalog::env_defaults("sample").unwrap_or(pt_core::Env { a: 0.0, d: 0.14, s: 1.0, r: 0.0 }) }

// ---------------------------------------------------------------------------------------------------------------- State
/// undo step of a sample edit (the history of the table knows no sample data)
pub struct SampleUndo { pub puck: PuckId, pub key: String, pub prev: Option<pt_core::SampleData>, pub prev_ref: Option<String>, pub prev_ex: std::collections::BTreeMap<String, Value> }

/// cache of the waveform
#[derive(Default)]
pub struct WaveCache { pub key: String, pub view: (u32, u32), pub bins: usize, pub peaks: Vec<(f32, f32)>, pub frames: usize, pub secs: f32 }

fn fp(sd: &pt_core::SampleData) -> u64 {
    let n = sd.data.len();
    let mut h = n as u64 ^ 0x9e37_79b9_7f4a_7c15;
    if n > 0 { let step = (n / 128).max(1); let mut i = 0; while i < n { h = h.rotate_left(5) ^ sd.data[i].to_bits() as u64; h = h.wrapping_mul(0x100_0000_01b3); i += step; } }
    h ^ sd.sample_rate as u64 ^ ((sd.channels as u64) << 40)
}

/// PCM for a sample reference (`builtin:…` or custom key)
pub fn pcm_of(scene: &pt_core::Scene, r: &str) -> Option<Pcm> {
    match r.strip_prefix("builtin:") { Some(b) => Some(smp::make_builtin(b, 48_000)), None => scene.samples.get(r).map(Pcm::from_sample_data) }
}

fn seconds_text(frac: f32, secs: f32) -> String { format!("{} s", crate::i18n::num(frac * secs, 3)) }

// ---------------------------------------------------------------------------------------------------------------- UI
impl InspCtx<'_> {
    pub(super) fn sample_ui(&mut self, ui: &mut Ui, id: PuckId) {
        let Some(p) = self.doc.scene.puck(id).cloned() else { return };
        let ty = p.ty.clone();
        let default = catalog::default_sample(&ty).unwrap_or("builtin:clap");
        let cur = p.sample.clone().unwrap_or_else(|| default.to_string());
        let color = crate::table::draw::rgb(se::color_of(&p));

        // ---- selection: file, built-in sounds, custom samples
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(format!("♪ {}", self.sample_title(&cur))).strong());
        });
        ui.horizontal_wrapped(|ui| {
            if ui.button(tr("Datei wählen …")).on_hover_text(tr("WAV, AIFF, FLAC, MP3, OGG, AAC (Datei lässt sich auch auf den Puck ziehen)")).clicked() {
                let mut d = rfd::FileDialog::new().add_filter(tr("Audio").into_owned(), &["wav", "aif", "aiff", "flac", "mp3", "ogg", "m4a", "aac"]);
                let dir = self.paths.samples_dir();
                if dir.is_dir() { d = d.set_directory(dir); }
                if let Some(path) = d.pick_file() { self.queue.push(Action::LoadSample(id, path)); }
            }
            egui::ComboBox::from_id_salt(("builtin", id)).selected_text(tr("Eingebaute Klänge")).show_ui(ui, |ui| {
                for b in catalog::BUILTIN_SAMPLES {
                    if ui.selectable_label(cur == catalog::builtin_ref(b), builtin_label(b)).clicked() {
                        self.doc.scene.set_sample(id, &catalog::builtin_ref(b));
                        self.commit(format!("{}: {}", name_of(self.doc, id), builtin_label(b)));
                    }
                }
            });
            let own: Vec<(String, String)> = self.doc.scene.samples.iter().map(|(k, v)| (k.clone(), v.name.clone())).collect();
            if !own.is_empty() {
                egui::ComboBox::from_id_salt(("ownsamples", id)).selected_text(tr("Eigene Samples")).show_ui(ui, |ui| {
                    for (k, n) in own { if ui.selectable_label(cur == k, &n).clicked() { self.doc.scene.set_sample(id, &k); self.commit(format!("{}: {}", name_of(self.doc, id), n)); } }
                });
            }
        });

        if let Some(m) = p.missing.as_deref() {
            ui.label(RichText::new(format!("⚠ {} „{}“ {}", tr("Sample"), m, tr("fehlt – bis zur Auswahl einer Datei spielt ein eingebauter Klang."))).color(Color32::from_rgb(0xff, 0xc0, 0x70)));
        }

        // ---- Wellenform
        let Some(pcm_len) = self.wave_info(&cur) else { dim(ui, &tr("Das Sample ist nicht vorhanden – es wird der Standardklang gespielt.")); self.settings_ui(ui, id); return };
        let (frames, secs) = pcm_len;
        let region = Region::of(&p);
        let with_loop = ty == "sample" && self.loops_enabled(&p);
        let n_slices = pt_audio::voices::slicer::slices_of(p.a);
        let edges: Vec<f32> = if ty == "slicer" { self.slice_marks(&cur, frames, region, n_slices, smp::ex_i(&p, "sl_mode", 0) == 1) } else { vec![] };
        let (peaks, view) = self.peaks_for(&cur, ui.available_width().max(120.0) as usize);
        let out = wave_widget(ui, id, &peaks, color, view, region, with_loop, &edges, (ty == "sample" && smp::ex_i(&p, "sm_bmode", 0) == 1).then_some(region.start + p.b * (region.end - region.start) * 0.95));
        if let Some((m, v)) = out.moved {
            let mut r = region;
            r.set(m, v);
            if r != region {
                if let Some(q) = self.doc.scene.puck_mut(id) { put_region(q, region, r); }
                self.doc.live_structure();
                self.commit_k(format!("{}: {}", name_of(self.doc, id), tr("Bereich")), format!("smreg:{id}"));
            }
        }
        // pre-listening: click/hold on the waveform (releasing reports `App::release_audition`)
        if let (Some(f), None) = (out.pressed, self.st.aud) {
            let note = match ty.as_str() { "slicer" => 36 + slice_at(&edges, f) as u8, "sample" => smp::ex_f(&p, "sm_root", 60.0).round().clamp(0.0, 127.0) as u8, _ => 60 };
            self.queue.push(Action::Audition(id, note, true));
            self.st.aud = Some((id, note));
        }
        ui.horizontal_wrapped(|ui| {
            dim(ui, &format!("{} · {} Hz · {}", tr(if frames > 0 { "Länge" } else { "Leer" }), self.sample_rate(&cur), seconds_text(1.0, secs)));
            dim(ui, &format!("{} {} – {}", tr("Bereich"), seconds_text(region.start, secs), seconds_text(region.end, secs)));
        });
        ui.horizontal(|ui| {
            let big = ui.button("▶ ").on_hover_text(tr("Vorhören (gedrückt halten für Gate- und Schleifenmodi)"));
            if big.is_pointer_button_down_on() && self.st.aud.is_none() {
                let note = if ty == "slicer" { 36 } else if ty == "sample" { smp::ex_f(&p, "sm_root", 60.0).round().clamp(0.0, 127.0) as u8 } else { 60 };
                self.queue.push(Action::Audition(id, note, true));
                self.st.aud = Some((id, note));
            }
            ui.label(tr("Vorhören"));
            let (z0, z1) = self.zoom();
            if ui.small_button("+").on_hover_text(tr("Wellenform vergrößern")).clicked() { let c = (z0 + z1) / 2.0; let w = ((z1 - z0) / 2.0).max(0.01); self.st.wave_zoom = ((c - w / 2.0).max(0.0), (c + w / 2.0).min(1.0)); }
            if ui.small_button("-").on_hover_text(tr("Wellenform verkleinern")).clicked() { let c = (z0 + z1) / 2.0; let w = ((z1 - z0) * 2.0).min(1.0); let a = (c - w / 2.0).clamp(0.0, 1.0 - w); self.st.wave_zoom = (a, a + w); }
            if ui.small_button(tr("Alles")).clicked() { self.st.wave_zoom = (0.0, 1.0); }
        });
        if ty == "slicer" { dim(ui, &format!("{} {} · {}", n_slices, tr("Teile"), tr("Klick auf einen Teil spielt ihn"))); }

        // ---- range and loop as controls
        let mut r = region;
        let mut moved: Option<(Mark, f32)> = None;
        for (m, name) in [(Mark::Start, "Start"), (Mark::End, "Ende")].into_iter().chain(if with_loop { vec![(Mark::LoopStart, "Schleifenstart"), (Mark::LoopEnd, "Schleifenende")] } else { vec![] }) {
            let mut v = r.get(m);
            let t = format!("{} ({})", seconds_text(v, secs), format!("{} %", (v * 100.0).round()));
            if knob(ui, name, &mut v, &t) { moved = Some((m, v)); }
        }
        if let Some((m, v)) = moved {
            r.set(m, v);
            if let Some(q) = self.doc.scene.puck_mut(id) { put_region(q, region, r); }
            self.doc.live_structure();
            self.commit_k(format!("{}: {}", name_of(self.doc, id), tr("Bereich")), format!("smreg:{id}"));
        }

        // ---- Bearbeiten
        ui.add_space(2.0);
        ui.label(RichText::new(tr("Bearbeiten")).small().strong());
        let shared = self.doc.scene.pucks.iter().filter(|q| q.id != id && q.sample.as_deref() == Some(cur.as_str())).count();
        ui.horizontal_wrapped(|ui| {
            let mut run: Option<Edit> = None;
            for (e, label, tip) in [
                (Edit::Normalize, "Normalisieren", "Lauteste Stelle auf −1 dBFS anheben"),
                (Edit::TrimSelection, "Auf Bereich zuschneiden", "Alles außerhalb von Start und Ende entfernen"),
                (Edit::TrimSilence, "Stille entfernen", "Stille am Anfang und Ende abschneiden"),
                (Edit::Reverse, "Umkehren", "Das Sample rückwärts"),
                (Edit::Fade, "Ein-/Ausblenden", "10 ms Ein- und Ausblenden gegen Knacken"),
                (Edit::RemoveDc, "Gleichanteil", "Gleichspannungsanteil entfernen"),
                (Edit::SnapZero, "Schnitte einrasten", "Start und Ende auf den nächsten Nulldurchgang legen"),
            ] { if ui.button(tr(label)).on_hover_text(tr(tip)).clicked() { run = Some(e); } }
            if with_loop && ui.button(tr("Schleife suchen")).on_hover_text(tr("Schleifenpunkte mit möglichst gleichem Umfeld vorschlagen")).clicked() { run = Some(Edit::FindLoop); }
            if let Some(e) = run { self.edit_sample(id, e); }
            let can_undo = self.st.sample_undo.last().is_some_and(|u| u.puck == id);
            if ui.add_enabled(can_undo, egui::Button::new(tr("Bearbeitung zurücknehmen"))).clicked() { self.undo_sample_edit(); }
        });
        if shared > 0 { dim(ui, &format!("{} {} {}", tr("Dieses Sample nutzen auch"), shared, tr("weitere Pucks – Änderungen wirken dort mit."))); }
        if ui.ctx().input(|i| !i.raw.hovered_files.is_empty()) { ui.label(RichText::new(format!("⤓ {}", tr("Datei hier ablegen"))).color(Color32::from_rgb(0x7c, 0xa6, 0xff))); }

        // ---- settings and envelope
        self.settings_ui(ui, id);
        self.sample_env_ui(ui, id);
        hint(ui, "Audiodateien lassen sich auch auf den Puck ziehen.");
    }

    fn zoom(&self) -> (f32, f32) { let z = self.st.wave_zoom; if z.1 > z.0 + 0.0001 { (z.0.clamp(0.0, 1.0), z.1.clamp(0.0, 1.0)) } else { (0.0, 1.0) } }

    fn loops_enabled(&self, p: &pt_core::Puck) -> bool {
        let mode = pt_audio::voices::sample::mode_of(p, p.c);
        matches!(mode, 1 | 4) || (mode == 2 && smp::ex_b(p, "sm_loop", false)) || p.ex.contains_key("sm_lstart") || p.ex.contains_key("sm_lend")
    }

    fn sample_title(&self, r: &str) -> String {
        match r.strip_prefix("builtin:") { Some(b) => format!("{} ({})", builtin_label(b), tr("eingebaut")), None => self.doc.scene.samples.get(r).map(|s| s.name.clone()).unwrap_or_else(|| r.to_string()) }
    }
    fn sample_rate(&self, r: &str) -> u32 { if r.starts_with("builtin:") { 48_000 } else { self.doc.scene.samples.get(r).map_or(0, |s| s.sample_rate) } }

    /// (frames, seconds) of the sample or None
    fn wave_info(&self, r: &str) -> Option<(usize, f32)> {
        if r.starts_with("builtin:") { let p = pcm_of(&self.doc.scene, r)?; return Some((p.frames(), p.seconds() as f32)); }
        let sd = self.doc.scene.samples.get(r)?;
        let frames = sd.data.len() / sd.channels.max(1) as usize;
        Some((frames, frames as f32 / sd.sample_rate.max(1) as f32))
    }

    /// peak values of the waveform for the visible section (cached)
    fn peaks_for(&mut self, r: &str, width: usize) -> (Vec<(f32, f32)>, (f32, f32)) {
        let (z0, z1) = self.zoom();
        let fp_now = match self.doc.scene.samples.get(r) { Some(sd) => fp(sd), None => 0 };
        let key = format!("{r}#{fp_now}");
        let vq = ((z0 * 10000.0) as u32, (z1 * 10000.0) as u32);
        let bins = width.clamp(40, 1200);
        if self.st.wave.key != key || self.st.wave.view != vq || self.st.wave.bins != bins {
            if let Some(pcm) = pcm_of(&self.doc.scene, r) {
                let n = pcm.frames();
                self.st.wave = WaveCache { key, view: vq, bins, peaks: pcm.waveform_peaks_range((z0 * n as f32) as usize, (z1 * n as f32).ceil() as usize, bins), frames: n, secs: pcm.seconds() as f32 };
            } else { self.st.wave = WaveCache::default(); }
        }
        (self.st.wave.peaks.clone(), (z0, z1))
    }

    /// cut marks of the slicer (with "At onsets" using the detected onsets, cached)
    fn slice_marks(&mut self, r: &str, frames: usize, reg: Region, n: usize, transient: bool) -> Vec<f32> {
        if !transient { return slice_edges(frames, reg.start, reg.end, n, None); }
        let fp_now = match self.doc.scene.samples.get(r) { Some(sd) => fp(sd), None => 0 };
        let key = format!("{r}#{fp_now}");
        if self.st.onset_key != key {
            self.st.onset_sample = pcm_of(&self.doc.scene, r).map(|p| { let sr = p.sr; smp::Sample::from_pcm(&p, sr) });
            self.st.onset_key = key;
        }
        slice_edges(frames, reg.start, reg.end, n, self.st.onset_sample.as_ref())
    }

    fn settings_ui(&mut self, ui: &mut Ui, id: PuckId) {
        let Some(p) = self.doc.scene.puck(id).cloned() else { return };
        let list = settings_for(&p.ty);
        if list.is_empty() { return; }
        ui.add_space(2.0);
        egui::CollapsingHeader::new(RichText::new(tr("Einstellungen")).small().strong()).id_salt(("smset", id)).default_open(true).show(ui, |ui| {
            for s in list {
                // granular: the range is part of the waveform; only the remaining values here
                let mut v = setting_value(&p, s);
                let before = v;
                match s.kind {
                    Kind::Float { lo, hi, unit, .. } => {
                        let t = format_unit(v, unit);
                        let integer = matches!(unit, Unit::Note | Unit::Count);
                        ui.horizontal(|ui| {
                            ui.add_sized([112.0, 18.0], egui::Label::new(tr(s.label)).truncate()).on_hover_text(tr(s.tip));
                            let mut sl = egui::Slider::new(&mut v, lo..=hi).show_value(true).custom_formatter(move |_, _| t.clone()).custom_parser(|_| None);
                            if integer { sl = sl.step_by(1.0); }
                            ui.add(sl).on_hover_text(tr(s.tip));
                        });
                    }
                    Kind::Choice { names, .. } => {
                        let mut pick = v as usize;
                        ui.horizontal(|ui| {
                            ui.add_sized([112.0, 18.0], egui::Label::new(tr(s.label)).truncate()).on_hover_text(tr(s.tip));
                            egui::ComboBox::from_id_salt((s.key, id)).selected_text(tr(names[pick])).width(170.0).show_ui(ui, |ui| { for (i, n) in names.iter().enumerate() { ui.selectable_value(&mut pick, i, tr(n)); } }).response.on_hover_text(tr(s.tip));
                        });
                        v = pick as f32;
                    }
                    Kind::Flag => {
                        let mut on = v >= 0.5;
                        ui.checkbox(&mut on, tr(s.label)).on_hover_text(tr(s.tip));
                        v = if on { 1.0 } else { 0.0 };
                    }
                }
                if (v - before).abs() > 1e-6 {
                    if let Some(q) = self.doc.scene.puck_mut(id) { put_setting(q, s, v); }
                    self.commit_k(format!("{}: {}", name_of(self.doc, id), tr(s.label)), format!("smx:{id}:{}", s.key));
                }
            }
        });
    }

    fn sample_env_ui(&mut self, ui: &mut Ui, id: PuckId) {
        let Some(p) = self.doc.scene.puck(id).cloned() else { return };
        let e = p.env.clone();
        egui::CollapsingHeader::new(RichText::new(tr("Hüllkurve")).small().strong()).id_salt(("smenv", id)).default_open(false).show(ui, |ui| {
            let mut on = e.is_some();
            if ui.checkbox(&mut on, tr("Eigene Hüllkurve")).on_hover_text(tr("Ohne: kurzer Anstieg und Ausklang (kein Knacken). Mit eigener Hüllkurve startest du bei diesen Standardwerten.")).changed() {
                if let Some(q) = self.doc.scene.puck_mut(id) { q.env = if on { Some(default_env()) } else { None }; }
                self.commit(format!("{}: {}", name_of(self.doc, id), tr("Hüllkurve")));
            }
            let Some(e) = self.doc.scene.puck(id).and_then(|q| q.env.clone()) else { return };
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width().min(260.0), 54.0), Sense::hover());
            let pt = ui.painter_at(rect);
            pt.rect_filled(rect, 4.0, Color32::from_rgb(0x12, 0x16, 0x20));
            let t = pt_audio::sampler::AdsrTimes::from_env(&e);
            let (a, d, s, r) = (t.a.max(0.002), t.d.max(0.03), t.s, t.r.max(0.03));
            let tot = a + d + 0.3 + r;
            let x = |tt: f32| rect.min.x + 4.0 + (rect.width() - 8.0) * (tt / tot);
            let y = |vv: f32| rect.max.y - 4.0 - (rect.height() - 8.0) * vv;
            let pts = vec![egui::pos2(x(0.0), y(0.0)), egui::pos2(x(a), y(1.0)), egui::pos2(x(a + d), y(s)), egui::pos2(x(a + d + 0.3), y(s)), egui::pos2(x(tot), y(0.0))];
            pt.add(egui::Shape::line(pts, Stroke::new(2.0, crate::table::draw::rgb(se::color_of(&p)))));
            for (k, name) in [('a', "Attack"), ('d', "Decay"), ('s', "Sustain"), ('r', "Release")] {
                let mut v = match k { 'a' => e.a, 'd' => e.d, 's' => e.s, _ => e.r };
                let secs = match k { 'a' => t.a, 'd' => t.d, 's' => t.s, _ => t.r };
                let txt = if k == 's' { format!("{} %", (v * 100.0).round()) } else { format!("{} ms", (secs * 1000.0).round()) };
                if knob(ui, name, &mut v, &txt) {
                    if let Some(q) = self.doc.scene.puck_mut(id) { if let Some(en) = q.env.as_mut() { match k { 'a' => en.a = v.clamp(0.0, 1.0), 'd' => en.d = v.clamp(0.0, 1.0), 's' => en.s = v.clamp(0.0, 1.0), _ => en.r = v.clamp(0.0, 1.0) } } }
                    self.doc.live_structure();
                    self.commit_k(format!("{}: {}", name_of(self.doc, id), tr(name)), format!("senv:{id}:{k}"));
                }
            }
        });
    }

    /// carry out an edit: custom samples are changed in place, built-in ones are first created as a copy
    fn edit_sample(&mut self, id: PuckId, e: Edit) {
        let Some(p) = self.doc.scene.puck(id).cloned() else { return };
        let default = catalog::default_sample(&p.ty).unwrap_or("builtin:clap");
        let cur = p.sample.clone().unwrap_or_else(|| default.to_string());
        let Some(mut pcm) = pcm_of(&self.doc.scene, &cur) else { return };
        let region = Region::of(&p);
        let out = apply_edit(&mut pcm, e, region);
        if let Some(n) = out.note { self.toast.push((tr(n).into_owned(), false)); return; }
        let undo_ex = p.ex.clone();
        if out.changed {
            let (key, prev, name) = match cur.strip_prefix("builtin:") {
                Some(b) => {
                    let base = format!("{} ({})", builtin_label(b), tr("bearbeitet"));
                    let mut key = base.clone(); let mut n = 1;
                    while self.doc.scene.samples.contains_key(&key) { n += 1; key = format!("{base} {n}"); }
                    (key.clone(), None, key)
                }
                None => { let sd = self.doc.scene.samples.get(&cur).cloned(); let nm = sd.as_ref().map(|s| s.name.clone()).unwrap_or_else(|| cur.clone()); (cur.clone(), sd, nm) }
            };
            self.st.sample_undo.push(SampleUndo { puck: id, key: key.clone(), prev, prev_ref: p.sample.clone(), prev_ex: undo_ex });
            if self.st.sample_undo.len() > 16 { self.st.sample_undo.remove(0); }
            self.doc.scene.samples.insert(key.clone(), pcm.to_sample_data(&name));
            self.doc.scene.set_sample(id, &key);
            self.st.wave = WaveCache::default();
            self.st.onset_key.clear();
        } else {
            self.st.sample_undo.push(SampleUndo { puck: id, key: cur.clone(), prev: self.doc.scene.samples.get(&cur).cloned(), prev_ref: p.sample.clone(), prev_ex: undo_ex });
        }
        if let Some(q) = self.doc.scene.puck_mut(id) {
            if out.reset_region { clear_region(q); }
            if out.mirror { let old = region; let new = region.mirrored(); put_region(q, Region { start: -1.0, end: -1.0, lstart: Some(-1.0), lend: Some(-1.0) }, new); let _ = old; }
            if let Some((a, b)) = out.loop_pts { let mut r = region; r.set(Mark::LoopStart, a); r.set(Mark::LoopEnd, b); put_region(q, Region { start: r.start, end: r.end, lstart: None, lend: None }, r); }
            if let Some(nr) = out.new_region { put_region(q, region, nr); }
        }
        let label = match e { Edit::Normalize => "Normalisiert", Edit::TrimSelection | Edit::TrimSilence => "Zugeschnitten", Edit::Reverse => "Umgekehrt", Edit::Fade => "Ein-/Ausgeblendet", Edit::RemoveDc => "Gleichanteil entfernt", Edit::FindLoop => "Schleife gesetzt", Edit::SnapZero => "Schnitte eingerastet" };
        self.doc.live_structure();
        self.commit(format!("{}: {}", name_of(self.doc, id), tr(label)));
        self.doc.live_structure(); // sample data is not in the history: update the engine and the "changed" mark anyway
        self.toast.push((tr(label).into_owned(), false));
    }

    fn undo_sample_edit(&mut self) {
        let Some(u) = self.st.sample_undo.pop() else { return };
        match u.prev { Some(sd) => { self.doc.scene.samples.insert(u.key.clone(), sd); } None => { self.doc.scene.samples.remove(&u.key); } }
        if let Some(q) = self.doc.scene.puck_mut(u.puck) { q.sample = u.prev_ref.clone(); q.ex = u.prev_ex.clone(); }
        self.st.wave = WaveCache::default();
        self.st.onset_key.clear();
        self.commit(format!("{}: {}", name_of(self.doc, u.puck), tr("Bearbeitung zurückgenommen")));
        self.doc.live_structure();
    }

    pub(super) fn granular_ui(&mut self, ui: &mut Ui, id: PuckId) {
        let Some(p) = self.doc.scene.puck(id).cloned() else { return };
        let (pitch, spread) = catalog::gran_of(&p);
        let mut pv = pitch;
        let t_ = format!("{:+} {}", pv.round() as i32, tr("Halbtöne")); if range_knob(ui, &tr("Tonhöhe"), &mut pv, -24.0, 24.0, &t_) { self.doc.scene.set_granular(id, Some(pv.round()), None); self.commit_k(format!("{}: {}", name_of(self.doc, id), tr("Tonhöhe")), format!("gp:{id}")); }
        let mut sv = spread;
        let t_ = format!("{} %", (sv * 100.0).round()); if knob(ui, &tr("Streuung"), &mut sv, &t_) { self.doc.scene.set_granular(id, None, Some(sv)); self.commit_k(format!("{}: {}", name_of(self.doc, id), tr("Streuung")), format!("gs:{id}")); }
    }
}

// ---------------------------------------------------------------------------------------------------------------- Wellenform-Widget
#[derive(Default)]
pub struct WaveOut {
    /// dragged marker and new position (fraction of the whole sample)
    pub moved: Option<(Mark, f32)>,
    /// pointer was pressed on the waveform (fraction)
    pub pressed: Option<f32>,
    /// pointer is still pressed on the waveform
    pub down: bool,
}

/// draws the waveform with range, loop and parts; markers are draggable.
/// `view` = visible section (fractions), `bmark` = start-point mark of control b (display only).
pub fn wave_widget(ui: &mut Ui, id: PuckId, peaks: &[(f32, f32)], color: Color32, view: (f32, f32), reg: Region, with_loop: bool, edges: &[f32], bmark: Option<f32>) -> WaveOut {
    let w = ui.available_width().max(120.0);
    let (rect, base) = ui.allocate_exact_size(vec2(w, 96.0), Sense::click_and_drag());
    let pt = ui.painter_at(rect);
    pt.rect_filled(rect, 4.0, Color32::from_rgb(0x12, 0x16, 0x20));
    let span = (view.1 - view.0).max(1e-4);
    let to_x = |f: f32| rect.min.x + (f - view.0) / span * rect.width();
    let to_f = |x: f32| view.0 + (x - rect.min.x) / rect.width() * span;
    let cy = rect.center().y;
    let hh = rect.height() / 2.0 - 4.0;
    pt.line_segment([egui::pos2(rect.min.x, cy), egui::pos2(rect.max.x, cy)], Stroke::new(1.0, Color32::from_white_alpha(20)));
    // darken outside the range
    let (xs, xe) = (to_x(reg.start).clamp(rect.min.x, rect.max.x), to_x(reg.end).clamp(rect.min.x, rect.max.x));
    let n = peaks.len().max(1);
    for (i, (lo, hi)) in peaks.iter().enumerate() {
        let x = rect.min.x + rect.width() * (i as f32 + 0.5) / n as f32;
        let inside = x >= xs && x <= xe;
        let c = if inside { color } else { color.gamma_multiply(0.35) };
        pt.line_segment([egui::pos2(x, cy - hi.clamp(-1.0, 1.0) * hh), egui::pos2(x, cy - lo.clamp(-1.0, 1.0) * hh - if (hi - lo).abs() < 0.004 { 1.0 } else { 0.0 })], Stroke::new(1.0, c));
    }
    if with_loop {
        let (a, b) = (to_x(reg.loop_start()).clamp(rect.min.x, rect.max.x), to_x(reg.loop_end()).clamp(rect.min.x, rect.max.x));
        pt.rect_filled(egui::Rect::from_min_max(egui::pos2(a, rect.min.y), egui::pos2(b, rect.max.y)), 0.0, Color32::from_rgba_unmultiplied(120, 200, 140, 28));
    }
    // Slicer-Teile
    for (i, e) in edges.iter().enumerate() {
        let x = to_x(*e);
        if x < rect.min.x - 1.0 || x > rect.max.x + 1.0 { continue; }
        pt.line_segment([egui::pos2(x, rect.min.y), egui::pos2(x, rect.max.y)], Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 70)));
        if i + 1 < edges.len() {
            let mid = to_x((edges[i] + edges[i + 1]) / 2.0);
            if mid > rect.min.x + 4.0 && mid < rect.max.x - 4.0 { pt.text(egui::pos2(mid, rect.min.y + 8.0), egui::Align2::CENTER_CENTER, format!("{}", i + 1), egui::FontId::proportional(10.0), Color32::from_white_alpha(150)); }
        }
    }
    if let Some(b) = bmark { let x = to_x(b); pt.line_segment([egui::pos2(x, rect.min.y), egui::pos2(x, rect.max.y)], Stroke::new(1.0, Color32::from_rgb(0xff, 0xd1, 0x66))); }
    // markers with handles
    let mut out = WaveOut::default();
    let marks: Vec<(Mark, Color32, bool)> = [(Mark::Start, Color32::from_rgb(0x7c, 0xa6, 0xff), true), (Mark::End, Color32::from_rgb(0x7c, 0xa6, 0xff), false)].into_iter()
        .chain(if with_loop { vec![(Mark::LoopStart, Color32::from_rgb(0x6c, 0xd0, 0x8c), true), (Mark::LoopEnd, Color32::from_rgb(0x6c, 0xd0, 0x8c), false)] } else { vec![] }).collect();
    for (m, col, left) in marks {
        let x = to_x(reg.get(m));
        if x < rect.min.x - 8.0 || x > rect.max.x + 8.0 { continue; }
        let loopm = matches!(m, Mark::LoopStart | Mark::LoopEnd);
        pt.line_segment([egui::pos2(x, rect.min.y), egui::pos2(x, rect.max.y)], Stroke::new(if loopm { 1.5 } else { 2.0 }, col));
        let gy = if loopm { rect.max.y - 12.0 } else { rect.min.y };
        let s = if left { 1.0 } else { -1.0 };
        pt.add(egui::Shape::convex_polygon(vec![egui::pos2(x, gy), egui::pos2(x + 9.0 * s, gy + 6.0), egui::pos2(x, gy + 12.0)], col, Stroke::NONE));
        let hr = egui::Rect::from_center_size(egui::pos2(x, rect.center().y), vec2(14.0, rect.height()));
        let r = ui.interact(hr, egui::Id::new(("smmark", id, m as u8)), Sense::drag());
        let name = match m { Mark::Start => tr("Start"), Mark::End => tr("Ende"), Mark::LoopStart => tr("Schleifenstart"), Mark::LoopEnd => tr("Schleifenende") };
        let r = r.on_hover_cursor(egui::CursorIcon::ResizeHorizontal).on_hover_text(name.into_owned());
        if r.dragged() { if let Some(pp) = r.interact_pointer_pos() { out.moved = Some((m, to_f(pp.x).clamp(0.0, 1.0))); } }
        let _ = r;
    }
    out.down = base.is_pointer_button_down_on();
    if base.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_pressed()) && out.moved.is_none() {
        if let Some(pp) = base.interact_pointer_pos() { out.pressed = Some(to_f(pp.x).clamp(0.0, 1.0)); }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use pt_core::Scene;

    fn pcm_ramp(n: usize) -> Pcm { Pcm::mono(48_000, (0..n).map(|i| ((i as f32 / n as f32) * 2.0 - 1.0) * 0.5).collect()) }

    #[test] fn region_set_keeps_order() {
        let mut r = Region::full();
        r.set(Mark::Start, 0.6); r.set(Mark::End, 0.5);
        assert!(r.start < r.end, "{r:?}");
        r.set(Mark::End, 0.9);
        r.set(Mark::LoopStart, 0.1); // outside: clamped into the range
        assert!(r.loop_start() >= r.start);
        r.set(Mark::LoopEnd, 5.0);
        assert!(r.loop_end() <= r.end);
        r.set(Mark::Start, 0.8);
        assert!(r.loop_start() >= r.start && r.loop_end() > r.loop_start() - 1e-6, "{r:?}");
        r.set(Mark::Start, f32::NAN);
        assert!(r.start.is_finite());
    }
    #[test] fn region_roundtrip_through_puck_ex() {
        let mut s = Scene::default();
        let id = s.spawn_puck("sample", 0.0, 100.0).unwrap();
        let mut r = Region::of(s.puck(id).unwrap());
        assert_eq!(r, Region::full());
        let old = r;
        r.set(Mark::Start, 0.25); r.set(Mark::End, 0.75); r.set(Mark::LoopStart, 0.3); r.set(Mark::LoopEnd, 0.6);
        put_region(s.puck_mut(id).unwrap(), old, r);
        let back = Region::of(s.puck(id).unwrap());
        assert!((back.start - 0.25).abs() < 1e-5 && (back.end - 0.75).abs() < 1e-5 && (back.loop_start() - 0.3).abs() < 1e-5 && (back.loop_end() - 0.6).abs() < 1e-5, "{back:?}");
        clear_region(s.puck_mut(id).unwrap());
        assert_eq!(Region::of(s.puck(id).unwrap()), Region::full());
    }
    #[test] fn slicer_and_granular_regions() {
        let mut s = Scene::default();
        for ty in ["slicer", "granular"] {
            let id = s.spawn_puck(ty, 0.0, 100.0).unwrap();
            let mut r = Region::full(); r.set(Mark::Start, 0.2); r.set(Mark::End, 0.9);
            put_region(s.puck_mut(id).unwrap(), Region::full(), r);
            let back = Region::of(s.puck(id).unwrap());
            assert!((back.start - 0.2).abs() < 1e-5 && (back.end - 0.9).abs() < 1e-5, "{ty}: {back:?}");
        }
    }
    #[test] fn mirrored_region() {
        let mut r = Region::full(); r.set(Mark::Start, 0.1); r.set(Mark::End, 0.6); r.set(Mark::LoopStart, 0.2); r.set(Mark::LoopEnd, 0.5);
        let m = r.mirrored();
        assert!((m.start - 0.4).abs() < 1e-6 && (m.end - 0.9).abs() < 1e-6 && (m.loop_start() - 0.5).abs() < 1e-6 && (m.loop_end() - 0.8).abs() < 1e-6);
        assert!((m.mirrored().start - r.start).abs() < 1e-6);
    }
    #[test] fn nearest_marker() {
        let mut r = Region::full(); r.set(Mark::Start, 0.3); r.set(Mark::End, 0.7);
        assert_eq!(r.nearest(0.31, 0.02, false), Some(Mark::Start));
        assert_eq!(r.nearest(0.5, 0.02, false), None);
        assert_eq!(r.nearest(0.69, 0.02, true), Some(Mark::End));
    }
    #[test] fn equal_slices() {
        let e = slice_edges(8000, 0.0, 1.0, 4, None);
        assert_eq!(e.len(), 5);
        assert!((e[2] - 0.5).abs() < 1e-3 && e[0] == 0.0 && (e[4] - 1.0).abs() < 1e-6);
        assert_eq!(slice_at(&e, 0.1), 0); assert_eq!(slice_at(&e, 0.6), 2); assert_eq!(slice_at(&e, 1.0), 3);
        let e = slice_edges(8000, 0.25, 0.75, 2, None);
        assert!((e[0] - 0.25).abs() < 1e-3 && (e[1] - 0.5).abs() < 1e-3 && (e[2] - 0.75).abs() < 1e-3);
    }
    #[test] fn edit_normalize_trim_reverse() {
        let mut p = pcm_ramp(1000);
        let o = apply_edit(&mut p, Edit::Normalize, Region::full());
        assert!(o.changed);
        assert!((p.peak() - 10f32.powf(-1.0 / 20.0)).abs() < 1e-4);
        let first = p.l[0];
        let o = apply_edit(&mut p, Edit::Reverse, Region::full());
        assert!(o.changed && o.mirror);
        assert_eq!(p.l[999], first);
        let mut r = Region::full(); r.set(Mark::Start, 0.25); r.set(Mark::End, 0.75);
        let o = apply_edit(&mut p, Edit::TrimSelection, r);
        assert!(o.changed && o.reset_region);
        assert!((p.frames() as i32 - 500).abs() <= 2, "{}", p.frames());
        let mut full = pcm_ramp(100);
        let o = apply_edit(&mut full, Edit::TrimSelection, Region::full());
        assert!(!o.changed && o.note.is_some());
    }
    #[test] fn edit_silence_and_empty() {
        let mut v = vec![0.0f32; 2000]; for i in 600..1200 { v[i] = (i as f32 * 0.1).sin() * 0.8; }
        let mut p = Pcm::mono(48_000, v);
        let o = apply_edit(&mut p, Edit::TrimSilence, Region::full());
        assert!(o.changed && p.frames() < 2000 && p.frames() >= 600, "{}", p.frames());
        let mut z = Pcm::silence(48_000, 100);
        assert!(apply_edit(&mut z, Edit::Normalize, Region::full()).note.is_some());
        assert!(apply_edit(&mut z, Edit::TrimSilence, Region::full()).note.is_some());
        let mut e = Pcm::silence(48_000, 0);
        assert!(apply_edit(&mut e, Edit::Reverse, Region::full()).note.is_some());
    }
    #[test] fn snap_zero_moves_markers_inside() {
        let mut p = Pcm::mono(48_000, (0..4800).map(|i| (i as f32 * 0.05).sin()).collect());
        let mut r = Region::full(); r.set(Mark::Start, 0.2); r.set(Mark::End, 0.8);
        let o = apply_edit(&mut p, Edit::SnapZero, r);
        let nr = o.new_region.unwrap();
        assert!(nr.start < nr.end && (nr.start - 0.2).abs() < 0.05 && (nr.end - 0.8).abs() < 0.05, "{nr:?}");
        assert!(!o.changed);
    }
    #[test] fn find_loop_on_sine() {
        let mut p = Pcm::mono(48_000, (0..48_000).map(|i| (i as f32 * 0.07).sin() * 0.7).collect());
        let o = apply_edit(&mut p, Edit::FindLoop, Region::full());
        let (a, b) = o.loop_pts.expect("Schleife");
        assert!(a < b && a >= 0.0 && b <= 1.0);
    }
    #[test] fn every_setting_roundtrips_and_survives_clean() {
        for ty in ["sample", "slicer", "granular"] {
            let mut s = Scene::default();
            let id = s.spawn_puck(ty, 0.0, 100.0).unwrap();
            for st in settings_for(ty) {
                let probe = match st.kind {
                    Kind::Float { lo, hi, def, .. } => if (hi - def).abs() > (lo - def).abs() { hi } else { lo },
                    Kind::Choice { names, def } => if def == 0 { (names.len() - 1) as f32 } else { 0.0 },
                    Kind::Flag => 1.0,
                };
                let p = s.puck_mut(id).unwrap();
                put_setting(p, st, probe);
                assert!(p.ex.contains_key(st.key) || matches!(st.kind, Kind::Flag) && st.key == "sm_mono", "{ty}/{}: Schlüssel fehlt nach put_setting ({probe})", st.key);
                let got = setting_value(s.puck(id).unwrap(), st);
                assert!((got - probe).abs() < 1e-3 || matches!(st.kind, Kind::Float { unit: Unit::Count, .. }), "{ty}/{}: {got} != {probe}", st.key);
                // the default deletes the key
                let def = match st.kind { Kind::Float { def, .. } => def, Kind::Choice { def, .. } => def as f32, Kind::Flag => 0.0 };
                put_setting(s.puck_mut(id).unwrap(), st, def);
                assert!(!s.puck(id).unwrap().ex.contains_key(st.key), "{ty}/{}: Vorgabe sollte den Schlüssel löschen", st.key);
            }
        }
    }
    #[test] fn setting_keys_exist_in_catalog_tables() {
        for ty in ["sample", "slicer", "granular"] {
            for st in settings_for(ty) {
                let known = catalog::EX_INT_KEYS.iter().any(|(k, ..)| *k == st.key) || catalog::EX_FLOAT_KEYS.iter().any(|(k, ..)| *k == st.key) || catalog::EX_BOOL_KEYS.contains(&st.key);
                assert!(known, "{} fehlt in den Tabellen von pt-core", st.key);
            }
        }
        // the range of the controls lies within what clean_ex allows
        for st in SAMPLE_SETTINGS.iter().chain(SLICER_SETTINGS).chain(GRANULAR_SETTINGS) {
            if let Kind::Float { lo, hi, .. } = st.kind {
                if let Some((_, a, b)) = catalog::EX_FLOAT_KEYS.iter().find(|(k, ..)| *k == st.key) { assert!(lo as f64 >= *a && hi as f64 <= *b, "{}", st.key); }
            }
        }
    }
    #[test] fn mono_default_follows_mode() {
        let mut s = Scene::default();
        let id = s.spawn_puck("sample", 0.0, 100.0).unwrap();
        let mono = SAMPLE_SETTINGS.iter().find(|x| x.key == "sm_mono").unwrap();
        assert_eq!(setting_value(s.puck(id).unwrap(), mono), 0.0);
        s.puck_mut(id).unwrap().ex.insert("sm_mode".into(), 1.into());
        assert_eq!(setting_value(s.puck(id).unwrap(), mono), 1.0);
        put_setting(s.puck_mut(id).unwrap(), mono, 0.0);
        assert_eq!(s.puck(id).unwrap().ex.get("sm_mono"), Some(&Value::Bool(false)), "ausdrücklich aus bleibt stehen");
        assert_eq!(setting_value(s.puck(id).unwrap(), mono), 0.0);
    }
    #[test] fn settings_and_env_survive_save_and_load() {
        let mut s = Scene::default();
        let id = s.spawn_puck("sample", 0.0, 100.0).unwrap();
        let st = SAMPLE_SETTINGS.iter().find(|x| x.key == "sm_fine").unwrap();
        put_setting(s.puck_mut(id).unwrap(), st, 37.0);
        let mut r = Region::full(); r.set(Mark::Start, 0.2);
        put_region(s.puck_mut(id).unwrap(), Region::full(), r);
        s.puck_mut(id).unwrap().env = Some(default_env());
        let bytes = crate::adapters::scene_to_bytes(&s, None).unwrap();
        let back = crate::adapters::scene_from_bytes(&bytes).unwrap().scene;
        let p = back.puck(id).unwrap();
        assert_eq!(p.ex.get("sm_fine").and_then(|v| v.as_f64()), Some(37.0));
        assert!((Region::of(p).start - 0.2).abs() < 1e-5);
        // pt-core knows default values for sample/slicer/granular: a custom envelope is kept
        assert_eq!(p.env, Some(default_env()), "Hüllkurve des Sample-Pucks geht beim Speichern nicht mehr verloren");
    }
    #[test] fn unit_text() {
        assert_eq!(format_unit(0.5, Unit::Percent), "50 %");
        assert_eq!(format_unit(60.0, Unit::Note), crate::i18n::note_label(60));
        assert_eq!(format_unit(1.0, Unit::Count), tr("aus").to_string());
        assert_eq!(format_unit(4.0, Unit::Count), "4");
        assert!(format_unit(-12.0, Unit::Cents).contains("-12"));
    }
    #[test] fn builtin_pcm_available() {
        let s = Scene::default();
        for b in catalog::BUILTIN_SAMPLES { let p = pcm_of(&s, &catalog::builtin_ref(b)).unwrap(); assert!(p.frames() > 100, "{b}"); assert!(!p.waveform_peaks(50).is_empty()); }
        assert!(pcm_of(&s, "gibt es nicht").is_none());
    }
}
