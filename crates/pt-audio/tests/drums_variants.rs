//! Drum sources (kick, snare, hat, perc, noise): audio path without memory allocation and CPU load of the appended variants.
//! Separate test file, because a counting `#[global_allocator]` may appear only once per test program.
use pt_audio::api::{Ctx, NoteEvent, Params, Source};
use pt_audio::voices::{self, legacy_variants as lv};
use pt_core::Puck;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::time::Instant;

struct Counting;
thread_local! { static TRACK: Cell<bool> = const { Cell::new(false) }; static COUNT: Cell<u64> = const { Cell::new(0) }; }
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 { bump(); unsafe { System.alloc(l) } }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) { unsafe { System.dealloc(p, l) } }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 { bump(); unsafe { System.realloc(p, l, n) } }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 { bump(); unsafe { System.alloc_zeroed(l) } }
}
fn bump() { let _ = TRACK.try_with(|t| if t.get() { let _ = COUNT.try_with(|c| c.set(c.get() + 1)); }); }
#[global_allocator]
static A: Counting = Counting;

const TYPES: [(&str, usize); 5] = [
    ("kick", pt_audio::voices::drums::KICK_VARIANTS), ("snare", pt_audio::voices::drums::SNARE_VARIANTS), ("hat", pt_audio::voices::drums::HAT_VARIANTS),
    ("perc", pt_audio::voices::perc::PERC_VARIANTS), ("noise", pt_audio::voices::noise::NOISE_VARIANTS),
];

fn ctx() -> Ctx { Ctx { sr: 48000.0, bpm: 120.0, step_secs: 0.125, key: 0, scale: "minor".into(), prog_shift: 0, bar: 0, step_global: 0, playing: true, rng: 5 } }
fn puck(ty: &str, var: usize, c: f32) -> Puck {
    let mut p = Puck::new(1, ty, 0.0, 0.0);
    p.b = 0.5;
    if var < lv::count(ty) { p.c = (var as f32 + 0.5) / lv::count(ty) as f32; } else { p.c = c; p.ex.insert("var".into(), serde_json::json!(var)); }
    p
}
fn ev(off: usize, accent: bool, slide: bool, hold: usize) -> NoteEvent {
    NoteEvent { offset: off, step: Some(0), note: 60.0, velocity: 0.9, accent, slide, hold_frames: hold, ratchet: (0, 1), off: false }
}

/// Triggers hits and renders in blocks; counts the allocations in the period after warm-up.
/// When `single_voice` is true (used for CPU cost comparison), the pool is cleared before each trigger so
/// non-choking long hits (e.g. crash) are not benchmarked with 8× polyphony against choking single-voice variants.
fn run(ty: &str, var: usize, c: f32, track: bool, single_voice: bool) -> u64 {
    let pk = puck(ty, var, c);
    let mut src = voices::create(ty, 48000.0).unwrap();
    let cx = ctx();
    let p = Params { a: 0.5, b: pk.b, c: pk.c, level: 0.8 };
    let (mut l, mut r) = (vec![0.0f32; 256], vec![0.0f32; 256]);
    // warm-up: one hit with all accessories
    src.trigger(&cx, &pk, &p, &ev(0, false, false, 0));
    src.render(&cx, &pk, &p, &mut l, &mut r);
    let events = [ev(10, false, false, 0), ev(20, true, false, 0), ev(30, false, true, 0), ev(40, false, false, 6000)];
    TRACK.with(|t| t.set(track));
    COUNT.with(|c| c.set(0));
    for k in 0..200 {
        if k % 25 == 0 {
            if single_voice {
                src.silence();
                src.trigger(&cx, &pk, &p, &events[(k / 25) % events.len()]);
            } else {
                for e in &events { src.trigger(&cx, &pk, &p, e); }
            }
        }
        l.iter_mut().for_each(|x| *x = 0.0);
        r.iter_mut().for_each(|x| *x = 0.0);
        src.render(&cx, &pk, &p, &mut l, &mut r);
    }
    TRACK.with(|t| t.set(false));
    COUNT.with(|c| c.get())
}

#[test]
fn audio_path_does_not_allocate() {
    for (ty, n) in TYPES {
        for v in 0..n {
            for c in [0.0f32, 1.0] {
                if c > 0.0 && v < lv::count(ty) { continue; }
                let allocs = run(ty, v, c, true, false);
                assert_eq!(allocs, 0, "{ty} v{v} c{c}: {allocs} Speicherzuweisungen im Audiopfad");
            }
        }
    }
}

fn time_of(ty: &str, var: usize, c: f32) -> f64 {
    let mut best = f64::MAX;
    for _ in 0..5 {
        let t = Instant::now();
        run(ty, var, c, false, true);
        best = best.min(t.elapsed().as_secs_f64());
    }
    best
}

/// The cost comparison is a timing test: on shared CI runners (`CI` is set) the measurements fluctuate strongly,
/// so the limit is looser there and both sides are re-measured together (interleaved) before the test fails.
#[test]
fn new_variants_cost_at_most_one_and_a_half_times_the_dearest_old_one() {
    let limit = if std::env::var_os("CI").is_some() { 2.5 } else { 1.5 };
    for (ty, n) in TYPES {
        // dearest old variant (index and time)
        let (old_v, mut old_max) = (0..lv::count(ty)).map(|v| (v, time_of(ty, v, 0.0))).fold((0, 0.0f64), |a, b| if b.1 > a.1 { b } else { a });
        for v in lv::count(ty)..n {
            for c in [0.0f32, 1.0] {
                let mut t = time_of(ty, v, c);
                // when other processes interfere: measure old and new again, alternating, and keep the best of each
                for _ in 0..4 {
                    if t <= limit * old_max { break; }
                    old_max = old_max.min(time_of(ty, old_v, 0.0));
                    t = t.min(time_of(ty, v, c));
                }
                assert!(t <= limit * old_max, "{ty} v{v} c{c}: {:.1} ms vs. {:.1} ms of the dearest old variant (x{:.2}, limit x{limit})", t * 1e3, old_max * 1e3, t / old_max);
            }
        }
    }
}
