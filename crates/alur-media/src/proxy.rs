//! Proxy generation. Originals are never modified.

use anyhow::{bail, Context, Result};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
pub enum ProxyCodec {
    /// H.264 long-GOP. In the spike encoded with libx264 (GPL); the shipped
    /// app would use the OS encoder (VideoToolbox / Media Foundation).
    H264LongGop,
    /// H.264 all-intra (same licensing note as above).
    H264Intra,
    /// Motion JPEG (FFmpeg native encoder, LGPL).
    Mjpeg,
    /// Apple ProRes 422 Proxy profile via FFmpeg prores_ks (LGPL).
    ProResProxy,
    /// DNxHR LB via FFmpeg dnxhd encoder (LGPL).
    DnxhrLb,
}

impl ProxyCodec {
    pub fn all() -> [ProxyCodec; 5] {
        [ProxyCodec::H264LongGop, ProxyCodec::H264Intra, ProxyCodec::Mjpeg, ProxyCodec::ProResProxy, ProxyCodec::DnxhrLb]
    }
    pub fn slug(&self) -> &'static str {
        match self {
            ProxyCodec::H264LongGop => "h264_lgop",
            ProxyCodec::H264Intra => "h264_intra",
            ProxyCodec::Mjpeg => "mjpeg",
            ProxyCodec::ProResProxy => "prores_proxy",
            ProxyCodec::DnxhrLb => "dnxhr_lb",
        }
    }
    fn args(&self) -> Vec<&'static str> {
        match self {
            ProxyCodec::H264LongGop => vec!["-c:v", "libx264", "-preset", "veryfast", "-crf", "23", "-g", "25", "-bf", "0", "-pix_fmt", "yuv420p"],
            ProxyCodec::H264Intra => vec!["-c:v", "libx264", "-preset", "veryfast", "-crf", "23", "-g", "1", "-bf", "0", "-pix_fmt", "yuv420p"],
            ProxyCodec::Mjpeg => vec!["-c:v", "mjpeg", "-q:v", "5", "-pix_fmt", "yuvj420p"],
            ProxyCodec::ProResProxy => vec!["-c:v", "prores_ks", "-profile:v", "0", "-pix_fmt", "yuv422p10le"],
            ProxyCodec::DnxhrLb => vec!["-c:v", "dnxhd", "-profile:v", "dnxhr_lb", "-pix_fmt", "yuv422p"],
        }
    }
    fn ext(&self) -> &'static str {
        match self {
            ProxyCodec::H264LongGop | ProxyCodec::H264Intra => "mp4",
            _ => "mov",
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct ProxyResult {
    pub codec: ProxyCodec,
    pub path: PathBuf,
    pub height: u32,
    pub encode_s: f64,
    pub size_mb: f64,
    pub mb_per_min: f64,
    pub frames_source: u64,
    pub frames_proxy: u64,
}

pub fn count_video_packets(path: &Path) -> Result<u64> {
    let out = Command::new("ffprobe")
        .args(["-v", "error", "-select_streams", "v:0", "-count_packets", "-show_entries", "stream=nb_read_packets", "-of", "csv=p=0"])
        .arg(path)
        .output()?;
    String::from_utf8_lossy(&out.stdout).trim().trim_end_matches(',').parse::<u64>().context("parse packet count")
}

pub fn make_proxy(src: &Path, out_dir: &Path, codec: ProxyCodec, height: u32, duration_s: f64) -> Result<ProxyResult> {
    std::fs::create_dir_all(out_dir)?;
    let stem = src.file_stem().unwrap().to_string_lossy();
    let out = out_dir.join(format!("{stem}.{}.{}p.{}", codec.slug(), height, codec.ext()));
    let tmp = out_dir.join(format!("{stem}.{}.{}p.partial.{}", codec.slug(), height, codec.ext()));
    let t = Instant::now();
    let st = Command::new("ffmpeg")
        .args(["-y", "-hide_banner", "-loglevel", "error", "-i"])
        .arg(src)
        .args(["-map", "0:v:0", "-map", "0:a?", "-vf", &format!("scale=-2:{height}:flags=bilinear")])
        // keep every source frame and its timestamp: no fps conversion
        .args(["-fps_mode", "passthrough"])
        .args(codec.args())
        .args(if codec.ext() == "mp4" { ["-c:a", "aac"] } else { ["-c:a", "pcm_s16le"] })
        .arg(&tmp)
        .status()?;
    if !st.success() {
        bail!("proxy encode failed for {}", src.display());
    }
    std::fs::rename(&tmp, &out)?;
    let encode_s = t.elapsed().as_secs_f64();
    let size_mb = std::fs::metadata(&out)?.len() as f64 / 1e6;
    let (fs, fp) = (count_video_packets(src)?, count_video_packets(&out)?);
    Ok(ProxyResult { codec, path: out, height, encode_s, size_mb, mb_per_min: size_mb / (duration_s / 60.0), frames_source: fs, frames_proxy: fp })
}
