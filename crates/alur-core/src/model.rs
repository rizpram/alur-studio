//! Project data model. Identity is always a stable UUID, never a file name.

use crate::look::{ChromaKey, Fit, Framing, Grade, Master, Place, PlaceKey, TrackFx};
use crate::time::{FrameRate, Rational, Time, TimeRange};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use uuid::Uuid;

pub type Id = Uuid;

pub fn new_id() -> Id {
    Uuid::new_v4()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StreamKind {
    Video,
    Audio,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MediaStream {
    pub index: u32,
    pub kind: StreamKind,
    pub codec: String,
    /// Video: nominal frame rate. None for audio.
    pub frame_rate: Option<FrameRate>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub sample_rate: Option<u32>,
    pub channels: Option<u32>,
    pub duration: Time,
    /// Set when the stream looks variable frame rate (avg != nominal).
    pub vfr_suspected: bool,
    #[serde(default)]
    pub rotation_deg: i32,
    #[serde(default)]
    pub color: Option<String>,
    /// Pictures with transparent parts, which must show what is below.
    #[serde(default)]
    pub alpha: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProxyVariant {
    pub path: String,
    pub codec: String,
    pub width: u32,
    pub height: u32,
    /// Fingerprint of the original this proxy was made from.
    pub source_fingerprint: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Asset {
    pub id: Id,
    pub name: String,
    /// Path as stored: relative to a relink root when possible, '/' separators.
    pub path: String,
    pub fingerprint: String,
    pub size_bytes: u64,
    pub container: String,
    pub streams: Vec<MediaStream>,
    pub proxies: Vec<ProxyVariant>,
    #[serde(default)]
    pub offline: bool,
    /// Folder in the media panel; empty = none.
    #[serde(default)]
    pub bin: String,
    #[serde(default)]
    pub favorite: bool,
    #[serde(default)]
    pub transcript: Vec<TranscriptLine>,
}

impl MediaStream {
    /// Width and height as shown: phones store upright video lying down with
    /// a note to turn it.
    pub fn shown_size(&self) -> (u32, u32) {
        let (w, h) = (self.width.unwrap_or(0), self.height.unwrap_or(0));
        if self.rotation_deg.rem_euclid(180) == 90 { (h, w) } else { (w, h) }
    }
}

impl Asset {
    pub fn stream(&self, kind: StreamKind) -> Option<&MediaStream> {
        self.streams.iter().find(|s| s.kind == kind)
    }
    pub fn duration(&self, kind: StreamKind) -> Option<Time> {
        self.stream(kind).map(|s| s.duration)
    }
    pub fn see_through(&self) -> bool {
        self.stream(StreamKind::Video).is_some_and(|s| s.alpha)
    }
}

/// One point of a speed ramp.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SpeedKey {
    /// From the start of the clip. Trimming moves the start, so a point can
    /// lie before it or after the end.
    pub time: Time,
    /// Source seconds per timeline second, always positive.
    pub speed: Rational,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Clip {
    pub id: Id,
    pub asset_id: Id,
    pub kind: StreamKind,
    /// Position on the sequence.
    pub start: Time,
    /// Position inside the source media (or inside the nested sequence for a
    /// compound clip).
    pub source_in: Time,
    pub duration: Time,
    /// Clips sharing a link id move/trim/delete together (linked A/V).
    pub link: Option<Id>,
    #[serde(default)]
    pub gain_db: f32,
    #[serde(default = "yes")]
    pub enabled: bool,
    /// Set on a compound clip: the clip's source is `Sequence.nested[id]`
    /// instead of an asset. `asset_id` repeats the same id.
    #[serde(default)]
    pub nested: Option<Id>,
    /// Fades of sound and of the picture's opacity, from the clip's edges.
    #[serde(default = "zero")]
    pub fade_in: Time,
    #[serde(default = "zero")]
    pub fade_out: Time,
    #[serde(default)]
    pub grade: Option<Grade>,
    /// Where the picture sits on the frame; `None` fills it.
    #[serde(default)]
    pub place: Option<Place>,
    /// How the picture fills the frame; `None` does as the sequence says.
    #[serde(default)]
    pub framing: Option<Framing>,
    /// Colour removed from the picture; `None` keeps every pixel.
    #[serde(default)]
    pub chroma: Option<ChromaKey>,
    /// Moves over time, sorted. Not empty: these count instead of `place`.
    #[serde(default)]
    pub keys: Vec<PlaceKey>,
    /// Move evenly between keys instead of starting and stopping softly.
    #[serde(default)]
    pub keys_linear: bool,
    /// Source seconds per second of timeline. Below 0 plays backwards from
    /// `source_in`, 0 holds one picture and is silent.
    #[serde(default = "one")]
    pub speed: Rational,
    /// Speed that changes evenly from point to point; outside them it holds.
    /// Empty: `speed` counts. Otherwise `speed` is only the average the ramp
    /// was made with.
    #[serde(default)]
    pub speed_keys: Vec<SpeedKey>,
    /// Blend from the clip that ends where this one starts, over this long.
    #[serde(default = "zero")]
    pub dissolve: Time,
    /// Set on a multicam clip: the sync group its angles come from.
    #[serde(default)]
    pub multicam: Option<Id>,
}

fn one() -> Rational {
    Rational::int(1)
}

fn zero() -> Time {
    Rational::ZERO
}

fn yes() -> bool {
    true
}

/// Ramps are summed in whole parts of this size, which holds a frame of every
/// common rate and a sample of every common sound rate exactly. Exact
/// fractions would outgrow 64 bits after a few cuts.
const FLICK: i64 = 705_600_000;
const SPEED_STEP: i128 = 1_000_000;

fn whole(v: Rational, step: i128) -> i128 {
    let (n, d) = (v.num() as i128 * step, v.den() as i128);
    (2 * n.abs() + d) / (2 * d) * n.signum()
}

/// Source time played `t` after the start of a clip (or piece of one).
pub fn ramp_offset(keys: &[SpeedKey], constant: Rational, t: Time) -> Time {
    let (Some(first), Some(last)) = (keys.first(), keys.last()) else {
        return t.mul(constant);
    };
    let at = |k: &SpeedKey| (whole(k.time, FLICK as i128), whole(k.speed, SPEED_STEP));
    let t = whole(t, FLICK as i128);
    let (lo, hi) = (t.min(0), t.max(0));
    let (head, tail) = (at(first), at(last));
    // rounded towards zero: a cut taken back lands where it was, and a clip
    // never needs more than its source holds
    let mut sum = (hi.min(head.0) - lo).max(0) * head.1 / SPEED_STEP
        + (hi - lo.max(tail.0)).max(0) * tail.1 / SPEED_STEP;
    for w in keys.windows(2) {
        let (a, b) = (at(&w[0]), at(&w[1]));
        let (x, y, span) = (lo.max(a.0), hi.min(b.0), b.0 - a.0);
        if y > x {
            let ends = 2 * a.1 * span + (b.1 - a.1) * (x + y - 2 * a.0);
            sum += (y - x) * ends / (2 * span * SPEED_STEP);
        }
    }
    Rational::new(sum as i64 * if t < 0 { -1 } else { 1 }, FLICK)
}

/// The same curve for sound, which needs places between samples.
pub struct Ramp(Vec<(f64, f64)>);

impl Ramp {
    pub fn new(keys: &[SpeedKey], constant: Rational) -> Self {
        Ramp(if keys.is_empty() {
            vec![(0.0, constant.to_f64())]
        } else {
            keys.iter().map(|k| (k.time.to_f64(), k.speed.to_f64())).collect()
        })
    }

    pub fn speed(&self, t: f64) -> f64 {
        let k = &self.0;
        match k.iter().position(|p| p.0 > t) {
            Some(0) => k[0].1,
            None => k[k.len() - 1].1,
            Some(i) => {
                let (a, b) = (k[i - 1], k[i]);
                a.1 + (b.1 - a.1) * (t - a.0) / (b.0 - a.0)
            }
        }
    }

    /// Area under the curve from the first point to `t`.
    fn area(&self, t: f64) -> f64 {
        let k = &self.0;
        if t <= k[0].0 {
            return (t - k[0].0) * k[0].1;
        }
        let mut sum = 0.0;
        for w in k.windows(2).take_while(|w| w[0].0 < t) {
            let end = t.min(w[1].0);
            sum += (end - w[0].0) * (w[0].1 + self.speed(end)) / 2.0;
        }
        let last = k[k.len() - 1];
        sum + (t - last.0).max(0.0) * last.1
    }

    pub fn offset(&self, t: f64) -> f64 {
        self.area(t) - self.area(0.0)
    }

    /// When the source is `offset` further on; the reverse of `offset`. Only
    /// for speeds above 0.
    pub fn time_at(&self, offset: f64) -> f64 {
        let k = &self.0;
        let want = offset + self.area(0.0);
        if want <= 0.0 {
            return k[0].0 + want / k[0].1;
        }
        let mut left = want;
        for w in k.windows(2) {
            let (a, b) = (w[0], w[1]);
            let part = (b.0 - a.0) * (a.1 + b.1) / 2.0;
            if left <= part {
                let slope = (b.1 - a.1) / (b.0 - a.0);
                return a.0 + 2.0 * left / (a.1 + (a.1 * a.1 + 2.0 * slope * left).max(0.0).sqrt());
            }
            left -= part;
        }
        let last = k[k.len() - 1];
        last.0 + left / last.1
    }
}

/// Keys counted from `d` later on.
pub fn shift_speed_keys(keys: &[SpeedKey], d: Time) -> Vec<SpeedKey> {
    keys.iter().map(|k| SpeedKey { time: k.time - d, ..*k }).collect()
}

/// Between 10 and 1000 %.
pub fn speed_allowed(v: Rational) -> bool {
    v >= Rational::new(1, 10) && v <= Rational::int(10)
}

pub fn speed_keys_valid(keys: &[SpeedKey]) -> bool {
    keys.iter().all(|k| speed_allowed(k.speed)) && keys.windows(2).all(|w| w[0].time < w[1].time)
}

impl Clip {
    pub fn range(&self) -> TimeRange {
        TimeRange::new(self.start, self.duration)
    }
    pub fn end(&self) -> Time {
        self.start + self.duration
    }
    pub fn source_range(&self) -> TimeRange {
        let end = self.to_source(self.end());
        TimeRange::from_bounds(self.source_in.min(end), self.source_in.max(end))
    }
    /// Map a sequence time inside this clip to source time.
    pub fn to_source(&self, t: Time) -> Time {
        self.source_in + ramp_offset(&self.speed_keys, self.speed, t - self.start)
    }
    pub fn ramp(&self) -> Ramp {
        Ramp::new(&self.speed_keys, self.speed)
    }
    /// Take `d` off the front, or put it back when negative. The clip's end
    /// stays where it is in the source; `start` is up to the caller.
    pub fn cut_front(&mut self, d: Time) {
        self.source_in = self.to_source(self.start + d);
        self.duration = self.duration - d;
        self.speed_keys = shift_speed_keys(&self.speed_keys, d);
        for k in self.keys.iter_mut() {
            k.time = k.time - d;
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Track {
    pub id: Id,
    pub name: String,
    pub kind: StreamKind,
    pub locked: bool,
    pub muted: bool,
    pub solo: bool,
    #[serde(default)]
    pub gain_db: f32,
    /// -1 left .. 1 right
    #[serde(default)]
    pub pan: f32,
    #[serde(default)]
    pub fx: TrackFx,
    /// Sorted by start, non-overlapping.
    pub clips: Vec<Clip>,
}

impl Track {
    pub fn new(name: &str, kind: StreamKind) -> Self {
        Track {
            id: new_id(),
            name: name.into(),
            kind,
            locked: false,
            muted: false,
            solo: false,
            gain_db: 0.0,
            pan: 0.0,
            fx: TrackFx::default(),
            clips: vec![],
        }
    }
    pub fn clip_at(&self, t: Time) -> Option<&Clip> {
        self.clips.iter().find(|c| c.range().contains(t))
    }
    pub fn end(&self) -> Time {
        self.clips.last().map(|c| c.end()).unwrap_or(Rational::ZERO)
    }
}

/// A range protected from AI cutting.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StoryLock {
    pub id: Id,
    pub label: String,
    pub range: TimeRange,
}

/// How a text sits on the picture.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextStyle {
    /// what is said; can also be delivered as a file next to the video
    #[default]
    Caption,
    Title,
    /// a name, with what is on the next lines smaller
    LowerThird,
    /// bars from lines like `Jakarta: 45`; see `motion::chart`
    Chart,
    /// a large number, with what it counts on the next lines
    Counter,
}

/// How a text comes in; see `motion` for which one suits which style.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Motion {
    #[default]
    None,
    Fade,
    /// line by line from below
    Rise,
    /// from the left, the panel first
    Slide,
    /// letter by letter
    Type,
    /// word by word
    Words,
    /// all there, the word being said in the accent colour
    Highlight,
    /// bars grow, numbers count up
    Grow,
}

pub const ACCENT: [u8; 3] = [0xf2, 0xb2, 0x33];

fn accent() -> [u8; 3] {
    ACCENT
}

/// Text on the timeline.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Subtitle {
    pub id: Id,
    pub range: TimeRange,
    pub text: String,
    #[serde(default)]
    pub style: TextStyle,
    #[serde(default)]
    pub motion: Motion,
    /// Colour of bars and of the word being said.
    #[serde(default = "accent")]
    pub accent: [u8; 3],
}

impl Subtitle {
    /// A text that stands still.
    pub fn still(range: TimeRange, text: String, style: TextStyle) -> Self {
        Subtitle { id: new_id(), range, text, style, motion: Motion::None, accent: ACCENT }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MarkerAnchor {
    /// Moves with the content under it during ripple edits.
    Content,
    /// Stays at its absolute sequence time.
    Absolute,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Marker {
    pub id: Id,
    pub time: Time,
    pub label: String,
    pub anchor: MarkerAnchor,
}

/// Start of a story section. A section runs to the next beat or to the end
/// of the sequence, so sections never overlap or leave holes between them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StoryBeat {
    pub id: Id,
    pub time: Time,
    pub title: String,
}

/// One planned part of the story, from the script or rundown. A story
/// section with the same id is the recorded version of it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RundownItem {
    pub id: Id,
    pub title: String,
    #[serde(default)]
    pub note: String,
    /// planned length in seconds
    #[serde(default)]
    pub target_s: Option<u32>,
}

/// What is said in a recording, with source times.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TranscriptLine {
    pub range: TimeRange,
    pub text: String,
    /// Each word with its own time; empty when the source had only lines.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub words: Vec<Word>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Word {
    pub range: TimeRange,
    pub text: String,
}

/// Crop position for one output ratio, 0..1 along each axis (0.5 = centre).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Reframe {
    pub width: u32,
    pub height: u32,
    pub x: f32,
    pub y: f32,
}

/// Cameras/recorders synchronised to a master clock.
/// For member asset `a`: asset_time = master_time + offset[a].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SyncGroup {
    pub id: Id,
    pub name: String,
    pub master_audio: Id,
    pub offsets: BTreeMap<Id, Time>,
    /// Confidence 0..1 per asset reported by the sync analysis.
    #[serde(default)]
    pub confidence: BTreeMap<Id, f32>,
    /// How far the offset is off at the start, middle and end of the
    /// overlap, in seconds, as measured.
    #[serde(default)]
    pub checks: BTreeMap<Id, Vec<f32>>,
}

/// Content of a compound clip: its own tracks, timed from zero.
/// A nested sequence never references its owner (cycles are refused).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NestedSequence {
    pub id: Id,
    pub name: String,
    pub tracks: Vec<Track>,
}

impl NestedSequence {
    pub fn duration(&self) -> Time {
        self.tracks
            .iter()
            .map(|t| t.end())
            .max()
            .unwrap_or(Rational::ZERO)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sequence {
    pub id: Id,
    pub name: String,
    pub frame_rate: FrameRate,
    pub width: u32,
    pub height: u32,
    /// For clips without a framing of their own.
    #[serde(default)]
    pub fit: Fit,
    pub sample_rate: u32,
    pub revision: u64,
    pub tracks: Vec<Track>,
    pub locks: Vec<StoryLock>,
    pub subtitles: Vec<Subtitle>,
    pub markers: Vec<Marker>,
    /// Sorted by time, at most one beat per position.
    #[serde(default)]
    pub story: Vec<StoryBeat>,
    #[serde(default)]
    pub rundown: Vec<RundownItem>,
    #[serde(default)]
    pub master: Master,
    /// How the picture is framed in ratios other than the sequence's own.
    #[serde(default)]
    pub reframes: Vec<Reframe>,
    /// Nested sequences addressed by compound clips on this sequence.
    #[serde(default)]
    pub nested: BTreeMap<Id, NestedSequence>,
}

impl Sequence {
    pub fn new(
        name: &str,
        frame_rate: FrameRate,
        width: u32,
        height: u32,
        sample_rate: u32,
    ) -> Self {
        Sequence {
            id: new_id(),
            name: name.into(),
            frame_rate,
            width,
            height,
            fit: Fit::Whole,
            sample_rate,
            revision: 0,
            tracks: vec![],
            locks: vec![],
            subtitles: vec![],
            markers: vec![],
            story: vec![],
            rundown: vec![],
            master: Master::default(),
            reframes: vec![],
            nested: BTreeMap::new(),
        }
    }
    pub fn track(&self, id: Id) -> Option<&Track> {
        self.tracks.iter().find(|t| t.id == id)
    }
    pub fn track_mut(&mut self, id: Id) -> Option<&mut Track> {
        self.tracks.iter_mut().find(|t| t.id == id)
    }
    pub fn find_clip(&self, id: Id) -> Option<(usize, usize)> {
        for (ti, t) in self.tracks.iter().enumerate() {
            if let Some(ci) = t.clips.iter().position(|c| c.id == id) {
                return Some((ti, ci));
            }
        }
        None
    }
    pub fn clip(&self, id: Id) -> Option<&Clip> {
        self.find_clip(id).map(|(t, c)| &self.tracks[t].clips[c])
    }
    pub fn duration(&self) -> Time {
        self.tracks
            .iter()
            .map(|t| t.end())
            .max()
            .unwrap_or(Rational::ZERO)
    }
    /// Topmost enabled video clip at `t` (later tracks are on top).
    pub fn video_at(&self, t: Time) -> Option<&Clip> {
        self.tracks
            .iter()
            .rev()
            .filter(|tr| tr.kind == StreamKind::Video && !tr.muted)
            .find_map(|tr| tr.clip_at(t).filter(|c| c.enabled))
    }
}

pub const PROJECT_FORMAT_VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Project {
    pub format_version: u32,
    pub id: Id,
    pub name: String,
    pub assets: BTreeMap<Id, Asset>,
    pub sequences: BTreeMap<Id, Sequence>,
    /// The sequence that was open last.
    #[serde(default)]
    pub open_sequence: Option<Id>,
    pub sync_groups: BTreeMap<Id, SyncGroup>,
    /// Named snapshots of whole sequences (a sequence's content at a point in
    /// time, kept for the user to return to later).
    #[serde(default)]
    pub snapshots: BTreeMap<Id, Snapshot>,
}

/// A named copy of a sequence taken at a particular revision. Restoring one
/// never moves the revision counter backwards; it becomes a new revision.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Snapshot {
    pub id: Id,
    pub sequence_id: Id,
    pub name: String,
    #[serde(default)]
    pub note: Option<String>,
    /// Unix seconds when the snapshot was taken.
    pub created_unix: u64,
    /// Content revision the sequence was at when the snapshot was taken.
    pub revision: u64,
    pub sequence: Sequence,
}

impl Project {
    pub fn new(name: &str) -> Self {
        Project {
            format_version: PROJECT_FORMAT_VERSION,
            id: new_id(),
            name: name.into(),
            assets: BTreeMap::new(),
            sequences: BTreeMap::new(),
            open_sequence: None,
            sync_groups: BTreeMap::new(),
            snapshots: BTreeMap::new(),
        }
    }
}
