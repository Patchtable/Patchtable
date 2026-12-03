//! Master chain: compressor (−14 dB, 4:1, 5/200 ms, like the DynamicsCompressor of the HTML version) → volume (b²·1.1)
//! → lookahead limiter (≈1.5 ms, ceiling −1 dBFS) → hard safety clip. No allocation during operation.
use crate::dsp::{db_to_lin, lin_to_db, one_pole_coef};

/// Ceiling of the limiter (QA: peak ≤ −1 dBFS)
pub const CEILING_DB: f32 = -1.0;
/// level boost of the master in dB (after the compressor, before the limiter): raises the templates/tables from ≈ −20 to ≈ −15 LUFS,
/// without changing the relative mix (QA A1)
pub const MAKEUP_DB: f32 = 5.0;
/// corner frequency of the DC filter at the master input in Hz (QA A5)
pub const DC_HZ: f32 = 5.0;

pub struct MasterChain {
    sr: f32,
    // Kompressor
    gr_db: f32,
    thresh_db: f32,
    ratio: f32,
    knee_db: f32,
    att: f32,
    rel: f32,
    /// level (linear) below which the compressor certainly does nothing (threshold − half knee − margin)
    quiet_lin: f32,
    pub comp_on: bool,
    // Gleichanteilfilter (Hochpass erster Ordnung)
    pub dc_on: bool,
    dc_r: f32,
    dc_x: [f32; 2],
    dc_y: [f32; 2],
    // volume
    pub vol: f32,
    vol_cur: f32,
    vol_coef: f32,
    /// Pegelanhebung (linear, `MAKEUP_DB`)
    makeup: f32,
    // Limiter
    pub limiter_on: bool,
    la: usize,
    dl: Vec<f32>,
    dr: Vec<f32>,
    w: usize,
    tgt: Vec<f32>,
    mins: Vec<f32>,
    min_sum: f64,
    mw: usize,
    /// number of entries in `tgt` that are ≠ 1.0 (0 → the minimum is 1.0, without searching)
    tgt_dips: usize,
    gain: f32,
    rel_coef: f32,
    ceiling: f32,
}

impl MasterChain {
    pub fn new(sr: f32) -> Self {
        let la = ((sr * 0.0015).round() as usize).max(2);
        MasterChain {
            sr, gr_db: 0.0, thresh_db: -14.0, ratio: 4.0, knee_db: 6.0, att: one_pole_coef(sr, 0.005), rel: one_pole_coef(sr, 0.2), quiet_lin: db_to_lin(-14.0 - 3.0 - 1.0), comp_on: true,
            dc_on: true, dc_r: 1.0 - std::f32::consts::TAU * DC_HZ / sr.max(8000.0), dc_x: [0.0; 2], dc_y: [0.0; 2],
            vol: 0.6, vol_cur: 0.6, vol_coef: one_pole_coef(sr, 0.03), makeup: db_to_lin(MAKEUP_DB), limiter_on: true,
            la, dl: vec![0.0; la], dr: vec![0.0; la], w: 0, tgt: vec![1.0; la], mins: vec![1.0; la], min_sum: la as f64, mw: 0, tgt_dips: 0,
            gain: 1.0, rel_coef: one_pole_coef(sr, 0.1), ceiling: db_to_lin(CEILING_DB),
        }
    }
    pub fn latency(&self) -> usize { if self.limiter_on { self.la - 1 } else { 0 } }
    pub fn reset(&mut self) {
        self.dc_x = [0.0; 2]; self.dc_y = [0.0; 2];
        self.gr_db = 0.0; self.vol_cur = self.vol; self.gain = 1.0; self.w = 0; self.mw = 0;
        for v in self.dl.iter_mut().chain(self.dr.iter_mut()) { *v = 0.0; }
        for v in self.tgt.iter_mut().chain(self.mins.iter_mut()) { *v = 1.0; }
        self.min_sum = self.la as f64;
        self.tgt_dips = 0;
    }
    /// Current gain reduction of the compressor in dB (≥ 0)
    pub fn comp_reduction_db(&self) -> f32 { -self.gr_db }

    #[inline]
    fn comp_gain_db(&self, in_db: f32) -> f32 {
        // static curve with soft knee; result = reduction (≤ 0)
        let over = in_db - self.thresh_db;
        let k = self.knee_db;
        let out = if over <= -k * 0.5 { in_db }
        else if over >= k * 0.5 { self.thresh_db + over / self.ratio }
        else { let x = over + k * 0.5; in_db + (1.0 / self.ratio - 1.0) * x * x / (2.0 * k) };
        out - in_db
    }

    /// run in place over a block
    pub fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        let n = l.len().min(r.len());
        for i in 0..n {
            let (mut xl, mut xr) = (l[i], r[i]);
            if self.dc_on {
                // y[n] = x[n] − x[n−1] + R·y[n−1]; catch small numbers against denormals
                let (yl, yr) = (xl - self.dc_x[0] + self.dc_r * self.dc_y[0], xr - self.dc_x[1] + self.dc_r * self.dc_y[1]);
                self.dc_x = [xl, xr];
                self.dc_y = [if yl.abs() < 1e-20 { 0.0 } else { yl }, if yr.abs() < 1e-20 { 0.0 } else { yr }];
                xl = self.dc_y[0]; xr = self.dc_y[1];
            }
            // far below the threshold and without reduction: gain exactly 1 (saves log/pow per sample; result bit-identical)
            if self.comp_on && !(self.gr_db == 0.0 && xl.abs().max(xr.abs()) < self.quiet_lin) {
                let pk = xl.abs().max(xr.abs());
                let want = self.comp_gain_db(lin_to_db(pk));
                let c = if want < self.gr_db { self.att } else { self.rel };
                self.gr_db += (want - self.gr_db) * c;
                if self.gr_db > -1e-4 && want >= 0.0 { self.gr_db = 0.0; }
                let g = db_to_lin(self.gr_db);
                xl *= g; xr *= g;
            }
            self.vol_cur += (self.vol - self.vol_cur) * self.vol_coef;
            xl *= self.vol_cur * self.makeup; xr *= self.vol_cur * self.makeup;
            if self.limiter_on {
                let pk = xl.abs().max(xr.abs());
                let t = if pk > self.ceiling { self.ceiling / pk } else { 1.0 };
                // minimum over the last `la` targets, then moving average over `la` minima
                if self.tgt[self.w] != 1.0 { self.tgt_dips -= 1; }
                if t != 1.0 { self.tgt_dips += 1; }
                self.tgt[self.w] = t;
                let mut m = 1.0f32;
                if self.tgt_dips > 0 { for v in self.tgt.iter() { if *v < m { m = *v; } } }
                self.min_sum += (m - self.mins[self.mw]) as f64;
                self.mins[self.mw] = m;
                self.mw = (self.mw + 1) % self.la;
                let avg = (self.min_sum / self.la as f64) as f32;
                // release: slow only upwards
                self.gain = if avg < self.gain { avg } else { self.gain + (avg - self.gain) * self.rel_coef };
                self.dl[self.w] = xl; self.dr[self.w] = xr;
                let rd = (self.w + 1) % self.la; // oldest entry: written la−1 samples ago
                let (dl, dr) = (self.dl[rd], self.dr[rd]);
                self.w = rd;
                xl = dl * self.gain; xr = dr * self.gain;
                let c = self.ceiling;
                xl = xl.clamp(-c, c); xr = xr.clamp(-c, c);
            } else {
                xl = xl.clamp(-4.0, 4.0); xr = xr.clamp(-4.0, 4.0);
            }
            l[i] = xl; r[i] = xr;
        }
    }
    pub fn sample_rate(&self) -> f32 { self.sr }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sine(n: usize, amp: f32) -> Vec<f32> { (0..n).map(|i| amp * (i as f32 * 0.05).sin()).collect() }
    #[test]
    fn limiter_haelt_die_decke() {
        let mut m = MasterChain::new(48000.0);
        m.comp_on = false; m.vol = 1.0; m.vol_cur = 1.0;
        let mut l = sine(20000, 3.0);
        let mut r = l.clone();
        m.process(&mut l, &mut r);
        let c = db_to_lin(CEILING_DB);
        assert!(l.iter().all(|v| v.abs() <= c + 1e-6));
        assert!(l[10000..].iter().fold(0.0f32, |a, v| a.max(v.abs())) > 0.8 * c, "Limiter zieht nicht zu viel");
    }
    #[test]
    fn gleichanteil_wird_entfernt_und_musik_bleibt() {
        let mut m = MasterChain::new(48000.0);
        m.comp_on = false; m.limiter_on = false; m.makeup = 1.0; m.vol = 1.0; m.vol_cur = 1.0;
        // 0.3 DC + 220 Hz sine: after one second the DC is gone, the sine almost unchanged
        let n = 96000;
        let x: Vec<f32> = (0..n).map(|i| 0.3 + 0.4 * (i as f32 * std::f32::consts::TAU * 220.0 / 48000.0).sin()).collect();
        let (mut l, mut r) = (x.clone(), x.clone());
        m.process(&mut l, &mut r);
        let tail = &l[n - 24000..];
        let mean = tail.iter().sum::<f32>() / tail.len() as f32;
        let amp = tail.iter().fold(0.0f32, |a, v| a.max(v.abs()));
        assert!(mean.abs() < 0.01, "Gleichanteil {mean}");
        assert!((amp - 0.4).abs() < 0.02, "Sinus-Amplitude {amp}");
    }
    #[test]
    fn makeup_hebt_den_pegel_an() {
        let mut m = MasterChain::new(48000.0);
        m.comp_on = false; m.dc_on = false; m.limiter_on = false; m.vol = 1.0; m.vol_cur = 1.0;
        let x = sine(4000, 0.1);
        let (mut l, mut r) = (x.clone(), x.clone());
        m.process(&mut l, &mut r);
        let pk = l[2000..].iter().fold(0.0f32, |a, v| a.max(v.abs()));
        assert!((pk / 0.1 - db_to_lin(MAKEUP_DB)).abs() < 0.02, "{pk}");
    }
    #[test]
    fn leises_bleibt_unveraendert() {
        let mut m = MasterChain::new(48000.0);
        m.comp_on = false; m.dc_on = false; m.makeup = 1.0; m.vol = 1.0; m.vol_cur = 1.0;
        let x = sine(4000, 0.2);
        let (mut l, mut r) = (x.clone(), x.clone());
        m.process(&mut l, &mut r);
        let d = m.latency();
        for i in 200..3000 { assert!((l[i + d] - x[i]).abs() < 1e-5); }
    }
    #[test]
    fn kompressor_senkt_laute_signale() {
        let mut m = MasterChain::new(48000.0);
        m.limiter_on = false; m.dc_on = false; m.makeup = 1.0; m.vol = 1.0; m.vol_cur = 1.0;
        let x = sine(48000, 0.9); // ≈ −0.9 dBFS, far above the threshold −14 dB
        let (mut l, mut r) = (x.clone(), x.clone());
        m.process(&mut l, &mut r);
        let pk = l[40000..].iter().fold(0.0f32, |a, v| a.max(v.abs()));
        assert!(pk < 0.5 && pk > 0.2, "{pk}");
        assert!(m.comp_reduction_db() > 3.0);
    }
}
