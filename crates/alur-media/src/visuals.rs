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

/// One source frame as tightly packed RGBA, THUMB_W x THUMB_H; upright video
/// stands in the middle of black.
pub fn thumbnail(path: &Path, source_frame: i64) -> Result<Vec<u8>> {
    let mut r = VideoReader::open(path, THUMB_W, THUMB_H, Pixel::RGBA, 1)?;
    let (sw, sh) = r.source_size();
    let k = (THUMB_W as f64 / sw as f64).min(THUMB_H as f64 / sh as f64);
    let fit = |v: u32, most: u32| ((v as f64 * k).round() as u32).clamp(1, most);
    r.set_output(fit(sw, THUMB_W), fit(sh, THUMB_H));
    let f = r.seek_frame(source_frame.max(0))?;
    let row = (f.width * 4) as usize;
    let (x, y0) = (((THUMB_W - f.width) / 2) as usize, ((THUMB_H - f.height) / 2) as usize);
    let mut out = [0u8, 0, 0, 255].repeat((THUMB_W * THUMB_H) as usize);
    for y in 0..f.height as usize {
        let to = ((y0 + y) * THUMB_W as usize + x) * 4;
        out[to..to + row].copy_from_slice(&f.data[y * f.stride..y * f.stride + row]);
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
