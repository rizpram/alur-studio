//! What a recording sounds like, every 10 ms: is someone speaking, how loud
//! is it, is it tonal. Runs on this computer; automatic cutting and mixing
//! decide from it.

use crate::audio::AudioReader;
use anyhow::{bail, Result};
use rustfft::num_complex::Complex;
use rustfft::{Fft, FftPlanner};
use std::path::Path;
use std::sync::Arc;

/// Moments per second.
pub const PER_SEC: usize = 100;
const RATE: usize = 48_000;
const HOP: usize = RATE / PER_SEC;
/// Level of digital silence, in LUFS.
pub const SILENT: f32 = -100.0;
/// The detector takes 16 ms at 16 kHz.
const VOICE_BLOCK: usize = 256;
const FFT: usize = 2048;
/// Tones stand still over this many moments; noise averages out.
const TONE_BLOCK: usize = 20;
/// Goes up when the numbers change meaning, so kept files are made again.
const FORMAT: &[u8; 4] = b"ALH1";

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moment {
    /// 0..1, how likely someone speaks
    pub voice: f32,
    /// LUFS
    pub level: f32,
    /// dB between the peaks of the spectrum and its average: noise is near
    /// 0, music and hum are higher
    pub tone: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Heard {
    /// voice, level and tone, one byte each
    data: Vec<[u8; 3]>,
}

impl Heard {
    pub fn len(&self) -> usize {
        self.data.len()
    }

    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }

    pub fn at(&self, i: usize) -> Option<Moment> {
        self.data.get(i).map(|[v, l, t]| Moment { voice: *v as f32 / 255.0, level: *l as f32 / 2.0 + SILENT, tone: *t as f32 / 10.0 })
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        FORMAT.iter().copied().chain(self.data.iter().flatten().copied()).collect()
    }

    pub fn from_bytes(b: &[u8]) -> Option<Self> {
        let b = b.strip_prefix(FORMAT)?;
        (b.len() % 3 == 0 && !b.is_empty()).then(|| Heard { data: b.chunks(3).map(|c| [c[0], c[1], c[2]]).collect() })
    }
}

/// K-weighting of ITU-R BS.1770 at 48 kHz.
const K: [[f64; 5]; 2] = [
    [1.535_124_859_586_97, -2.691_696_189_406_38, 1.198_392_810_852_85, -1.690_659_293_182_41, 0.732_480_774_215_85],
    [1.0, -2.0, 1.0, -1.990_047_454_833_98, 0.990_072_250_366_21],
];

/// Loudness of consecutive 10 ms blocks of 48 kHz stereo.
#[derive(Default)]
pub struct Loud {
    z: [[[f64; 2]; 2]; 2],
}

impl Loud {
    pub fn block(&mut self, s: &[f32]) -> f32 {
        let mut sum = 0.0;
        for f in s.chunks_exact(2) {
            for (c, v) in f.iter().enumerate() {
                let mut x = *v as f64;
                for (k, z) in K.iter().zip(self.z[c].iter_mut()) {
                    let y = k[0] * x + z[0];
                    z[0] = k[1] * x - k[3] * y + z[1];
                    z[1] = k[2] * x - k[4] * y;
                    x = y;
                }
                sum += x * x;
            }
        }
        lufs(sum / (s.len() / 2).max(1) as f64)
    }
}

/// Power summed over the channels to LUFS.
fn lufs(power: f64) -> f32 {
    ((-0.691 + 10.0 * power.max(1e-12).log10()) as f32).max(SILENT)
}

/// Loudness of several moments together.
pub fn together(levels: impl Iterator<Item = f32>) -> Option<f32> {
    let (sum, n) = levels.fold((0.0, 0u32), |(s, n), l| (s + 10f64.powf(l as f64 / 10.0), n + 1));
    (n > 0).then(|| (10.0 * (sum / n as f64).log10()) as f32)
}

struct Tones {
    fft: Arc<dyn Fft<f32>>,
    window: Vec<f32>,
    power: Vec<f32>,
}

impl Tones {
    fn new() -> Self {
        let window = (0..FFT).map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / FFT as f32).cos()).collect();
        Tones { fft: FftPlanner::new().plan_fft_forward(FFT), window, power: vec![0.0; FFT / 2] }
    }

    fn add(&mut self, x: &[f32]) {
        let mut b: Vec<Complex<f32>> = x.iter().zip(&self.window).map(|(v, w)| Complex::new(v * w, 0.0)).collect();
        b.resize(FFT, Complex::default());
        self.fft.process(&mut b);
        for (p, v) in self.power.iter_mut().zip(&b) {
            *p += v.norm_sqr();
        }
    }

    /// Spectral flatness in dB, positive, as the middle one of eight bands
    /// between 200 and 4000 Hz, so a slope or one whistle does not count.
    fn take(&mut self) -> f32 {
        let hz = RATE as f32 / FFT as f32;
        let (from, to) = ((200.0 / hz) as usize, (4000.0 / hz) as usize);
        let mut bands: Vec<f32> = self.power[from..to]
            .chunks_exact((to - from) / 8)
            .map(|b| {
                let mean = b.iter().sum::<f32>() / b.len() as f32;
                let log = b.iter().map(|p| (p + 1e-14).log10()).sum::<f32>() / b.len() as f32;
                10.0 * ((mean + 1e-14).log10() - log)
            })
            .collect();
        self.power.fill(0.0);
        bands.sort_by(f32::total_cmp);
        bands[bands.len() / 2]
    }
}

/// Listen to a whole recording, a second at a time so a long one does not
/// have to fit in memory. `progress` gets the share done; false stops.
pub fn listen(path: &Path, duration_s: f64, mut progress: impl FnMut(f64) -> bool) -> Result<Heard> {
    if !duration_s.is_finite() || duration_s <= 0.0 {
        bail!("audio without a duration");
    }
    let mut r = AudioReader::open_as(path, RATE as u32, 2)?;
    let total = (duration_s * PER_SEC as f64).ceil() as usize;
    let mut data = Vec::with_capacity(total + PER_SEC);
    let mut voices: Vec<f32> = vec![];
    let (mut loud, mut tones, mut detector) = (Loud::default(), Tones::new(), earshot::Detector::default());
    // sound at 16 kHz still waiting for a full block
    let mut low: Vec<f32> = vec![];
    while data.len() < total {
        let s = r.read((data.len() * HOP) as i64, RATE)?;
        let mono: Vec<f32> = s.chunks_exact(2).map(|f| (f[0] + f[1]) / 2.0).collect();
        low.extend(mono.chunks_exact(3).map(|c| (c[0] + c[1] + c[2]) / 3.0));
        let whole = low.len() / VOICE_BLOCK * VOICE_BLOCK;
        voices.extend(low[..whole].chunks_exact(VOICE_BLOCK).map(|b| detector.predict(b).as_f32()));
        low.drain(..whole);
        for (part, sound) in s.chunks_exact(HOP * 2 * TONE_BLOCK).zip(mono.chunks_exact(HOP * TONE_BLOCK)) {
            for w in sound.windows(FFT).step_by(FFT / 2) {
                tones.add(w);
            }
            let tone = (tones.take() * 10.0).round().clamp(0.0, 255.0) as u8;
            for b in part.chunks_exact(HOP * 2) {
                data.push([0, ((loud.block(b) - SILENT) * 2.0).round().clamp(0.0, 255.0) as u8, tone]);
            }
        }
        if !progress((data.len() as f64 / total as f64).min(1.0)) {
            bail!(crate::export::CANCELLED);
        }
    }
    data.truncate(total);
    let block_s = VOICE_BLOCK as f64 / 16_000.0;
    for (i, d) in data.iter_mut().enumerate() {
        let at = ((i as f64 + 0.5) / PER_SEC as f64 / block_s) as usize;
        d[0] = (voices.get(at).copied().unwrap_or(0.0).clamp(0.0, 1.0) * 255.0).round() as u8;
    }
    Ok(Heard { data })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loudness_of_a_block_matches_the_standard() {
        // EBU Tech 3341: 1 kHz stereo sine at -23 dBFS reads -23 LUFS
        let a = 10f32.powf(-23.0 / 20.0);
        let s: Vec<f32> = (0..RATE).flat_map(|i| [a * (std::f32::consts::TAU * 1000.0 * i as f32 / RATE as f32).sin(); 2]).collect();
        let mut l = Loud::default();
        let v: Vec<f32> = s.chunks(HOP * 2).map(|b| l.block(b)).collect();
        let all = together(v[50..].iter().copied()).unwrap();
        assert!((all + 23.0).abs() < 0.1, "{all}");
    }

    #[test]
    fn kept_analysis_reads_back_and_junk_is_refused() {
        let h = Heard { data: vec![[255, 120, 30], [0, 0, 0]] };
        assert_eq!(Heard::from_bytes(&h.to_bytes()), Some(h));
        assert!(Heard::from_bytes(b"ALH1").is_none() && Heard::from_bytes(b"xxxx123").is_none());
        assert_eq!(Heard { data: vec![[0, 0, 0]] }.at(0).unwrap().level, SILENT);
    }
}
