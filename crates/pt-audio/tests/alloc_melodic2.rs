//! Audio-thread rule for the sources fm, wave, pluck, modal, chord (all sound variants, including the appended ones):
//! striking and rendering allocate nothing (no freeing and no locking through the allocator either).
use pt_audio::api::{Ctx, NoteEvent, Params, Source};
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
fn ev(note: f32, step: usize, hold: usize) -> NoteEvent { NoteEvent { offset: 0, step: Some(step), note, velocity: 0.9, accent: step % 3 == 0, slide: step % 5 == 0, hold_frames: hold, ratchet: (0, 1), off: false } }

#[test]
fn melodic2_sources_do_not_allocate_in_the_audio_path() {
    let sr = 48000.0;
    let counts: [(&str, usize); 5] = [("fm", 14), ("modal", 14), ("pluck", 10), ("wave", 9), ("chord", 8)];
    for (ty, n) in counts {
        for var in 0..n {
            let mut src: Box<dyn Source> = pt_audio::voices::melodic::create(ty, sr).unwrap();
            let mut puck = Puck::new(1, ty, 0.0, 0.0);
            puck.ex.insert("var".into(), serde_json::json!(var));
            let prm = Params { a: 0.3, b: 0.6, c: 0.5, level: 0.8 };
            let c = ctx(sr);
            let mut l = vec![0.0f32; 256]; let mut r = vec![0.0f32; 256];
            // warm-up: the first notes may create state
            for b in 0..16 { src.trigger(&c, &puck, &prm, &ev(48.0 + b as f32, b, 3000)); src.render(&c, &puck, &prm, &mut l, &mut r); }
            ARMED.with(|a| a.set(true)); COUNT.with(|k| k.set(0));
            for b in 0..400 {
                if b % 3 == 0 { src.trigger(&c, &puck, &prm, &ev(40.0 + (b % 30) as f32, b % 16, 500 + (b % 7) * 600)); }
                l.fill(0.0); r.fill(0.0);
                src.render(&c, &puck, &prm, &mut l, &mut r);
            }
            ARMED.with(|a| a.set(false));
            let k = COUNT.with(|k| k.get());
            assert_eq!(k, 0, "{ty}[{var}]: {k} Allokationen im Audiopfad");
        }
    }
}
