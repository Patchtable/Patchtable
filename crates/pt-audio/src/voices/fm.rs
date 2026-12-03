//! FM: four-operator FM (phase modulation) with six voices. As in the HTML version, control c chooses the ratio of the
//! main modulator (FM_RATIOS 0.5 · 1 · 1.5 · 2 · 3 · 4 · 5 · 7) and at the same time an algorithm with operator ratios:
//! sub bass, electric piano, organ, flute, bell, marimba, metal, glass. b = index (modulation depth, 0..10), a = root note (sequencer).
//! `ex["var"]` overrides the choice through c. Slide = legato glide, accent = louder and brighter.
use super::util_b::*;
use crate::api::{Ctx, Params};
use pt_core::Puck;

pub const FM_RATIOS: [f32; 8] = [0.5, 1.0, 1.5, 2.0, 3.0, 4.0, 5.0, 7.0];
pub const VARIANTS: [&str; 14] = ["Sub-Bass (1:0,5)", "E-Piano (1:1)", "Orgel (1:1,5)", "Flöte (1:2)", "Glocke (1:3)", "Marimba (1:4)", "Metall (1:5)", "Glas/Gong (1:7)",
    "DX-Bass (1:1)", "Wurli (Rohrblatt-Piano)", "Brass (Blech)", "Bell-Pad (weich)", "Clav (funky)", "Slap-Bass (FM)"];
const NV: usize = 6;
const CI: u32 = 8;
/// band limiting of the operators (fraction of the sample rate): full strength up to BL_LO, silent from BL_HI
const BL_LO: f32 = 0.36;
const BL_HI: f32 = 0.45;

/// description of an algorithm. Frequency of operator i = f · (ratio[i] + rmul[i] · R); m[i][j] = index with which operator j modulates operator i (j > i)
struct Preset {
    ratio: [f32; 4], rmul: [f32; 4], m: [[f32; 4]; 4], out: [f32; 4], pan: [f32; 4],
    fb_op: usize, fb: f32,
    /// time (s) in which the operator falls to 8 % (0 = constant); carriers sound through the main curve
    dec: [f32; 4],
    /// factor on the sound duration (bells ring longer)
    ring: f32,
    /// detune of the second carriers in cents
    det: f32,
    /// ratio R of the main modulator (operators with `rmul` > 0 run at `ratio + rmul · R`); the original eight = `FM_RATIOS[i]`
    r: f32,
    /// default rise (s) and sustain level of the envelope (without the puck's own envelope); the original eight: 3 ms and 0
    att: f32, sus: f32,
    /// control c (remainder) scales the decay times of the operators (appended variants only): 0.5 + c
    cdec: bool,
    /// detune of the second carrier (`det`) also applies to its modulator (operator 3), so that the pair stays in a fixed ratio and does not slowly beat
    dtb: bool,
}
const P: [Preset; 14] = [
    // 0 sub bass: carrier 1:1 with modulator 0.5×; second stack one octave lower
    Preset { ratio: [1.0, 0.0, 0.5, 1.0], rmul: [0.0, 1.0, 0.0, 0.0], m: [[0.0, 1.0, 0.0, 0.0], [0.0; 4], [0.0, 0.0, 0.0, 0.6], [0.0; 4]], out: [0.8, 0.0, 0.55, 0.0], pan: [0.0, 0.0, 0.0, 0.0], fb_op: 1, fb: 0.35, dec: [0.0, 0.35, 0.0, 0.25], ring: 0.8, det: 0.0, r: 0.5, att: 0.003, sus: 0.0, cdec: false, dtb: false },
    // 1 electric piano: stack 1:1 (index falls slowly) + tine 1:14 with a short attack
    Preset { ratio: [1.0, 0.0, 1.0, 14.0], rmul: [0.0, 1.0, 0.0, 0.0], m: [[0.0, 1.0, 0.0, 0.0], [0.0; 4], [0.0, 0.0, 0.0, 1.3], [0.0; 4]], out: [0.62, 0.0, 0.32, 0.0], pan: [-0.15, 0.0, 0.25, 0.0], fb_op: 1, fb: 0.0, dec: [0.0, 1.3, 0.0, 0.07], ring: 1.2, det: 2.0, r: 1.0, att: 0.003, sus: 0.0, cdec: false, dtb: false },
    // 2 organ/hollow: main modulator 1.5 plus second stack 2:3
    Preset { ratio: [1.0, 0.0, 2.0, 3.0], rmul: [0.0, 1.0, 0.0, 0.0], m: [[0.0, 0.8, 0.0, 0.0], [0.0; 4], [0.0, 0.0, 0.0, 0.5], [0.0; 4]], out: [0.7, 0.0, 0.35, 0.0], pan: [0.0, 0.0, 0.2, 0.0], fb_op: 1, fb: 0.2, dec: [0.0, 1.0, 0.0, 1.0], ring: 1.0, det: 0.0, r: 1.5, att: 0.003, sus: 0.0, cdec: false, dtb: false },
    // 3 flute/clarinet: feedback on the carrier, modulator 1:2 and an odd overtone
    Preset { ratio: [1.0, 0.0, 3.0, 1.0], rmul: [0.0, 1.0, 0.0, 0.0], m: [[0.0, 0.7, 0.0, 0.0], [0.0; 4], [0.0, 0.0, 0.0, 0.3], [0.0; 4]], out: [0.7, 0.0, 0.18, 0.0], pan: [0.0, 0.0, 0.0, 0.0], fb_op: 0, fb: 0.25, dec: [0.0, 0.8, 0.0, 0.8], ring: 1.0, det: 0.0, r: 2.0, att: 0.003, sus: 0.0, cdec: false, dtb: false },
    // 4 bell: classic 1:3.5 + inharmonic second carrier
    Preset { ratio: [1.0, 0.5, 2.756, 1.414], rmul: [0.0, 1.0, 0.0, 0.0], m: [[0.0, 1.0, 0.0, 0.0], [0.0; 4], [0.0, 0.0, 0.0, 0.8], [0.0; 4]], out: [0.6, 0.0, 0.3, 0.0], pan: [-0.2, 0.0, 0.2, 0.0], fb_op: 1, fb: 0.0, dec: [0.0, 0.9, 0.0, 0.5], ring: 3.0, det: 0.0, r: 3.0, att: 0.003, sus: 0.0, cdec: false, dtb: false },
    // 5 marimba/vibraphone: short index attack, fast overtone 4:1
    Preset { ratio: [1.0, 0.0, 0.0, 1.0], rmul: [0.0, 1.0, 1.0, 0.0], m: [[0.0, 1.2, 0.0, 0.0], [0.0; 4], [0.0, 0.0, 0.0, 0.5], [0.0; 4]], out: [0.7, 0.0, 0.28, 0.0], pan: [0.0, 0.0, 0.15, 0.0], fb_op: 1, fb: 0.0, dec: [0.0, 0.06, 0.12, 0.08], ring: 1.4, det: 0.0, r: 4.0, att: 0.003, sus: 0.0, cdec: false, dtb: false },
    // 6 metal: main modulator 5:1, second stack inharmonic (1.414 → 2.89), feedback
    Preset { ratio: [1.0, 0.0, 2.89, 1.414], rmul: [0.0, 1.0, 0.0, 0.0], m: [[0.0, 1.5, 0.0, 0.0], [0.0; 4], [0.0, 0.0, 0.0, 1.0], [0.0; 4]], out: [0.55, 0.0, 0.4, 0.0], pan: [-0.2, 0.0, 0.3, 0.0], fb_op: 1, fb: 0.5, dec: [0.0, 1.0, 0.0, 0.8], ring: 1.6, det: 0.0, r: 5.0, att: 0.003, sus: 0.0, cdec: false, dtb: false },
    // 7 glass/gong: modulator 7:1 on the carrier plus 2.756×/5.4× on a second carrier that also modulates the first
    Preset { ratio: [1.0, 0.0, 2.756, 5.4], rmul: [0.0, 1.0, 0.0, 0.0], m: [[0.0, 0.7, 0.45, 0.0], [0.0; 4], [0.0, 0.0, 0.0, 0.6], [0.0; 4]], out: [0.75, 0.0, 0.0, 0.0], pan: [0.0, 0.0, 0.0, 0.0], fb_op: 1, fb: 0.15, dec: [0.0, 1.4, 1.1, 0.9], ring: 2.2, det: 0.0, r: 7.0, att: 0.003, sus: 0.0, cdec: false, dtb: false },
    // ---- appended variants (index ≥ 8, only through ex.var; control c = decay of the operators, 0.5 + c)
    // 8 DX bass: carrier 1:1 with a quickly falling index (thumb strike), second stack one octave lower for the body
    Preset { ratio: [1.0, 0.0, 0.5, 0.5], rmul: [0.0, 1.0, 0.0, 0.0], m: [[0.0, 1.5, 0.0, 0.0], [0.0; 4], [0.0, 0.0, 0.0, 0.7], [0.0; 4]], out: [0.72, 0.0, 0.5, 0.0], pan: [0.0, 0.0, 0.0, 0.0], fb_op: 1, fb: 0.3, dec: [0.0, 0.16, 0.0, 0.1], ring: 0.7, det: 0.0, r: 1.0, att: 0.002, sus: 0.0, cdec: true, dtb: true },
    // 9 Wurli: carrier 1:1, modulator 1:1 with feedback (reed bite), second stack 2:2 with a short "bark"
    Preset { ratio: [1.0, 0.0, 2.0, 2.0], rmul: [0.0, 1.0, 0.0, 0.0], m: [[0.0, 0.9, 0.0, 0.0], [0.0; 4], [0.0, 0.0, 0.0, 1.1], [0.0; 4]], out: [0.62, 0.0, 0.3, 0.0], pan: [-0.2, 0.0, 0.2, 0.0], fb_op: 1, fb: 0.4, dec: [0.0, 0.7, 0.0, 0.1], ring: 1.1, det: 3.0, r: 1.0, att: 0.003, sus: 0.0, cdec: true, dtb: true },
    // 10 brass: modulator 1:1, second carrier slightly detuned (chorus), high index with slow decay, sustain level
    Preset { ratio: [1.0, 0.0, 1.0, 1.0], rmul: [0.0, 1.0, 0.0, 0.0], m: [[0.0, 1.1, 0.0, 0.0], [0.0; 4], [0.0, 0.0, 0.0, 0.8], [0.0; 4]], out: [0.36, 0.0, 0.25, 0.0], pan: [-0.25, 0.0, 0.25, 0.0], fb_op: 1, fb: 0.2, dec: [0.0, 0.7, 0.0, 0.7], ring: 1.0, det: 6.0, r: 1.0, att: 0.035, sus: 0.7, cdec: true, dtb: true },
    // 11 bell pad: soft bell partials (1:3.5 and 2:2) with a long rise, very slowly falling index
    Preset { ratio: [1.0, 3.5, 2.0, 2.0], rmul: [0.0, 0.0, 0.0, 0.0], m: [[0.0, 0.8, 0.0, 0.0], [0.0; 4], [0.0, 0.0, 0.0, 0.5], [0.0; 4]], out: [0.58, 0.0, 0.36, 0.0], pan: [-0.3, 0.0, 0.3, 0.0], fb_op: 1, fb: 0.0, dec: [0.0, 2.8, 0.0, 2.2], ring: 2.0, det: 5.0, r: 3.5, att: 0.22, sus: 0.6, cdec: true, dtb: true },
    // 12 clav: modulator 1:3 with strong feedback, index falls very fast → "pick", short decay
    Preset { ratio: [1.0, 0.0, 1.0, 3.0], rmul: [0.0, 1.0, 0.0, 0.0], m: [[0.0, 1.5, 0.0, 0.0], [0.0; 4], [0.0, 0.0, 0.0, 1.0], [0.0; 4]], out: [0.66, 0.0, 0.26, 0.0], pan: [0.0, 0.0, 0.15, 0.0], fb_op: 1, fb: 0.55, dec: [0.0, 0.1, 0.0, 0.05], ring: 0.5, det: 0.0, r: 3.0, att: 0.002, sus: 0.0, cdec: true, dtb: true },
    // 13 slap bass: body 1:1 with falling index plus "pop" (2:5, very short) and a short high part
    Preset { ratio: [1.0, 0.0, 2.0, 5.0], rmul: [0.0, 1.0, 0.0, 0.0], m: [[0.0, 1.2, 0.0, 0.0], [0.0; 4], [0.0, 0.0, 0.0, 1.8], [0.0; 4]], out: [0.7, 0.0, 0.3, 0.0], pan: [0.0, 0.0, 0.0, 0.0], fb_op: 1, fb: 0.15, dec: [0.0, 0.28, 0.1, 0.03], ring: 0.65, det: 0.0, r: 1.0, att: 0.002, sus: 0.0, cdec: true, dtb: true },
];

#[derive(Clone)]
struct FVoice {
    ctl: Ctl, amp: Adsr, gl: Glide,
    ph: [f32; 4], e: [f32; 4], d: [f32; 4], fbp: f32,
    p: usize, vel: f32, acc: bool, since_off: i64,
    fr: [f32; 4], cc: u32, ks: f32,
    /// ratio of the main modulator of this voice (from the variant at the strike; a variant changed later does not detune sounding notes)
    rr: f32,
    /// damping of the feedback at high notes (appended variants only: feedback produces overtones without a band limit)
    fbs: f32,
    /// band limiting (control rate): output weight per operator and largest permitted index per modulation path
    wo: [f32; 4], bmax: [[f32; 4]; 4],
}
impl FVoice {
    fn new() -> Self { FVoice { ctl: Ctl::new(), amp: Adsr::new(), gl: Glide::new(60.0), ph: [0.0; 4], e: [1.0; 4], d: [1.0; 4], fbp: 0.0, p: 1, vel: 1.0, acc: false, since_off: 0, fr: [0.0; 4], cc: 0, ks: 1.0, rr: 1.0, fbs: 1.0, wo: [1.0; 4], bmax: [[1e9; 4]; 4] } }
}
pub struct Fm { sr: f32, v: Vec<FVoice>, last: usize, age: u64, bend: ModBus }
impl Fm { pub fn new(sr: f32) -> Self { Fm { sr, v: (0..NV).map(|_| FVoice::new()).collect(), last: 0, age: 0, bend: ModBus::new() } } }

impl Synth for Fm {
    fn note_on(&mut self, _ctx: &Ctx, puck: &Puck, p: &Params, ev: &Ev) {
        let sr = self.sr;
        let (pi, rest) = variant_l(puck, p.c, super::legacy_variants::FM, VARIANTS.len());
        let pr = &P[pi];
        // appended variants: c lengthens/shortens the decay of the operators (0.5 … 1.5 ×)
        let dscale = if pr.cdec { 0.5 + rest } else { 1.0 };
        let gate_s = ev.gate.map(|g| g as f32 / sr).unwrap_or(0.5);
        let ts = (gate_s * 4.0 / 0.5).clamp(0.7, 3.0); // longer hold time → longer index course
        let decay = (0.4 * pr.ring).max(gate_s * 4.0 * pr.ring.min(1.5));
        let times = env_times(puck, EnvTimes::new(pr.att, decay, pr.sus, 0.18 * pr.ring.min(2.0)), 1.0);
        self.age += 1;
        let gain = ev.vel * if ev.accent { ACCENT_GAIN } else { 1.0 };
        let c = self.last;
        let can_slide = ev.slide && self.v[c].ctl.active && !self.v[c].amp.idle() && (!self.v[c].ctl.released || self.v[c].since_off < (0.06 * sr) as i64);
        if can_slide {
            let v = &mut self.v[c];
            v.gl.tgt = ev.note; v.gl.a = coef(0.03, sr);
            v.ctl.start(ev.note, ev.gate, self.age);
            v.vel = gain; v.acc = ev.accent;
            let mut t = times; t.a = 0.008; v.amp.trigger(&t, sr);
            return;
        }
        let n = pick_voice(NV, |i| (self.v[i].ctl.active, self.v[i].ctl.released, self.v[i].ctl.age));
        let v = &mut self.v[n];
        if v.ctl.active && !v.amp.idle() { v.amp.kill(0.003, sr); }
        v.p = pi; v.rr = pr.r;
        v.vel = gain; v.acc = ev.accent;
        v.ctl.start(ev.note, ev.gate, self.age);
        v.gl.jump(ev.note); v.gl.a = coef(0.03, sr);
        v.since_off = 0; v.cc = 0; v.fbp = 0.0;
        for i in 0..4 {
            v.ph[i] = 0.0;
            v.e[i] = 1.0;
            v.d[i] = if pr.dec[i] > 0.0 { 0.08f32.powf(1.0 / (pr.dec[i] * dscale * ts * sr)) } else { 1.0 };
        }
        v.amp.reset();
        v.amp.trigger(&times, sr);
        self.last = n;
    }
    fn note_off(&mut self, ev: &Ev) {
        let m = ev.note.round() as i32;
        for v in self.v.iter_mut() { if v.ctl.active && !v.ctl.released && v.ctl.midi_note == m && v.ctl.off() { v.amp.release(); } }
    }
    fn render(&mut self, _ctx: &Ctx, _puck: &Puck, p: &Params, l: &mut [f32], r: &mut [f32]) {
        let sr = self.sr;
        let n = l.len().min(r.len());
        for i in 0..n {
            let (mut yl, mut yr) = (0.0f32, 0.0f32);
            for v in self.v.iter_mut() {
                if !v.ctl.active { continue; }
                let pr = &P[v.p];
                if v.cc == 0 {
                    let note = v.gl.tick_n(CI) + self.bend.semis(v.ctl.note);
                    let f = midi_hz(note);
                    v.ks = (440.0 / f).powf(0.4).clamp(0.45, 1.6).min(1.0) ;
                    for k in 0..4 {
                        let mut fk = f * (pr.ratio[k] + pr.rmul[k] * v.rr);
                        if (k == 2 || (k == 3 && pr.dtb)) && pr.det != 0.0 { fk *= (pr.det / 1200.0).exp2(); }
                        v.fr[k] = fk / sr;
                    }
                    // band limiting (QA A3): operators above 0.45·sr no longer sound (softly faded out), and the index of each
                    // modulation path is limited so that the sidebands (fk + (β+2)·fj, from this order the Bessel parts are small) stay below 0.45·sr → no mirror lines
                    for k in 0..4 {
                        v.wo[k] = if v.fr[k] <= BL_LO { 1.0 } else if v.fr[k] >= BL_HI { 0.0 } else { (BL_HI - v.fr[k]) / (BL_HI - BL_LO) };
                        for j in (k + 1)..4 {
                            v.bmax[k][j] = if pr.m[k][j] == 0.0 || v.fr[j] <= 1e-6 { 1e9 } else { ((0.45 - v.fr[k]) / v.fr[j] - 2.0).max(0.0) };
                        }
                    }
                    v.fbs = if pr.cdec { (1.0 - v.fr[pr.fb_op] / 0.12).clamp(0.0, 1.0) } else { 1.0 };
                    v.cc = CI;
                }
                v.cc -= 1;
                if v.ctl.tick_gate() { v.amp.release(); }
                if v.ctl.released { v.since_off += 1; }
                let a = v.amp.tick();
                if v.amp.idle() { v.ctl.active = false; continue; }
                let mut y = [0.0f32; 4];
                // index follows p.b live (modulation), acts on all modulation paths
                let idx = p.b * 10.0 * (0.65 + 0.35 * v.vel.min(1.0)) * if v.acc { 1.2 } else { 1.0 } * v.ks;
                for k in (0..4).rev() {
                    let mut pm = 0.0;
                    for j in (k + 1)..4 {
                        let m = pr.m[k][j];
                        if m == 0.0 { continue; }
                        let beta = idx * m;
                        let sc = if beta > v.bmax[k][j] { v.bmax[k][j] / beta } else { 1.0 };
                        pm += m * y[j] * sc;
                    }
                    pm *= idx;
                    if k == pr.fb_op { pm += pr.fb * v.fbs * v.fbp; }
                    let s = (TAU * v.ph[k] + pm).sin();
                    if k == pr.fb_op { v.fbp = s; }
                    v.ph[k] += v.fr[k]; if v.ph[k] >= 1.0 { v.ph[k] -= 1.0; }
                    y[k] = s * v.e[k] * v.wo[k];
                    v.e[k] *= v.d[k];
                }
                let g = a * v.vel * 0.6;
                for k in 0..4 {
                    if pr.out[k] != 0.0 {
                        let (gl, gr) = pan_gains(pr.pan[k]);
                        yl += y[k] * pr.out[k] * g * gl * 1.4; yr += y[k] * pr.out[k] * g * gr * 1.4;
                    }
                }
            }
            l[i] += soft_limit(yl); r[i] += soft_limit(yr);
        }
    }
    fn silence(&mut self) { for v in self.v.iter_mut() { v.ctl.active = false; v.amp.reset(); } }
    fn active(&self) -> bool { self.v.iter().any(|v| v.ctl.active) }
    fn bus(&mut self) -> Option<&mut ModBus> { Some(&mut self.bend) }
}
pub fn create(sr: f32) -> Box<dyn crate::api::Source> { Box::new(Driver::new(Fm::new(sr), sr)) }
