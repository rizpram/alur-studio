//! Pictures for the timeline: small still frames and audio peak envelopes.

use crate::audio::AudioReader;
use crate::decode::VideoReader;
use anyhow::{bail, Result};
use ffmpeg_next::format::Pixel;
use std::path::Path;

pub const THUMB_W: u32 = 160;
pub const THUMB_H: u32 = 90;
/// Envelope resolution: one peak per 20 ms.
pub const PEAKS_PER_SEC: u32 = 50;
const PEAK_RATE: u32 = 8_000;

/// One source frame as tightly packed RGBA, THUMB_W x THUMB_H.
pub fn thumbnail(path: &Path, source_frame: i64) -> Result<Vec<u8>> {
    let mut r = VideoReader::open(path, THUMB_W, THUMB_H, Pixel::RGBA, 1)?;
    let f = r.seek_frame(source_frame.max(0))?;
    let row = (f.width * 4) as usize;
    let mut out = Vec::with_capacity(row * f.height as usize);
    for y in 0..f.height as usize {
        out.extend_from_slice(&f.data[y * f.stride..y * f.stride + row]);
    }
    Ok(out)
}

/// Peak level per 20 ms of the mono mix, 0..=255 linear. Reads one second
/// at a time so a long recording does not have to fit in memory.
pub fn peaks(path: &Path, duration_s: f64) -> Result<Vec<u8>> {
    if !duration_s.is_finite() || duration_s <= 0.0 {
        bail!("audio without a duration");
    }
    let mut r = AudioReader::open(path, PEAK_RATE)?;
    let total = (duration_s * PEAK_RATE as f64).ceil() as i64;
    let step = (PEAK_RATE / PEAKS_PER_SEC) as usize;
    let mut out = Vec::with_capacity(total as usize / step + 1);
    let mut at = 0i64;
    while at < total {
        let n = (total - at).min(PEAK_RATE as i64) as usize;
        for w in r.read(at, n)?.chunks(step) {
            let p = w.iter().fold(0f32, |m, v| m.max(v.abs()));
            out.push((p.min(1.0) * 255.0).round() as u8);
        }
        at += n as i64;
    }
    Ok(out)
}
