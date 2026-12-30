//! Flatten a sequence into a render plan shared by preview and export.
//! Compound clips are expanded recursively so preview/export see the media
//! inside them at the right place and source offset.

use crate::look::{place_at, ChromaKey, Fit, Framing, Grade, Master, Place, PlaceKey, TrackFx};
use crate::model::{ramp_offset, shift_speed_keys, Asset, Clip, Id, Motion, Ramp, Sequence, SpeedKey, StreamKind, TextStyle, Track};
use crate::time::{frames_to_time, time_to_frame, Rational, Time};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct VideoSegment {
    pub start_frame: i64,
    pub frames: i64,
    /// from the bottom up; empty = black. Pictures hidden behind a full one
    /// are left out.
    pub layers: Vec<Layer>,
}

impl VideoSegment {
    /// The picture on top.
    pub fn asset_id(&self) -> Option<Id> {
        self.layers.last().map(|l| l.asset_id)
    }
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Layer {
    pub asset_id: Id,
    /// at the start of the segment
    pub source_in: Time,
    /// see `Clip::speed`
    pub speed: Rational,
    /// see `Clip::speed_keys`, counted from the start of the segment
    pub speed_keys: Vec<SpeedKey>,
    /// corrections from the inside out (a clip, then the compound around it)
    pub grades: Vec<Grade>,
    /// positions, from the inside out
    pub places: Vec<Placed>,
    /// opacity ramps that touch this segment
    pub fades: Vec<Fade>,
    /// how the picture fills the frame, before `places`
    #[serde(default)]
    pub framing: Framing,
    /// colour removed from this picture; transparent where it matches
    #[serde(default)]
    pub chroma: Option<ChromaKey>,
}

impl Layer {
    /// Source time of the picture `frames` after the segment's start. Played
    /// backwards, a frame shows the start of the stretch it covers.
    pub fn source_time(&self, frames: i64, fps: Rational) -> Time {
        let n = if self.speed.is_negative() { frames + 1 } else { frames };
        self.source_in + ramp_offset(&self.speed_keys, self.speed, frames_to_time(n, fps))
    }

    /// Fills the frame and hides what is under it.
    pub fn covers(&self) -> bool {
        self.places.is_empty() && self.fades.is_empty() && self.chroma.is_none()
    }

    pub fn opacity(&self, t: Time) -> f32 {
        self.places.iter().map(|p| p.at(t).opacity).product::<f32>()
            * self.fades.iter().map(|f| f.level(t)).product::<f32>()
    }
}

/// Where a picture, or a compound with everything in it, sits over time.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Placed {
    /// in timeline time, at least one
    pub keys: Vec<PlaceKey>,
    pub linear: bool,
    /// crop and mask count from the frame of a compound, not from the
    /// edges of a picture
    pub frame: bool,
}

impl Placed {
    pub fn still(place: Place) -> Self {
        let keys = vec![PlaceKey { time: Rational::ZERO, place }];
        Placed { keys, linear: false, frame: false }
    }

    fn of(c: &Clip, offset: Time) -> Option<Self> {
        let mut p = match (&c.keys[..], c.place) {
            ([], None) => return None,
            ([], Some(p)) => Placed::still(p),
            (keys, _) => Placed {
                keys: keys
                    .iter()
                    .map(|k| PlaceKey { time: offset + c.start + k.time, ..*k })
                    .collect(),
                linear: c.keys_linear,
                frame: false,
            },
        };
        p.frame = c.nested.is_some();
        Some(p)
    }

    pub fn at(&self, t: Time) -> Place {
        place_at(&self.keys, self.linear, t)
    }
}

/// Ramp of volume or opacity over a stretch of the timeline.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Fade {
    pub start: Time,
    pub end: Time,
    pub fade_in: Time,
    pub fade_out: Time,
}

impl Fade {
    /// 0..1 at `t`.
    pub fn level(&self, t: Time) -> f32 {
        let part = |gone: Time, len: Time| {
            if len > Rational::ZERO {
                (gone.to_f64() / len.to_f64()).clamp(0.0, 1.0) as f32
            } else {
                1.0
            }
        };
        part(t - self.start, self.fade_in).min(part(self.end - t, self.fade_out))
    }
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct AudioSegment {
    pub track_index: usize,
    pub start: Time,
    pub duration: Time,
    pub asset_id: Id,
    pub source_in: Time,
    /// never 0: a held picture is silent
    pub speed: Rational,
    pub speed_keys: Vec<SpeedKey>,
    /// clip volume; the track fader is in `RenderPlan::tracks`
    pub gain_db: f32,
    pub fades: Vec<Fade>,
    /// the sound carries on unbroken from the previous / into the next
    /// segment, so its edge needs no click guard
    pub joined_in: bool,
    pub joined_out: bool,
}

impl AudioSegment {
    /// Source time played `t` after the segment starts.
    pub fn source_at(&self, t: Time) -> Time {
        self.source_in + ramp_offset(&self.speed_keys, self.speed, t)
    }
}

#[derive(Clone, Debug, Default, Serialize, PartialEq)]
pub struct TrackMix {
    pub index: usize,
    pub gain_db: f32,
    pub pan: f32,
    pub fx: TrackFx,
}

/// Text to draw over the picture on frames [start_frame, end_frame).
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct TextCue {
    pub start_frame: i64,
    pub end_frame: i64,
    pub text: String,
    pub style: TextStyle,
    pub motion: Motion,
    pub accent: [u8; 3],
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct RenderPlan {
    pub frame_rate: Rational,
    /// width and height of the sequence
    pub size: (u32, u32),
    pub total_frames: i64,
    pub video: Vec<VideoSegment>,
    pub audio: Vec<AudioSegment>,
    pub texts: Vec<TextCue>,
    /// sources with transparent parts
    pub see_through: HashSet<Id>,
    /// audio tracks
    pub tracks: Vec<TrackMix>,
    pub master: Master,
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
    speed: Rational,
    speed_keys: Vec<SpeedKey>,
    gain_db: f32,
    enabled: bool,
    muted: bool,
    solo: bool,
    fades: Vec<Fade>,
    framing: Option<Framing>,
    chroma: Option<ChromaKey>,
    grades: Vec<Grade>,
    places: Vec<Placed>,
}

#[allow(clippy::too_many_arguments)]
fn collect(
    seq: &Sequence,
    tracks: &[Track],
    top_index: &HashMap<Id, usize>,
    offset: Time,
    window: Option<(Time, Time)>,
    acc: Acc,
    fades: &[Fade],
    grades: &[Grade],
    places: &[Placed],
    out: &mut Vec<Flat>,
) {
    for t in tracks {
        let idx = *top_index.get(&t.id).unwrap_or(&acc.track_index);
        let base = Acc {
            muted: acc.muted || t.muted,
            solo: acc.solo || t.solo,
            // the outermost faders are applied by the mixer, after effects
            gain_db: acc.gain_db + if window.is_some() { t.gain_db } else { 0.0 },
            track_index: idx,
            ..acc
        };
        for (ci, c) in t.clips.iter().enumerate() {
            let (s, e) = match window {
                None => (c.start, c.end()),
                Some((ws, we)) => (c.start.max(ws), c.end().min(we)),
            };
            if e <= s {
                continue;
            }
            let start = offset + s;
            let duration = e - s;
            let source_in = c.to_source(s);
            let here = Acc {
                enabled: acc.enabled && c.enabled,
                gain_db: base.gain_db + c.gain_db,
                ..base
            };
            let mut fades = fades.to_vec();
            if c.fade_in > Rational::ZERO || c.fade_out > Rational::ZERO {
                fades.push(Fade {
                    start: offset + c.start,
                    end: offset + c.end(),
                    fade_in: c.fade_in,
                    fade_out: c.fade_out,
                });
            }
            let mut looks: Vec<Grade> = c
                .grade
                .iter()
                .filter(|g| !g.is_neutral())
                .cloned()
                .collect();
            looks.extend_from_slice(grades);
            let mut spots: Vec<Placed> = Placed::of(c, offset).into_iter().collect();
            spots.extend_from_slice(places);
            // the previous clip runs on under a dissolve
            let blend = c.dissolve.min(c.duration);
            let before = ci
                .checked_sub(1)
                .map(|i| &t.clips[i])
                .filter(|p| p.end() == c.start && p.nested.is_none() && p.enabled);
            if c.kind == StreamKind::Video && blend > Rational::ZERO {
                let tail = window.map_or(c.start + blend, |(_, we)| (c.start + blend).min(we));
                if let Some(p) = before.filter(|_| tail > s) {
                    let mut under: Vec<Grade> =
                        p.grade.iter().filter(|g| !g.is_neutral()).cloned().collect();
                    under.extend_from_slice(grades);
                    let mut spot: Vec<Placed> = Placed::of(p, offset).into_iter().collect();
                    spot.extend_from_slice(places);
                    out.push(Flat {
                        kind: c.kind,
                        track_index: idx,
                        start,
                        duration: tail - s,
                        asset_id: p.asset_id,
                        source_in: p.to_source(s),
                        speed: p.speed,
                        speed_keys: shift_speed_keys(&p.speed_keys, s - p.start),
                        gain_db: 0.0,
                        enabled: here.enabled,
                        muted: here.muted,
                        solo: here.solo,
                        fades: fades.clone(),
                        framing: p.framing,
                        chroma: p.chroma,
                        grades: under,
                        places: spot,
                    });
                }
                fades.push(Fade {
                    start: offset + c.start,
                    end: offset + c.end(),
                    fade_in: blend,
                    fade_out: Rational::ZERO,
                });
            }
            match c.nested {
                None => out.push(Flat {
                    kind: c.kind,
                    track_index: idx,
                    start,
                    duration,
                    asset_id: c.asset_id,
                    source_in,
                    speed: c.speed,
                    speed_keys: shift_speed_keys(&c.speed_keys, s - c.start),
                    gain_db: here.gain_db,
                    enabled: here.enabled,
                    muted: here.muted,
                    solo: here.solo,
                    fades,
                    framing: c.framing,
                    chroma: c.chroma,
                    grades: looks,
                    places: spots,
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
                        &fades,
                        &looks,
                        &spots,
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
        &[],
        &[],
        &[],
        &mut out,
    );
    out
}

pub fn plan(seq: &Sequence) -> RenderPlan {
    plan_with(seq, HashSet::new())
}

/// The plan for a project: pictures stay visible behind transparent media.
pub fn plan_in(seq: &Sequence, assets: &BTreeMap<Id, Asset>) -> RenderPlan {
    plan_with(seq, assets.values().filter(|a| a.see_through()).map(|a| a.id).collect())
}

fn plan_with(seq: &Sequence, see_through: HashSet<Id>) -> RenderPlan {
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
        for f in &c.fades {
            for t in [f.start + f.fade_in, f.end - f.fade_out] {
                if t > c.start && t < c.start + c.duration {
                    cuts.push(t);
                }
            }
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
        let mut here: Vec<&&Flat> = video_clips
            .iter()
            .filter(|c| c.start <= a && a < c.start + c.duration)
            .collect();
        here.sort_by_key(|c| c.track_index); // stable: a dissolve's tail stays below
        let mut layers: Vec<Layer> = here
            .iter()
            .map(|c| Layer {
                asset_id: c.asset_id,
                source_in: c.source_in + ramp_offset(&c.speed_keys, c.speed, a - c.start),
                speed: c.speed,
                speed_keys: shift_speed_keys(&c.speed_keys, a - c.start),
                grades: c.grades.clone(),
                places: c.places.clone(),
                fades: c
                    .fades
                    .iter()
                    .filter(|f| a < f.start + f.fade_in || b > f.end - f.fade_out)
                    .cloned()
                    .collect(),
                // a logo or strap with transparent parts would lose its ends
                framing: c.framing.unwrap_or(Framing::of(if see_through.contains(&c.asset_id) { Fit::Whole } else { seq.fit })),
                chroma: c.chroma,
            })
            .collect();
        if let Some(i) = layers.iter().rposition(|l| l.covers() && !see_through.contains(&l.asset_id)) {
            layers.drain(..i);
        }
        let seg = VideoSegment {
            start_frame: time_to_frame(a, fps),
            frames: time_to_frame(b, fps) - time_to_frame(a, fps),
            layers,
        };
        if seg.frames > 0 {
            video.push(seg);
        }
    }
    let any_solo = flats.iter().any(|f| f.kind == StreamKind::Audio && f.solo);
    let mut audio = vec![];
    for c in flats
        .iter()
        .filter(|f| f.kind == StreamKind::Audio && f.enabled && !f.muted && !f.speed.is_zero() && (!any_solo || f.solo))
    {
        audio.push(AudioSegment {
            track_index: c.track_index,
            start: c.start,
            duration: c.duration,
            asset_id: c.asset_id,
            source_in: c.source_in,
            speed: c.speed,
            speed_keys: c.speed_keys.clone(),
            gain_db: c.gain_db,
            fades: c.fades.clone(),
            joined_in: false,
            joined_out: false,
        });
    }
    for i in 0..audio.len() {
        let a: &AudioSegment = &audio[i];
        let (end, source_end) = (a.start + a.duration, a.source_in + ramp_offset(&a.speed_keys, a.speed, a.duration));
        let carries_on = |b: &AudioSegment| {
            if a.speed_keys.is_empty() && b.speed_keys.is_empty() {
                return b.source_in == source_end && b.speed == a.speed;
            }
            // a ramp is summed in steps, so its pieces can be one step apart
            let pace = |s: &AudioSegment, t: Time| Ramp::new(&s.speed_keys, s.speed).speed(t.to_f64());
            (b.source_in - source_end).to_f64().abs() < 1e-6 && (pace(a, a.duration) - pace(b, Rational::ZERO)).abs() < 1e-6
        };
        let next = audio.iter().position(|b| {
            b.track_index == a.track_index
                && b.asset_id == a.asset_id
                && b.start == end
                && carries_on(b)
                && b.gain_db == a.gain_db
        });
        if let Some(j) = next {
            audio[i].joined_out = true;
            audio[j].joined_in = true;
        }
    }
    let tracks = seq
        .tracks
        .iter()
        .enumerate()
        .filter(|(_, t)| t.kind == StreamKind::Audio)
        .map(|(index, t)| TrackMix {
            index,
            gain_db: t.gain_db,
            pan: t.pan,
            fx: t.fx.clone(),
        })
        .collect();
    RenderPlan {
        frame_rate: fps,
        size: (seq.width, seq.height),
        total_frames: total,
        video,
        audio,
        texts: seq
            .subtitles
            .iter()
            .map(|s| TextCue {
                start_frame: time_to_frame(s.range.start, fps),
                end_frame: time_to_frame(s.range.end(), fps),
                text: s.text.clone(),
                style: s.style,
                motion: s.motion,
                accent: s.accent,
            })
            .collect(),
        see_through,
        tracks,
        master: seq.master,
    }
}
