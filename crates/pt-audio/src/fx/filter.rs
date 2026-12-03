//! FILTER: SVF (low-/high-/band-pass) and Moog ladder (low-/high-/band-pass).
//! Controls: a cutoff (80 Hz–14 kHz exponential), b resonance, c type.
//! Type zones of c (boundaries 0.18 · 0.34 · 0.50 · 0.67 · 0.84): SVF low, SVF high, SVF band, ladder low, ladder high, ladder band.
//! (Default c = 0.17 = SVF low-pass as in the HTML version.) When the type changes, an 8 ms crossfade is applied.
//! Extra value `fkind` (integer, default 0 = type per `c`): 1 notch · 2 peak · 3 comb (+) · 4 comb (−) · 5 low-pass 24 dB (two SVFs).
//! With `fkind` ≥ 1, a (cutoff / comb frequency) and b (resonance / comb feedback) still apply, c is ignored.
use super::util_fx::*;
use crate::api::{Ctx, Effect, Params};
use pt_core::Puck;

pub const FILTER_KINDS: [&str; 6] = ["SVF Tiefpass", "SVF Hochpass", "SVF Bandpass", "Leiter Tiefpass", "Leiter Hochpass", "Leiter Bandpass"];
/// Additional filter kinds (`ex.fkind` 1…5), names in this order
pub const EXTRA_KINDS: [&str; 5] = ["Kerbe", "Spitze", "Kamm (+)", "Kamm (−)", "Tiefpass 24 dB"];
pub fn filter_kind(c: f32) -> usize {
    const B: [f32; 5] = [0.18, 0.34, 0.50, 0.67, 0.84];
    B.iter().position(|&b| c < b).unwrap_or(5)
}

/// Linear TPT ladder filter with saturation at the input (stable up to feedback 3.95)
#[derive(Debug, Clone, Copy, Default)]
struct Ladder { s: [f32; 4], y: [f32; 4] }
impl Ladder {
    /// returns (LP, HP, BP)
    #[inline]
    fn process(&mut self, x: f32, gg: f32, k: f32) -> (f32, f32, f32) {
        let g2 = gg * gg;
        let g4 = g2 * g2;
        let om = 1.0 - gg;
        // share of the states at the output of the 4th stage
        let sx = gg * g2 * om * self.s[0] + g2 * om * self.s[1] + gg * om * self.s[2] + om * self.s[3];
        let y4 = (g4 * x + sx) / (1.0 + k * g4);
        let u = tanh_s(x - k * y4);
        let mut inp = u;
        for i in 0..4 {
            let v = (inp - self.s[i]) * gg;
            let y = v + self.s[i];
            self.s[i] = flush(y + v);
            self.y[i] = y;
            inp = y;
        }
        let (y1, y2, y3, y4) = (self.y[0], self.y[1], self.y[2], self.y[3]);
        let lp = y4 * (1.0 + 0.45 * k);
        let hp = u - 4.0 * y1 + 6.0 * y2 - 4.0 * y3 + y4;
        let bp = (y2 - y4) * 2.0;
        (lp, hp, bp)
    }
}

#[inline] fn comb_on_kind(k: usize) -> bool { matches!(k, 8 | 9) }

pub struct Filter {
    sr: f32,
    svf: [Svf; 2],
    svf2: [Svf; 2],
    comb: [Delay; 2],
    lad: [Ladder; 2],
    ln_fc: Smooth,
    res: Smooth,
    kind: usize,
    prev: usize,
    fade: f32,
    fade_inc: f32,
    moving: bool,
    first: bool,
    tail: f32,
}
impl Filter {
    pub fn new(sr: f32) -> Self {
        Filter { sr, svf: [Svf::default(); 2], svf2: [Svf::default(); 2], comb: [Delay::new((sr / 60.0) as usize + 8), Delay::new((sr / 60.0) as usize + 8)], lad: [Ladder::default(); 2], ln_fc: Smooth::new(1000f32.ln(), 0.015, sr), res: Smooth::new(0.25, 0.015, sr),
            kind: 0, prev: 0, fade: 1.0, fade_inc: 1.0 / (0.008 * sr), moving: true, first: true, tail: 0.0 }
    }
    #[inline]
    fn pick_out(kind: usize, s: SvfOut, r2: f32, l: (f32, f32, f32), x: f32, s2: f32, comb: f32) -> f32 {
        match kind { 0 => s.lp, 1 => s.hp, 2 => s.bp * r2, 3 => l.0, 4 => l.1, 5 => l.2,
            6 => x - s.bp * r2,
            7 => s.lp - s.hp,
            8 | 9 => comb,
            _ => s2 }
    }
}
impl Effect for Filter {
    fn process(&mut self, _ctx: &Ctx, puck: &Puck, p: &Params, l: &mut [f32], r: &mut [f32]) {
        let P { a, b, c } = prm(p);
        let n = frames(l, r);
        sanitize_in(l, r);
        let fk = ex_i(puck, "fkind", 0).clamp(0, EXTRA_KINDS.len() as i32) as usize;
        let kind = if fk > 0 { 5 + fk } else { filter_kind(c) };
        let fc_t = exp_map(a, 80.0, 14000.0);
        if self.first { self.ln_fc.jump(fc_t.ln()); self.res.jump(b); self.kind = kind; self.prev = kind; self.first = false; }
        self.ln_fc.set(fc_t.ln());
        self.res.set(b);
        if kind != self.kind { self.prev = self.kind; self.kind = kind; self.fade = 0.0; }
        let mut comb_d = 100.0f32; let mut comb_g = 0.0f32;
        let mut g = 0.0f32; let mut gg = 0.0f32; let mut kfb = 0.0f32; let mut r2 = 1.0f32;
        let mut coef_dirty = true;
        for i in 0..n {
            let moving = !(self.ln_fc.is_settled() && self.res.is_settled());
            if moving || self.moving || coef_dirty {
                let fc = self.ln_fc.tick().exp();
                let bb = self.res.tick();
                let q = 0.75 * 10f32.powf(bb * bb * 16.0 / 20.0);
                for ch in 0..2 { self.svf[ch].set(fc, q, self.sr); }
                g = (PI * fc.min(self.sr * 0.45) / self.sr).tan();
                gg = g / (1.0 + g);
                kfb = 3.95 * bb.powf(1.5);
                r2 = 1.0 / q;
                for ch in 0..2 { self.svf2[ch].set(fc, 0.707, self.sr); }
                comb_d = (self.sr / fc).clamp(2.0, (self.sr / 60.0).max(4.0));
                comb_g = 0.15 + 0.77 * bb;
                self.tail = (6.9 * q / (PI * fc)).min(3.0);
                coef_dirty = false;
            }
            self.moving = moving;
            let fading = self.fade < 1.0;
            let ladder_on = (3..=5).contains(&self.kind) || (fading && (3..=5).contains(&self.prev));
            let comb_on = matches!(self.kind, 8 | 9) || (fading && matches!(self.prev, 8 | 9));
            let two_on = self.kind == 10 || (fading && self.prev == 10);
            let mut outs = [0.0f32; 2];
            for ch in 0..2 {
                let x = if ch == 0 { l[i] } else { r[i] };
                let s = self.svf[ch].process(x);
                let ld = if ladder_on { self.lad[ch].process(x, gg, kfb) } else { self.lad[ch] = Ladder::default(); (0.0, 0.0, 0.0) };
                // Comb: y = x + g·y[n−d] (feedback ±), level compensated so that the peaks do not exceed ≈ +10 dB
                let comb = if comb_on {
                    let sg = if self.kind == 9 || (!comb_on_kind(self.kind) && self.prev == 9) { -comb_g } else { comb_g };
                    let y = tanh_s(x + sg * self.comb[ch].read_fb(comb_d));
                    self.comb[ch].push(y);
                    y * (1.0 - 0.8 * comb_g)
                } else { self.comb[ch].push(0.0); 0.0 };
                let s2 = if two_on { self.svf2[ch].process(s.lp).lp } else { self.svf2[ch].reset(); 0.0 };
                let new = Self::pick_out(self.kind, s, r2, ld, x, s2, comb);
                outs[ch] = if fading { let old = Self::pick_out(self.prev, s, r2, ld, x, s2, comb); old + (new - old) * self.fade } else { new };
            }
            if fading { self.fade = (self.fade + self.fade_inc).min(1.0); }
            l[i] = outs[0]; r[i] = outs[1];
        }
        let _ = g;
        if matches!(self.kind, 8 | 9) { self.tail = self.tail.max(echo_tail(comb_d / self.sr, comb_g)); }
        if guard(l, r, 64.0) { self.reset(); }
    }
    fn reset(&mut self) { for c in 0..2 { self.svf[c].reset(); self.svf2[c].reset(); self.comb[c].clear(); self.lad[c] = Ladder::default(); } self.first = true; }
    fn tail_secs(&self) -> f32 { self.tail }
}
