//! Flatten a sequence into a render plan shared by preview and export.
//! Compound clips are expanded recursively so preview/export see the media
//! inside them at the right place and source offset.

use crate::model::{Id, Sequence, StreamKind, Track};
use crate::time::{time_to_frame, Rational, Time};
use serde::Serialize;
use std::collections::HashMap;

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct VideoSegment {
    pub start_frame: i64,
    pub frames: i64,
    /// None = black/gap
    pub asset_id: Option<Id>,
    pub source_in: Time,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct AudioSegment {
    pub track_index: usize,
    pub start: Time,
    pub duration: Time,
    pub asset_id: Id,
    pub source_in: Time,
    pub gain_db: f32,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct RenderPlan {
    pub frame_rate: Rational,
    pub total_frames: i64,
    pub video: Vec<VideoSegment>,
    pub audio: Vec<AudioSegment>,
}

#[derive(Clone, Copy)]
struct Acc {
    enabled: bool,
    muted: bool,
    solo: bool,
    gain_db: f32,
    track_index: usize,
}

#[derive(Clone)]
struct Flat {
    kind: StreamKind,
    track_index: usize,
    start: Time,
    duration: Time,
    asset_id: Id,
    source_in: Time,
    gain_db: f32,
    enabled: bool,
    muted: bool,
    solo: bool,
}

fn collect(
    seq: &Sequence,
    tracks: &[Track],
    top_index: &HashMap<Id, usize>,
    offset: Time,
    window: Option<(Time, Time)>,
    acc: Acc,
    out: &mut Vec<Flat>,
) {
    for t in tracks {
        let idx = *top_index.get(&t.id).unwrap_or(&acc.track_index);
        let base = Acc {
            muted: acc.muted || t.muted,
            solo: acc.solo || t.solo,
            gain_db: acc.gain_db + t.gain_db,
            track_index: idx,
            ..acc
        };
        for c in &t.clips {
            let (s, e) = match window {
                None => (c.start, c.end()),
                Some((ws, we)) => (c.start.max(ws), c.end().min(we)),
            };
            if e <= s {
                continue;
            }
            let start = offset + s;
            let duration = e - s;
            let source_in = c.source_in + (s - c.start);
            let here = Acc {
                enabled: acc.enabled && c.enabled,
                gain_db: base.gain_db + c.gain_db,
                ..base
            };
            match c.nested {
                None => out.push(Flat {
                    kind: c.kind,
                    track_index: idx,
                    start,
                    duration,
                    asset_id: c.asset_id,
                    source_in,
                    gain_db: here.gain_db,
                    enabled: here.enabled,
                    muted: here.muted,
                    solo: here.solo,
                }),
                Some(nid) => {
                    let Some(ns) = seq.nested.get(&nid) else {
                        continue;
                    };
                    let inner_offset = start - source_in;
                    collect(
                        seq,
                        &ns.tracks,
                        top_index,
                        inner_offset,
                        Some((source_in, source_in + duration)),
                        here,
                        out,
                    );
                }
            }
        }
    }
}

fn flatten(seq: &Sequence) -> Vec<Flat> {
    let top_index: HashMap<Id, usize> = seq
        .tracks
        .iter()
        .enumerate()
        .map(|(i, t)| (t.id, i))
        .collect();
    let mut out = vec![];
    let acc = Acc {
        enabled: true,
        muted: false,
        solo: false,
        gain_db: 0.0,
        track_index: 0,
    };
    collect(
        seq,
        &seq.tracks,
        &top_index,
        Rational::ZERO,
        None,
        acc,
        &mut out,
    );
    out
}

pub fn plan(seq: &Sequence) -> RenderPlan {
    let fps = seq.frame_rate;
    let total = time_to_frame(seq.duration(), fps);
    let flats = flatten(seq);
    let video_clips: Vec<&Flat> = flats
        .iter()
        .filter(|f| f.kind == StreamKind::Video && f.enabled && !f.muted)
        .collect();

    let mut cuts: Vec<Time> = vec![Rational::ZERO, seq.duration()];
    for c in &video_clips {
        cuts.push(c.start);
        cuts.push(c.start + c.duration);
    }
    cuts.sort();
    cuts.dedup();
    let mut video: Vec<VideoSegment> = vec![];
    for w in cuts.windows(2) {
        let (a, b) = (w[0], w[1]);
        if a >= b {
            continue;
        }
        let clip = video_clips
            .iter()
            .filter(|c| c.start <= a && a < c.start + c.duration)
            .max_by_key(|c| c.track_index);
        let seg = VideoSegment {
            start_frame: time_to_frame(a, fps),
            frames: time_to_frame(b, fps) - time_to_frame(a, fps),
            asset_id: clip.map(|c| c.asset_id),
            source_in: clip
                .map(|c| c.source_in + (a - c.start))
                .unwrap_or(Rational::ZERO),
        };
        if seg.frames > 0 {
            video.push(seg);
        }
    }
    let any_solo = flats.iter().any(|f| f.kind == StreamKind::Audio && f.solo);
    let mut audio = vec![];
    for c in flats
        .iter()
        .filter(|f| f.kind == StreamKind::Audio && f.enabled && !f.muted && (!any_solo || f.solo))
    {
        audio.push(AudioSegment {
            track_index: c.track_index,
            start: c.start,
            duration: c.duration,
            asset_id: c.asset_id,
            source_in: c.source_in,
            gain_db: c.gain_db,
        });
    }
    RenderPlan {
        frame_rate: fps,
        total_frames: total,
        video,
        audio,
    }
}
