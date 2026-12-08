//! Audio-based sync of cameras/recorders to a master recording.
//! Convention (matches alur_core::model::SyncGroup):
//!     camera_time = master_time + offset

use rustfft::{num_complex::Complex32, FftPlanner};
use serde::Serialize;

/// r[lag] = sum_n a[n] * b[n + lag], for lag in [-max_lag, max_lag].
/// Returns (values, index_of_lag_zero).
fn xcorr(a: &[f32], b: &[f32], max_lag: usize) -> (Vec<f32>, usize) {
    let n = (a.len() + b.len()).next_power_of_two();
    let mut planner = FftPlanner::<f32>::new();
    let fwd = planner.plan_fft_forward(n);
    let inv = planner.plan_fft_inverse(n);
    let mut fa: Vec<Complex32> = a.iter().map(|&x| Complex32::new(x, 0.0)).chain(std::iter::repeat(Complex32::new(0.0, 0.0))).take(n).collect();
    let mut fb: Vec<Complex32> = b.iter().map(|&x| Complex32::new(x, 0.0)).chain(std::iter::repeat(Complex32::new(0.0, 0.0))).take(n).collect();
    fwd.process(&mut fa);
    fwd.process(&mut fb);
    for (x, y) in fa.iter_mut().zip(fb.iter()) {
        *x = x.conj() * y;
    }
    inv.process(&mut fa);
    let mut out = Vec::with_capacity(2 * max_lag + 1);
    for lag in -(max_lag as i64)..=(max_lag as i64) {
        let idx = if lag >= 0 { lag as usize } else { n - (-lag) as usize };
        out.push(fa[idx].re / n as f32);
    }
    (out, max_lag)
}

fn decimate(x: &[f32], k: usize) -> Vec<f32> {
    x.chunks(k).map(|c| c.iter().sum::<f32>() / c.len() as f32).collect()
}

fn parabolic(ym1: f32, y0: f32, yp1: f32) -> f64 {
    let d = ym1 - 2.0 * y0 + yp1;
    if d.abs() < 1e-12 {
        0.0
    } else {
        (0.5 * (ym1 - yp1) / d) as f64
    }
}

fn ncc_at(a: &[f32], b: &[f32], lag: i64) -> f32 {
    let (mut sab, mut saa, mut sbb) = (0f64, 0f64, 0f64);
    for (i, &x) in a.iter().enumerate() {
        let j = i as i64 + lag;
        if j < 0 || j as usize >= b.len() {
            continue;
        }
        let y = b[j as usize];
        sab += x as f64 * y as f64;
        saa += x as f64 * x as f64;
        sbb += y as f64 * y as f64;
    }
    if saa == 0.0 || sbb == 0.0 {
        0.0
    } else {
        (sab / (saa * sbb).sqrt()) as f32
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct SyncResult {
    pub offset_s: f64,
    /// Normalised correlation at the peak, 0..1.
    pub ncc: f32,
    /// Peak / strongest sidelobe (>50 ms away).
    pub peak_to_sidelobe: f32,
    pub confidence: f32,
    pub checks: Vec<WindowCheck>,
    pub drift_ppm: f64,
    pub needs_review: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct WindowCheck {
    pub master_time_s: f64,
    pub offset_s: f64,
    pub ncc: f32,
}

/// Offset of `cam` relative to `master` (both mono, same rate).
pub fn find_offset(master: &[f32], cam: &[f32], rate: u32, max_offset_s: f64) -> SyncResult {
    let k = 12usize; // 48 kHz -> 4 kHz coarse search
    let (md, cd) = (decimate(master, k), decimate(cam, k));
    let max_lag = ((max_offset_s * rate as f64) as usize / k).min(md.len() + cd.len());
    let (r, z) = xcorr(&md, &cd, max_lag);
    let (pi, &pv) = r.iter().enumerate().max_by(|a, b| a.1.partial_cmp(b.1).unwrap()).unwrap();
    let guard = (0.05 * rate as f64 / k as f64) as usize;
    let side = r.iter().enumerate().filter(|(i, _)| (*i as i64 - pi as i64).unsigned_abs() as usize > guard).map(|(_, v)| *v).fold(f32::MIN, f32::max);
    let psr = if side > 0.0 { pv / side } else { f32::INFINITY };
    let coarse_lag = (pi as i64 - z as i64) * k as i64;
    // refine at full rate around the coarse peak, using a central window
    let win = (20 * rate as usize).min(master.len());
    let start = master.len().saturating_sub(win) / 2;
    let seg = &master[start..start + win];
    let mut best = (coarse_lag, f32::MIN);
    let mut vals = vec![];
    for lag in (coarse_lag - 2 * k as i64)..=(coarse_lag + 2 * k as i64) {
        let v = ncc_at(seg, cam, lag + start as i64);
        vals.push((lag, v));
        if v > best.1 {
            best = (lag, v);
        }
    }
    let i = vals.iter().position(|x| x.0 == best.0).unwrap();
    let frac = if i > 0 && i + 1 < vals.len() { parabolic(vals[i - 1].1, vals[i].1, vals[i + 1].1) } else { 0.0 };
    let offset_s = (best.0 as f64 + frac) / rate as f64;

    // verify at start / middle / end of the overlap to expose drift
    let mut checks = vec![];
    let off_samples = offset_s * rate as f64;
    let ov_start = (-off_samples).max(0.0) as usize;
    let ov_end = ((cam.len() as f64 - off_samples).min(master.len() as f64)) as usize;
    let w = (10 * rate as usize).min(ov_end.saturating_sub(ov_start) / 3);
    if w > rate as usize {
        let search = (0.25 * rate as f64) as i64;
        for pos in [ov_start, (ov_start + ov_end - w) / 2, ov_end - w] {
            let mseg = &master[pos..pos + w];
            let base = pos as i64 + off_samples.round() as i64;
            let cs = (base - search).max(0) as usize;
            let ce = ((base + w as i64 + search) as usize).min(cam.len());
            let cseg = &cam[cs..ce];
            let (rr, zz) = xcorr(mseg, cseg, (search * 2) as usize);
            let (bi, _) = rr.iter().enumerate().max_by(|a, b| a.1.partial_cmp(b.1).unwrap()).unwrap();
            let fr = if bi > 0 && bi + 1 < rr.len() { parabolic(rr[bi - 1], rr[bi], rr[bi + 1]) } else { 0.0 };
            let lag = bi as f64 - zz as f64 + fr + cs as f64 - pos as f64;
            let ncc = ncc_at(mseg, cam, (lag.round() as i64) + pos as i64);
            checks.push(WindowCheck { master_time_s: (pos + w / 2) as f64 / rate as f64, offset_s: lag / rate as f64, ncc });
        }
    }
    let drift_ppm = if checks.len() == 3 {
        let (a, b) = (&checks[0], &checks[2]);
        (b.offset_s - a.offset_s) / (b.master_time_s - a.master_time_s) * 1e6
    } else {
        0.0
    };
    let spread = checks.iter().map(|c| c.offset_s).fold(f64::MIN, f64::max) - checks.iter().map(|c| c.offset_s).fold(f64::MAX, f64::min);
    let ncc = best.1.max(0.0);
    let confidence = (ncc * (psr.min(4.0) - 1.0).max(0.0) / 3.0).clamp(0.0, 1.0);
    SyncResult {
        offset_s,
        ncc,
        peak_to_sidelobe: psr,
        confidence,
        needs_review: confidence < 0.3 || checks.iter().any(|c| c.ncc < 0.3) || spread > 0.5 / 25.0,
        checks,
        drift_ppm,
    }
}
