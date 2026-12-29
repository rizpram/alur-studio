//! Audio for preview playback: a seekable reader that streams one source
//! as mono f32 at a fixed rate, and a mixer that evaluates the render plan's
//! audio segments over a block of timeline samples.
//!
//! Mono is a preview simplification: interview material is usually mono
//! per source; stereo monitoring belongs to the mixer work in G4.

use crate::decode::init;
use alur_core::model::Id;
use alur_core::render::RenderPlan;
use alur_core::time::{Rational, Time};
use anyhow::{anyhow, bail, Result};
use ffmpeg_next as ff;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};

pub struct AudioReader {
    ictx: ff::format::context::Input,
    idx: usize,
    dec: ff::decoder::Audio,
    rs: Option<ff::software::resampling::Context>,
    rate: u32,
    tb: f64,
    buf: VecDeque<f32>,
    /// source sample index (at `rate`) of buf[0]
    buf_start: i64,
    anchored: bool,
    eof: bool,
}

// FFmpeg contexts are used from one thread at a time (behind a Mutex).
unsafe impl Send for AudioReader {}

impl AudioReader {
    pub fn open(path: &Path, rate: u32) -> Result<Self> {
        init();
        let ictx = ff::format::input(path)?;
        let st = ictx.streams().best(ff::media::Type::Audio).ok_or_else(|| anyhow!("no audio stream"))?;
        let idx = st.index();
        let tb = f64::from(st.time_base());
        let dec = ff::codec::context::Context::from_parameters(st.parameters())?.decoder().audio()?;
        Ok(AudioReader { ictx, idx, dec, rs: None, rate, tb, buf: VecDeque::new(), buf_start: 0, anchored: true, eof: false })
    }

    fn buf_end(&self) -> i64 {
        self.buf_start + self.buf.len() as i64
    }

    fn seek(&mut self, sample: i64) -> Result<()> {
        let secs = (sample.max(0) as f64) / self.rate as f64;
        let ts = (secs / self.tb) as i64;
        unsafe {
            let r = ff::sys::av_seek_frame(self.ictx.as_mut_ptr(), self.idx as i32, ts, ff::sys::AVSEEK_FLAG_BACKWARD);
            if r < 0 {
                bail!("audio seek failed ({r})");
            }
        }
        self.dec.flush();
        self.rs = None;
        self.buf.clear();
        self.anchored = false;
        self.eof = false;
        Ok(())
    }

    /// Decode packets until at least one frame was added or EOF.
    fn decode_more(&mut self) -> Result<()> {
        let mut frame = ff::frame::Audio::empty();
        loop {
            if self.dec.receive_frame(&mut frame).is_ok() {
                self.push(&mut frame)?;
                return Ok(());
            }
            match self.ictx.packets().next() {
                Some((s, p)) => {
                    if s.index() == self.idx {
                        self.dec.send_packet(&p)?;
                    }
                }
                None => {
                    if !self.eof {
                        let _ = self.dec.send_eof();
                        self.eof = true;
                        continue;
                    }
                    return Ok(());
                }
            }
        }
    }

    fn push(&mut self, f: &mut ff::frame::Audio) -> Result<()> {
        if f.channel_layout().is_empty() {
            f.set_channel_layout(ff::ChannelLayout::default(f.channels() as i32));
        }
        if self.rs.is_none() {
            self.rs = Some(ff::software::resampling::Context::get(
                f.format(),
                f.channel_layout(),
                f.rate(),
                ff::format::Sample::F32(ff::format::sample::Type::Packed),
                ff::ChannelLayout::MONO,
                self.rate,
            )?);
        }
        let mut o = ff::frame::Audio::empty();
        self.rs.as_mut().unwrap().run(f, &mut o)?;
        if !self.anchored {
            // first frame after a seek: place it by its timestamp
            let pts = f.pts().or(f.timestamp()).unwrap_or(0);
            self.buf_start = (pts as f64 * self.tb * self.rate as f64).round() as i64;
            self.anchored = true;
        }
        if o.samples() > 0 {
            let p: &[f32] = o.plane(0);
            self.buf.extend(&p[..o.samples()]);
        }
        Ok(())
    }

    /// `n` samples starting at source sample `start`. Before 0 and after the
    /// end of the stream the result is silence.
    pub fn read(&mut self, start: i64, n: usize) -> Result<Vec<f32>> {
        let end = start + n as i64;
        // jump when the wanted block is behind us or far ahead
        if start < self.buf_start || start > self.buf_end() + self.rate as i64 / 2 {
            self.seek(start)?;
        }
        while (!self.anchored || self.buf_end() < end) && !(self.eof && self.dec_drained()) {
            let before = (self.buf_end(), self.eof);
            self.decode_more()?;
            if (self.buf_end(), self.eof) == before && self.eof {
                break;
            }
        }
        let mut out = vec![0.0f32; n];
        for (i, o) in out.iter_mut().enumerate() {
            let s = start + i as i64;
            if s >= self.buf_start && s < self.buf_end() {
                *o = self.buf[(s - self.buf_start) as usize];
            }
        }
        // keep a little history for small backward steps
        let keep_from = start - self.rate as i64 / 10;
        while self.buf_start < keep_from && !self.buf.is_empty() {
            self.buf.pop_front();
            self.buf_start += 1;
        }
        Ok(out)
    }

    fn dec_drained(&mut self) -> bool {
        let mut frame = ff::frame::Audio::empty();
        if self.dec.receive_frame(&mut frame).is_ok() {
            let _ = self.push(&mut frame);
            return false;
        }
        true
    }
}

fn samples(t: Time, rate: u32) -> i64 {
    t.mul(Rational::int(rate as i64)).floor()
}

/// Mixes the plan's audio segments; one reader per (asset, track).
pub struct AudioMix {
    pub rate: u32,
    sources: HashMap<Id, PathBuf>,
    readers: HashMap<(Id, usize), AudioReader>,
    /// sources that could not be opened (moved or damaged); they play as
    /// silence so the rest of the timeline keeps going
    failed: HashSet<Id>,
}

impl AudioMix {
    pub fn new(rate: u32) -> Self {
        AudioMix { rate, sources: HashMap::new(), readers: HashMap::new(), failed: HashSet::new() }
    }

    pub fn set_source(&mut self, asset: Id, path: PathBuf) {
        self.failed.remove(&asset);
        if self.sources.get(&asset) != Some(&path) {
            self.readers.retain(|(a, _), _| *a != asset);
            self.sources.insert(asset, path);
        }
    }

    /// Mono mix of timeline samples [start, start + n).
    pub fn render(&mut self, plan: &RenderPlan, start: i64, n: usize) -> Result<Vec<f32>> {
        let mut out = vec![0.0f32; n];
        let end = start + n as i64;
        for seg in &plan.audio {
            let (s0, s1) = (samples(seg.start, self.rate), samples(seg.start + seg.duration, self.rate));
            let (a, b) = (start.max(s0), end.min(s1));
            if a >= b {
                continue;
            }
            let Some(path) = self.sources.get(&seg.asset_id) else { continue };
            let key = (seg.asset_id, seg.track_index);
            if self.failed.contains(&seg.asset_id) {
                continue;
            }
            if !self.readers.contains_key(&key) {
                match AudioReader::open(path, self.rate) {
                    Ok(r) => self.readers.insert(key, r),
                    Err(e) => {
                        eprintln!("audio source {}: {e}", path.display());
                        self.failed.insert(seg.asset_id);
                        continue;
                    }
                };
            }
            let src = samples(seg.source_in, self.rate) + (a - s0);
            let block = self.readers.get_mut(&key).unwrap().read(src, (b - a) as usize)?;
            let g = 10f32.powf(seg.gain_db / 20.0);
            for (i, v) in block.into_iter().enumerate() {
                out[(a - start) as usize + i] += v * g;
            }
        }
        Ok(out)
    }
}
