//! Track effects and the master limiter, on interleaved stereo blocks.

use alur_core::look::TrackFx;
use std::f32::consts::{FRAC_1_SQRT_2, PI};

pub fn gain(db: f32) -> f32 {
    10f32.powf(db / 20.0)
}

/// Coefficients from the RBJ audio EQ cookbook, normalised by a0.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Coef([f32; 5]);

impl Coef {
    fn norm(b: [f32; 3], a: [f32; 3]) -> Self {
        Coef([b[0] / a[0], b[1] / a[0], b[2] / a[0], a[1] / a[0], a[2] / a[0]])
    }
    fn high_pass(rate: f32, hz: f32) -> Self {
        let w = 2.0 * PI * hz / rate;
        let (c, al) = (w.cos(), w.sin() / (2.0 * FRAC_1_SQRT_2));
        Self::norm([(1.0 + c) / 2.0, -(1.0 + c), (1.0 + c) / 2.0], [1.0 + al, -2.0 * c, 1.0 - al])
    }
    fn bell(rate: f32, hz: f32, db: f32) -> Self {
        let (a, w) = (10f32.powf(db / 40.0), 2.0 * PI * hz / rate);
        let (c, al) = (w.cos(), w.sin() / 1.6);
        Self::norm([1.0 + al * a, -2.0 * c, 1.0 - al * a], [1.0 + al / a, -2.0 * c, 1.0 - al / a])
    }
    fn shelf(rate: f32, hz: f32, db: f32, high: bool) -> Self {
        let (a, w) = (10f32.powf(db / 40.0), 2.0 * PI * hz / rate);
        // the low shelf is the high shelf with cos negated and odd terms flipped
        let s = if high { 1.0 } else { -1.0 };
        let c = w.cos() * s;
        let k = 2.0 * a.sqrt() * w.sin() * FRAC_1_SQRT_2;
        Self::norm(
            [a * ((a + 1.0) + (a - 1.0) * c + k), -2.0 * s * a * ((a - 1.0) + (a + 1.0) * c), a * ((a + 1.0) + (a - 1.0) * c - k)],
            [(a + 1.0) - (a - 1.0) * c + k, 2.0 * s * ((a - 1.0) - (a + 1.0) * c), (a + 1.0) - (a - 1.0) * c - k],
        )
    }
}

#[derive(Clone, Copy, Default)]
struct Biquad {
    z: [[f32; 2]; 2],
}

impl Biquad {
    fn run(&mut self, k: Coef, buf: &mut [f32]) {
        let [b0, b1, b2, a1, a2] = k.0;
        for f in buf.chunks_mut(2) {
            for (v, z) in f.iter_mut().zip(self.z.iter_mut()) {
                let x = *v;
                let y = b0 * x + z[0];
                z[0] = b1 * x - a1 * y + z[1];
                z[1] = b2 * x - a2 * y;
                *v = y;
            }
        }
    }
}

/// One-pole smoothing factor reaching 63 % in `ms`.
fn pole(rate: f32, ms: f32) -> f32 {
    (-1.0 / (rate * ms / 1000.0)).exp()
}

/// Memory of one track's effects between blocks.
pub struct TrackChain {
    rate: f32,
    cut: Biquad,
    eq: [Biquad; 3],
    /// compressor gain reduction in dB
    comp: f32,
    /// level of the ducking key and the current drop in dB
    key: f32,
    duck: f32,
}

/// The dialogue level that counts as speaking.
const SPEECH_DB: f32 = -40.0;

impl TrackChain {
    pub fn new(rate: u32) -> Self {
        TrackChain { rate: rate as f32, cut: Biquad::default(), eq: [Biquad::default(); 3], comp: 0.0, key: 0.0, duck: 0.0 }
    }

    /// `key` is the dialogue track for the same samples; without it the
    /// track does not duck.
    pub fn run(&mut self, fx: &TrackFx, buf: &mut [f32], key: Option<&[f32]>) {
        if fx.bypass {
            return;
        }
        let rate = self.rate;
        if let Some(hz) = fx.low_cut {
            self.cut.run(Coef::high_pass(rate, hz), buf);
        }
        if let Some(e) = fx.eq {
            let bands = [Coef::shelf(rate, 120.0, e.low, false), Coef::bell(rate, 2500.0, e.mid), Coef::shelf(rate, 8000.0, e.high, true)];
            for (b, k) in self.eq.iter_mut().zip(bands) {
                b.run(k, buf);
            }
        }
        if let Some(c) = fx.compressor {
            let (up, down) = (pole(rate, 10.0), pole(rate, 120.0));
            for f in buf.chunks_mut(2) {
                let lvl = 20.0 * f[0].abs().max(f[1].abs()).max(1e-6).log10();
                let want = (lvl - c.threshold_db).max(0.0) * (1.0 - 1.0 / c.ratio);
                let k = if want > self.comp { up } else { down };
                self.comp = want + (self.comp - want) * k;
                let g = gain(c.makeup_db - self.comp);
                f[0] *= g;
                f[1] *= g;
            }
        }
        if let (Some(db), Some(key)) = (fx.duck_db, key) {
            let (hold, up, down) = (pole(rate, 150.0), pole(rate, 60.0), pole(rate, 500.0));
            let speech = gain(SPEECH_DB);
            for (f, k) in buf.chunks_mut(2).zip(key.chunks(2)) {
                self.key = k[0].abs().max(k[1].abs()).max(self.key * hold);
                let want = if self.key > speech { db } else { 0.0 };
                self.duck = want + (self.duck - want) * if want > self.duck { up } else { down };
                let g = gain(-self.duck);
                f[0] *= g;
                f[1] *= g;
            }
        }
    }
}

/// Holds sample peaks at the ceiling: gain drops at once and recovers over
/// 80 ms. Peaks between samples can end slightly higher, which is why true
/// peak is measured after it.
pub struct Limiter {
    rel: f32,
    g: f32,
}

impl Limiter {
    pub fn new(rate: u32) -> Self {
        Limiter { rel: pole(rate as f32, 80.0), g: 1.0 }
    }
    pub fn reset(&mut self) {
        self.g = 1.0;
    }
    pub fn run(&mut self, ceiling: f32, buf: &mut [f32]) {
        for f in buf.chunks_mut(2) {
            let p = f[0].abs().max(f[1].abs());
            self.g = 1.0 - (1.0 - self.g) * self.rel;
            if p * self.g > ceiling {
                self.g = ceiling / p;
            }
            f[0] *= self.g;
            f[1] *= self.g;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alur_core::look::{Compressor, Eq};

    const RATE: u32 = 48_000;
    fn tone(hz: f32, amp: f32) -> Vec<f32> {
        (0..RATE).flat_map(|i| [amp * (2.0 * PI * hz * i as f32 / RATE as f32).sin(); 2]).collect()
    }
    /// level change in dB over the settled second half
    fn change(fx: &TrackFx, hz: f32, amp: f32) -> f32 {
        let a = tone(hz, amp);
        let mut b = a.clone();
        // in uneven blocks: memory must carry over
        let mut ch = TrackChain::new(RATE);
        let (x, y) = b.split_at_mut(3334);
        ch.run(fx, x, None);
        ch.run(fx, y, None);
        let rms = |v: &[f32]| (v[RATE as usize..].iter().map(|x| x * x).sum::<f32>() / RATE as f32).sqrt();
        20.0 * (rms(&b) / rms(&a)).log10()
    }

    #[test]
    fn eq_and_low_cut_change_the_band_they_name() {
        let cut = TrackFx { low_cut: Some(100.0), ..Default::default() };
        assert!(change(&cut, 30.0, 0.1) < -18.0);
        assert!(change(&cut, 1000.0, 0.1).abs() < 0.2);
        let eq = |low, mid, high| TrackFx { eq: Some(Eq { low, mid, high }), ..Default::default() };
        assert!((change(&eq(6.0, 0.0, 0.0), 40.0, 0.1) - 6.0).abs() < 0.7);
        assert!(change(&eq(6.0, 0.0, 0.0), 5000.0, 0.1).abs() < 0.3);
        assert!((change(&eq(0.0, -6.0, 0.0), 2500.0, 0.1) + 6.0).abs() < 0.3);
        assert!((change(&eq(0.0, 0.0, 6.0), 16_000.0, 0.1) - 6.0).abs() < 0.7);
        assert!(change(&eq(0.0, 0.0, 6.0), 200.0, 0.1).abs() < 0.3);
        assert_eq!(change(&TrackFx { bypass: true, ..eq(6.0, 6.0, 6.0) }, 2500.0, 0.1), 0.0);
    }

    #[test]
    fn compressor_and_limiter_hold_loud_parts() {
        let fx = TrackFx { compressor: Some(Compressor { threshold_db: -20.0, ratio: 4.0, makeup_db: 0.0 }), ..Default::default() };
        assert!(change(&fx, 1000.0, 0.03).abs() < 0.1, "below the threshold nothing changes");
        let d = change(&fx, 1000.0, 0.8);
        assert!((-15.0..-8.0).contains(&d), "{d}");
        let mut loud = tone(440.0, 3.0);
        Limiter::new(RATE).run(gain(-1.0), &mut loud);
        assert!(loud.iter().all(|v| v.abs() <= gain(-1.0) + 1e-4));
    }

    #[test]
    fn music_drops_only_while_someone_speaks() {
        let fx = TrackFx { duck_db: Some(12.0), ..Default::default() };
        let mut key = tone(200.0, 0.3);
        key[RATE as usize..].fill(0.0); // speaks for the first half second
        key.extend(vec![0.0; 6 * RATE as usize]);
        let mut music = vec![0.5f32; key.len()];
        TrackChain::new(RATE).run(&fx, &mut music, Some(&key));
        let at = |s: f32| 20.0 * (music[(s * RATE as f32) as usize * 2] / 0.5).log10();
        assert!((at(0.45) + 12.0).abs() < 0.3, "{}", at(0.45));
        assert!(at(3.5) > -0.2, "{}", at(3.5));
    }
}
