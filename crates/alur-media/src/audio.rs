//! Sound for playback, loudness and export: a seekable reader that streams
//! one source as f32 at a fixed rate, and the mixer that evaluates a render
//! plan over a block of timeline samples. Export uses this same mixer, so
//! what is heard is what is written.

use crate::decode::init;
use alur_core::model::{Id, Ramp};
use crate::fx::{gain, TrackChain, Limiter};
use alur_core::render::{AudioSegment, RenderPlan, TrackMix};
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
    /// interleaved output channels, 1 or 2
    ch: usize,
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
    /// Mono downmix, for analysis and waveforms.
    pub fn open(path: &Path, rate: u32) -> Result<Self> {
        Self::open_as(path, rate, 1)
    }

    pub fn open_as(path: &Path, rate: u32, ch: usize) -> Result<Self> {
        init();
        let ictx = ff::format::input(path)?;
        let st = ictx.streams().best(ff::media::Type::Audio).ok_or_else(|| anyhow!("no audio stream"))?;
        let idx = st.index();
        let tb = f64::from(st.time_base());
        let dec = ff::codec::context::Context::from_parameters(st.parameters())?.decoder().audio()?;
        Ok(AudioReader { ictx, idx, dec, rs: None, rate, ch, tb, buf: VecDeque::new(), buf_start: 0, anchored: true, eof: false })
    }

    fn buf_end(&self) -> i64 {
        self.buf_start + (self.buf.len() / self.ch) as i64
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
        // a mono source goes to both sides at full level; the resampler's own
        // upmix would drop it by 3 dB
        let double = self.ch == 2 && f.channels() == 1;
        if self.rs.is_none() {
            self.rs = Some(ff::software::resampling::Context::get(
                f.format(),
                f.channel_layout(),
                f.rate(),
                ff::format::Sample::F32(ff::format::sample::Type::Packed),
                if self.ch == 1 || double { ff::ChannelLayout::MONO } else { ff::ChannelLayout::STEREO },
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
            if self.ch == 2 && !double {
                self.buf.extend(o.plane::<(f32, f32)>(0)[..o.samples()].iter().flat_map(|v| [v.0, v.1]));
            } else {
                let p = &o.plane::<f32>(0)[..o.samples()];
                if double {
                    self.buf.extend(p.iter().flat_map(|v| [*v, *v]));
                } else {
                    self.buf.extend(p);
                }
            }
        }
        Ok(())
    }

    /// `n` frames (of `ch` samples) starting at source frame `start`. Before 0
    /// and after the end of the stream the result is silence.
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
        let ch = self.ch;
        let mut out = vec![0.0f32; n * ch];
        for (i, o) in out.chunks_mut(ch).enumerate() {
            let s = start + i as i64;
            if s >= self.buf_start && s < self.buf_end() {
                let at = (s - self.buf_start) as usize * ch;
                for (c, v) in o.iter_mut().enumerate() {
                    *v = self.buf[at + c];
                }
            }
        }
        // keep a little history for small backward steps
        let keep_from = start - self.rate as i64 / 10;
        let drop = (keep_from - self.buf_start).clamp(0, (self.buf.len() / ch) as i64);
        self.buf.drain(..drop as usize * ch);
        self.buf_start += drop;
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

/// Seconds of source sound, kept so playing backwards does not seek for
/// every block.
type Chunks = HashMap<i64, Vec<f32>>;

/// `n` stereo frames of a clip whose speed changes, `at` seconds after the
/// segment starts; `src` is its source position there, in samples.
fn ramped(reader: &mut AudioReader, chunks: &mut Chunks, src: f64, ramp: &Ramp, at: f64, n: usize, rate: u32) -> Result<Vec<f32>> {
    let r = rate as f64;
    let pos = |i: usize| src + ramp.offset(at + i as f64 / r) * r;
    let widest = ramp.speed(at).max(ramp.speed(at + n as f64 / r)).max(1.0).ceil() as i64;
    load(reader, chunks, pos(0).floor() as i64 - 1, pos(n).ceil() as i64 + widest + 2, rate)?;
    let mut out = Vec::with_capacity(n * 2);
    for i in 0..n {
        let x = pos(i);
        // the stretch averaged grows with the speed without steps, which
        // would be heard
        let wide = ramp.speed(at + i as f64 / r).max(1.0);
        let (x0, f) = (x.floor() as i64, (x - x.floor()) as f32);
        for c in 0..2 {
            let mut v = 0.0;
            for t in 0..wide.ceil() as i64 {
                let share = (wide - t as f64).min(1.0) as f32;
                v += share * (sample(chunks, x0 + t, c, rate) * (1.0 - f) + sample(chunks, x0 + t + 1, c, rate) * f);
            }
            out.push(v / wide as f32);
        }
    }
    Ok(out)
}

fn sample(chunks: &Chunks, x: i64, c: usize, rate: u32) -> f32 {
    let size = rate as i64;
    chunks[&x.div_euclid(size)][x.rem_euclid(size) as usize * 2 + c]
}

/// Read the chunks that hold source samples `from..=to`.
fn load(reader: &mut AudioReader, chunks: &mut Chunks, from: i64, to: i64, rate: u32) -> Result<()> {
    let size = rate as i64;
    let (first, last) = (from.div_euclid(size), to.div_euclid(size));
    chunks.retain(|k, _| *k >= first - 1 && *k <= last + 1);
    for k in first..=last {
        if !chunks.contains_key(&k) {
            chunks.insert(k, reader.read(k * size, size as usize)?);
        }
    }
    Ok(())
}

/// `n` stereo frames from `at` on, at `speed` source samples per sample. The
/// pitch follows the speed, as on tape.
fn retimed(reader: &mut AudioReader, chunks: &mut Chunks, src: f64, speed: f64, at: i64, n: usize, rate: u32) -> Result<Vec<f32>> {
    let pos = |i: i64| src + (at + i) as f64 * speed - if speed < 0.0 { 1.0 } else { 0.0 };
    let (p, q) = (pos(0), pos(n as i64));
    // faster than normal averages what it skips, so high sounds do not alias
    let taps = speed.abs().ceil() as i64;
    load(reader, chunks, p.min(q).floor() as i64 - 1, p.max(q).ceil() as i64 + taps + 1, rate)?;
    let mut out = Vec::with_capacity(n * 2);
    for i in 0..n as i64 {
        let x = pos(i);
        let (x0, f) = (x.floor() as i64, (x - x.floor()) as f32);
        for c in 0..2 {
            let mut v = 0.0;
            for t in 0..taps {
                v += sample(chunks, x0 + t, c, rate) * (1.0 - f) + sample(chunks, x0 + t + 1, c, rate) * f;
            }
            out.push(v / taps as f32);
        }
    }
    Ok(out)
}

fn samples(t: Time, rate: u32) -> i64 {
    t.mul(Rational::int(rate as i64)).floor()
}

/// Loudest sample per side.
pub type Peak = [f32; 2];

#[derive(Clone, Debug, Default)]
pub struct Levels {
    pub tracks: Vec<(usize, Peak)>,
    pub master: Peak,
}

/// Mixes a render plan to interleaved stereo; one reader per (asset, track).
pub struct AudioMix {
    pub rate: u32,
    sources: HashMap<Id, PathBuf>,
    readers: HashMap<(Id, usize), AudioReader>,
    /// sources that could not be opened (moved or damaged); they play as
    /// silence so the rest of the timeline keeps going
    failed: HashSet<Id>,
    chunks: HashMap<(Id, usize), Chunks>,
    chains: HashMap<usize, TrackChain>,
    limiter: Limiter,
    /// where the filters' memory belongs; anywhere else starts clean
    next: i64,
    pub levels: Levels,
}

impl AudioMix {
    pub fn new(rate: u32) -> Self {
        AudioMix {
            rate,
            sources: HashMap::new(),
            readers: HashMap::new(),
            failed: HashSet::new(),
            chunks: HashMap::new(),
            chains: HashMap::new(),
            limiter: Limiter::new(rate),
            next: i64::MIN,
            levels: Levels::default(),
        }
    }

    pub fn set_source(&mut self, asset: Id, path: PathBuf) {
        self.failed.remove(&asset);
        if self.sources.get(&asset) != Some(&path) {
            self.readers.retain(|(a, _), _| *a != asset);
            self.chunks.retain(|(a, _), _| *a != asset);
            self.sources.insert(asset, path);
        }
    }

    pub fn has_failed(&self) -> bool {
        !self.failed.is_empty()
    }

    fn segment(&mut self, seg: &AudioSegment, start: i64, out: &mut [f32]) -> Result<()> {
        let rate = self.rate;
        let end = start + (out.len() / 2) as i64;
        let (s0, s1) = (samples(seg.start, rate), samples(seg.start + seg.duration, rate));
        let (a, b) = (start.max(s0), end.min(s1));
        if a >= b || self.failed.contains(&seg.asset_id) {
            return Ok(());
        }
        let Some(path) = self.sources.get(&seg.asset_id) else { return Ok(()) };
        let key = (seg.asset_id, seg.track_index);
        if !self.readers.contains_key(&key) {
            match AudioReader::open_as(path, rate, 2) {
                Ok(r) => self.readers.insert(key, r),
                Err(e) => {
                    eprintln!("audio source {}: {e}", path.display());
                    self.failed.insert(seg.asset_id);
                    return Ok(());
                }
            };
        }
        let reader = self.readers.get_mut(&key).unwrap();
        let src = samples(seg.source_in, rate);
        let block = if !seg.speed_keys.is_empty() {
            let chunks = self.chunks.entry(key).or_default();
            let ramp = Ramp::new(&seg.speed_keys, seg.speed);
            let at = a as f64 / rate as f64 - seg.start.to_f64();
            ramped(reader, chunks, seg.source_in.to_f64() * rate as f64, &ramp, at, (b - a) as usize, rate)?
        } else if seg.speed == Rational::int(1) {
            reader.read(src + (a - s0), (b - a) as usize)?
        } else {
            let chunks = self.chunks.entry(key).or_default();
            retimed(reader, chunks, src as f64, seg.speed.to_f64(), a - s0, (b - a) as usize, rate)?
        };
        let g = gain(seg.gain_db);
        // 2 ms ramp where a clip starts or stops in the middle of a sound
        let guard = (rate / 500) as f32;
        let fades: Vec<[f32; 4]> = seg
            .fades
            .iter()
            .map(|f| [f.start, f.end, f.fade_in, f.fade_out].map(|t| samples(t, rate) as f32))
            .collect();
        let off = (a - start) as usize;
        for (i, v) in block.chunks(2).enumerate() {
            let t = a + i as i64;
            let mut k = g;
            if !seg.joined_in {
                k *= (((t - s0) as f32 + 0.5) / guard).min(1.0);
            }
            if !seg.joined_out {
                k *= (((s1 - t) as f32 - 0.5) / guard).min(1.0);
            }
            for [from, to, up, down] in &fades {
                let t = t as f32;
                if *up > 0.0 {
                    k *= ((t - from) / up).clamp(0.0, 1.0);
                }
                if *down > 0.0 {
                    k *= ((to - t) / down).clamp(0.0, 1.0);
                }
            }
            out[(off + i) * 2] += v[0] * k;
            out[(off + i) * 2 + 1] += v[1] * k;
        }
        Ok(())
    }

    /// Interleaved stereo mix of timeline samples [start, start + n), through
    /// track effects, faders, master fader and limiter.
    pub fn render(&mut self, plan: &RenderPlan, start: i64, n: usize) -> Result<Vec<f32>> {
        self.mix(plan, start, n, None)
    }

    /// One track after its effects and fader, before the master: a stem.
    pub fn render_stem(&mut self, plan: &RenderPlan, track: usize, start: i64, n: usize) -> Result<Vec<f32>> {
        self.mix(plan, start, n, Some(track))
    }

    fn mix(&mut self, plan: &RenderPlan, start: i64, n: usize, stem: Option<usize>) -> Result<Vec<f32>> {
        if start != self.next {
            self.chains.clear();
            self.limiter.reset();
        }
        self.next = start + n as i64;
        let mut tracks: Vec<TrackMix> = plan.tracks.clone();
        for s in &plan.audio {
            if !tracks.iter().any(|t| t.index == s.track_index) {
                tracks.push(TrackMix { index: s.track_index, ..Default::default() });
            }
        }
        let mut out = vec![0.0f32; n * 2];
        let mut levels = Levels::default();
        // speech goes first: its sound tells the others when to duck
        if !tracks.iter().any(|t| t.fx.speech) {
            if let Some(t) = tracks.first_mut() {
                t.fx.speech = true;
            }
        }
        tracks.sort_by_key(|t| !t.fx.speech);
        let ducking = tracks.iter().any(|t| !t.fx.speech && t.fx.duck_db.is_some());
        let mut key = vec![0.0f32; n * 2];
        for t in &tracks {
            if stem.is_some_and(|x| x != t.index) && !(t.fx.speech && ducking) {
                continue;
            }
            let mut buf = vec![0.0f32; n * 2];
            for seg in plan.audio.iter().filter(|s| s.track_index == t.index) {
                self.segment(seg, start, &mut buf)?;
            }
            let rate = self.rate;
            let chain = self.chains.entry(t.index).or_insert_with(|| TrackChain::new(rate));
            chain.run(&t.fx, &mut buf, (!t.fx.speech).then_some(&key[..]));
            let g = gain(t.gain_db);
            // balance: the far side falls, the near side keeps its level
            let (l, r) = (g * (1.0 - t.pan.max(0.0)), g * (1.0 + t.pan.min(0.0)));
            let mut peak = [0f32; 2];
            for v in buf.chunks_mut(2) {
                v[0] *= l;
                v[1] *= r;
                peak = [peak[0].max(v[0].abs()), peak[1].max(v[1].abs())];
            }
            levels.tracks.push((t.index, peak));
            if t.fx.speech {
                for (k, v) in key.iter_mut().zip(&buf) {
                    *k += v;
                }
            }
            if stem.is_none_or(|x| x == t.index) {
                for (o, v) in out.iter_mut().zip(&buf) {
                    *o += v;
                }
            }
        }
        if stem.is_none() {
            let g = gain(plan.master.gain_db);
            for v in out.iter_mut() {
                *v *= g;
            }
            if let Some(c) = plan.master.limiter_db {
                self.limiter.run(gain(c), &mut out);
            }
        }
        for v in out.chunks(2) {
            levels.master = [levels.master[0].max(v[0].abs()), levels.master[1].max(v[1].abs())];
        }
        self.levels = levels;
        Ok(out)
    }
}
