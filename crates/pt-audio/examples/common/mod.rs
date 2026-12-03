//! Shared helpers of the QA example programs (render_demo, load_bench, fuzz_scenes, import_check).
//! Included via `#[path = "common/mod.rs"] mod common;`; not an example of its own.
#![allow(dead_code)]
use pt_core::{catalog, Puck, Scene, Target};
use serde_json::{json, Value};
use std::f64::consts::PI;

// ------------------------------------------------------------------------------------------------ Zufall
pub struct Rng(pub u64);
impl Rng {
    pub fn new(seed: u64) -> Self { Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xD1B5_4A32_D192_ED03) }
    pub fn next_u64(&mut self) -> u64 {
        // xorshift64*
        let mut x = self.0; if x == 0 { x = 0x1234_5678_9ABC_DEF1; }
        x ^= x >> 12; x ^= x << 25; x ^= x >> 27; self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    pub fn f(&mut self) -> f32 { (self.next_u64() >> 40) as f32 / 16_777_216.0 }
    pub fn below(&mut self, n: usize) -> usize { if n == 0 { 0 } else { (self.next_u64() % n as u64) as usize } }
    pub fn range(&mut self, a: usize, b: usize) -> usize { a + self.below(b - a + 1) }
    pub fn chance(&mut self, p: f32) -> bool { self.f() < p }
    pub fn pick<'a, T>(&mut self, v: &'a [T]) -> &'a T { &v[self.below(v.len())] }
}

// ------------------------------------------------------------------------------------------------ FFT
pub fn fft(re: &mut [f64], im: &mut [f64]) {
    let n = re.len();
    let mut j = 0usize;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 { j ^= bit; bit >>= 1; }
        j ^= bit;
        if i < j { re.swap(i, j); im.swap(i, j); }
    }
    let mut len = 2;
    while len <= n {
        let ang = -2.0 * PI / len as f64;
        let (wr, wi) = (ang.cos(), ang.sin());
        for i in (0..n).step_by(len) {
            let (mut cr, mut ci) = (1.0f64, 0.0f64);
            for k in 0..len / 2 {
                let (a, b) = (i + k, i + k + len / 2);
                let (tr, ti) = (re[b] * cr - im[b] * ci, re[b] * ci + im[b] * cr);
                re[b] = re[a] - tr; im[b] = im[a] - ti; re[a] += tr; im[a] += ti;
                let ncr = cr * wr - ci * wi; ci = cr * wi + ci * wr; cr = ncr;
            }
        }
        len <<= 1;
    }
}

// ------------------------------------------------------------------------------------------------ Kennzahlen
#[derive(Debug, Clone, Default)]
pub struct Metrics {
    pub frames: usize,
    pub seconds: f64,
    pub nan_inf: usize,
    pub peak_db: f64,
    pub rms_db: f64,
    pub lufs: Option<f64>,
    pub dc_l: f64,
    pub dc_r: f64,
    pub silence_frac: f64,
    pub centroid_hz: f64,
    pub rolloff95_hz: f64,
    /// energy share above 16 kHz in dB relative to total energy
    pub hf16_db: f64,
    /// energy share below 40 Hz in dB relative to total energy
    pub lf40_db: f64,
    pub clicks: usize,
    pub max_jump: f64,
    pub clip_frac: f64,
    pub crest_db: f64,
    /// Stereo width: RMS(side)/RMS(mid) in dB
    pub side_db: f64,
}
fn db(x: f64) -> f64 { 20.0 * x.max(1e-12).log10() }

pub fn analyze(l_in: &[f32], r_in: &[f32], sr: u32) -> Metrics {
    let n = l_in.len().min(r_in.len());
    let mut m = Metrics { frames: n, seconds: n as f64 / sr as f64, ..Default::default() };
    let mut l = Vec::with_capacity(n);
    let mut r = Vec::with_capacity(n);
    for i in 0..n {
        let (a, b) = (l_in[i], r_in[i]);
        if !a.is_finite() || !b.is_finite() { m.nan_inf += (!a.is_finite()) as usize + (!b.is_finite()) as usize; }
        l.push(if a.is_finite() { a as f64 } else { 0.0 });
        r.push(if b.is_finite() { b as f64 } else { 0.0 });
    }
    if n == 0 { m.peak_db = -240.0; m.rms_db = -240.0; return m; }
    let peak = l.iter().chain(r.iter()).fold(0.0f64, |a, &b| a.max(b.abs()));
    m.peak_db = db(peak);
    let ss: f64 = l.iter().zip(&r).map(|(a, b)| a * a + b * b).sum();
    let rms = (ss / (2.0 * n as f64)).sqrt();
    m.rms_db = db(rms);
    m.crest_db = m.peak_db - m.rms_db;
    let lu = pt_audio::export::integrated_lufs(l_in, r_in, sr as f32);
    m.lufs = if lu.is_finite() && lu > -120.0 { Some(lu as f64) } else { None };
    m.dc_l = l.iter().sum::<f64>() / n as f64;
    m.dc_r = r.iter().sum::<f64>() / n as f64;
    m.clip_frac = l.iter().chain(r.iter()).filter(|v| v.abs() >= 0.999).count() as f64 / (2 * n) as f64;
    // Silence: 20 ms window below -70 dBFS
    let w = (sr as usize / 50).max(1);
    let (mut quiet, mut tot) = (0usize, 0usize);
    for c in 0..n / w {
        let e: f64 = (c * w..(c + 1) * w).map(|i| l[i] * l[i] + r[i] * r[i]).sum::<f64>() / (2 * w) as f64;
        tot += 1; if db(e.sqrt()) < -70.0 { quiet += 1; }
    }
    m.silence_frac = if tot > 0 { quiet as f64 / tot as f64 } else { 1.0 };
    // Side/mid
    let (mut sm, mut ss2) = (0.0, 0.0);
    for i in 0..n { let (mid, side) = ((l[i] + r[i]) * 0.5, (l[i] - r[i]) * 0.5); sm += mid * mid; ss2 += side * side; }
    m.side_db = db((ss2 / n as f64).sqrt()) - db((sm / n as f64).sqrt());
    // clicks: outliers of the second difference relative to their surroundings
    let (mut clicks, mut maxj) = (0usize, 0.0f64);
    for ch in [&l, &r] {
        if n < 300 { continue; }
        let d2: Vec<f64> = (1..n - 1).map(|i| ch[i + 1] - 2.0 * ch[i] + ch[i - 1]).collect();
        let mut pre = vec![0.0f64; d2.len() + 1];
        for i in 0..d2.len() { pre[i + 1] = pre[i] + d2[i] * d2[i]; }
        let mut last = usize::MAX;
        for i in 0..d2.len() {
            maxj = maxj.max((ch[i + 1] - ch[i]).abs());
            let a = d2[i].abs();
            if a < 0.15 { continue; }
            let (lo, hi) = (i.saturating_sub(64), (i + 65).min(d2.len()));
            let e = (pre[hi] - pre[lo] - d2[i] * d2[i]) / (hi - lo - 1).max(1) as f64;
            if a > 12.0 * e.sqrt().max(1e-6) && (last == usize::MAX || i - last > 48) { clicks += 1; last = i; }
        }
    }
    m.clicks = clicks; m.max_jump = maxj;
    // spectrum (middle), Hann 4096, hop 2048, averaged over windows with energy
    let nf = 4096usize;
    let hann: Vec<f64> = (0..nf).map(|i| 0.5 - 0.5 * (2.0 * PI * i as f64 / nf as f64).cos()).collect();
    let mut pw = vec![0.0f64; nf / 2 + 1];
    let (mut re, mut im) = (vec![0.0; nf], vec![0.0; nf]);
    let mut pos = 0usize;
    while pos + nf <= n {
        let mut e = 0.0;
        for i in 0..nf { let v = (l[pos + i] + r[pos + i]) * 0.5; re[i] = v * hann[i]; im[i] = 0.0; e += v * v; }
        if e / nf as f64 > 1e-9 {
            fft(&mut re, &mut im);
            for k in 0..=nf / 2 { pw[k] += re[k] * re[k] + im[k] * im[k]; }
        }
        pos += nf / 2;
    }
    let tot: f64 = pw.iter().sum();
    if tot > 0.0 {
        let bin = sr as f64 / nf as f64;
        m.centroid_hz = pw.iter().enumerate().map(|(k, p)| k as f64 * bin * p).sum::<f64>() / tot;
        let mut acc = 0.0;
        for (k, p) in pw.iter().enumerate() { acc += p; if acc >= 0.95 * tot { m.rolloff95_hz = k as f64 * bin; break; } }
        let k16 = (16000.0 / bin) as usize; let k40 = (40.0 / bin) as usize;
        let hf: f64 = pw[k16.min(pw.len())..].iter().sum();
        let lf: f64 = pw[..k40.min(pw.len())].iter().sum();
        m.hf16_db = 10.0 * (hf / tot).max(1e-15).log10();
        m.lf40_db = 10.0 * (lf / tot).max(1e-15).log10();
    } else { m.hf16_db = -150.0; m.lf40_db = -150.0; }
    m
}

impl Metrics {
    pub fn to_json(&self) -> Value {
        let f = |x: f64| (x * 100.0).round() / 100.0;
        json!({
            "seconds": f(self.seconds), "nan_inf": self.nan_inf, "peak_db": f(self.peak_db), "rms_db": f(self.rms_db),
            "lufs": self.lufs.map(f), "dc_l": (self.dc_l * 1e5).round() / 1e5, "dc_r": (self.dc_r * 1e5).round() / 1e5,
            "silence_frac": f(self.silence_frac), "centroid_hz": f(self.centroid_hz), "rolloff95_hz": f(self.rolloff95_hz),
            "hf16_db": f(self.hf16_db), "lf40_db": f(self.lf40_db), "clicks": self.clicks, "max_jump": f(self.max_jump),
            "clip_frac": (self.clip_frac * 1e6).round() / 1e6, "crest_db": f(self.crest_db), "side_db": f(self.side_db),
        })
    }
    /// findings (German, short)
    pub fn flags(&self, expect_audio: bool) -> Vec<String> {
        let mut v = vec![];
        if self.nan_inf > 0 { v.push(format!("NaN/Inf ({} Werte)", self.nan_inf)); }
        if expect_audio && self.peak_db < -60.0 { v.push("STILL (Spitze < -60 dBFS)".into()); }
        else if expect_audio && self.peak_db < -40.0 { v.push("sehr leise (Spitze < -40 dBFS)".into()); }
        if let Some(l) = self.lufs { if l < -40.0 && self.peak_db >= -60.0 { v.push(format!("sehr leise ({l:.1} LUFS)")); } if l > -8.0 { v.push(format!("sehr laut ({l:.1} LUFS)")); } }
        if self.peak_db > -0.3 { v.push(format!("Spitze {:.2} dBFS (am Limit)", self.peak_db)); }
        if self.clip_frac > 0.0005 { v.push(format!("Clipping {:.3} %", self.clip_frac * 100.0)); }
        if self.dc_l.abs().max(self.dc_r.abs()) > 0.01 { v.push(format!("DC {:.3}", self.dc_l.abs().max(self.dc_r.abs()))); }
        if self.clicks >= 8 { v.push(format!("{} Klick-Kandidaten", self.clicks)); }
        if self.hf16_db > -45.0 && self.peak_db > -60.0 { v.push(format!("viel Energie > 16 kHz ({:.0} dB)", self.hf16_db)); }
        if self.silence_frac > 0.9 && expect_audio && self.peak_db >= -60.0 { v.push(format!("fast nur Stille ({:.0} %)", self.silence_frac * 100.0)); }
        v
    }
}

// ------------------------------------------------------------------------------------------------ Test-Tische
pub const MASTER: u32 = 1;

fn put(s: &mut Scene, ty: &str, x: f32, y: f32, to: Target) -> u32 {
    let id = s.add_puck(ty, x, y);
    if let Some(p) = s.puck_mut(id) { p.to = to; }
    id
}
pub fn base_scene(name: &str) -> Scene {
    let mut s = Scene::default();
    s.name = name.into();
    s.manual_cables = true;
    s.sync_master();
    s
}

/// input material for effects: kick + hat + arp (broadband, rhythmic)
pub fn fx_input(s: &mut Scene, to: Target) -> Vec<u32> {
    vec![put(s, "kick", -300.0, 300.0, to), put(s, "hat", 0.0, 320.0, to), put(s, "arp", 300.0, 300.0, to)]
}

/// test table per puck type (default pattern, default controls)
pub fn type_scene(ty: &str) -> Scene {
    let mut s = base_scene(&format!("QA {ty}"));
    match catalog::kind(ty) {
        Some(catalog::Kind::Source) => { put(&mut s, ty, 0.0, 400.0, Target::Master); }
        Some(catalog::Kind::Fx) => { let f = put(&mut s, ty, 0.0, 150.0, Target::Master); fx_input(&mut s, Target::Puck(f)); }
        Some(catalog::Kind::Mod) => {
            // target: bass (mod input b = cutoff); gate needs a source with a step ring (hat). According to STATUS.md the arp no longer has a mod input.
            let target_ty = if ty == "gate" { "hat" } else { "bass" };
            let t = put(&mut s, target_ty, 200.0, 400.0, Target::Master);
            put(&mut s, "kick", -300.0, 400.0, Target::Master);
            put(&mut s, ty, 0.0, 250.0, Target::Puck(t));
        }
        Some(catalog::Kind::Bus) => { let b = put(&mut s, "bus", 0.0, 150.0, Target::Master); if let Some(p) = s.puck_mut(b) { p.slot = Some(2); } fx_input(&mut s, Target::Puck(b)); }
        Some(catalog::Kind::Master) | None => {
            // master: small mix, everything straight into the master
            for t in ["kick", "snare", "hat", "bass", "arp", "pad"] { put(&mut s, t, 0.0, 300.0, Target::Master); }
        }
    }
    s.sync_master();
    s
}
/// same table without the tested type (reference for the null test of effects/modulators): the effect is bypassed
pub fn type_scene_dry(ty: &str) -> Option<Scene> {
    let mut s = type_scene(ty);
    let k = catalog::kind(ty)?;
    for p in s.pucks.iter_mut() {
        if p.ty == ty {
            match k {
                catalog::Kind::Fx | catalog::Kind::Bus => p.bypass = true,
                catalog::Kind::Mod => p.to = Target::None,
                _ => return None,
            }
        }
    }
    Some(s)
}

/// table with exactly one sound variant of a source
pub fn variant_scene(ty: &str, var: usize, n: usize) -> Scene {
    let mut s = base_scene(&format!("QA {ty} v{var}"));
    let id = put(&mut s, ty, 0.0, 400.0, Target::Master);
    let p = s.puck_mut(id).unwrap();
    let legacy = pt_audio::voices::legacy_variants::count(ty).max(1);
    if matches!(ty, "fat" | "chord") || var >= legacy { p.ex.insert("var".into(), json!(var)); }
    else { p.c = (var as f32 + 0.5) / legacy as f32; }
    let _ = n;
    s.sync_master();
    s
}

/// number of sound variants (from pt-audio)
pub fn variant_names(ty: &str) -> Vec<&'static str> {
    use pt_audio::voices as v;
    match ty {
        "kick" => v::drums::KICK_NAMES.to_vec(), "snare" => v::drums::SNARE_NAMES.to_vec(), "hat" => v::drums::HAT_NAMES.to_vec(),
        "perc" => v::perc::PERC_NAMES.to_vec(), "noise" => v::noise::NOISE_NAMES.to_vec(), "bass" => v::bass::VARIANTS.to_vec(),
        "arp" => v::arp::VARIANTS.to_vec(), "pad" => v::pad::VARIANTS.to_vec(), "fm" => v::fm::VARIANTS.to_vec(),
        "fat" => v::fat::VARIANTS.to_vec(), "pluck" => v::pluck::VARIANTS.to_vec(), "modal" => v::modal::VARIANTS.to_vec(),
        "chord" => v::chord::VARIANTS.to_vec(), "wave" => v::wave::TABLE_NAMES.to_vec(), _ => vec![],
    }
}

/// random table for fuzz/load. `n` pucks (without master), `extreme` = controls preferably at 0/1
pub fn random_scene(rng: &mut Rng, n: usize, extreme: bool, manual: bool) -> Scene {
    let mut s = Scene::default();
    s.name = "fuzz".into();
    s.manual_cables = manual;
    s.key = rng.below(12) as i32;
    s.master.a = rng.f(); s.master.b = if extreme && rng.chance(0.3) { 1.0 } else { 0.3 + 0.7 * rng.f() };
    let types: Vec<&str> = catalog::type_ids().into_iter().filter(|t| *t != "master").collect();
    let mut ids = vec![];
    for i in 0..n {
        let ty = if i < 2 { *rng.pick(&["kick", "bass", "arp", "hat"]) } else { *rng.pick(&types) };
        let id = s.add_puck(ty, (rng.f() - 0.5) * 1200.0, (rng.f() - 0.5) * 800.0);
        ids.push(id);
    }
    let knob = |rng: &mut Rng| -> f32 { if extreme { match rng.below(4) { 0 => 0.0, 1 => 1.0, _ => rng.f() } } else { rng.f() } };
    let buses: Vec<u32> = ids.iter().copied().filter(|id| s.puck(*id).map_or(false, |p| p.ty == "bus")).collect();
    let mut slot = 2u8;
    for &b in &buses { if let Some(p) = s.puck_mut(b) { p.slot = Some(slot.min(9)); slot += 1; } }
    for &id in &ids {
        let all = ids.clone();
        let (a, b, c) = (knob(rng), knob(rng), knob(rng));
        let to = match rng.below(5) { 0 => Target::Master, 1 => Target::None, 2 => Target::Auto, _ => Target::Puck(*rng.pick(&all)) };
        let also: Vec<Target> = (0..rng.below(4)).map(|_| if rng.chance(0.2) { Target::Master } else { Target::Puck(*rng.pick(&all)) }).collect();
        let p = s.puck_mut(id).unwrap();
        p.a = a; p.b = b; p.c = c;
        p.level = if extreme && rng.chance(0.3) { 1.2 } else { rng.f() * 1.2 };
        p.mute = rng.chance(0.05); p.bypass = rng.chance(0.1);
        p.to = to; p.also = also;
        if extreme && rng.chance(0.6) {
            // extra values (ex) with extreme values and wrong types
            const KEYS: [&str; 40] = ["var", "kit", "sat", "hum", "tune", "dec", "wid", "pan", "len", "un", "voicing", "chord", "shape", "sync", "uni", "phase",
                "tp", "sc", "dk", "sm_mode", "sm_start", "sm_end", "sm_lstart", "sm_lend", "sm_xf", "sm_root", "sm_fine", "sm_rr", "sl_start", "sl_end", "sl_mode",
                "gr_win", "gr_scan", "gr_start", "gr_mode", "vst_a", "gain", "div", "type", "mode"];
            const VALS: [&str; 12] = ["-1e30", "-1000", "-1", "0", "0.5", "1", "2", "7", "1000", "1e30", "\"text\"", "null"];
            for _ in 0..rng.range(1, 6) {
                let k = *rng.pick(&KEYS); let v = *rng.pick(&VALS);
                p.ex.insert(k.to_string(), serde_json::from_str(v).unwrap());
            }
        }
        if catalog::has_pattern(&p.ty) && rng.chance(0.7) {
            let len = if rng.chance(0.3) { *rng.pick(&[2usize, 3, 5, 7, 63, 64]) } else { rng.range(2, 64) };
            p.len = len as u8;
            p.steps = Some((0..len).map(|_| rng.chance(if extreme { 0.9 } else { 0.4 })).collect());
            if rng.chance(0.5) { p.acc = Some((0..len).map(|_| rng.chance(0.3)).collect()); }
            if rng.chance(0.5) { p.slide = Some((0..len).map(|_| rng.chance(0.3)).collect()); }
            if rng.chance(0.5) { p.hold = Some((0..len).map(|_| 1 + rng.below(8) as u8).collect()); }
            if rng.chance(0.5) { p.rat = Some((0..len).map(|_| 1 + rng.below(4) as u8).collect()); }
            if rng.chance(0.5) { p.prob = Some((0..len).map(|_| *rng.pick(&[100u8, 75, 50, 25])).collect()); }
            if rng.chance(0.5) { p.shf = Some((0..len).map(|_| (rng.below(101) as i32 - 50) as i8).collect()); }
            if rng.chance(0.5) { p.notes = Some((0..len).map(|_| if rng.chance(0.5) { Some(rng.below(29) as i32 - 14) } else { None }).collect()); }
            if rng.chance(0.3) { p.swing = Some(rng.f()); }
        }
    }
    s.sync_master();
    s
}

pub fn write_json(path: &std::path::Path, v: &Value) {
    std::fs::write(path, serde_json::to_string_pretty(v).unwrap()).unwrap();
}

#[allow(unused)]
pub fn puck_dbg(p: &Puck) -> String { format!("{}#{}", p.ty, p.id) }

/// modulation matrix: LFO (fast, full depth) on a puck of type `ty`; `dry` = LFO without target
pub fn modmatrix_scene(ty: &str, dry: bool) -> Scene {
    let mut s = base_scene(&format!("QA lfo -> {ty}"));
    let target = match catalog::kind(ty) {
        Some(catalog::Kind::Fx) => { let f = put(&mut s, ty, 0.0, 150.0, Target::Master); fx_input(&mut s, Target::Puck(f)); f }
        Some(catalog::Kind::Bus) => { let b = put(&mut s, "bus", 0.0, 150.0, Target::Master); if let Some(p) = s.puck_mut(b) { p.slot = Some(2); } fx_input(&mut s, Target::Puck(b)); b }
        _ => { put(&mut s, "kick", -300.0, 400.0, Target::Master); put(&mut s, ty, 0.0, 400.0, Target::Master) }
    };
    let l = put(&mut s, "lfo", 0.0, 250.0, if dry { Target::None } else { Target::Puck(target) });
    if let Some(p) = s.puck_mut(l) { p.a = 0.75; p.b = 1.0; }
    s.sync_master();
    s
}
