//! Preview frames for the viewer: evaluate the render plan at a frame and
//! decode from proxies (fallback: original). Keeps one reader per source and
//! decodes sequentially when frames are requested in order, so playback does
//! not seek on every frame.

use crate::decode::VideoReader;
use alur_core::model::Id;
use alur_core::render::RenderPlan;
use alur_core::time::{frames_to_time, Rational};
use anyhow::Result;
use ffmpeg_next::format::Pixel;
use std::collections::HashMap;
use std::path::PathBuf;

pub struct PreviewSource {
    pub path: PathBuf,
    pub fps: Rational,
}

struct Slot {
    reader: VideoReader,
    last_index: i64,
}

pub struct Preview {
    pub width: u32,
    pub height: u32,
    sources: HashMap<Id, PreviewSource>,
    readers: HashMap<Id, Slot>,
}

pub struct PreviewFrame {
    pub width: u32,
    pub height: u32,
    /// RGBA, tightly packed (width * 4 per row)
    pub rgba: Vec<u8>,
    pub asset: Option<Id>,
    pub source_frame: Option<i64>,
}

impl Preview {
    pub fn new(width: u32, height: u32) -> Self {
        Preview { width, height, sources: HashMap::new(), readers: HashMap::new() }
    }

    pub fn set_source(&mut self, asset: Id, src: PreviewSource) {
        let changed = self.sources.get(&asset).map(|s| s.path != src.path).unwrap_or(true);
        if changed {
            self.readers.remove(&asset);
        }
        self.sources.insert(asset, src);
    }

    fn black(&self) -> PreviewFrame {
        let mut rgba = vec![0u8; (self.width * self.height * 4) as usize];
        for px in rgba.chunks_mut(4) {
            px[3] = 255;
        }
        PreviewFrame { width: self.width, height: self.height, rgba, asset: None, source_frame: None }
    }

    pub fn frame(&mut self, plan: &RenderPlan, k: i64) -> Result<PreviewFrame> {
        let Some(seg) = plan.video.iter().find(|s| k >= s.start_frame && k < s.start_frame + s.frames) else {
            return Ok(self.black());
        };
        let Some(asset) = seg.asset_id else { return Ok(self.black()) };
        let Some(src) = self.sources.get(&asset) else { return Ok(self.black()) };
        let t = seg.source_in + frames_to_time(k - seg.start_frame, plan.frame_rate);
        let idx = t.mul(src.fps).floor();
        if !self.readers.contains_key(&asset) {
            let r = VideoReader::open(&src.path, self.width, self.height, Pixel::RGBA, 2)?;
            self.readers.insert(asset, Slot { reader: r, last_index: i64::MIN });
        }
        let slot = self.readers.get_mut(&asset).unwrap();
        let f = if slot.last_index != i64::MIN && idx > slot.last_index && idx <= slot.last_index + 3 {
            // sequential: decode forward a few frames instead of seeking
            let mut out = None;
            while let Some(f) = slot.reader.next_frame()? {
                if f.index >= idx {
                    out = Some(f);
                    break;
                }
            }
            match out {
                Some(f) => f,
                None => return Ok(self.black()),
            }
        } else {
            slot.reader.seek_frame(idx)?
        };
        slot.last_index = f.index;
        let row = (f.width * 4) as usize;
        let mut rgba = Vec::with_capacity(row * f.height as usize);
        for y in 0..f.height as usize {
            rgba.extend_from_slice(&f.data[y * f.stride..y * f.stride + row]);
        }
        Ok(PreviewFrame { width: f.width, height: f.height, rgba, asset: Some(asset), source_frame: Some(f.index) })
    }
}
