//! Pictures of a render plan. The same compositor feeds the viewer (from
//! proxies) and export (from originals): one reader per source, decoding
//! forward while frames are asked for in order, then colour correction.

use crate::decode::{VideoFrame, VideoReader};
use crate::lut::Grader;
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
    /// where the picture lands on the canvas: x, y, width, height
    fit: (i64, i64, u32, u32),
    last: Option<VideoFrame>,
}

/// Decoding forward this many frames is cheaper than seeking.
const FORWARD: i64 = 12;

impl Slot {
    /// The picture on screen at source frame `idx`. Sources with an uneven
    /// frame rate may not have exactly that frame; the nearest one after it
    /// is used, and past the end the last one stays.
    fn picture(&mut self, idx: i64) -> Result<bool> {
        let at = self.last.as_ref().map(|f| f.index);
        if at == Some(idx) {
            return Ok(true);
        }
        if at.is_none_or(|a| idx < a || idx > a + FORWARD) {
            self.last = self.reader.seek_near(idx)?;
            return Ok(self.last.is_some());
        }
        while let Some(f) = self.reader.next_frame()? {
            let done = f.index >= idx;
            self.last = Some(f);
            if done {
                break;
            }
        }
        Ok(true)
    }
}

pub struct Preview {
    /// size of the returned picture
    pub width: u32,
    pub height: u32,
    /// the sequence frame, and where the returned picture sits on it
    canvas: (u32, u32),
    origin: (u32, u32),
    sources: HashMap<Id, PreviewSource>,
    readers: HashMap<Id, Slot>,
    pub grader: Grader,
    /// show the picture left of this share of the width without correction
    pub compare: Option<f32>,
    threads: usize,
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
        Preview {
            width,
            height,
            canvas: (width, height),
            origin: (0, 0),
            sources: HashMap::new(),
            readers: HashMap::new(),
            grader: Grader::default(),
            compare: None,
            threads: 2,
        }
    }

    /// A window of `size` cut from a frame of `aspect`, scaled to cover it.
    /// `pos` (0..1 per axis) slides the window over the part that is left.
    pub fn window(size: (u32, u32), aspect: f64, pos: (f32, f32)) -> Self {
        let (w, h) = size;
        let mut p = Preview::new(w, h);
        let canvas = if aspect > w as f64 / h as f64 {
            (((h as f64 * aspect / 2.0).round() as u32 * 2).max(w), h)
        } else {
            (w, ((w as f64 / aspect / 2.0).round() as u32 * 2).max(h))
        };
        p.canvas = canvas;
        p.origin = (((canvas.0 - w) as f32 * pos.0).round() as u32, ((canvas.1 - h) as f32 * pos.1).round() as u32);
        p.threads = 0; // as many as the machine has
        p
    }

    pub fn set_source(&mut self, asset: Id, src: PreviewSource) {
        let changed = self.sources.get(&asset).map(|s| s.path != src.path).unwrap_or(true);
        if changed {
            self.readers.remove(&asset);
        }
        self.sources.insert(asset, src);
    }

    /// Close every reader except these; each one holds a decoder.
    pub fn keep_only(&mut self, assets: &[Id]) {
        self.readers.retain(|a, _| assets.contains(a));
    }

    fn black(&self) -> PreviewFrame {
        PreviewFrame { width: self.width, height: self.height, rgba: [0u8, 0, 0, 255].repeat((self.width * self.height) as usize), asset: None, source_frame: None }
    }

    /// Source `asset` at `t`, letterboxed on the canvas, without correction.
    pub fn source_frame(&mut self, asset: Id, t: Rational) -> Result<PreviewFrame> {
        let mut out = self.black();
        let Some(src) = self.sources.get(&asset) else { return Ok(out) };
        let idx = t.mul(src.fps).floor().max(0);
        if !self.readers.contains_key(&asset) {
            let mut r = VideoReader::open(&src.path, 16, 16, Pixel::RGBA, self.threads)?;
            let (sw, sh) = r.source_size();
            let k = (self.canvas.0 as f64 / sw as f64).min(self.canvas.1 as f64 / sh as f64);
            let even = |v: f64, max: u32| ((v / 2.0).round() as u32 * 2).clamp(2, max.max(2));
            let (w, h) = (even(sw as f64 * k, self.canvas.0), even(sh as f64 * k, self.canvas.1));
            r.set_output(w, h);
            let x = (self.canvas.0 - w) as i64 / 2 - self.origin.0 as i64;
            let y = (self.canvas.1 - h) as i64 / 2 - self.origin.1 as i64;
            self.readers.insert(asset, Slot { reader: r, fit: (x, y, w, h), last: None });
        }
        let slot = self.readers.get_mut(&asset).unwrap();
        if !slot.picture(idx)? {
            return Ok(out);
        }
        let f = slot.last.as_ref().unwrap();
        let (x, y, w, h) = slot.fit;
        let (from, to) = (x.max(0), (x + w as i64).min(self.width as i64));
        for row in y.max(0)..(y + h as i64).min(self.height as i64) {
            if to > from {
                let n = (to - from) as usize * 4;
                let s = (row - y) as usize * f.stride + (from - x) as usize * 4;
                let d = (row * self.width as i64 + from) as usize * 4;
                out.rgba[d..d + n].copy_from_slice(&f.data[s..s + n]);
            }
        }
        out.asset = Some(asset);
        out.source_frame = Some(f.index);
        Ok(out)
    }

    pub fn frame(&mut self, plan: &RenderPlan, k: i64) -> Result<PreviewFrame> {
        let Some(seg) = plan.video.iter().find(|s| k >= s.start_frame && k < s.start_frame + s.frames) else {
            return Ok(self.black());
        };
        let Some(asset) = seg.asset_id else { return Ok(self.black()) };
        let t = seg.source_in + frames_to_time(k - seg.start_frame, plan.frame_rate);
        let mut f = self.source_frame(asset, t)?;
        if let Some(cube) = self.grader.bake(&seg.grades)? {
            let from = self.compare.map_or(0, |c| (c.clamp(0.0, 1.0) * self.width as f32) as usize);
            cube.apply_rgba(&mut f.rgba, self.width as usize, from);
        }
        Ok(f)
    }
}
