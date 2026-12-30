//! Export a render plan. Pictures come from the preview compositor reading
//! the originals and go to an ffmpeg process that only encodes; sound comes
//! from the playback mixer. One decoder per source keeps memory flat however
//! many cuts the timeline has.

use crate::audio::AudioMix;
use crate::listen::{together, Loud, PER_SEC};
use crate::loudness::{Loudness, Meter};
use crate::preview::{Preview, PreviewSource};
use alur_core::model::Id;
use alur_core::render::RenderPlan;
use alur_core::time::{frames_to_time, time_to_samples, Rational};
use anyhow::{anyhow, bail, Context, Result};
use serde::Serialize;
use std::collections::HashMap;
use std::io::{BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Instant;

#[derive(Clone, Debug)]
pub struct ExportSettings {
    pub width: u32,
    pub height: u32,
    pub sample_rate: u32,
    pub video_args: Vec<String>,
    pub audio_args: Vec<String>,
}

impl ExportSettings {
    pub fn h264_1080p() -> Self {
        ExportSettings {
            width: 1920,
            height: 1080,
            sample_rate: 48_000,
            // libx264 is the H.264 encoder of record (GPL build, ADR-0003);
            // OS hardware encoders can be added as a faster option later.
            video_args: ["-c:v", "libx264", "-preset", "veryfast", "-crf", "18", "-pix_fmt", "yuv420p"].map(String::from).to_vec(),
            audio_args: ["-c:a", "aac", "-b:a", "192k"].map(String::from).to_vec(),
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct ExportResult {
    pub path: PathBuf,
    pub wall_s: f64,
    pub realtime_factor: f64,
    pub segments_video: usize,
    pub segments_audio: usize,
    /// measured on the sound that was written
    pub loudness: Option<Loudness>,
}

pub struct MediaRef {
    pub path: PathBuf,
    pub fps: Rational,
}

/// What `export` leaves at its defaults.
pub struct Options<'a> {
    /// timeline frames [from, to)
    pub range: Option<(i64, i64)>,
    /// shape of the sequence frame; the output is cut from it
    pub aspect: f64,
    pub pos: (f32, f32),
    pub lut_dir: PathBuf,
    /// bring integrated loudness here (LUFS)
    pub target_lufs: Option<f64>,
    /// measured share done, 0..1; false cancels
    pub progress: &'a mut dyn FnMut(f64) -> bool,
}

pub const CANCELLED: &str = "cancelled";
/// Loudness is only ever raised to this sample peak.
const CEILING_DB: f32 = -1.0;

fn partial(out: &Path) -> PathBuf {
    let ext = out.extension().map_or("mp4".into(), |e| e.to_string_lossy().into_owned());
    out.with_extension(format!("partial.{ext}"))
}

/// Deletes the file unless told to keep it, on every way out.
struct Temp(PathBuf);
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn wav_header(rate: u32, bits: u16, float: bool, data: u64) -> Vec<u8> {
    let (block, len) = (2 * bits / 8, data.min(u32::MAX as u64 - 64) as u32);
    let mut h = b"RIFF".to_vec();
    h.extend((36 + len).to_le_bytes());
    h.extend(b"WAVEfmt ");
    h.extend(16u32.to_le_bytes());
    h.extend((if float { 3u16 } else { 1 }).to_le_bytes());
    h.extend(2u16.to_le_bytes());
    h.extend(rate.to_le_bytes());
    h.extend((rate * block as u32).to_le_bytes());
    h.extend(block.to_le_bytes());
    h.extend(bits.to_le_bytes());
    h.extend(b"data");
    h.extend(len.to_le_bytes());
    h
}

/// Timeline sample range of the exported frames.
fn sample_range(plan: &RenderPlan, (a, b): (i64, i64), rate: u32) -> (i64, i64) {
    let at = |f| time_to_samples(frames_to_time(f, plan.frame_rate), rate as i64);
    (at(a), at(b))
}

fn mixer(media: &HashMap<Id, MediaRef>, rate: u32) -> AudioMix {
    let mut m = AudioMix::new(rate);
    for (id, r) in media {
        m.set_source(*id, r.path.clone());
    }
    m
}

/// Measure the mix without writing anything.
pub fn measure(plan: &RenderPlan, media: &HashMap<Id, MediaRef>, range: (i64, i64), mut progress: impl FnMut(f64) -> bool) -> Result<Loudness> {
    let rate = 48_000;
    let mut mix = mixer(media, rate);
    let mut meter = Meter::new(rate)?;
    let (from, to) = sample_range(plan, range, rate);
    let mut at = from;
    while at < to {
        let n = (to - at).min(rate as i64 / 2);
        meter.add(&mix.render(plan, at, n as usize)?)?;
        at += n;
        if !progress((at - from) as f64 / (to - from) as f64) {
            bail!(CANCELLED);
        }
    }
    if mix.has_failed() {
        bail!("an audio file could not be read");
    }
    meter.result()
}

/// Loudness of one track after its effects and fader, over the 10 ms steps of
/// the timeline where `count` is true.
pub fn stem_level(plan: &RenderPlan, media: &HashMap<Id, MediaRef>, track: usize, count: &[bool], mut progress: impl FnMut(f64) -> bool) -> Result<Option<f32>> {
    let rate = 48_000;
    let hop = rate as usize / PER_SEC;
    let mut mix = mixer(media, rate);
    let mut loud = Loud::default();
    let mut levels = vec![];
    for (n, block) in count.chunks(PER_SEC / 2).enumerate() {
        let at = n * PER_SEC / 2 * hop;
        let s = mix.render_stem(plan, track, at as i64, block.len() * hop)?;
        let heard: Vec<f32> = s.chunks_exact(hop * 2).map(|b| loud.block(b)).collect();
        levels.extend(heard.into_iter().zip(block).filter(|(_, c)| **c).map(|(l, _)| l));
        if !progress((n * PER_SEC / 2) as f64 / count.len() as f64) {
            bail!(CANCELLED);
        }
    }
    if mix.has_failed() {
        bail!("an audio file could not be read");
    }
    Ok(together(levels.into_iter()))
}

/// One track as a 24-bit stereo WAV, after its effects and fader.
pub fn export_stem(plan: &RenderPlan, media: &HashMap<Id, MediaRef>, track: usize, range: (i64, i64), out: &Path, mut progress: impl FnMut(f64) -> bool) -> Result<()> {
    let rate = 48_000;
    let tmp = Temp(partial(out));
    let mut mix = mixer(media, rate);
    let (from, to) = sample_range(plan, range, rate);
    let bytes = (to - from) as u64 * 6;
    if bytes > u32::MAX as u64 - 64 {
        bail!("a WAV file cannot be longer than about 4 hours");
    }
    let mut w = BufWriter::new(std::fs::File::create(&tmp.0)?);
    w.write_all(&wav_header(rate, 24, false, bytes))?;
    let mut at = from;
    while at < to {
        let n = (to - at).min(rate as i64 / 2);
        for v in mix.render_stem(plan, track, at, n as usize)? {
            let i = (v.clamp(-1.0, 1.0) * 8_388_607.0).round() as i32;
            w.write_all(&i.to_le_bytes()[..3])?;
        }
        at += n;
        if !progress((at - from) as f64 / (to - from) as f64) {
            bail!(CANCELLED);
        }
    }
    if mix.has_failed() {
        bail!("an audio file could not be read");
    }
    w.flush()?;
    drop(w);
    std::fs::rename(&tmp.0, out)?;
    Ok(())
}

/// Write the mix as raw f32 stereo, levelled to the target when there is one.
fn write_sound(plan: &RenderPlan, media: &HashMap<Id, MediaRef>, range: (i64, i64), rate: u32, o: &mut Options, path: &Path) -> Result<Loudness> {
    let mut gain = 1.0f32;
    if let Some(target) = o.target_lufs {
        let now = measure(plan, media, range, |p| (o.progress)(p * 0.03))?;
        if let Some(i) = now.integrated {
            gain = 10f32.powf((target - i) as f32 / 20.0);
        }
    }
    let mut mix = mixer(media, rate);
    let mut meter = Meter::new(rate)?;
    let mut limiter = crate::fx::Limiter::new(rate);
    let (from, to) = sample_range(plan, range, rate);
    let mut w = BufWriter::new(std::fs::File::create(path)?);
    let mut at = from;
    while at < to {
        let n = (to - at).min(rate as i64 / 2);
        let mut b = mix.render(plan, at, n as usize)?;
        if gain != 1.0 {
            for v in b.iter_mut() {
                *v *= gain;
            }
            limiter.run(crate::fx::gain(CEILING_DB), &mut b);
        }
        meter.add(&b)?;
        for v in &b {
            w.write_all(&v.to_le_bytes())?;
        }
        at += n;
        if !(o.progress)(0.03 + 0.03 * (at - from) as f64 / (to - from) as f64) {
            bail!(CANCELLED);
        }
    }
    if mix.has_failed() {
        bail!("an audio file could not be read");
    }
    w.flush()?;
    meter.result()
}

/// Render to a temporary file and promote it only after ffmpeg finished
/// successfully, so a failed or cancelled export never looks complete.
pub fn export_with(plan: &RenderPlan, media: &HashMap<Id, MediaRef>, s: &ExportSettings, out: &Path, mut o: Options) -> Result<ExportResult> {
    let t = Instant::now();
    let fps = plan.frame_rate;
    let range = o.range.unwrap_or((0, plan.total_frames));
    let frames = range.1 - range.0;
    if frames <= 0 {
        bail!("nothing to export in this range");
    }
    let tmp = Temp(partial(out));
    let sound = Temp(out.with_extension("partial.f32"));
    let loudness = write_sound(plan, media, range, s.sample_rate, &mut o, &sound.0)?;

    let mut pv = Preview::window((s.width, s.height), o.aspect, o.pos);
    pv.grader.lut_dir = o.lut_dir.clone();
    for (id, m) in media {
        pv.set_source(*id, PreviewSource { path: m.path.clone(), fps: m.fps });
    }
    let rate = s.sample_rate.to_string();
    let mut child = Command::new("ffmpeg")
        .args(["-y", "-hide_banner", "-loglevel", "error", "-nostats"])
        .args(["-f", "rawvideo", "-pix_fmt", "rgba", "-s", &format!("{}x{}", s.width, s.height), "-r", &format!("{}/{}", fps.num(), fps.den()), "-i", "pipe:0"])
        .args(["-f", "f32le", "-ar", &rate, "-ac", "2", "-i"])
        .arg(&sound.0)
        .args(["-map", "0:v", "-map", "1:a", "-vf", "scale=out_color_matrix=bt709:out_range=tv"])
        .args(["-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709", "-color_range", "tv"])
        .args(&s.video_args)
        .args(&s.audio_args)
        .args(["-movflags", "+faststart"])
        .arg(&tmp.0)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .context("ffmpeg could not be started")?;
    let mut errs = child.stderr.take().unwrap();
    let log = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = errs.read_to_string(&mut s);
        s
    });
    let mut pipe = child.stdin.take().unwrap();
    let mut why: Option<anyhow::Error> = None;
    for k in range.0..range.1 {
        let f = match pv.frame(plan, k) {
            Ok(f) => f,
            Err(e) => {
                why = Some(e.context(format!("frame {k}")));
                break;
            }
        };
        if pipe.write_all(&f.rgba).is_err() {
            break; // the encoder stopped; its own message says why
        }
        if !(o.progress)(0.06 + 0.93 * (k + 1 - range.0) as f64 / frames as f64) {
            why = Some(anyhow!(CANCELLED));
            break;
        }
    }
    if why.is_some() {
        let _ = child.kill();
    }
    drop(pipe);
    let st = child.wait()?;
    let log = log.join().unwrap_or_default();
    if let Some(e) = why {
        return Err(e);
    }
    if !st.success() {
        bail!("encoder: {}", log.lines().last().unwrap_or("stopped without a message"));
    }
    std::fs::rename(&tmp.0, out)?;
    (o.progress)(1.0);
    let wall = t.elapsed().as_secs_f64();
    Ok(ExportResult {
        path: out.into(),
        wall_s: wall,
        realtime_factor: frames as f64 / fps.to_f64() / wall,
        segments_video: plan.video.len(),
        segments_audio: plan.audio.len(),
        loudness: Some(loudness),
    })
}

pub fn export(plan: &RenderPlan, media: &HashMap<Id, MediaRef>, s: &ExportSettings, out: &Path) -> Result<ExportResult> {
    let aspect = s.width as f64 / s.height as f64;
    export_with(plan, media, s, out, Options { range: None, aspect, pos: (0.5, 0.5), lut_dir: PathBuf::new(), target_lufs: None, progress: &mut |_| true })
}
