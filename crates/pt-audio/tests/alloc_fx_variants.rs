//! Audio-thread rule for the effect variants (new modes/kinds/shapes): `process` allocates nothing (no freeing either),
//! also when switching between variants during operation.
use pt_audio::api::{Ctx, Effect, Params};
use pt_core::Puck;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

struct Counting;
thread_local! { static ARMED: Cell<bool> = const { Cell::new(false) }; static COUNT: Cell<usize> = const { Cell::new(0) }; }
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 { ARMED.with(|a| if a.get() { COUNT.with(|c| c.set(c.get() + 1)); }); System.alloc(l) }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) { ARMED.with(|a| if a.get() { COUNT.with(|c| c.set(c.get() + 1)); }); System.dealloc(p, l) }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 { ARMED.with(|a| if a.get() { COUNT.with(|c| c.set(c.get() + 1)); }); System.realloc(p, l, n) }
}
#[global_allocator]
static A: Counting = Counting;

fn ctx(sr: f32) -> Ctx { Ctx { sr, bpm: 120.0, step_secs: 0.125, key: 0, scale: "minor".into(), prog_shift: 0, bar: 0, step_global: 0, playing: true, rng: 1 } }

#[test]
fn effect_variants_do_not_allocate_in_process() {
    let cases: [(&str, &str, &[i64]); 13] = [
        ("filter", "fkind", &[0, 1, 2, 3, 4, 5]), ("dist", "dkind", &[0, 1, 2, 3, 4]), ("delay", "mode", &[0, 3, 4, 5, 6]), ("reverb", "room", &[0, 4, 5, 6, 7]),
        ("shimmer", "ival", &[0, 1, 2, 3, 4]), ("reso", "mode", &[0, 3, 4, 5, 6]), ("formant", "voice", &[0, 3, 4]), ("phaser", "stages", &[4, 10, 12]),
        ("chorus", "voices", &[2, 4, 6]), ("tremolo", "shape", &[0, 3, 4, 5, 6]), ("flanger", "fwave", &[0, 1]), ("autofilter", "type", &[0, 3, 4]), ("crush", "cmode", &[0, 1, 2, 3]),
    ];
    for sr in [44100.0f32, 48000.0] {
        for (ty, key, vals) in cases {
            let mut fx: Box<dyn Effect> = pt_audio::fx::create(ty, sr).unwrap();
            let pucks: Vec<Puck> = vals.iter().map(|v| { let mut p = Puck::new(1, ty, 0.0, 0.0); p.ex.insert(key.into(), serde_json::json!(v)); p }).collect();
            let prm = Params { a: 0.4, b: 0.6, c: 0.3, level: 0.8 };
            let c = ctx(sr);
            let src: Vec<f32> = (0..256).map(|i| (i as f32 * 0.07).sin() * 0.4).collect();
            let (mut xl, mut xr) = (src.clone(), src.clone());
            for b in 0..8 { xl.copy_from_slice(&src); xr.copy_from_slice(&src); fx.process(&c, &pucks[b % pucks.len()], &prm, &mut xl, &mut xr); }
            ARMED.with(|a| a.set(true)); COUNT.with(|k| k.set(0));
            for b in 0..200 {
                xl.copy_from_slice(&src); xr.copy_from_slice(&src);
                fx.process(&c, &pucks[b % pucks.len()], &prm, &mut xl, &mut xr);
            }
            ARMED.with(|a| a.set(false));
            let k = COUNT.with(|k| k.get());
            assert!(k == 0, "{ty} {key}: {k} Allokationen im Audiopfad");
        }
    }
}
