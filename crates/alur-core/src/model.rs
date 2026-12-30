//! Project data model. Identity is always a stable UUID, never a file name.

use crate::look::{ChromaKey, Grade, Master, TrackFx, Place, PlaceKey};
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

impl Asset {
    pub fn stream(&self, kind: StreamKind) -> Option<&MediaStream> {
        self.streams.iter().find(|s| s.kind == kind)
    }
    pub fn duration(&self, kind: StreamKind) -> Option<Time> {
        self.stream(kind).map(|s| s.duration)
    }
}

/// One point of a changing-speed curve, at clip-local time.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SpeedKey {
    /// From the start of the clip.
    pub time: Time,
    /// Source seconds per timeline second; must be positive.
    pub speed: Rational,
}

impl Default for SpeedKey {
    fn default() -> Self {
        SpeedKey { time: Rational::ZERO, speed: Rational::int(1) }
    }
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
    /// Gradual speed inside the clip, at clip-local times, always positive.
    /// Empty keeps the constant `speed` behaviour.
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

/// Speed at clip-local time `t`; linear between keys, held outside them.
pub fn ramp_speed(keys: &[SpeedKey], constant: Rational, t: Time) -> Rational {
    if keys.is_empty() {
        return constant;
    }
    if t <= keys[0].time {
        return keys[0].speed;
    }
    for w in keys.windows(2) {
        let (a, b) = (w[0], w[1]);
        if t <= b.time {
            let span = b.time - a.time;
            if span <= Rational::ZERO {
                return b.speed;
            }
            return a.speed + (b.speed - a.speed).mul((t - a.time).div(span));
        }
    }
    keys.last().unwrap().speed
}

/// Source time consumed over `t` seconds of clip-local time: the integral of
/// the speed curve from 0 to `t`. Exact, so picture and sound share it.
pub fn ramp_offset(keys: &[SpeedKey], constant: Rational, t: Time) -> Time {
    if keys.is_empty() {
        return t.mul(constant);
    }
    if t <= Rational::ZERO {
        return t.mul(keys[0].speed);
    }
    let mut total = Rational::ZERO;
    let mut at = Rational::ZERO;
    if keys[0].time > Rational::ZERO {
        let end = t.min(keys[0].time);
        total = end.mul(keys[0].speed);
        at = end;
        if t <= keys[0].time {
            return total;
        }
    }
    for w in keys.windows(2) {
        let (a, b) = (w[0], w[1]);
        let start = a.time.max(at);
        if start >= t {
            break;
        }
        let end = b.time.min(t);
        if end > start {
            let span = b.time - a.time;
            let v0 = if span <= Rational::ZERO {
                b.speed
            } else {
                a.speed + (b.speed - a.speed).mul((start - a.time).div(span))
            };
            let v1 = if span <= Rational::ZERO {
                b.speed
            } else {
                a.speed + (b.speed - a.speed).mul((end - a.time).div(span))
            };
            total = total + (end - start).mul((v0 + v1).div(Rational::int(2)));
            at = end;
        }
        if at >= t {
            return total;
        }
    }
    if at < t {
        total = total + (t - at).mul(keys.last().unwrap().speed);
    }
    total
}

/// Speed keys for a piece starting `at` seconds into the clip: keys before
/// it are dropped, and a key at 0 holds the rate where the piece starts.
pub fn cut_speed_keys(keys: &[SpeedKey], constant: Rational, at: Time) -> Vec<SpeedKey> {
    if keys.is_empty() {
        return vec![];
    }
    let rate = ramp_speed(keys, constant, at);
    let mut out: Vec<SpeedKey> = keys
        .iter()
        .filter(|k| k.time > at)
        .map(|k| SpeedKey { time: k.time - at, speed: k.speed })
        .collect();
    if out.first().map_or(true, |k| k.time > Rational::ZERO) {
        out.insert(0, SpeedKey { time: Rational::ZERO, speed: rate });
    }
    out
}

/// Sorted, starting at 0, positive speeds inside the allowed range, and not
/// reaching past the clip.
pub fn speed_keys_valid(keys: &[SpeedKey], duration: Time) -> bool {
    if keys.is_empty() {
        return true;
    }
    let lo = Rational::new(1, 10);
    let hi = Rational::int(10);
    keys[0].time == Rational::ZERO
        && keys.last().unwrap().time <= duration
        && keys.iter().all(|k| k.speed >= lo && k.speed <= hi)
        && keys.windows(2).all(|w| w[0].time < w[1].time)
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
    /// Source seconds per timeline second at clip-local time `u`.
    pub fn speed_at(&self, u: Time) -> Rational {
        ramp_speed(&self.speed_keys, self.speed, u)
    }
    /// True when the clip changes speed gradually.
    pub fn ramped(&self) -> bool {
        !self.speed_keys.is_empty()
    }
    /// Take `d` off the front, or put it back when negative. The clip's end
    /// stays where it is in the source; `start` is up to the caller.
    pub fn cut_front(&mut self, d: Time) {
        self.source_in = self.to_source(self.start + d);
        self.duration = self.duration - d;
        if !self.speed_keys.is_empty() {
            self.speed_keys = cut_speed_keys(&self.speed_keys, self.speed, d);
            if self.speed_keys.len() == 1 {
                self.speed = self.speed_keys[0].speed;
                self.speed_keys.clear();
            }
        }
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
}

/// Text on the timeline.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Subtitle {
    pub id: Id,
    pub range: TimeRange,
    pub text: String,
    #[serde(default)]
    pub style: TextStyle,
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
            sync_groups: BTreeMap::new(),
            snapshots: BTreeMap::new(),
        }
    }
}
