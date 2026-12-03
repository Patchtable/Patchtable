//! "Idea": random table (port of `js/idea.js`). From a seed, key and scale, the same small, coherent table is always generated:
//! master, three to five starter pucks with matching patterns and fixed cables. Same random stream (mulberry32) as in the
//! HTML version; the individual values may differ from those of the HTML version in rounding.
use pt_core::{legacy, Scene};
use serde_json::{json, Map, Value};

/// mulberry32 as in `audio.js`
pub struct Rng(u32);
impl Rng {
    pub fn new(seed: u32) -> Rng { Rng(seed) }
    pub fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x6d2b79f5);
        let a = self.0;
        let mut t = (a ^ (a >> 15)).wrapping_mul(1 | a);
        t = t.wrapping_add((t ^ (t >> 7)).wrapping_mul(61 | t)) ^ t;
        ((t ^ (t >> 14)) as f64) / 4294967296.0
    }
    fn pick<'a, T>(&mut self, a: &'a [T]) -> &'a T { &a[(self.next() * a.len() as f64) as usize % a.len()] }
    fn chance(&mut self, p: f64) -> bool { self.next() < p }
    fn range(&mut self, lo: f64, hi: f64) -> f64 { lo + (hi - lo) * self.next() }
}
fn r3(x: f64) -> f64 { (x * 1000.0).round() / 1000.0 }

const KICKS: [&[usize]; 5] = [&[0, 4, 8, 12], &[0, 6, 10], &[0, 4, 8, 11, 14], &[0, 10], &[0, 3, 8, 10]];
const SNARES: [&[usize]; 4] = [&[4, 12], &[8], &[4, 12, 15], &[4, 11, 12]];
const HATS: [&[usize]; 4] = [&[2, 6, 10, 14], &[0, 2, 4, 6, 8, 10, 12, 14], &[1, 3, 5, 7, 9, 11, 13, 15], &[0, 3, 6, 8, 11, 14]];
const BASS_POOL: [i64; 9] = [0, 0, 0, 0, 2, 3, 4, -1, -2];
const ARP_POOL: [i64; 8] = [0, 2, 4, 5, 7, 4, 2, 9];
const CHORD_POOL: [i64; 5] = [0, 0, 3, 4, 5];

struct Shape { name: &'static str, bpm: (f64, f64), swing: (f64, f64), types: &'static [&'static str], thru: &'static [&'static str], chain: bool }
const SHAPES: [Shape; 5] = [
    Shape { name: "Puls", bpm: (112.0, 128.0), swing: (0.0, 0.2), types: &["kick", "hat", "bass", "chord", "reverb"], thru: &["chord"], chain: false },
    Shape { name: "Drift", bpm: (84.0, 104.0), swing: (0.0, 0.1), types: &["pad", "arp", "bass", "delay", "reverb"], thru: &["pad", "arp"], chain: true },
    Shape { name: "Groove", bpm: (96.0, 118.0), swing: (0.1, 0.35), types: &["kick", "snare", "bass", "arp", "delay"], thru: &["arp"], chain: false },
    Shape { name: "Tropfen", bpm: (90.0, 110.0), swing: (0.0, 0.15), types: &["arp", "pad", "reverb"], thru: &["arp", "pad"], chain: false },
    Shape { name: "Boom", bpm: (100.0, 124.0), swing: (0.0, 0.25), types: &["kick", "snare", "bass", "hat"], thru: &[], chain: false },
];

fn scatter(s: &mut Rng, p: f64, from: usize, to: usize, step: usize) -> Vec<usize> { let mut o = vec![]; let mut i = from; while i < to { if s.chance(p) { o.push(i); } i += step; } o }
fn uniq_sorted(mut v: Vec<usize>) -> Vec<usize> { v.sort_unstable(); v.dedup(); v }
fn melody(s: &mut Rng, slots: &[usize], pool: &[i64], first: i64) -> Value {
    let mut notes = vec![Value::Null; 16];
    for (i, st) in slots.iter().enumerate() { notes[*st] = json!(if i == 0 { first } else { *s.pick(pool) }); }
    Value::Array(notes)
}
fn bits(steps: &[usize]) -> String { (0..16).map(|i| if steps.contains(&i) { '1' } else { '0' }).collect() }

/// A puck in the HTML version's v4 format (without position and cables)
fn make_puck(s: &mut Rng, ty: &str) -> Map<String, Value> {
    let mut o = Map::new();
    o.insert("type".into(), ty.into());
    let mut set = |k: &str, v: Value| { o.insert(k.into(), v); };
    match ty {
        "kick" => { set("a", json!(r3(s.range(0.12, 0.3)))); set("b", json!(r3(s.range(0.3, 0.55)))); set("level", json!(0.9)); set("steps", json!(bits(s.pick(&KICKS)))); set("name", json!(crate::i18n::tr("PULS"))); }
        "snare" => { set("a", json!(r3(s.range(0.0, 0.2)))); set("b", json!(r3(s.range(0.3, 0.5)))); set("level", json!(0.65)); set("steps", json!(bits(s.pick(&SNARES)))); }
        "hat" => {
            set("a", json!(r3(s.range(0.1, 0.4)))); set("b", json!(r3(s.range(0.05, 0.25)))); set("level", json!(0.4)); set("steps", json!(bits(s.pick(&HATS))));
            if s.chance(0.5) { let mut p = vec![100; 16]; p[15] = 60; set("prob", json!(p)); }
        }
        "bass" => {
            let slots = uniq_sorted([vec![0], scatter(s, 0.35, 2, 16, 2)].concat());
            set("a", json!(r3(s.range(0.25, 0.5)))); set("b", json!(r3(s.range(0.25, 0.5)))); set("level", json!(0.65)); set("c", json!(r3(s.range(0.4, 0.8))));
            set("notes", melody(s, &slots, &BASS_POOL, 0)); set("steps", json!(bits(&slots)));
            set("hold", json!(vec![if slots.len() < 4 { 2 } else { 1 }; 16]));
        }
        "arp" => {
            let slots: Vec<usize> = uniq_sorted([vec![0], scatter(s, 0.55, 1, 16, 1)].concat()).into_iter().take(8).collect();
            set("a", json!(r3(s.range(0.2, 0.45)))); set("b", json!(r3(s.range(0.35, 0.7)))); set("level", json!(0.5));
            set("notes", melody(s, &slots, &ARP_POOL, 0)); set("steps", json!(bits(&slots)));
            if slots.len() > 4 { let mut p = vec![100; 16]; p[*slots.last().unwrap()] = 70; set("prob", json!(p)); }
        }
        "chord" => {
            let opts: [&[usize]; 4] = [&[0, 6, 10], &[0, 8], &[0, 3, 6, 10, 14], &[2, 6, 10, 14]];
            let slots = s.pick(&opts).to_vec();
            set("a", json!(0)); set("b", json!(r3(s.range(0.05, 0.4)))); set("level", json!(0.5)); set("c", json!(r3(s.range(0.2, 0.5))));
            set("notes", melody(s, &slots, &CHORD_POOL, 0)); set("steps", json!(bits(&slots))); set("hold", json!(vec![3; 16]));
        }
        "pad" => { set("a", json!(r3(s.range(0.15, 0.4)))); set("b", json!(r3(s.range(0.3, 0.55)))); set("level", json!(0.5)); }
        "delay" => { set("a", json!(r3(s.range(0.4, 0.7)))); set("b", json!(r3(s.range(0.3, 0.55)))); }
        _ => { set("a", json!(r3(s.range(0.35, 0.6)))); set("b", json!(r3(s.range(0.3, 0.5)))); } // reverb
    }
    o
}

/// The table for (seed, key, scale, chord progression). Pure: same input, same table.
pub fn make(seed: u32, key: i32, scale: &str, prog: &str) -> Option<(Scene, &'static str)> {
    let mut s = Rng::new(seed ^ 0x1dea1dea);
    let shape = s.pick(&SHAPES);
    let bpm = s.range(shape.bpm.0, shape.bpm.1);
    let mut pucks: Vec<Map<String, Value>> = shape.types.iter().map(|t| make_puck(&mut s, t)).collect();
    let a0 = s.range(0.0, std::f64::consts::TAU);
    let n = pucks.len() as f64;
    for (i, q) in pucks.iter_mut().enumerate() {
        let fx = matches!(shape.types[i], "delay" | "reverb");
        let ang = a0 + i as f64 / n * std::f64::consts::TAU;
        let rad = if fx { 230.0 } else { 330.0 };
        q.insert("x".into(), json!((ang.cos() * rad * 1.15).round()));
        q.insert("y".into(), json!((ang.sin() * rad * 0.85).round()));
    }
    let fxs: Vec<usize> = shape.types.iter().enumerate().filter(|(_, t)| matches!(**t, "delay" | "reverb")).map(|(i, _)| i).collect();
    for (i, t) in shape.types.iter().enumerate() {
        if fxs.contains(&i) { continue; }
        let to = if shape.thru.contains(t) && !fxs.is_empty() { json!(fxs[0]) } else { json!("m") };
        pucks[i].insert("to".into(), to);
    }
    for (nn, fi) in fxs.iter().enumerate() {
        pucks[*fi].insert("to".into(), if shape.chain && nn == 0 && fxs.len() > 1 { json!(fxs[1]) } else { json!("m") });
    }
    let swing = r3(s.range(shape.swing.0, shape.swing.1));
    let d = json!({
        "v": 4, "key": key, "scale": scale, "prog": prog, "cables": "manual",
        "master": { "a": r3((bpm - 70.0) / 110.0), "b": 0.8, "c": swing },
        "pucks": pucks.into_iter().map(Value::Object).collect::<Vec<_>>(),
    });
    let (mut scene, _) = legacy::import_value(&d).ok()?;
    scene.name = format!("{} {}", crate::i18n::tr("Idee"), seed % 100000);
    scene.cam = pt_core::world::fit_camera(&scene, pt_core::world::View { w: 1280.0, h: 720.0 }, 64.0, 120.0);
    Some((scene, shape.name))
}

/// New seed from the clock
pub fn fresh_seed() -> u32 {
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(1);
    (t ^ (t >> 32)) as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn gleicher_startwert_gleicher_tisch() {
        let a = make(1234, 9, "minor", "off").unwrap().0;
        let b = make(1234, 9, "minor", "off").unwrap().0;
        assert_eq!(a, b);
        let verschieden = (1u32..30).any(|s| make(s, 9, "minor", "off").unwrap().0 != a);
        assert!(verschieden);
    }
    #[test] fn jede_form_ist_gueltig_und_hoerbar() {
        for seed in 0..60u32 {
            let (s, _) = make(seed, 0, "major", "off").unwrap();
            let n = s.pucks.len();
            assert!((4..=6).contains(&n), "Master + 3..5 Pucks, war {n}");
            assert!(s.manual_cables);
            assert_eq!(s.key, 0);
            assert!(s.bpm() >= 70.0 && s.bpm() <= 180.0);
            let l = pt_core::world::compute_links(&s);
            let quellen: Vec<_> = s.pucks.iter().filter(|p| pt_core::catalog::is_source(&p.ty)).collect();
            assert!(!quellen.is_empty());
            for p in quellen { assert!(!l.outs_of(p.id).is_empty(), "Quelle {} ohne Ausgang", p.ty); }
        }
    }
    #[test] fn mulberry_ist_deterministisch() {
        let (mut r, mut r2) = (Rng::new(0), Rng::new(0));
        for _ in 0..5 { let (x, y) = (r.next(), r2.next()); assert_eq!(x, y); assert!((0.0..1.0).contains(&x)); }
    }
}
