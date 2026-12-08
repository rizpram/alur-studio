//! Flatten a sequence into a render plan shared by preview and export.

use crate::model::{Id, Sequence, StreamKind};
use crate::time::{time_to_frame, Rational, Time};
use serde::Serialize;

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

pub fn plan(seq: &Sequence) -> RenderPlan {
    let fps = seq.frame_rate;
    let total = time_to_frame(seq.duration(), fps);
    let mut cuts: Vec<Time> = vec![Rational::ZERO, seq.duration()];
    for t in seq.tracks.iter().filter(|t| t.kind == StreamKind::Video) {
        for c in &t.clips {
            cuts.push(c.start);
            cuts.push(c.end());
        }
    }
    cuts.sort();
    cuts.dedup();
    let mut video: Vec<VideoSegment> = vec![];
    for w in cuts.windows(2) {
        let (a, b) = (w[0], w[1]);
        if a >= b {
            continue;
        }
        let clip = seq.video_at(a);
        let seg = VideoSegment {
            start_frame: time_to_frame(a, fps),
            frames: time_to_frame(b, fps) - time_to_frame(a, fps),
            asset_id: clip.map(|c| c.asset_id),
            source_in: clip.map(|c| c.to_source(a)).unwrap_or(Rational::ZERO),
        };
        if seg.frames > 0 {
            video.push(seg);
        }
    }
    let any_solo = seq.tracks.iter().any(|t| t.solo && t.kind == StreamKind::Audio);
    let mut audio = vec![];
    for (ti, t) in seq.tracks.iter().enumerate() {
        if t.kind != StreamKind::Audio || t.muted || (any_solo && !t.solo) {
            continue;
        }
        for c in t.clips.iter().filter(|c| c.enabled) {
            audio.push(AudioSegment {
                track_index: ti,
                start: c.start,
                duration: c.duration,
                asset_id: c.asset_id,
                source_in: c.source_in,
                gain_db: c.gain_db + t.gain_db,
            });
        }
    }
    RenderPlan { frame_rate: fps, total_frames: total, video, audio }
}
