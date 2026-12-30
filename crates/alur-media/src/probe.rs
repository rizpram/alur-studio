//! Ingest: inspect container/streams and fingerprint the file.
//! The file extension is never trusted as proof of codec.

use crate::decode::{alpha_decoder, has_alpha, init};
use alur_core::model::{new_id, Asset, MediaStream, StreamKind};
use alur_core::time::Rational;
use anyhow::{Context, Result};
use ffmpeg_next as ff;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

/// Fast content fingerprint: size + BLAKE3 of three 1 MiB windows.
/// Used for relink and analysis cache keys, not as a security hash.
pub fn fingerprint(path: &Path) -> Result<(String, u64)> {
    let mut f = std::fs::File::open(path)?;
    let size = f.metadata()?.len();
    let mut h = blake3::Hasher::new();
    h.update(&size.to_le_bytes());
    let win = 1u64 << 20;
    let mut buf = vec![0u8; win as usize];
    for off in [0, size.saturating_sub(win) / 2, size.saturating_sub(win)] {
        f.seek(SeekFrom::Start(off))?;
        let n = f.read(&mut buf)?;
        h.update(&buf[..n]);
    }
    Ok((h.finalize().to_hex()[..32].to_string(), size))
}

fn rat(r: ff::Rational) -> Option<Rational> {
    (r.denominator() != 0 && r.numerator() > 0).then(|| Rational::new(r.numerator() as i64, r.denominator() as i64))
}

pub fn probe(path: &Path) -> Result<Asset> {
    init();
    let ictx = ff::format::input(path).with_context(|| format!("cannot open {} (unsupported or damaged)", path.display()))?;
    let (fp, size) = fingerprint(path)?;
    let container_dur = if ictx.duration() > 0 { Rational::new(ictx.duration(), ff::ffi::AV_TIME_BASE as i64) } else { Rational::ZERO };
    let mut streams = vec![];
    for st in ictx.streams() {
        let par = st.parameters();
        let kind = match par.medium() {
            ff::media::Type::Video => StreamKind::Video,
            ff::media::Type::Audio => StreamKind::Audio,
            _ => continue,
        };
        let tb = st.time_base();
        let duration = if st.duration() > 0 {
            Rational::new(st.duration() * tb.numerator() as i64, tb.denominator() as i64)
        } else {
            container_dur
        };
        let ctx = ff::codec::context::Context::from_parameters(par.clone())?;
        let codec = par.id().name().to_string();
        match kind {
            StreamKind::Video => {
                let v = ctx.decoder().video()?;
                let avg = rat(st.avg_frame_rate());
                let nominal = rat(st.rate());
                let vfr = matches!((avg, nominal), (Some(a), Some(n)) if a != n);
                let rotation = unsafe {
                    // codecpar side data API: FFmpeg >= 6.1 (the stream-level
                    // av_stream_get_side_data was removed in FFmpeg 8)
                    let par = (*st.as_ptr()).codecpar;
                    let sd = ff::sys::av_packet_side_data_get((*par).coded_side_data, (*par).nb_coded_side_data, ff::sys::AVPacketSideDataType::AV_PKT_DATA_DISPLAYMATRIX);
                    if sd.is_null() { 0 } else { -(ff::sys::av_display_rotation_get((*sd).data as *const i32).round() as i32) }
                };
                streams.push(MediaStream {
                    index: st.index() as u32,
                    kind,
                    codec,
                    frame_rate: nominal.or(avg),
                    width: Some(v.width()),
                    height: Some(v.height()),
                    sample_rate: None,
                    channels: None,
                    duration,
                    vfr_suspected: vfr,
                    rotation_deg: rotation,
                    color: Some(format!("{:?}/{:?}/{:?}", v.color_space(), v.color_transfer_characteristic(), v.color_primaries())),
                    alpha: has_alpha(v.format()) || alpha_decoder(&st).is_some(),
                });
            }
            StreamKind::Audio => {
                let a = ctx.decoder().audio()?;
                streams.push(MediaStream {
                    index: st.index() as u32,
                    kind,
                    codec,
                    frame_rate: None,
                    width: None,
                    height: None,
                    sample_rate: Some(a.rate()),
                    channels: Some(a.channels() as u32),
                    duration,
                    vfr_suspected: false,
                    rotation_deg: 0,
                    color: None,
                    alpha: false,
                });
            }
        }
    }
    Ok(Asset {
        id: new_id(),
        name: path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(),
        path: path.to_string_lossy().replace('\\', "/"),
        fingerprint: fp,
        size_bytes: size,
        container: ictx.format().name().to_string(),
        streams,
        proxies: vec![],
        offline: false,
        bin: String::new(),
        favorite: false,
        transcript: vec![],
    })
}
