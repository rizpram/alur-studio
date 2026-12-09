//! Export a render plan. The spike drives the FFmpeg CLI with a filter
//! graph built from the plan; the production engine is expected to render
//! in-process through the same compositor as preview (see ADR-0001).

use alur_core::model::Id;
use alur_core::render::RenderPlan;
use alur_core::time::{time_to_samples, Rational};
use anyhow::{bail, Result};
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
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
}

pub struct MediaRef {
    pub path: PathBuf,
    pub fps: Rational,
}

fn secs(r: Rational) -> String {
    format!("{:.6}", r.to_f64())
}

/// Build the ffmpeg argument list for a plan.
pub fn build_args(plan: &RenderPlan, media: &HashMap<Id, MediaRef>, s: &ExportSettings, out: &Path) -> Result<Vec<String>> {
    let fps = plan.frame_rate;
    let mut args: Vec<String> = ["-y", "-hide_banner", "-loglevel", "error"].map(String::from).to_vec();
    let mut filters = vec![];
    let mut vlabels = vec![];
    let mut input = 0usize;
    for (i, seg) in plan.video.iter().enumerate() {
        let lbl = format!("v{i}");
        match seg.asset_id {
            Some(a) => {
                let m = media.get(&a).ok_or_else(|| anyhow::anyhow!("no media for {a}"))?;
                // frame containing source_in; seek a quarter frame before its
                // timestamp so the decoder's first kept frame is exactly it
                let src_frame = seg.source_in.mul(m.fps).floor();
                let ss = (Rational::int(src_frame) - Rational::new(1, 4)).div(m.fps);
                args.extend(["-ss".into(), secs(ss.max(Rational::ZERO)), "-i".into(), m.path.to_string_lossy().into_owned()]);
                filters.push(format!(
                    "[{input}:v:0]trim=end_frame={n},setpts=PTS-STARTPTS,scale={w}:{h}:flags=bicubic,setsar=1,format=yuv420p[{lbl}]",
                    n = seg.frames,
                    w = s.width,
                    h = s.height
                ));
                input += 1;
            }
            None => filters.push(format!(
                "color=c=black:s={w}x{h}:r={fn_}/{fd},trim=end_frame={n},setsar=1,format=yuv420p[{lbl}]",
                w = s.width,
                h = s.height,
                fn_ = fps.num(),
                fd = fps.den(),
                n = seg.frames
            )),
        }
        vlabels.push(format!("[{lbl}]"));
    }
    filters.push(format!("{}concat=n={}:v=1:a=0,settb=1/{},setpts=N/({}/{})/TB[vout]", vlabels.join(""), vlabels.len(), fps.num() * 1000, fps.num(), fps.den()));

    let total_samples = time_to_samples(alur_core::time::frames_to_time(plan.total_frames, fps), s.sample_rate as i64);
    let mut alabels = vec![];
    for (i, seg) in plan.audio.iter().enumerate() {
        let m = media.get(&seg.asset_id).ok_or_else(|| anyhow::anyhow!("no media for {}", seg.asset_id))?;
        args.extend(["-ss".into(), secs(seg.source_in), "-i".into(), m.path.to_string_lossy().into_owned()]);
        let n = time_to_samples(seg.duration, s.sample_rate as i64);
        let delay = time_to_samples(seg.start, s.sample_rate as i64);
        let lbl = format!("a{i}");
        filters.push(format!(
            "[{input}:a:0]aresample={sr},aformat=channel_layouts=stereo,atrim=end_sample={n},asetpts=PTS-STARTPTS,volume={g}dB,adelay=delays={delay}S:all=1[{lbl}]",
            sr = s.sample_rate,
            g = seg.gain_db
        ));
        alabels.push(format!("[{lbl}]"));
        input += 1;
    }
    let amix = if alabels.is_empty() {
        format!("anullsrc=r={}:cl=stereo,atrim=end_sample={total_samples}[aout]", s.sample_rate)
    } else {
        format!("{}amix=inputs={}:normalize=0:dropout_transition=0,apad=whole_len={total_samples},atrim=end_sample={total_samples}[aout]", alabels.join(""), alabels.len())
    };
    filters.push(amix);
    args.extend(["-filter_complex".into(), filters.join(";"), "-map".into(), "[vout]".into(), "-map".into(), "[aout]".into()]);
    args.extend(["-r".into(), format!("{}/{}", fps.num(), fps.den())]);
    args.extend(s.video_args.iter().cloned());
    args.extend(s.audio_args.iter().cloned());
    args.extend(["-movflags".into(), "+faststart".into(), out.to_string_lossy().into_owned()]);
    Ok(args)
}

/// Render to a temporary file and promote it only after ffmpeg finished
/// successfully, so a failed or cancelled export never looks complete.
pub fn export(plan: &RenderPlan, media: &HashMap<Id, MediaRef>, s: &ExportSettings, out: &Path) -> Result<ExportResult> {
    let tmp = out.with_extension("partial.mp4");
    let args = build_args(plan, media, s, &tmp)?;
    let t = Instant::now();
    let st = Command::new("ffmpeg").args(&args).status()?;
    if !st.success() {
        let _ = std::fs::remove_file(&tmp);
        bail!("export failed");
    }
    std::fs::rename(&tmp, out)?;
    let wall = t.elapsed().as_secs_f64();
    let dur = plan.total_frames as f64 / plan.frame_rate.to_f64();
    Ok(ExportResult { path: out.into(), wall_s: wall, realtime_factor: dur / wall, segments_video: plan.video.len(), segments_audio: plan.audio.len() })
}
