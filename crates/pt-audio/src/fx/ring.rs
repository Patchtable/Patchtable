//! RING: ring modulator with band-limited carrier (PolyBLEP).
//! Controls: a frequency (20 Hz – 4 kHz exponential), b mix (wet up to ×1.4), c carrier: sine · triangle · square · sawtooth.
//! Extra value `mode`: 0 ring (default) · 1 amplitude modulation (unipolar carrier) · 2 diode (softly overdriven multiplication).
use super::util_fx::*;
use crate::api::{Ctx, Effect, Params};
use pt_core::Puck;

pub const RING_WAVES: [&str; 4] = ["Sinus", "Dreieck", "Rechteck", "Sägezahn"];

#[inline]
fn polyblep(t: f32, dt: f32) -> f32 {
    if t < dt { let x = t / dt; x + x - x * x - 1.0 } else if t > 1.0 - dt { let x = (t - 1.0) / dt; x * x + x + x + 1.0 } else { 0.0 }
}
pub fn carrier(wave: usize, ph: f64, dt: f32) -> f32 {
    let t = ph as f32;
    match wave {
        0 => (ph * TAU).sin() as f32,
        1 => tri_ph(ph),
        2 => { let s = if t < 0.5 { 1.0 } else { -1.0 }; s + polyblep(t, dt) - polyblep((t + 0.5).fract(), dt) }
        _ => (2.0 * t - 1.0) - polyblep(t, dt),
    }
}

pub struct Ring {
    sr: f32,
    ph: Phase,
    freq: Smooth,
    mix: Smooth,
    dc: [DcBlock; 2],
}
impl Ring {
    pub fn new(sr: f32) -> Self { Ring { sr, ph: Phase::default(), freq: Smooth::new(400.0, 0.03, sr), mix: Smooth::new(0.7, 0.03, sr), dc: [DcBlock::new(sr, 8.0), DcBlock::new(sr, 8.0)] } }
}
impl Effect for Ring {
    fn process(&mut self, _ctx: &Ctx, puck: &Puck, p: &Params, l: &mut [f32], r: &mut [f32]) {
        let P { a, b, c } = prm(p);
        let n = frames(l, r);
        sanitize_in(l, r);
        let wave = pick(4, c);
        let mode = ex_i(puck, "mode", 0).clamp(0, 2);
        self.freq.set(exp_map(a, 20.0, 4000.0));
        self.mix.set(b);
        for i in 0..n {
            let f = self.freq.tick();
            let m = self.mix.tick();
            let inc = f as f64 / self.sr as f64;
            let ph = self.ph.advance(inc);
            let car = carrier(wave, ph, (f / self.sr).min(0.4));
            let (xl, xr) = (l[i], r[i]);
            let (wl, wr) = match mode {
                1 => { let g = 0.5 * (1.0 + car); (xl * g, xr * g) }
                2 => ((xl * car * 3.0).clamp(-12.0, 12.0).tanh() / 3.0 * 1.5, (xr * car * 3.0).clamp(-12.0, 12.0).tanh() / 3.0 * 1.5),
                _ => (xl * car, xr * car),
            };
            let (wl, wr) = (self.dc[0].process(wl), self.dc[1].process(wr));
            l[i] = xl * (1.0 - m) + wl * m * 1.4;
            r[i] = xr * (1.0 - m) + wr * m * 1.4;
        }
        if guard(l, r, 64.0) { self.reset(); }
    }
    fn reset(&mut self) { self.dc[0].reset(); self.dc[1].reset(); }
}
