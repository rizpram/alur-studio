//! Objective checks on rendered output: read the frame code of every
//! frame and find audio marker tones.

use crate::decode::{VideoFrame, VideoReader};
use crate::fixture::{code_block_rect, decode_word, CODE_BITS, MARKER_HZ};
use anyhow::Result;
use ffmpeg_next::format::Pixel;
use std::path::Path;

/// Read (source_frame, camera_id) from a GRAY8 frame. None = black/garbled.
pub fn read_code(f: &VideoFrame) -> Option<(u32, u32)> {
    let mut w = 0u32;
    for bit in 0..CODE_BITS {
        let (x0, y0, bw, bh) = code_block_rect(bit, f.width, f.height);
        // sample the centre third of the block
        let (cx0, cx1) = (x0 + bw / 3, x0 + 2 * bw / 3);
        let (cy0, cy1) = (y0 + bh / 3, y0 + 2 * bh / 3);
        let (mut sum, mut n) = (0u64, 0u64);
        for y in cy0..cy1.max(cy0 + 1) {
            for x in cx0..cx1.max(cx0 + 1) {
                sum += f.data[y as usize * f.stride + x as usize] as u64;
                n += 1;
            }
        }
        if sum / n.max(1) > 128 {
            w |= 1 << bit;
        }
    }
    decode_word(w)
}

/// Decode every frame of a file and return the code of each (in order).
pub fn read_all_codes(path: &Path) -> Result<Vec<Option<(u32, u32)>>> {
    let mut r = VideoReader::open(path, 640, 360, Pixel::GRAY8, 0)?;
    let mut out = vec![];
    while let Some(f) = r.next_frame()? {
        out.push(read_code(&f));
    }
    Ok(out)
}

/// Goertzel power of `freq` over a window.
fn goertzel(x: &[f32], freq: f32, rate: f32) -> f32 {
    let w = 2.0 * std::f32::consts::PI * freq / rate;
    let c = 2.0 * w.cos();
    let (mut s1, mut s2) = (0f32, 0f32);
    for &v in x {
        let s0 = v + c * s1 - s2;
        s2 = s1;
        s1 = s0;
    }
    (s1 * s1 + s2 * s2 - c * s1 * s2) / (x.len() as f32 * x.len() as f32)
}

/// Return onset sample positions of marker tones (5 kHz bursts).
/// Onsets are refined to ~0.1 ms using a 2 ms sliding window.
pub fn find_markers(x: &[f32], rate: u32) -> Vec<i64> {
    let hop = (rate / 1000) as usize; // 1 ms
    let win = 4 * hop;
    let mut p: Vec<f32> = vec![];
    let mut i = 0;
    while i + win < x.len() {
        p.push(goertzel(&x[i..i + win], MARKER_HZ, rate as f32));
        i += hop;
    }
    let peak = p.iter().cloned().fold(0f32, f32::max);
    let thr = peak * 0.02;
    let mut out = vec![];
    let mut k = 0;
    while k < p.len() {
        if p[k] > thr {
            // find the burst's extent, take the centre of mass of power and
            // subtract half the nominal tone length (30 ms) for the onset
            let s = k;
            while k < p.len() && p[k] > thr * 0.25 {
                k += 1;
            }
            let (mut m0, mut m1) = (0f64, 0f64);
            for (j, v) in p[s..k].iter().enumerate() {
                m0 += *v as f64;
                m1 += (*v as f64) * (s + j) as f64;
            }
            let centre = (m1 / m0) * hop as f64 + win as f64 / 2.0;
            out.push((centre - 0.015 * rate as f64).round() as i64);
            k += 20;
        } else {
            k += 1;
        }
    }
    out
}
