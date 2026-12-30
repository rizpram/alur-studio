//! Pictures of a render plan. The same compositor feeds the viewer (from
//! proxies) and export (from originals): one reader per source, decoding
//! forward while frames are asked for in order, then colour correction.

use crate::decode::{VideoFrame, VideoReader};
use crate::lut::Grader;
use crate::titles::Titles;
use alur_core::look::{Blend, ChromaKey, MaskShape, Place};
use alur_core::model::Id;
use alur_core::render::RenderPlan;
use alur_core::time::{frames_to_time, Rational};
use anyhow::Result;
use ffmpeg_next::format::Pixel;
use std::collections::HashMap;
use std::path::PathBuf;

/// How much of a source pixel remains with `key` applied: 0 transparent,
/// 1 opaque. `rgb` is 0..255. The distance is measured in chroma only, so
/// shadows and highlights of the key colour are removed too.
pub fn chroma_matte(key: ChromaKey, rgb: [f32; 3]) -> f32 {
    let chroma = |c: [f32; 3]| {
        let (r, g, b) = (c[0] / 255.0, c[1] / 255.0, c[2] / 255.0);
        (
            -0.168_736 * r - 0.331_264 * g + 0.5 * b,
            0.5 * r - 0.418_688 * g - 0.081_312 * b,
        )
    };
    let (kb, kr) = chroma([key.color[0] as f32, key.color[1] as f32, key.color[2] as f32]);
    let (pb, pr) = chroma(rgb);
    let d = (((pb - kb).powi(2) + (pr - kr).powi(2)).sqrt() / 0.707_106_77).clamp(0.0, 1.0);
    if d <= key.similarity {
        0.0
    } else if key.smoothness <= 0.0 || d >= key.similarity + key.smoothness {
        1.0
    } else {
        let t = (d - key.similarity) / key.smoothness;
        t * t * (3.0 - 2.0 * t)
    }
}

pub struct PreviewSource {
    pub path: PathBuf,
    pub fps: Rational,
}

struct Slot {
    reader: VideoReader,
    /// size the reader decodes to
    size: (u32, u32),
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

/// One decoded picture, tightly packed RGBA.
struct Picture {
    data: Vec<u8>,
    size: (u32, u32),
    /// the size at which it fits the canvas
    fit: (u32, u32),
    index: i64,
}

/// Put the matte of `key` in the alpha of the picture, on top of the
/// transparency it came with.
fn write_matte(p: &mut Picture, key: ChromaKey) {
    let row = p.size.0 as usize * 4;
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).min(8);
    let part = (p.size.1 as usize).div_ceil(threads).max(1) * row;
    std::thread::scope(|s| {
        for chunk in p.data.chunks_mut(part) {
            s.spawn(move || {
                for px in chunk.chunks_mut(4) {
                    px[3] = (chroma_matte(key, [px[0] as f32, px[1] as f32, px[2] as f32]) * px[3] as f32 + 0.5) as u8;
                }
            });
        }
    });
}

/// Crop and mask of one place, tested per pixel of the window.
struct Cut {
    /// window pixel to a point counted from the middle of the picture
    m: [f32; 6],
    /// left, top, right, bottom in that space
    crop: [f32; 4],
    /// shape, middle, half size, soft edge, inverted
    mask: Option<(MaskShape, f32, f32, f32, f32, f32, bool)>,
    /// that many units make one window pixel
    px: f32,
}

impl Cut {
    fn new(q: &Place, m: [f64; 6], size: (f64, f64), px: f32) -> Self {
        let (w, h) = (size.0 as f32, size.1 as f32);
        let c = q.crop;
        Cut {
            m: m.map(|v| v as f32),
            crop: [w * (c[0] - 0.5), h * (c[1] - 0.5), w * (0.5 - c[2]), h * (0.5 - c[3])],
            mask: q.mask.map(|k| (k.shape, k.x * w, k.y * h, k.w * w / 2.0, k.h * h / 2.0, (k.feather * h).max(px), k.invert)),
            px,
        }
    }

    fn shows(&self, x: f32, y: f32) -> f32 {
        let m = &self.m;
        let u = m[0] * x + m[1] * y + m[2];
        let v = m[3] * x + m[4] * y + m[5];
        let [l, t, r, b] = self.crop;
        let a = ((u - l).min(r - u).min(v - t).min(b - v) / self.px + 0.5).clamp(0.0, 1.0);
        let Some((shape, cx, cy, hw, hh, soft, invert)) = self.mask else { return a };
        let (dx, dy) = ((u - cx).abs(), (v - cy).abs());
        let inside = match shape {
            MaskShape::Rect => (hw - dx).min(hh - dy),
            MaskShape::Ellipse => (1.0 - ((dx / hw).powi(2) + (dy / hh).powi(2)).sqrt()) * hw.min(hh),
        };
        let k = (inside / soft + 0.5).clamp(0.0, 1.0);
        a * if invert { 1.0 - k } else { k }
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
    /// a source shown twice at once (a dissolve) has a reader for each
    readers: HashMap<(Id, usize), Slot>,
    pub grader: Grader,
    /// show the picture left of this share of the width without correction
    pub compare: Option<f32>,
    /// draw subtitles and titles
    pub text: bool,
    titles: Titles,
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
            text: true,
            titles: Titles::default(),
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
            self.readers.retain(|(a, _), _| *a != asset);
        }
        self.sources.insert(asset, src);
    }

    /// Close every reader except these; each one holds a decoder.
    pub fn keep_only(&mut self, assets: &[Id]) {
        self.readers.retain(|(a, _), _| assets.contains(a));
    }

    fn black(&self) -> PreviewFrame {
        PreviewFrame { width: self.width, height: self.height, rgba: [0u8, 0, 0, 255].repeat((self.width * self.height) as usize), asset: None, source_frame: None }
    }

    /// Decode `asset` at `t` to `zoom` times the size that fits the canvas,
    /// tightly packed, with the size it fits in. Never larger than the source.
    fn picture(&mut self, key: (Id, usize), t: Rational, zoom: f64) -> Result<Option<Picture>> {
        let Some(src) = self.sources.get(&key.0) else { return Ok(None) };
        let idx = t.mul(src.fps).floor().max(0);
        if !self.readers.contains_key(&key) {
            let r = VideoReader::open(&src.path, 16, 16, Pixel::RGBA, self.threads)?;
            self.readers.insert(key, Slot { reader: r, size: (0, 0), last: None });
        }
        let slot = self.readers.get_mut(&key).unwrap();
        let (sw, sh) = slot.reader.source_size();
        let k = (self.canvas.0 as f64 / sw as f64).min(self.canvas.1 as f64 / sh as f64);
        let even = |v: f64, max: u32| ((v / 2.0).round() as u32 * 2).clamp(2, max.max(2));
        let fit = (even(sw as f64 * k, self.canvas.0), even(sh as f64 * k, self.canvas.1));
        let zoom = zoom.min((1.0 / k).max(1.0));
        let size = if zoom == 1.0 { fit } else { (even(fit.0 as f64 * zoom, 8192), even(fit.1 as f64 * zoom, 8192)) };
        if slot.size != size {
            slot.reader.set_output(size.0, size.1);
            slot.size = size;
            slot.last = None;
        }
        if !slot.picture(idx)? {
            return Ok(None);
        }
        let f = slot.last.as_ref().unwrap();
        let row = size.0 as usize * 4;
        let mut data = Vec::with_capacity(row * size.1 as usize);
        for r in f.data.chunks(f.stride).take(size.1 as usize) {
            data.extend_from_slice(&r[..row]);
        }
        Ok(Some(Picture { data, size, fit, index: f.index }))
    }

    /// Source `asset` at `t`, letterboxed on the canvas, without correction.
    pub fn source_frame(&mut self, asset: Id, t: Rational) -> Result<PreviewFrame> {
        let mut out = self.black();
        if let Some(p) = self.picture((asset, 0), t, 1.0)? {
            self.put(&mut out.rgba, &p);
            out.asset = Some(asset);
            out.source_frame = Some(p.index);
        }
        Ok(out)
    }

    /// Copy a picture that fits the canvas to its place in the middle.
    fn put(&self, rgba: &mut [u8], p: &Picture) {
        let (w, h) = (p.size.0 as i64, p.size.1 as i64);
        let x = (self.canvas.0 as i64 - w) / 2 - self.origin.0 as i64;
        let y = (self.canvas.1 as i64 - h) / 2 - self.origin.1 as i64;
        let (from, to) = (x.max(0), (x + w).min(self.width as i64));
        for row in y.max(0)..(y + h).min(self.height as i64) {
            if to > from {
                let n = (to - from) as usize * 4;
                let s = ((row - y) * w + from - x) as usize * 4;
                let d = (row * self.width as i64 + from) as usize * 4;
                rgba[d..d + n].copy_from_slice(&p.data[s..s + n]);
            }
        }
    }

    /// Blend a picture over `rgba`, moved, scaled and turned by `places`.
    fn blend(&self, rgba: &mut [u8], p: &Picture, places: &[(Place, bool)], opacity: f32, keyed: bool) {
        // from a pixel of the window back to a point of the picture:
        // u = m[0] x + m[1] y + m[2], v = m[3] x + m[4] y + m[5]
        let (cw, ch) = (self.canvas.0 as f64, self.canvas.1 as f64);
        let mut m = [1.0, 0.0, self.origin.0 as f64 + 0.5 - cw / 2.0, 0.0, 1.0, self.origin.1 as f64 + 0.5 - ch / 2.0];
        let mut zoom = 1.0;
                // crop and mask are tested in the space of the picture they belong to
        let mut cuts = vec![];
        for (q, frame) in places.iter().rev() {
            let (sin, cos) = (q.rotation as f64).to_radians().sin_cos();
            let k = 1.0 / q.scale as f64;
            zoom *= q.scale as f64;
            let (dx, dy) = (m[2] - q.x as f64 * cw, m[5] - q.y as f64 * ch);
            m = [
                k * (cos * m[0] + sin * m[3]),
                k * (cos * m[1] + sin * m[4]),
                k * (cos * dx + sin * dy),
                k * (cos * m[3] - sin * m[0]),
                k * (cos * m[4] - sin * m[1]),
                k * (cos * dy - sin * dx),
            ];
            if q.crop != [0.0; 4] || q.mask.is_some() {
                let size = if *frame { (cw, ch) } else { (p.fit.0 as f64, p.fit.1 as f64) };
                cuts.push(Cut::new(q, m, size, (1.0 / zoom) as f32));
            }
        }
        let (w, h) = (p.size.0 as f64, p.size.1 as f64);
        let (kx, ky) = (w / p.fit.0 as f64, h / p.fit.1 as f64);
        let m = [m[0] * kx, m[1] * kx, m[2] * kx + w / 2.0, m[3] * ky, m[4] * ky, m[5] * ky + h / 2.0].map(|v| v as f32);
        // picture pixels per window pixel, to soften exactly one pixel of edge
        let step = (kx / zoom) as f32;
        let cuts = &cuts;
        // a mode set on the clip itself wins over one on the compound around it
        let mode = places.iter().map(|(q, _)| q.blend).find(|m| *m != Blend::Normal).unwrap_or_default();
        let (w, h) = (p.size.0 as usize, p.size.1 as usize);
        let stride = self.width as usize * 4;
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).min(8);
        let part = (self.height as usize).div_ceil(threads).max(1);
        std::thread::scope(|s| {
            for (i, chunk) in rgba.chunks_mut(part * stride).enumerate() {
                s.spawn(move || {
                    for (j, row) in chunk.chunks_mut(stride).enumerate() {
                        let y = (i * part + j) as f32;
                        for (x, px) in row.chunks_mut(4).enumerate() {
                            let x = x as f32;
                            let u = m[0] * x + m[1] * y + m[2];
                            let v = m[3] * x + m[4] * y + m[5];
                            let edge = u.min(w as f32 - u).min(v).min(h as f32 - v) / step + 0.5;
                            if edge <= 0.0 {
                                continue;
                            }
                            let a = cuts.iter().fold(opacity * edge.min(1.0), |a, c| a * c.shows(x, y));
                            if a <= 0.0 {
                                continue;
                            }
                            let (u, v) = ((u - 0.5).clamp(0.0, w as f32 - 1.0), (v - 0.5).clamp(0.0, h as f32 - 1.0));
                            let (x0, y0) = (u as usize, v as usize);
                            let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
                            let (tx, ty) = (u - x0 as f32, v - y0 as f32);
                            let mut col = [0.0f32; 4];
                            for c in 0..if keyed { 4 } else { 3 } {
                                let g = |x: usize, y: usize| p.data[(y * w + x) * 4 + c] as f32;
                                let top = g(x0, y0) + (g(x1, y0) - g(x0, y0)) * tx;
                                let low = g(x0, y1) + (g(x1, y1) - g(x0, y1)) * tx;
                                col[c] = top + (low - top) * ty;
                            }
                            let a = if keyed { a * col[3] / 255.0 } else { a };
                            if a <= 0.0 {
                                continue;
                            }
                            for c in 0..3 {
                                let mut s = col[c];
                                if mode != Blend::Normal {
                                    s = mode.mix(px[c] as f32 / 255.0, s / 255.0) * 255.0;
                                }
                                px[c] = (px[c] as f32 + (s - px[c] as f32) * a + 0.5) as u8;
                            }
                        }
                    }
                });
            }
        });
    }

    pub fn frame(&mut self, plan: &RenderPlan, k: i64) -> Result<PreviewFrame> {
        let mut out = self.compose(plan, k, true)?;
        if let Some(split) = self.compare {
            let before = self.compose(plan, k, false)?;
            let n = (split.clamp(0.0, 1.0) * self.width as f32) as usize * 4;
            let stride = self.width as usize * 4;
            for (a, b) in out.rgba.chunks_mut(stride).zip(before.rgba.chunks(stride)) {
                a[..n].copy_from_slice(&b[..n]);
            }
        }
        if self.text {
            let fps = plan.frame_rate.to_f64();
            for cue in plan.texts.iter().filter(|c| k >= c.start_frame && k < c.end_frame) {
                self.titles.draw(&mut out.rgba, self.width, self.height, cue, k, fps);
            }
        }
        Ok(out)
    }

    fn compose(&mut self, plan: &RenderPlan, k: i64, graded: bool) -> Result<PreviewFrame> {
        let mut out = self.black();
        let Some(seg) = plan.video.iter().find(|s| k >= s.start_frame && k < s.start_frame + s.frames) else {
            return Ok(out);
        };
        let now = frames_to_time(k, plan.frame_rate);
        for (i, l) in seg.layers.iter().enumerate() {
            let opacity = l.opacity(now);
            if opacity <= 0.0 {
                continue;
            }
            let nth = seg.layers[..i].iter().filter(|o| o.asset_id == l.asset_id).count();
            let places: Vec<(Place, bool)> = l.places.iter().map(|p| (p.at(now), p.frame)).collect();
            // the largest size a move reaches: a new decode size per frame would
            // mean a new seek per frame
            let zoom: f64 = l.places.iter().map(|p| p.keys.iter().map(|k| k.place.scale).fold(0.0, f32::max) as f64).product();
            let t = l.source_time(k - seg.start_frame, plan.frame_rate);
            let Some(mut p) = self.picture((l.asset_id, nth), t, zoom)? else { continue };
            if let Some(key) = l.chroma {
                // from the colours as filmed, so a correction cannot undo the key
                write_matte(&mut p, key);
            }
            if graded {
                if let Some(cube) = self.grader.bake(&l.grades)? {
                    cube.apply_rgba(&mut p.data, p.size.0 as usize, 0);
                }
            }
            let clear = plan.see_through.contains(&l.asset_id);
            if l.covers() && !clear {
                // bars beside a picture of another shape hide what is below
                out = self.black();
                self.put(&mut out.rgba, &p);
            } else {
                self.blend(&mut out.rgba, &p, &places, opacity, clear || l.chroma.is_some());
            }
            out.asset = Some(l.asset_id);
            out.source_frame = Some(p.index);
        }
        Ok(out)
    }
}
