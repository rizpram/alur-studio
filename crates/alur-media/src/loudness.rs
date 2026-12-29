//! Loudness per EBU R128 / ITU-R BS.1770, always measured, never estimated.

use anyhow::Result;
use ebur128::{EbuR128, Mode};
use serde::Serialize;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct Loudness {
    /// LUFS over the whole range; None when it is silent
    pub integrated: Option<f64>,
    /// loudness range in LU
    pub range: f64,
    /// dBTP; None for digital silence
    pub true_peak: Option<f64>,
    /// samples at or above full scale
    pub clipped: u64,
}

pub struct Meter {
    m: EbuR128,
    clipped: u64,
}

impl Meter {
    pub fn new(rate: u32) -> Result<Self> {
        Ok(Meter { m: EbuR128::new(2, rate, Mode::I | Mode::LRA | Mode::TRUE_PEAK)?, clipped: 0 })
    }

    /// Interleaved stereo.
    pub fn add(&mut self, s: &[f32]) -> Result<()> {
        self.clipped += s.iter().filter(|v| v.abs() >= 1.0).count() as u64;
        Ok(self.m.add_frames_f32(s)?)
    }

    pub fn result(&self) -> Result<Loudness> {
        let i = self.m.loudness_global()?;
        let peak = self.m.true_peak(0)?.max(self.m.true_peak(1)?);
        Ok(Loudness {
            integrated: i.is_finite().then_some(i),
            range: self.m.loudness_range()?,
            true_peak: (peak > 0.0).then(|| 20.0 * peak.log10()),
            clipped: self.clipped,
        })
    }
}
