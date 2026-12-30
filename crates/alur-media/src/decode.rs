//! In-process decoding through the FFmpeg libraries (dynamically linked).

use anyhow::{anyhow, bail, Context, Result};
use ffmpeg_next as ff;
use ff::format::Pixel;
use ff::software::scaling;
use std::path::Path;
use std::sync::Once;

static INIT: Once = Once::new();
pub fn init() {
    INIT.call_once(|| {
        ff::init().expect("ffmpeg init");
        ff::util::log::set_level(ff::util::log::Level::Error);
    });
}

/// WebM keeps transparency beside the picture, and only libvpx reads it;
/// FFmpeg's own VP8 and VP9 decoders would show such a file on black.
pub fn alpha_decoder(st: &ff::format::stream::Stream) -> Option<ff::Codec> {
    if st.metadata().get("alpha_mode") != Some("1") {
        return None;
    }
    ff::decoder::find_by_name(match st.parameters().id() {
        ff::codec::Id::VP8 => "libvpx",
        ff::codec::Id::VP9 => "libvpx-vp9",
        _ => return None,
    })
}

/// Whether the pixel format itself has transparency.
pub fn has_alpha(p: Pixel) -> bool {
    // SAFETY: the descriptors are static tables; unknown formats give null.
    unsafe {
        let d = ff::sys::av_pix_fmt_desc_get(p.into());
        !d.is_null() && (*d).flags & ff::sys::AV_PIX_FMT_FLAG_ALPHA as u64 != 0
    }
}

/// How the pictures of a file must be turned to be upright, as phones note
/// it. Only quarter turns and mirrors, which is all that cameras write.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Turn {
    /// width and height change places
    swap: bool,
    /// read the source from its right (bottom) end
    flip_x: bool,
    flip_y: bool,
}

/// The display matrix of a stream: a point (x, y) of the file is shown at
/// (a x + c y, b x + d y).
fn display_matrix(st: &ff::format::stream::Stream) -> Option<[i32; 4]> {
    // SAFETY: codecpar lives as long as the stream; the side data is read
    // only when it holds the nine numbers of a matrix.
    unsafe {
        let par = (*st.as_ptr()).codecpar;
        let sd = ff::sys::av_packet_side_data_get((*par).coded_side_data, (*par).nb_coded_side_data, ff::sys::AVPacketSideDataType::AV_PKT_DATA_DISPLAYMATRIX);
        if sd.is_null() || (*sd).size < 36 {
            return None;
        }
        let m = std::slice::from_raw_parts((*sd).data as *const [u8; 4], 9);
        let at = |i: usize| i32::from_ne_bytes(m[i]);
        Some([at(0), at(1), at(3), at(4)])
    }
}

impl Turn {
    fn of(m: Option<[i32; 4]>) -> Turn {
        let Some([a, b, c, d]) = m else { return Turn::default() };
        if a.unsigned_abs() >= b.unsigned_abs() {
            Turn { swap: false, flip_x: a < 0, flip_y: d < 0 }
        } else {
            Turn { swap: true, flip_x: b < 0, flip_y: c < 0 }
        }
    }

    /// `w` x `h` tightly packed pixels of `N` bytes, turned.
    fn run<const N: usize>(self, data: &[u8], stride: usize, w: usize, h: usize) -> Vec<u8> {
        let (ow, oh) = if self.swap { (h, w) } else { (w, h) };
        let mut out = vec![0u8; ow * oh * N];
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).min(4);
        let part = oh.div_ceil(threads).max(1);
        std::thread::scope(|s| {
            for (i, chunk) in out.chunks_mut(part * ow * N).enumerate() {
                s.spawn(move || {
                    for (j, row) in chunk.chunks_mut(ow * N).enumerate() {
                        for (x, px) in row.chunks_mut(N).enumerate() {
                            let (u, v) = if self.swap { (i * part + j, x) } else { (x, i * part + j) };
                            let u = if self.flip_x { w - 1 - u } else { u };
                            let v = if self.flip_y { h - 1 - v } else { v };
                            px.copy_from_slice(&data[v * stride + u * N..][..N]);
                        }
                    }
                });
            }
        });
        out
    }
}

pub struct VideoFrame {
    /// Frame index in source frame numbering (pts * fps).
    pub index: i64,
    pub width: u32,
    pub height: u32,
    pub stride: usize,
    pub data: Vec<u8>,
}

pub struct VideoReader {
    ictx: ff::format::context::Input,
    stream_index: usize,
    decoder: ff::decoder::Video,
    time_base: ff::Rational,
    start_pts: i64,
    pub fps: (i32, i32),
    scaler: Option<scaling::Context>,
    out_w: u32,
    out_h: u32,
    out_fmt: Pixel,
    eof_sent: bool,
    turn: Turn,
    pub decoded_frames: u64,
}

// SAFETY: FFmpeg demuxer/decoder/scaler contexts are not tied to the thread
// that created them; they only must not be used from two threads at once.
// VideoReader is moved between threads (e.g. behind a Mutex) but never
// shared, so sending it is sound.
unsafe impl Send for VideoReader {}

impl VideoReader {
    /// `out_fmt` RGBA approximates the cost of handing frames to a viewer;
    /// GRAY8 is used for code reading in verification.
    pub fn open(path: &Path, out_w: u32, out_h: u32, out_fmt: Pixel, threads: usize) -> Result<Self> {
        init();
        let ictx = ff::format::input(path).with_context(|| format!("open {}", path.display()))?;
        let st = ictx.streams().best(ff::media::Type::Video).ok_or_else(|| anyhow!("no video stream"))?;
        let stream_index = st.index();
        let time_base = st.time_base();
        let start_pts = if st.start_time() == i64::MIN { 0 } else { st.start_time() };
        let r = st.avg_frame_rate();
        let see_through = alpha_decoder(&st);
        let turn = Turn::of(display_matrix(&st));
        let mut cctx = ff::codec::context::Context::from_parameters(st.parameters())?;
        if threads != 1 {
            cctx.set_threading(ff::threading::Config { kind: ff::threading::Type::Frame, count: threads });
        }
        let decoder = match see_through {
            Some(c) => cctx.decoder().open_as(c)?.video()?,
            None => cctx.decoder().video()?,
        };
        Ok(VideoReader {
            ictx,
            stream_index,
            decoder,
            time_base,
            start_pts,
            fps: (r.numerator(), r.denominator()),
            scaler: None,
            out_w,
            out_h,
            out_fmt,
            eof_sent: false,
            turn,
            decoded_frames: 0,
        })
    }

    fn pts_to_index(&self, pts: i64) -> i64 {
        let num = (pts - self.start_pts) as i128 * self.time_base.numerator() as i128 * self.fps.0 as i128;
        let den = self.time_base.denominator() as i128 * self.fps.1 as i128;
        ((2 * num + den) / (2 * den)) as i64 // round
    }

    fn index_to_pts(&self, idx: i64) -> i64 {
        let num = idx as i128 * self.fps.1 as i128 * self.time_base.denominator() as i128;
        let den = self.fps.0 as i128 * self.time_base.numerator() as i128;
        (num / den) as i64 + self.start_pts
    }

    fn convert(&mut self, f: &ff::frame::Video) -> Result<VideoFrame> {
        // scaled lying down, as it is in the file, then turned
        let (w, h) = if self.turn.swap { (self.out_h, self.out_w) } else { (self.out_w, self.out_h) };
        if self.scaler.is_none() {
            let mut sc = scaling::Context::get(f.format(), f.width(), f.height(), self.out_fmt, w, h, scaling::Flags::BILINEAR)?;
            source_matrix(&mut sc, f);
            self.scaler = Some(sc);
        }
        let mut out = ff::frame::Video::empty();
        self.scaler.as_mut().unwrap().run(f, &mut out)?;
        let pts = f.timestamp().or(f.pts()).unwrap_or(0);
        if self.turn != Turn::default() {
            let (px, turn) = (if self.out_fmt == Pixel::GRAY8 { 1 } else { 4 }, self.turn);
            let run = if px == 1 { Turn::run::<1> } else { Turn::run::<4> };
            let data = run(turn, out.data(0), out.stride(0), w as usize, h as usize);
            return Ok(VideoFrame { index: self.pts_to_index(pts), width: self.out_w, height: self.out_h, stride: self.out_w as usize * px, data });
        }
        Ok(VideoFrame {
            index: self.pts_to_index(pts),
            width: out.width(),
            height: out.height(),
            stride: out.stride(0),
            data: out.data(0).to_vec(),
        })
    }

    /// Size of the pictures as shown, before scaling.
    pub fn source_size(&self) -> (u32, u32) {
        let (w, h) = (self.decoder.width(), self.decoder.height());
        if self.turn.swap { (h, w) } else { (w, h) }
    }

    /// Change the output size; takes effect with the next frame.
    pub fn set_output(&mut self, w: u32, h: u32) {
        self.scaler = None;
        self.out_w = w;
        self.out_h = h;
    }

    /// Decode the next frame in presentation order.
    pub fn next_frame(&mut self) -> Result<Option<VideoFrame>> {
        let mut decoded = ff::frame::Video::empty();
        loop {
            if self.decoder.receive_frame(&mut decoded).is_ok() {
                self.decoded_frames += 1;
                return Ok(Some(self.convert(&decoded)?));
            }
            if self.eof_sent {
                return Ok(None);
            }
            let mut got = false;
            for (s, packet) in self.ictx.packets() {
                if s.index() == self.stream_index {
                    self.decoder.send_packet(&packet)?;
                    got = true;
                    break;
                }
            }
            if !got {
                self.decoder.send_eof()?;
                self.eof_sent = true;
            }
        }
    }

    /// Seek for playback: the wanted frame, else the first one after it,
    /// else the last frame of the file. `None` only for an empty stream.
    pub fn seek_near(&mut self, idx: i64) -> Result<Option<VideoFrame>> {
        let mut last = None;
        // near the end some files refuse the seek or hold no later frame
        for from in [idx, (idx - 2 * self.fps.0 as i64 / self.fps.1.max(1) as i64).max(0), 0] {
            if self.jump(from).is_err() {
                continue;
            }
            while let Some(f) = self.next_frame()? {
                let done = f.index >= idx;
                last = Some(f);
                if done {
                    break;
                }
            }
            if last.is_some() {
                break;
            }
        }
        Ok(last)
    }

    fn jump(&mut self, idx: i64) -> Result<()> {
        let pts = self.index_to_pts(idx);
        // seek in stream timebase on this stream
        unsafe {
            let r = ff::sys::av_seek_frame(self.ictx.as_mut_ptr(), self.stream_index as i32, pts, ff::sys::AVSEEK_FLAG_BACKWARD);
            if r < 0 {
                bail!("seek failed ({r})");
            }
        }
        self.decoder.flush();
        self.eof_sent = false;
        Ok(())
    }

    /// Frame-accurate seek: jump to the keyframe before, then decode
    /// forward until the exact frame. Returns that frame.
    pub fn seek_frame(&mut self, idx: i64) -> Result<VideoFrame> {
        self.jump(idx)?;
        loop {
            match self.next_frame()? {
                Some(f) if f.index >= idx => {
                    if f.index != idx {
                        bail!("seek landed on frame {} instead of {}", f.index, idx);
                    }
                    return Ok(f);
                }
                Some(_) => continue,
                None => bail!("frame {idx} beyond end of stream"),
            }
        }
    }
}

/// swscale assumes BT.601 unless told; HD cameras write BT.709, so without
/// this every HD picture comes out with shifted reds and greens.
fn source_matrix(sc: &mut scaling::Context, f: &ff::frame::Video) {
    use ff::color::{Range, Space};
    let full = f.color_range() == Range::JPEG || matches!(f.format(), Pixel::YUVJ420P | Pixel::YUVJ422P | Pixel::YUVJ444P);
    let matrix = match f.color_space() {
        Space::BT709 => ff::sys::SWS_CS_ITU709,
        Space::BT470BG | Space::SMPTE170M => ff::sys::SWS_CS_ITU601,
        Space::BT2020NCL | Space::BT2020CL => ff::sys::SWS_CS_BT2020,
        _ if f.height() >= 720 => ff::sys::SWS_CS_ITU709,
        _ => ff::sys::SWS_CS_ITU601,
    };
    // SAFETY: the context is live; the tables are static in libswscale.
    // A refusal (RGB sources) leaves the defaults, which are right for them.
    unsafe {
        let from = ff::sys::sws_getCoefficients(matrix as i32);
        let to = ff::sys::sws_getCoefficients(ff::sys::SWS_CS_ITU709 as i32);
        ff::sys::sws_setColorspaceDetails(sc.as_mut_ptr(), from, full as i32, to, 1, 0, 1 << 16, 1 << 16);
    }
}

/// Decode a whole audio stream to mono f32 at `rate` (for analysis).
pub fn decode_audio_mono(path: &Path, rate: u32) -> Result<Vec<f32>> {
    init();
    let mut ictx = ff::format::input(path)?;
    let st = ictx.streams().best(ff::media::Type::Audio).ok_or_else(|| anyhow!("no audio stream"))?;
    let idx = st.index();
    let mut dec = ff::codec::context::Context::from_parameters(st.parameters())?.decoder().audio()?;
    let mut rs: Option<ff::software::resampling::Context> = None;
    let mut out = Vec::new();
    let mut frame = ff::frame::Audio::empty();
    let push = |rs: &mut ff::software::resampling::Context, f: Option<&ff::frame::Audio>, out: &mut Vec<f32>| -> Result<()> {
        let mut o = ff::frame::Audio::empty();
        match f {
            Some(f) => {
                rs.run(f, &mut o)?;
            }
            None => {
                if rs.flush(&mut o)?.is_none() && o.samples() == 0 {
                    return Ok(());
                }
            }
        }
        if o.samples() > 0 {
            let p: &[f32] = o.plane(0);
            out.extend_from_slice(&p[..o.samples()]);
        }
        Ok(())
    };
    let mut handle = |dec: &mut ff::decoder::Audio, rs: &mut Option<ff::software::resampling::Context>, out: &mut Vec<f32>| -> Result<()> {
        while dec.receive_frame(&mut frame).is_ok() {
            if frame.channel_layout().is_empty() {
                frame.set_channel_layout(ff::ChannelLayout::default(frame.channels() as i32));
            }
            if rs.is_none() {
                *rs = Some(ff::software::resampling::Context::get(
                    frame.format(),
                    frame.channel_layout(),
                    frame.rate(),
                    ff::format::Sample::F32(ff::format::sample::Type::Packed),
                    ff::ChannelLayout::MONO,
                    rate,
                )?);
            }
            push(rs.as_mut().unwrap(), Some(&frame), out)?;
        }
        Ok(())
    };
    for (s, p) in ictx.packets() {
        if s.index() == idx {
            dec.send_packet(&p)?;
            handle(&mut dec, &mut rs, &mut out)?;
        }
    }
    dec.send_eof()?;
    handle(&mut dec, &mut rs, &mut out)?;
    Ok(out)
}
