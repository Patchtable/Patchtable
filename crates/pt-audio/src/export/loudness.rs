//! Loudness per ITU-R BS.1770-4 / EBU R128: K-weighting, momentary (400 ms), short-term (3 s) and integrated loudness
//! (absolute gate −70 LUFS, relative gate −10 LU). Fixed memory size (histogram instead of a block list), so it is also usable on the
//! audio thread. Computed in f64, coefficients for any sample rate derived from the design formulas (as in libebur128).
use std::f64::consts::PI;

#[derive(Debug, Clone, Copy, Default)]
struct Bq { b0: f64, b1: f64, b2: f64, a1: f64, a2: f64, z1: f64, z2: f64 }
impl Bq {
    #[inline]
    fn run(&mut self, x: f64) -> f64 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        y
    }
}
/// K-weighting (stage 1: high-frequency shelf, stage 2: RLB high-pass) for a given sample rate
fn k_filters(sr: f64) -> [Bq; 2] {
    let (f0, g, q) = (1681.974450955533, 3.999843853973347, 0.7071752369554196);
    let k = (PI * f0 / sr).tan();
    let vh = 10f64.powf(g / 20.0);
    let vb = vh.powf(0.4996667741545416);
    let a0 = 1.0 + k / q + k * k;
    let s1 = Bq { b0: (vh + vb * k / q + k * k) / a0, b1: 2.0 * (k * k - vh) / a0, b2: (vh - vb * k / q + k * k) / a0,
        a1: 2.0 * (k * k - 1.0) / a0, a2: (1.0 - k / q + k * k) / a0, z1: 0.0, z2: 0.0 };
    let (f0, q) = (38.13547087602444, 0.5003270373238773);
    let k = (PI * f0 / sr).tan();
    let a0 = 1.0 + k / q + k * k;
    let s2 = Bq { b0: 1.0, b1: -2.0, b2: 1.0, a1: 2.0 * (k * k - 1.0) / a0, a2: (1.0 - k / q + k * k) / a0, z1: 0.0, z2: 0.0 };
    [s1, s2]
}

const BIN: f64 = 0.02; // LU per histogram bin
const LO: f64 = -70.0;
const HI: f64 = 10.0;
const NBIN: usize = ((HI - LO) / BIN) as usize;
#[inline] fn to_lufs(e: f64) -> f64 { if e <= 0.0 { -f64::INFINITY } else { -0.691 + 10.0 * e.log10() } }

/// Loudness meter (stereo). `push` feeds samples; the queries can be called at any time.
#[derive(Clone)]
pub struct Loudness {
    sr: f64,
    f: [[Bq; 2]; 2],
    sub_len: usize,
    sub_pos: usize,
    sub_acc: f64,
    ring: [f64; 30],
    ring_n: usize,
    ring_w: usize,
    counts: Vec<u32>,
    sums: Vec<f64>,
    peak: f32,
}

impl Loudness {
    pub fn new(sr: f32) -> Self {
        let sr = sr as f64;
        let k = k_filters(sr);
        Loudness { sr, f: [k, k], sub_len: (sr / 10.0).round() as usize, sub_pos: 0, sub_acc: 0.0, ring: [0.0; 30], ring_n: 0, ring_w: 0,
            counts: vec![0; NBIN], sums: vec![0.0; NBIN], peak: 0.0 }
    }
    pub fn reset(&mut self) {
        let k = k_filters(self.sr);
        self.f = [k, k];
        self.sub_pos = 0; self.sub_acc = 0.0; self.ring = [0.0; 30]; self.ring_n = 0; self.ring_w = 0;
        for c in self.counts.iter_mut() { *c = 0; }
        for s in self.sums.iter_mut() { *s = 0.0; }
        self.peak = 0.0;
    }
    /// Feed samples (stereo buffers of equal length)
    pub fn push(&mut self, l: &[f32], r: &[f32]) {
        for i in 0..l.len().min(r.len()) {
            let (xl, xr) = (l[i], r[i]);
            self.peak = self.peak.max(xl.abs()).max(xr.abs());
            let mut e = 0.0;
            for (c, x) in [xl as f64, xr as f64].into_iter().enumerate() {
                let t = self.f[c][0].run(x);
                let y = self.f[c][1].run(t);
                e += y * y;
            }
            self.sub_acc += e;
            self.sub_pos += 1;
            if self.sub_pos >= self.sub_len { self.finish_sub(); }
        }
    }
    /// Feed `n` samples of exact silence (without filter computation; the measured value decays as it would with real zeros). The filter states
    /// stay unchanged – only use after longer silence, when they have decayed anyway.
    pub fn push_silence(&mut self, n: usize) {
        let mut left = n;
        while left > 0 {
            let take = (self.sub_len - self.sub_pos).min(left).max(1);
            self.sub_pos += take;
            left -= take.min(left);
            if self.sub_pos >= self.sub_len { self.finish_sub(); }
        }
    }
    fn finish_sub(&mut self) {
        let z = self.sub_acc / self.sub_len as f64;
        self.sub_acc = 0.0; self.sub_pos = 0;
        self.ring[self.ring_w] = z;
        self.ring_w = (self.ring_w + 1) % 30;
        self.ring_n = (self.ring_n + 1).min(30);
        // 400 ms block (4 sub-blocks, 75 % overlap) for integrated loudness
        if self.ring_n >= 4 {
            let e = self.window_energy(4);
            let l = to_lufs(e);
            if (LO..HI).contains(&l) {
                let b = (((l - LO) / BIN) as usize).min(NBIN - 1);
                self.counts[b] += 1;
                self.sums[b] += e;
            }
        }
    }
    fn window_energy(&self, n: usize) -> f64 {
        let mut s = 0.0;
        for k in 0..n { s += self.ring[(self.ring_w + 30 - 1 - k) % 30]; }
        s / n as f64
    }
    /// Momentary loudness (400 ms) in LUFS; −inf without enough data
    pub fn momentary(&self) -> f32 { if self.ring_n < 4 { f32::NEG_INFINITY } else { to_lufs(self.window_energy(4)) as f32 } }
    /// Short-term loudness (3 s); valid earlier if less than 3 s is available (average over what is there)
    pub fn short_term(&self) -> f32 { if self.ring_n == 0 { f32::NEG_INFINITY } else { to_lufs(self.window_energy(self.ring_n.min(30))) as f32 } }
    /// Integrated loudness with gating
    pub fn integrated(&self) -> f32 {
        let (mut n, mut s) = (0u64, 0.0f64);
        for i in 0..NBIN { n += self.counts[i] as u64; s += self.sums[i]; }
        if n == 0 { return f32::NEG_INFINITY; }
        let rel = to_lufs(s / n as f64) - 10.0;
        let (mut n2, mut s2) = (0u64, 0.0f64);
        for i in 0..NBIN {
            let lo = LO + i as f64 * BIN;
            if lo + BIN > rel && self.counts[i] > 0 { n2 += self.counts[i] as u64; s2 += self.sums[i]; }
        }
        if n2 == 0 { f32::NEG_INFINITY } else { to_lufs(s2 / n2 as f64) as f32 }
    }
    /// Highest sample value since the start (sample peak)
    pub fn sample_peak(&self) -> f32 { self.peak }
}

/// Integrated loudness of an entire stereo signal
pub fn integrated_lufs(l: &[f32], r: &[f32], sr: f32) -> f32 {
    let mut m = Loudness::new(sr);
    m.push(l, r);
    m.integrated()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sine(sr: f32, hz: f32, db: f32, secs: f32) -> Vec<f32> {
        let a = 10f32.powf(db / 20.0);
        (0..(sr * secs) as usize).map(|i| a * (2.0 * std::f32::consts::PI * hz * i as f32 / sr).sin()).collect()
    }
    #[test]
    fn sinus_referenz_ebu() {
        // EBU Tech 3341: 997 Hz sine, both channels −23 dBFS (peak) → −23.0 LUFS
        for sr in [44100.0, 48000.0, 96000.0] {
            let x = sine(sr, 997.0, -23.0, 12.0);
            let v = integrated_lufs(&x, &x, sr);
            assert!((v - -23.0).abs() < 0.1, "sr {sr}: {v}");
        }
    }
    #[test]
    fn momentan_und_kurzzeit() {
        let x = sine(48000.0, 997.0, -20.0, 5.0);
        let mut m = Loudness::new(48000.0);
        m.push(&x, &x);
        assert!((m.momentary() - -20.0).abs() < 0.15, "{}", m.momentary());
        assert!((m.short_term() - -20.0).abs() < 0.15);
    }
    #[test]
    fn gate_ignoriert_stille() {
        let sr = 48000.0;
        let mut x = sine(sr, 997.0, -23.0, 6.0);
        x.extend(vec![0.0; (sr * 6.0) as usize]); // half silence: the absolute gate drops it
        let v = integrated_lufs(&x, &x, sr);
        assert!((v - -23.0).abs() < 0.2, "{v}");
        let mut y = sine(sr, 997.0, -23.0, 6.0);
        y.extend(sine(sr, 997.0, -50.0, 6.0)); // the quiet part is below the relative gate (−10 LU)
        let v2 = integrated_lufs(&y, &y, sr);
        assert!((v2 - -23.0).abs() < 0.3, "{v2}");
    }
    #[test]
    fn mono_auf_einem_kanal_ist_3db_leiser() {
        let sr = 48000.0;
        let x = sine(sr, 997.0, -23.0, 8.0);
        let z = vec![0.0; x.len()];
        let v = integrated_lufs(&x, &z, sr);
        assert!((v - (-23.0 - 3.01)).abs() < 0.1, "{v}");
    }
}
