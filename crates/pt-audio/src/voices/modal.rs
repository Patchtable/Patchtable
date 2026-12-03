//! MODAL: modal synthesis, eight voices. Each hit excites up to eight damped partials (complex phasors, precisely tuned,
//! each partial with its own decay time) plus a short mallet transient. Eight materials via c: marimba, vibraphone (with tremolo),
//! bell, glass (twin partials, beating), tube (chime), steel drum, gong, xylophone. b = decay time (0.15…4 s).
//! The remainder of c within the material controls the character (vibraphone: tremolo depth, glass: beating, gong: density …).
use super::util_b::*;
use crate::api::{Ctx, Params};
use pt_core::Puck;

pub const VARIANTS: [&str; 14] = ["Marimba", "Vibraphon", "Glocke", "Glas", "Röhre (Chime)", "Steeldrum", "Gong", "Xylophon",
    "Röhrenglocken", "Spieluhr", "Klangschale", "Gamelan (Saron)", "Triangel", "Handpan"];
const NV: usize = 8;
const NM: usize = 8;

/// `lv`: level factor of the material (the original eight: 1.0)
struct Mat { r: &'static [f32], g: &'static [f32], d: &'static [f32], twin: f32, click: f32, tmul: f32, trem: f32, lv: f32 }
const MATS: [Mat; 14] = [
    Mat { r: &[1.0, 3.93, 9.18, 15.5], g: &[1.0, 0.45, 0.16, 0.06], d: &[1.0, 0.35, 0.15, 0.08], twin: 0.0, click: 0.5, tmul: 0.55, trem: 0.0, lv: 1.0 },
    Mat { r: &[1.0, 3.99, 9.38, 15.9], g: &[1.0, 0.40, 0.18, 0.07], d: &[1.0, 0.55, 0.30, 0.12], twin: 0.0, click: 0.2, tmul: 1.3, trem: 1.0, lv: 1.0 },
    Mat { r: &[1.0, 2.76, 5.4, 8.93, 13.34], g: &[1.0, 0.7, 0.5, 0.35, 0.25], d: &[1.0, 0.5, 0.33, 0.25, 0.2], twin: 0.002, click: 0.25, tmul: 1.4, trem: 0.0, lv: 1.0 },
    Mat { r: &[1.0, 2.32, 4.25, 6.63], g: &[1.0, 0.6, 0.4, 0.25], d: &[1.0, 0.5, 0.33, 0.25], twin: 0.0035, click: 0.1, tmul: 1.2, trem: 0.0, lv: 1.0 },
    Mat { r: &[1.0, 2.76, 5.4, 8.93], g: &[1.0, 0.7, 0.45, 0.25], d: &[1.0, 0.6, 0.4, 0.25], twin: 0.0, click: 0.35, tmul: 1.0, trem: 0.0, lv: 1.0 },
    Mat { r: &[1.0, 2.01, 3.02, 4.2], g: &[1.0, 0.7, 0.4, 0.2], d: &[1.0, 0.8, 0.5, 0.3], twin: 0.004, click: 0.4, tmul: 0.8, trem: 0.0, lv: 1.0 },
    Mat { r: &[1.0, 1.47, 2.09, 2.56, 3.45, 4.12], g: &[1.0, 0.6, 0.5, 0.4, 0.3, 0.2], d: &[1.0, 0.9, 0.8, 0.7, 0.6, 0.5], twin: 0.0, click: 0.2, tmul: 1.8, trem: 0.0, lv: 1.0 },
    Mat { r: &[1.0, 3.0, 6.0, 10.0], g: &[1.0, 0.5, 0.25, 0.12], d: &[1.0, 0.3, 0.15, 0.08], twin: 0.0, click: 0.9, tmul: 0.35, trem: 0.0, lv: 1.0 },
    // ---- appended materials (index >= 8, only via ex.var; the remainder of c acts as with the others: beating or stereo width)
    // 8 tubular bells: modes 4–6 of a free tube (≈ 2 : 3 : 4.2 above the strike tone) plus the low modes 0.62 and 1.21; long, hard strike
    Mat { r: &[0.617, 1.0, 1.21, 2.0, 2.99, 4.17], g: &[0.3, 1.0, 0.35, 0.7, 0.5, 0.3], d: &[1.0, 1.0, 0.8, 0.55, 0.4, 0.3], twin: 0.0, click: 0.55, tmul: 2.2, trem: 0.0, lv: 1.0 },
    // 9 music box: comb tine (cantilevered bar 1 : 6.27 : 17.55), short and bright
    Mat { r: &[1.0, 6.27, 17.55], g: &[1.0, 0.5, 0.18], d: &[1.0, 0.25, 0.1], twin: 0.0, click: 0.6, tmul: 0.75, trem: 0.0, lv: 1.0 },
    // 10 singing bowl: 1 : 2.71 : 5.12 : 8.34, pronounced beating of the twins, very long, soft strike
    Mat { r: &[1.0, 2.71, 5.12, 8.34], g: &[1.0, 0.55, 0.3, 0.14], d: &[1.0, 0.75, 0.5, 0.35], twin: 0.0055, click: 0.05, tmul: 3.0, trem: 0.0, lv: 1.0 },
    // 11 gamelan (saron): metallophone bar with paired, slightly detuned plates (ombak beating)
    Mat { r: &[1.0, 2.35, 4.4, 6.9], g: &[1.0, 0.45, 0.25, 0.12], d: &[1.0, 0.6, 0.4, 0.25], twin: 0.0065, click: 0.35, tmul: 1.6, trem: 0.0, lv: 1.0 },
    // 12 triangle: dense, high inharmonicity (cluster around 2.2·), short bright strike, medium-length sound
    Mat { r: &[1.0, 1.6, 2.14, 2.3, 2.65, 2.92, 3.4], g: &[1.0, 0.7, 0.8, 0.6, 0.5, 0.45, 0.35], d: &[1.0, 0.9, 0.8, 0.7, 0.6, 0.55, 0.4], twin: 0.0, click: 0.7, tmul: 1.2, trem: 0.0, lv: 1.0 },
    // 13 handpan: fundamental, octave and twelfth (1 : 2 : 3), slightly detuned, soft "thump"
    Mat { r: &[1.0, 2.0, 3.0, 4.02], g: &[1.0, 0.6, 0.22, 0.1], d: &[1.0, 0.65, 0.4, 0.2], twin: 0.0015, click: 0.3, tmul: 1.0, trem: 0.0, lv: 1.0 },
];

#[derive(Clone, Copy, Default)]
struct Mode { re: f32, im: f32, cr: f32, ci: f32, a: f32, pl: f32, pr: f32, w: f32, rr: f32 }
#[derive(Clone)]
struct MVoice {
    m: [Mode; NM], nm: usize, active: bool, age: u64, life: i64, click: f32, click_d: f32, click_gain: f32, nz: Lp1, rng: Rng,
    trem: Ph, trem_d: f32, trem_rate: f32, vel: f32, note: f32,
    /// current bend factor (phasors are recomputed on change)
    rat: f32,
}
impl MVoice {
    fn new() -> Self { MVoice { m: [Mode::default(); NM], nm: 0, active: false, age: 0, life: 0, click: 0.0, click_d: 0.99, click_gain: 0.0, nz: Lp1::default(), rng: Rng::new(7), trem: Ph(0.0), trem_d: 0.0, trem_rate: 0.0, vel: 1.0, note: 0.0, rat: 1.0 } }
}
pub struct Modal { sr: f32, v: Vec<MVoice>, age: u64, bend: ModBus }
impl Modal { pub fn new(sr: f32) -> Self { Modal { sr, v: (0..NV).map(|_| MVoice::new()).collect(), age: 0, bend: ModBus::new() } } }
impl Synth for Modal {
    fn note_on(&mut self, _ctx: &Ctx, puck: &Puck, p: &Params, ev: &Ev) {
        let sr = self.sr;
        let (mi, frac) = variant_l(puck, p.c, super::legacy_variants::MODAL, VARIANTS.len());
        let mat = &MATS[mi];
        self.age += 1;
        let f0 = midi_hz(ev.note);
        let vel = ev.vel * if ev.accent { ACCENT_GAIN } else { 1.0 };
        let t = exp_map(p.b, 0.15, 4.0) * mat.tmul * (261.6 / f0).powf(0.25).clamp(0.5, 1.5);
        let n = pick_voice(NV, |i| (self.v[i].active, false, self.v[i].age));
        let v = &mut self.v[n];
        v.age = self.age; v.vel = vel; v.note = ev.note;
        // build up partials (twins for glass/bell/steel drum: slightly detuned pair → beating)
        let twin = mat.twin * (0.4 + 1.2 * frac);
        let mut nm = 0;
        let mut sum = 0.0;
        let bright = 0.45 + 0.55 * ev.vel.min(1.0) + if ev.accent { 0.2 } else { 0.0 };
        let mut tmax = 0.0f32;
        for (k, (&r, &g)) in mat.r.iter().zip(mat.g.iter()).enumerate() {
            let reps = if twin > 0.0 { 2 } else { 1 };
            for tw in 0..reps {
                if nm >= NM { break; }
                let f = f0 * r * (1.0 + if tw == 1 { twin } else { 0.0 });
                if f > 0.45 * sr { continue; }
                let tk = (t * mat.d[k]).max(0.02);
                tmax = tmax.max(tk);
                let rr = (-6.9078 / (tk * sr)).exp();
                let w = TAU * f / sr;
                // fade out partials between 0.36 and 0.45·sr softly (QA A3: line near Nyquist at the highest notes)
                let fade = ((0.45 - f / sr) / 0.09).clamp(0.0, 1.0);
                let a = g * bright.powf(k as f32 * 0.6) * if reps == 2 { 0.6 } else { 1.0 } * fade;
                let pan = if (k + tw) % 2 == 0 { -1.0 } else { 1.0 } * (0.1 + 0.4 * frac) * (k as f32 / 3.0).min(1.0) + 0.25 * ((self.age as f32) * 2.399963).sin();
                let (pl, pr) = pan_gains(pan);
                v.m[nm] = Mode { re: 1.0, im: 0.0, cr: rr * w.cos(), ci: rr * w.sin(), a, pl, pr, w, rr };
                sum += a;
                nm += 1;
            }
        }
        let sc = 0.85 * mat.lv / sum.max(1e-3);
        for k in 0..nm { v.m[k].a *= sc; }
        v.nm = nm;
        v.rat = 1.0;
        v.life = ((tmax * 1.25 + 0.05) * sr) as i64;
        // mallet transient
        v.click = 1.0;
        v.click_d = (-1.0 / ((0.002 + 0.004 * (1.0 - mat.click)) * sr)).exp();
        v.click_gain = 0.22 * mat.click * (0.4 + 0.6 * ev.vel.min(1.0));
        v.nz.set_cut((f0 * 6.0).clamp(1500.0, 9000.0), sr);
        v.nz.z = 0.0;
        v.rng = Rng::new(self.age as u32 * 2654435 + ev.note as u32);
        v.trem = Ph(0.0);
        v.trem_d = if mat.trem > 0.0 { 0.12 + 0.35 * frac } else { 0.0 };
        v.trem_rate = 4.2 + 3.0 * frac;
        v.active = true;
    }
    fn note_off(&mut self, _ev: &Ev) {}
    fn render(&mut self, _ctx: &Ctx, _puck: &Puck, _p: &Params, l: &mut [f32], r: &mut [f32]) {
        let n = l.len().min(r.len());
        let sr = self.sr;
        // pitch bend: recompute phasor steps (state is kept, so phase-continuous)
        for v in self.v.iter_mut().filter(|v| v.active) {
            let ratio = self.bend.ratio(v.note);
            if ratio != v.rat {
                v.rat = ratio;
                for m in v.m[..v.nm].iter_mut() {
                    let w = (m.w * ratio).clamp(0.0, 0.45 * TAU);
                    m.cr = m.rr * w.cos(); m.ci = m.rr * w.sin();
                }
            }
        }
        for i in 0..n {
            let (mut yl, mut yr) = (0.0f32, 0.0f32);
            for v in self.v.iter_mut() {
                if !v.active { continue; }
                let mut tr = 1.0;
                if v.trem_d > 0.0 { v.trem.0 = (v.trem.0 + v.trem_rate / sr).fract(); tr = 1.0 - v.trem_d * 0.5 * (1.0 - (TAU * v.trem.0).cos()); }
                for k in 0..v.nm {
                    let m = &mut v.m[k];
                    let nr = m.re * m.cr - m.im * m.ci;
                    let ni = m.re * m.ci + m.im * m.cr;
                    m.re = nr; m.im = ni;
                    let o = ni * m.a * tr;
                    yl += o * m.pl * v.vel; yr += o * m.pr * v.vel;
                }
                if v.click > 1e-3 {
                    let nz = v.nz.tick(v.rng.bi());
                    let c = (v.rng.bi() - nz * 1.0) * v.click * v.click_gain * v.vel;
                    v.click *= v.click_d;
                    yl += c; yr += c;
                }
                v.life -= 1;
                if v.life <= 0 { v.active = false; }
            }
            l[i] += soft_limit(yl); r[i] += soft_limit(yr);
        }
    }
    fn silence(&mut self) { for v in self.v.iter_mut() { v.active = false; } }
    fn active(&self) -> bool { self.v.iter().any(|v| v.active) }
    fn bus(&mut self) -> Option<&mut ModBus> { Some(&mut self.bend) }
}
pub fn create(sr: f32) -> Box<dyn crate::api::Source> { Box::new(Driver::new(Modal::new(sr), sr)) }
