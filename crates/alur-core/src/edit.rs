//! Timeline commands. Every change to a sequence goes through `Command`,
//! which is also the allowlist that AI proposals are restricted to.

use crate::look::{ChromaKey, Fit, Framing, Grade, Master, Place, PlaceKey, TrackFx};
use crate::model::*;
use crate::time::{is_on_frame_boundary, Rational, Time, TimeRange};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use thiserror::Error;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    User,
    Ai,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlaceMode {
    /// Pushes later material on all unlocked tracks to make room.
    Insert,
    /// Replaces whatever is under the new clip on its own track.
    Overwrite,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Edge {
    In,
    Out,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ClipSpec {
    pub clip_id: Id,
    pub track_id: Id,
    pub asset_id: Id,
    pub kind: StreamKind,
    pub source_in: Time,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Command {
    AddTrack {
        track_id: Id,
        name: String,
        kind: StreamKind,
    },
    /// Place one or more clips of equal duration at `at`. More than one clip
    /// are linked together (e.g. camera video + its audio).
    PlaceClips {
        clips: Vec<ClipSpec>,
        at: Time,
        duration: Time,
        mode: PlaceMode,
    },
    /// Cut clips at `at`. `track_ids: None` means every unlocked track.
    Blade {
        at: Time,
        track_ids: Option<Vec<Id>>,
    },
    Trim {
        clip_id: Id,
        edge: Edge,
        delta: Time,
        ripple: bool,
    },
    /// Move the cut between a clip and the clip that starts where it ends:
    /// one gets longer, the other shorter, nothing else moves.
    Roll {
        clip_id: Id,
        delta: Time,
    },
    /// Change which part of the source a clip shows; position and length
    /// stay.
    Slip {
        clip_id: Id,
        delta: Time,
    },
    /// Move a clip along the track; the neighbour before it absorbs the
    /// change at its end and the neighbour after it at its start.
    Slide {
        clip_id: Id,
        delta: Time,
    },
    /// Swap the media under one clip keeping position and length. Linked
    /// clips are left alone (replacing a picture keeps the interview audio).
    Replace {
        clip_id: Id,
        asset_id: Id,
        source_in: Time,
    },
    /// Remove a range from every unlocked track and close the gap.
    RippleDelete {
        range: TimeRange,
    },
    /// Ripple out several ranges at once. On the `steady` tracks a clip that
    /// plays through a whole range is not cut there: it plays on and ends
    /// earlier, so music does not jump at every pause taken out.
    CutRanges {
        ranges: Vec<TimeRange>,
        #[serde(default)]
        steady: Vec<Id>,
    },
    DeleteClip {
        clip_id: Id,
        ripple: bool,
    },
    SetClipGain {
        clip_id: Id,
        gain_db: f32,
    },
    /// Sound fades from the clip's edges; linked clips are left alone.
    SetClipFades {
        clip_id: Id,
        fade_in: Time,
        fade_out: Time,
    },
    /// `None` removes the correction.
    SetClipGrade {
        clip_id: Id,
        grade: Option<Grade>,
    },
    /// `None` removes the chroma key. Only on a picture clip, not a compound.
    SetChromaKey {
        clip_id: Id,
        key: Option<ChromaKey>,
    },
    /// `None` fills the frame again.
    SetClipPlace {
        clip_id: Id,
        place: Option<Place>,
        /// set a key at this time on the timeline; without it the place
        /// holds for the whole clip and its keys go
        #[serde(default)]
        at: Option<Time>,
    },
    /// Play a clip and the clips linked to it at another speed; the part of
    /// the source stays the same, so the length changes. Speed 0 holds the
    /// first picture for as long as the clip lasts.
    SetClipSpeed {
        clip_id: Id,
        speed: Rational,
        /// move everything after the clip along with its new end
        ripple: bool,
    },
    /// Play a clip and the clips linked to it at a speed that changes evenly
    /// from `from` to `to`, forwards. The part of the source stays the same.
    SetClipSpeedRamp {
        clip_id: Id,
        from: Rational,
        to: Rational,
        ripple: bool,
    },
    SetPlaceKeys {
        clip_id: Id,
        keys: Vec<PlaceKey>,
        linear: bool,
    },
    /// Blend from the previous clip on the track; zero is a plain cut.
    SetDissolve {
        clip_id: Id,
        duration: Time,
    },
    /// Copy look and sound settings (not the cut) from one clip to others.
    /// Colour goes to picture clips, volume and fades to sound clips.
    CopyAttributes {
        from: Id,
        to: Vec<Id>,
    },
    SetTrackMix {
        track_id: Id,
        gain_db: Option<f32>,
        pan: Option<f32>,
        fx: Option<TrackFx>,
    },
    SetMaster {
        master: Master,
    },
    SetReframe {
        reframe: Reframe,
    },
    /// Give the sequence another shape. `fit` counts for clips without a
    /// framing of their own; positions chosen for this ratio on the Deliver
    /// screen carry over, and pictures made smaller stay whole.
    SetFrame {
        width: u32,
        height: u32,
        fit: Fit,
    },
    /// `None` does as the sequence says.
    SetClipFraming {
        clip_id: Id,
        framing: Option<Framing>,
    },
    SetTrackState {
        track_id: Id,
        locked: Option<bool>,
        muted: Option<bool>,
        solo: Option<bool>,
    },
    /// Multicam: show another synchronised angle over `range` without
    /// touching the master audio.
    SelectAngle {
        track_id: Id,
        range: TimeRange,
        sync_group: Id,
        angle_asset: Id,
    },
    /// Replace the selected clip and its linked partners with one compound
    /// clip backed by a new nested sequence holding their content. Refused
    /// if `compound_id` already exists or would nest a sequence in itself.
    CompoundClip {
        clip_id: Id,
        compound_id: Id,
        name: String,
    },
    /// Dissolve a compound clip back onto the timeline, trimmed to what the
    /// clip shows. Refused on a locked track or if inner clips would overlap
    /// existing material.
    ExpandCompound {
        clip_id: Id,
    },
    /// Mark a picture clip as cut from a synchronised group, so its angle
    /// can be switched while it stays linked to its sound.
    SetMulticam {
        clip_id: Id,
        sync_group: Option<Id>,
    },
    /// Move the picture of one clip in its source without its linked
    /// partners: a corrected sync offset.
    ShiftSource {
        clip_id: Id,
        delta: Time,
    },
    SetRundown {
        items: Vec<RundownItem>,
    },
    /// Replace every subtitle, e.g. with an imported file.
    SetSubtitles {
        subtitles: Vec<Subtitle>,
    },
    RemoveMarker {
        marker_id: Id,
    },
    AddStoryLock {
        lock_id: Id,
        label: String,
        range: TimeRange,
    },
    RemoveStoryLock {
        lock_id: Id,
    },
    AddSubtitle {
        subtitle_id: Id,
        range: TimeRange,
        text: String,
    },
    AddMarker {
        marker_id: Id,
        time: Time,
        label: String,
        anchor: MarkerAnchor,
    },
    /// Start a story section at `time`; it ends where the next one starts.
    AddStoryBeat {
        beat_id: Id,
        time: Time,
        title: String,
    },
    RenameStoryBeat {
        beat_id: Id,
        title: String,
    },
    /// Remove the section start; its range joins the section before it.
    RemoveStoryBeat {
        beat_id: Id,
    },
}

impl Command {
    pub fn name(&self) -> &'static str {
        match self {
            Command::AddTrack { .. } => "add_track",
            Command::PlaceClips { .. } => "place_clips",
            Command::Blade { .. } => "blade",
            Command::Trim { .. } => "trim",
            Command::Roll { .. } => "roll",
            Command::Slip { .. } => "slip",
            Command::Slide { .. } => "slide",
            Command::Replace { .. } => "replace",
            Command::RippleDelete { .. } => "ripple_delete",
            Command::CutRanges { .. } => "cut_ranges",
            Command::DeleteClip { .. } => "delete_clip",
            Command::SetClipGain { .. } => "set_clip_gain",
            Command::SetClipFades { .. } => "set_clip_fades",
            Command::SetClipGrade { .. } => "set_clip_grade",
            Command::SetChromaKey { .. } => "set_chroma_key",
            Command::SetClipPlace { .. } => "set_clip_place",
            Command::SetPlaceKeys { .. } => "set_place_keys",
            Command::SetClipSpeed { .. } => "set_clip_speed",
            Command::SetClipSpeedRamp { .. } => "set_clip_speed_ramp",
            Command::SetDissolve { .. } => "set_dissolve",
            Command::CopyAttributes { .. } => "copy_attributes",
            Command::SetTrackMix { .. } => "set_track_mix",
            Command::SetMaster { .. } => "set_master",
            Command::SetReframe { .. } => "set_reframe",
            Command::SetFrame { .. } => "set_frame",
            Command::SetClipFraming { .. } => "set_clip_framing",
            Command::SetTrackState { .. } => "set_track_state",
            Command::SelectAngle { .. } => "select_angle",
            Command::SetMulticam { .. } => "set_multicam",
            Command::ShiftSource { .. } => "shift_source",
            Command::SetRundown { .. } => "set_rundown",
            Command::SetSubtitles { .. } => "set_subtitles",
            Command::RemoveMarker { .. } => "remove_marker",
            Command::CompoundClip { .. } => "compound_clip",
            Command::ExpandCompound { .. } => "expand_compound",
            Command::AddStoryLock { .. } => "add_story_lock",
            Command::RemoveStoryLock { .. } => "remove_story_lock",
            Command::AddSubtitle { .. } => "add_subtitle",
            Command::AddMarker { .. } => "add_marker",
            Command::AddStoryBeat { .. } => "add_story_beat",
            Command::RenameStoryBeat { .. } => "rename_story_beat",
            Command::RemoveStoryBeat { .. } => "remove_story_beat",
        }
    }

    /// Commands an AI proposal may contain. Locks, track state and structural
    /// changes (new tracks, nesting) are user-only so a model can never
    /// unlock what it is told to protect or rewrite the timeline structure.
    pub fn allowed_for_ai(&self) -> bool {
        !matches!(
            self,
            Command::AddStoryLock { .. }
                | Command::RemoveStoryLock { .. }
                | Command::SetTrackState { .. }
                | Command::AddTrack { .. }
                | Command::SetFrame { .. }
                | Command::CompoundClip { .. }
                | Command::ExpandCompound { .. }
                | Command::SetRundown { .. }
                | Command::SetSubtitles { .. }
                | Command::AddStoryBeat { .. }
                | Command::RenameStoryBeat { .. }
                | Command::RemoveStoryBeat { .. }
        )
    }
}

#[derive(Debug, Error, Clone, PartialEq)]
pub enum EditError {
    #[error("track {0} not found")]
    TrackNotFound(Id),
    #[error("clip {0} not found")]
    ClipNotFound(Id),
    #[error("asset {0} not found")]
    AssetNotFound(Id),
    #[error("sync group {0} not found")]
    SyncGroupNotFound(Id),
    #[error("track '{0}' is locked")]
    TrackLocked(String),
    #[error("ripple would desync locked track '{0}'")]
    RippleWouldDesyncLockedTrack(String),
    #[error("stream kind does not match track")]
    KindMismatch,
    #[error("asset has no {0:?} stream")]
    MissingStream(StreamKind),
    #[error("source range {range:?} outside media duration {media:?}")]
    SourceOutOfRange { range: TimeRange, media: Time },
    #[error("time {0} is not on a frame boundary")]
    NotOnFrameBoundary(Time),
    #[error("duration must be positive")]
    InvalidDuration,
    #[error("story lock '{0}' protects this range")]
    StoryLockViolation(String),
    #[error("command '{0}' is not allowed in AI proposals")]
    NotAllowedForAi(&'static str),
    #[error("edit would overlap clips on track '{0}'")]
    Overlap(String),
    #[error("ripple conflicts with other material on track '{0}'")]
    RippleConflict(String),
    #[error("duplicate id {0}")]
    DuplicateId(Id),
    #[error("no clip directly after this one to roll against")]
    NoAdjacentClip,
    #[error("nested sequence {0} not found")]
    NestedNotFound(Id),
    #[error("nesting {0} inside itself would create a cycle")]
    NestingCycle(Id),
    #[error("clip {0} is not a compound clip")]
    NotCompound(Id),
    #[error("story section {0} not found")]
    StoryBeatNotFound(Id),
    #[error("a story section already starts at this frame")]
    StoryBeatTaken,
    #[error("marker {0} not found")]
    MarkerNotFound(Id),
    #[error("a setting is out of range")]
    BadSetting,
    #[error("linked clips do not cover the same stretch")]
    LinkedLengths,
    #[error("story section title is empty")]
    EmptyTitle,
    #[error("invariant broken: {0}")]
    Invariant(String),
}

pub type EditResult<T = ()> = Result<T, EditError>;

/// Read-only context needed to validate commands.
pub struct Ctx<'a> {
    pub assets: &'a std::collections::BTreeMap<Id, Asset>,
    pub sync_groups: &'a std::collections::BTreeMap<Id, SyncGroup>,
}

fn check_frame(t: Time, seq: &Sequence) -> EditResult {
    if is_on_frame_boundary(t, seq.frame_rate) {
        Ok(())
    } else {
        Err(EditError::NotOnFrameBoundary(t))
    }
}

fn check_source(ctx: &Ctx, asset_id: Id, kind: StreamKind, r: TimeRange) -> EditResult {
    let a = ctx
        .assets
        .get(&asset_id)
        .ok_or(EditError::AssetNotFound(asset_id))?;
    let d = a.duration(kind).ok_or(EditError::MissingStream(kind))?;
    if r.start.is_negative() || r.end() > d {
        return Err(EditError::SourceOutOfRange { range: r, media: d });
    }
    Ok(())
}

fn check_locks(seq: &Sequence, r: TimeRange) -> EditResult {
    for l in &seq.locks {
        if l.range.overlaps(&r) {
            return Err(EditError::StoryLockViolation(l.label.clone()));
        }
    }
    Ok(())
}

/// Source bounds for a clip: nested sequence length for a compound clip,
/// asset media length otherwise.
fn check_clip_source(seq: &Sequence, ctx: &Ctx, clip: &Clip) -> EditResult {
    match clip.nested {
        Some(nid) => {
            let ns = seq.nested.get(&nid).ok_or(EditError::NestedNotFound(nid))?;
            let d = ns.duration();
            let r = clip.source_range();
            if r.start.is_negative() || r.end() > d {
                return Err(EditError::SourceOutOfRange { range: r, media: d });
            }
            Ok(())
        }
        None => check_source(ctx, clip.asset_id, clip.kind, clip.source_range()),
    }
}

/// Nested sequences must exist and must never contain themselves, directly
/// or through another compound clip. Public so callers can validate a
/// loaded or edited project.
pub fn check_nesting(seq: &Sequence) -> EditResult {
    fn visit(seq: &Sequence, id: Id, stack: &mut Vec<Id>) -> EditResult {
        if stack.contains(&id) {
            return Err(EditError::NestingCycle(id));
        }
        let ns = seq.nested.get(&id).ok_or(EditError::NestedNotFound(id))?;
        stack.push(id);
        for t in &ns.tracks {
            for c in &t.clips {
                if let Some(inner) = c.nested {
                    visit(seq, inner, stack)?;
                }
            }
        }
        stack.pop();
        Ok(())
    }
    for t in &seq.tracks {
        for c in &t.clips {
            if let Some(id) = c.nested {
                visit(seq, id, &mut Vec::new())?;
            }
        }
    }
    for id in seq.nested.keys() {
        visit(seq, *id, &mut Vec::new())?;
    }
    Ok(())
}

fn check_point_not_inside_lock(seq: &Sequence, t: Time) -> EditResult {
    for l in &seq.locks {
        if l.range.start < t && t < l.range.end() {
            return Err(EditError::StoryLockViolation(l.label.clone()));
        }
    }
    Ok(())
}

// ---------- track primitives ----------

pub fn derive_id(parent: Id, salt: &str) -> Id {
    uuid::Uuid::new_v5(&parent, salt.as_bytes())
}

/// Linked clips must cover the same range. When a single-track edit breaks
/// that (e.g. overwriting part of the picture), the pieces are unlinked
/// rather than left half-linked.
fn normalize_links(seq: &mut Sequence) {
    let mut ranges: HashMap<Id, Vec<TimeRange>> = HashMap::new();
    for c in seq.tracks.iter().flat_map(|t| t.clips.iter()) {
        if let Some(l) = c.link {
            ranges.entry(l).or_default().push(c.range());
        }
    }
    let broken: Vec<Id> = ranges
        .into_iter()
        .filter(|(_, v)| v.len() < 2 || v.iter().any(|r| *r != v[0]))
        .map(|(l, _)| l)
        .collect();
    for c in seq.tracks.iter_mut().flat_map(|t| t.clips.iter_mut()) {
        if c.link.is_some_and(|l| broken.contains(&l)) {
            c.link = None;
        }
    }
}

/// Split the clip under `t` (strictly inside). Right halves get fresh ids;
/// links are remapped through `link_map` so linked pieces stay linked.
fn split_track_at(track: &mut Track, t: Time, link_map: &mut HashMap<Id, Id>) {
    if let Some(i) = track.clips.iter().position(|c| c.start < t && t < c.end()) {
        let c = track.clips[i].clone();
        let left_d = t - c.start;
        let mut right = c.clone();
        // deterministic ids so journal replay reproduces the same state
        let mut salt = format!("split@{t:?}");
        // after a change of speed or a trim the same clip can be cut at the
        // same time again
        while track.clips.iter().any(|x| x.id == derive_id(c.id, &salt)) {
            salt.push('+');
        }
        right.id = derive_id(c.id, &salt);
        right.start = t;
        right.cut_front(left_d);
        right.link = c.link.map(|l| {
            *link_map
                .entry(l)
                .or_insert_with(|| derive_id(l, &salt))
        });
        track.clips[i].duration = left_d;
        track.clips[i].fade_out = Rational::ZERO;
        right.fade_in = Rational::ZERO;
        right.dissolve = Rational::ZERO;
        track.clips.insert(i + 1, right);
    }
}

/// Undo cuts that switching angles back and forth left behind: neighbouring
/// pieces of the same camera that play on without a jump become one clip,
/// together with the sound linked to them.
fn join_multicam(seq: &mut Sequence, track_id: Id, group: Id) {
    fn runs_on(a: &Clip, b: &Clip) -> bool {
        a.end() == b.start
            && a.asset_id == b.asset_id
            && a.to_source(a.end()) == b.source_in
            && a.speed == b.speed
            && shift_speed_keys(&a.speed_keys, a.duration) == b.speed_keys
            && a.gain_db == b.gain_db
            && a.grade == b.grade
            && a.place == b.place
            && a.chroma == b.chroma
            && a.keys.len() == b.keys.len()
            && a.keys.iter().zip(&b.keys).all(|(x, y)| x.place == y.place && x.time == y.time + a.duration)
            && a.keys_linear == b.keys_linear
            && b.dissolve == Rational::ZERO
            && a.enabled == b.enabled
            && a.fade_out == Rational::ZERO
            && b.fade_in == Rational::ZERO
            && a.multicam == b.multicam
    }
    'again: loop {
        let t = seq.track(track_id).unwrap();
        for w in t.clips.windows(2) {
            let (a, b) = (&w[0], &w[1]);
            if a.multicam != Some(group) || !runs_on(a, b) || a.link.is_some() != b.link.is_some()
            {
                continue;
            }
            let pairs: Vec<(Id, Id)> = match (a.link, b.link) {
                (Some(la), Some(lb)) => {
                    let all = |l| {
                        seq.tracks
                            .iter()
                            .flat_map(move |t| t.clips.iter().filter(move |c| c.link == Some(l)))
                            .collect::<Vec<_>>()
                    };
                    let (xs, ys) = (all(la), all(lb));
                    let next = |x: &Clip| {
                        ys.iter()
                            .find(|y| {
                                runs_on(x, y)
                                    && seq.find_clip(x.id).unwrap().0
                                        == seq.find_clip(y.id).unwrap().0
                            })
                            .map(|y| (x.id, y.id))
                    };
                    let p: Vec<_> = xs.iter().filter_map(|x| next(x)).collect();
                    if p.len() != xs.len() || p.len() != ys.len() {
                        continue;
                    }
                    p
                }
                _ => vec![(a.id, b.id)],
            };
            for (x, y) in pairs {
                let (ti, yi) = seq.find_clip(y).unwrap();
                let gone = seq.tracks[ti].clips.remove(yi);
                let (ti, xi) = seq.find_clip(x).unwrap();
                let keep = &mut seq.tracks[ti].clips[xi];
                keep.duration = keep.duration + gone.duration;
                keep.fade_out = gone.fade_out;
            }
            continue 'again;
        }
        return;
    }
}

fn remove_range_on_track(track: &mut Track, r: TimeRange, link_map: &mut HashMap<Id, Id>) {
    split_track_at(track, r.start, link_map);
    split_track_at(track, r.end(), link_map);
    track
        .clips
        .retain(|c| !(c.start >= r.start && c.end() <= r.end()));
}

fn shift_track(track: &mut Track, from: Time, delta: Time, exclude: &[Id]) {
    for c in track.clips.iter_mut() {
        if c.start >= from && !exclude.contains(&c.id) {
            c.start = c.start + delta;
        }
    }
}

fn insert_sorted(track: &mut Track, clip: Clip) -> EditResult {
    if track
        .clips
        .iter()
        .any(|c| c.range().overlaps(&clip.range()))
    {
        return Err(EditError::Overlap(track.name.clone()));
    }
    let pos = track
        .clips
        .iter()
        .position(|c| c.start > clip.start)
        .unwrap_or(track.clips.len());
    track.clips.insert(pos, clip);
    Ok(())
}

/// Ripple-time mapping used for subtitles, markers and locks.
fn map_ripple_delete(t: Time, r: &TimeRange) -> Time {
    if t < r.start {
        t
    } else if t >= r.end() {
        t - r.duration
    } else {
        r.start
    }
}

fn map_range_ripple_delete(x: TimeRange, r: &TimeRange) -> Option<TimeRange> {
    let s = map_ripple_delete(x.start, r);
    let e = if x.end() > r.start && x.end() <= r.end() {
        r.start
    } else {
        map_ripple_delete(x.end(), r)
    };
    (e > s).then(|| TimeRange::from_bounds(s, e))
}

fn map_insert(t: Time, at: Time, d: Time) -> Time {
    if t >= at {
        t + d
    } else {
        t
    }
}

fn ripple_insert_metadata(seq: &mut Sequence, at: Time, d: Time) {
    for s in seq.subtitles.iter_mut() {
        s.range.start = map_insert(s.range.start, at, d);
    }
    for m in seq
        .markers
        .iter_mut()
        .filter(|m| m.anchor == MarkerAnchor::Content)
    {
        m.time = map_insert(m.time, at, d);
    }
    for l in seq.locks.iter_mut() {
        l.range.start = map_insert(l.range.start, at, d);
    }
    // material inserted exactly at a section start joins that section
    for b in seq.story.iter_mut().filter(|b| b.time > at) {
        b.time = b.time + d;
    }
}

fn ripple_delete_metadata(seq: &mut Sequence, r: &TimeRange) {
    seq.subtitles = seq
        .subtitles
        .drain(..)
        .filter_map(|mut s| {
            map_range_ripple_delete(s.range, r).map(|nr| {
                s.range = nr;
                s
            })
        })
        .collect();
    for m in seq
        .markers
        .iter_mut()
        .filter(|m| m.anchor == MarkerAnchor::Content)
    {
        m.time = map_ripple_delete(m.time, r);
    }
    for b in seq.story.iter_mut() {
        b.time = map_ripple_delete(b.time, r);
    }
    // sections whose whole range was removed collapse onto the next start
    let beats = std::mem::take(&mut seq.story);
    for b in beats {
        if seq.story.last().is_some_and(|l| l.time == b.time) {
            seq.story.pop();
        }
        seq.story.push(b);
    }
    seq.locks = seq
        .locks
        .drain(..)
        .filter_map(|mut l| {
            map_range_ripple_delete(l.range, r).map(|nr| {
                l.range = nr;
                l
            })
        })
        .collect();
}

fn ripple_delete(seq: &mut Sequence, r: TimeRange, steady: &[Id], ai: bool) -> EditResult {
    check_frame(r.start, seq)?;
    check_frame(r.duration, seq)?;
    if r.duration <= Rational::ZERO {
        return Err(EditError::InvalidDuration);
    }
    if ai {
        check_locks(seq, r)?;
    }
    check_ripple_locked(seq, r.start)?;
    let mut lm = HashMap::new();
    for t in seq.tracks.iter_mut().filter(|t| !t.locked) {
        let over = t
            .clips
            .iter_mut()
            .find(|c| c.start <= r.start && r.end() <= c.end() && r.duration < c.duration)
            .filter(|c| c.link.is_none() && steady.contains(&t.id));
        match over {
            Some(c) => {
                c.duration = c.duration - r.duration;
                c.fade_in = c.fade_in.min(c.duration);
                c.fade_out = c.fade_out.min(c.duration - c.fade_in);
            }
            None => remove_range_on_track(t, r, &mut lm),
        }
        shift_track(t, r.end(), -r.duration, &[]);
    }
    ripple_delete_metadata(seq, &r);
    Ok(())
}

/// Every unlocked track will be rippled from `from`; a locked track with
/// material at/after `from` would drift out of sync, so refuse.
fn check_ripple_locked(seq: &Sequence, from: Time) -> EditResult {
    for t in &seq.tracks {
        if t.locked && t.clips.iter().any(|c| c.end() > from) {
            return Err(EditError::RippleWouldDesyncLockedTrack(t.name.clone()));
        }
    }
    Ok(())
}

fn link_group(seq: &Sequence, clip_id: Id) -> EditResult<Vec<Id>> {
    let c = seq.clip(clip_id).ok_or(EditError::ClipNotFound(clip_id))?;
    Ok(match c.link {
        None => vec![clip_id],
        Some(l) => seq
            .tracks
            .iter()
            .flat_map(|t| t.clips.iter())
            .filter(|x| x.link == Some(l))
            .map(|x| x.id)
            .collect(),
    })
}

fn track_of_clip(seq: &Sequence, clip_id: Id) -> EditResult<&Track> {
    let (ti, _) = seq
        .find_clip(clip_id)
        .ok_or(EditError::ClipNotFound(clip_id))?;
    Ok(&seq.tracks[ti])
}

/// Indices of the clips touching `ci` on track `ti`: the one ending
/// exactly where it starts, and the one starting exactly where it ends.
fn neighbours(seq: &Sequence, ti: usize, ci: usize) -> (Option<usize>, Option<usize>) {
    let cl = &seq.tracks[ti].clips;
    let c = &cl[ci];
    let left = (ci > 0 && cl[ci - 1].end() == c.start).then(|| ci - 1);
    let right = (ci + 1 < cl.len() && cl[ci + 1].start == c.end()).then_some(ci + 1);
    (left, right)
}

fn check_group_unlocked(seq: &Sequence, group: &[Id]) -> EditResult {
    for id in group {
        let tr = track_of_clip(seq, *id)?;
        if tr.locked {
            return Err(EditError::TrackLocked(tr.name.clone()));
        }
    }
    Ok(())
}

/// Shared tail of roll/slide: validate every touched clip.
fn check_clips(seq: &Sequence, ctx: &Ctx, touched: &[(usize, usize)]) -> EditResult {
    for &(ti, ci) in touched {
        let c = &seq.tracks[ti].clips[ci];
        if c.duration <= Rational::ZERO || c.start.is_negative() {
            return Err(EditError::InvalidDuration);
        }
        check_clip_source(seq, ctx, c)?;
    }
    Ok(())
}

/// Keep position keys on the picture they were set on when the speed changes.
fn move_keys(c: &mut Clip, old: &Clip) {
    if old.speed.is_negative() {
        for k in c.keys.iter_mut() {
            k.time = k.time.mul(c.duration).div(old.duration);
        }
        return;
    }
    let (from, to) = (old.ramp(), c.ramp());
    for k in c.keys.iter_mut() {
        k.time = Rational::from_f64(to.time_at(from.offset(k.time.to_f64())), 48_000);
    }
}

/// After clips of a link group went from ending at `ends.0` to `ends.1`:
/// move what follows, and refuse what does not fit.
fn settle_length(
    seq: &mut Sequence,
    ctx: &Ctx,
    group: &[Id],
    touched: &[(usize, usize)],
    (old_end, end): (Time, Time),
    ripple: bool,
) -> EditResult {
    let shift = end - old_end;
    if ripple && !shift.is_zero() {
        check_ripple_locked(seq, old_end)?;
        for t in seq.tracks.iter_mut().filter(|t| !t.locked) {
            shift_track(t, old_end, shift, group);
        }
        if shift.is_negative() {
            ripple_delete_metadata(seq, &TimeRange::new(end, -shift));
        } else {
            ripple_insert_metadata(seq, old_end, shift);
        }
    }
    check_clips(seq, ctx, touched)?;
    for t in &seq.tracks {
        for w in t.clips.windows(2) {
            if w[0].end() > w[1].start {
                return Err(EditError::Overlap(t.name.clone()));
            }
        }
    }
    Ok(())
}

/// Apply one command in place. Callers run this on a scratch copy inside a
/// transaction so a failure leaves the real sequence untouched.
pub fn apply(seq: &mut Sequence, ctx: &Ctx, cmd: &Command, origin: Origin) -> EditResult {
    apply_inner(seq, ctx, cmd, origin)?;
    normalize_links(seq);
    check_nesting(seq)?;
    Ok(())
}

fn apply_inner(seq: &mut Sequence, ctx: &Ctx, cmd: &Command, origin: Origin) -> EditResult {
    if origin == Origin::Ai && !cmd.allowed_for_ai() {
        return Err(EditError::NotAllowedForAi(cmd.name()));
    }
    let ai = origin == Origin::Ai;
    match cmd {
        Command::AddTrack {
            track_id,
            name,
            kind,
        } => {
            if seq.track(*track_id).is_some() {
                return Err(EditError::DuplicateId(*track_id));
            }
            let mut t = Track::new(name, *kind);
            t.id = *track_id;
            seq.tracks.push(t);
        }
        Command::PlaceClips {
            clips,
            at,
            duration,
            mode,
        } => {
            check_frame(*at, seq)?;
            check_frame(*duration, seq)?;
            if *duration <= Rational::ZERO || at.is_negative() {
                return Err(EditError::InvalidDuration);
            }
            let range = TimeRange::new(*at, *duration);
            for s in clips {
                let tr = seq
                    .track(s.track_id)
                    .ok_or(EditError::TrackNotFound(s.track_id))?;
                if tr.locked {
                    return Err(EditError::TrackLocked(tr.name.clone()));
                }
                if tr.kind != s.kind {
                    return Err(EditError::KindMismatch);
                }
                if seq.clip(s.clip_id).is_some() {
                    return Err(EditError::DuplicateId(s.clip_id));
                }
                check_source(
                    ctx,
                    s.asset_id,
                    s.kind,
                    TimeRange::new(s.source_in, *duration),
                )?;
            }
            let link = (clips.len() > 1).then(|| derive_id(clips[0].clip_id, "link"));
            let mut lm = HashMap::new();
            match mode {
                PlaceMode::Insert => {
                    if ai {
                        check_point_not_inside_lock(seq, *at)?;
                    }
                    check_ripple_locked(seq, *at)?;
                    for t in seq.tracks.iter_mut().filter(|t| !t.locked) {
                        split_track_at(t, *at, &mut lm);
                        shift_track(t, *at, *duration, &[]);
                    }
                    ripple_insert_metadata(seq, *at, *duration);
                }
                PlaceMode::Overwrite => {
                    if ai {
                        check_locks(seq, range)?;
                    }
                    for s in clips {
                        let t = seq.track_mut(s.track_id).unwrap();
                        remove_range_on_track(t, range, &mut lm);
                    }
                }
            }
            for s in clips {
                let clip = Clip {
                    id: s.clip_id,
                    asset_id: s.asset_id,
                    kind: s.kind,
                    start: *at,
                    source_in: s.source_in,
                    duration: *duration,
                    link,
                    gain_db: 0.0,
                    enabled: true,
                    nested: None,
                    fade_in: Rational::ZERO,
                    fade_out: Rational::ZERO,
                    grade: None,
                    place: None,
                    framing: None,
                    chroma: None,
                    keys: vec![],
                    keys_linear: false,
                speed: Rational::int(1),
                    speed_keys: vec![],
                    dissolve: Rational::ZERO,
                    multicam: None,
                };
                let t = seq.track_mut(s.track_id).unwrap();
                insert_sorted(t, clip)?;
            }
        }
        Command::Blade { at, track_ids } => {
            check_frame(*at, seq)?;
            if ai {
                check_point_not_inside_lock(seq, *at)?;
            }
            let mut lm = HashMap::new();
            for t in seq.tracks.iter_mut() {
                let selected = match track_ids {
                    None => !t.locked,
                    Some(ids) => ids.contains(&t.id),
                };
                if !selected {
                    continue;
                }
                if t.locked {
                    return Err(EditError::TrackLocked(t.name.clone()));
                }
                split_track_at(t, *at, &mut lm);
            }
        }
        Command::Trim {
            clip_id,
            edge,
            delta,
            ripple,
        } => {
            check_frame(*delta, seq)?;
            let group = link_group(seq, *clip_id)?;
            let first = seq.clip(*clip_id).unwrap().clone();
            for id in &group {
                let tr = track_of_clip(seq, *id)?;
                if tr.locked {
                    return Err(EditError::TrackLocked(tr.name.clone()));
                }
            }
            // affected range for lock checks
            let affected = match edge {
                Edge::In => TimeRange::from_bounds(
                    first.start.min(first.start + *delta),
                    first.start.max(first.start + *delta),
                ),
                Edge::Out => TimeRange::from_bounds(
                    first.end().min(first.end() + *delta),
                    first.end().max(first.end() + *delta),
                ),
            };
            if ai && !delta.is_zero() {
                check_locks(seq, affected)?;
            }
            let old_end = first.end();
            if *ripple {
                check_ripple_locked(seq, old_end)?;
            }
            let mut touched = vec![];
            for id in &group {
                let (ti, ci) = seq.find_clip(*id).unwrap();
                let c = &mut seq.tracks[ti].clips[ci];
                match (edge, ripple) {
                    (Edge::In, false) => {
                        c.start = c.start + *delta;
                        c.cut_front(*delta);
                    }
                    (Edge::In, true) => {
                        c.cut_front(*delta);
                    }
                    (Edge::Out, _) => {
                        c.duration = c.duration + *delta;
                    }
                }
                touched.push((ti, ci));
            }
            for &(ti, ci) in &touched {
                let c = &seq.tracks[ti].clips[ci];
                if c.duration <= Rational::ZERO {
                    return Err(EditError::InvalidDuration);
                }
                check_clip_source(seq, ctx, c)?;
            }
            if *ripple {
                let shift = match edge {
                    Edge::In => -*delta,
                    Edge::Out => *delta,
                };
                for t in seq.tracks.iter_mut().filter(|t| !t.locked) {
                    shift_track(t, old_end, shift, &group);
                }
                if shift.is_negative() {
                    ripple_delete_metadata(seq, &TimeRange::new(old_end + shift, -shift));
                } else {
                    ripple_insert_metadata(seq, old_end, shift);
                }
            }
        }
        Command::Roll { clip_id, delta } => {
            check_frame(*delta, seq)?;
            let group = link_group(seq, *clip_id)?;
            check_group_unlocked(seq, &group)?;
            let first = seq.clip(*clip_id).unwrap().clone();
            if ai {
                let cut = first.end();
                check_locks(
                    seq,
                    TimeRange::from_bounds(cut.min(cut + *delta), cut.max(cut + *delta)),
                )?;
            }
            let (pt, pc) = seq.find_clip(*clip_id).unwrap();
            if neighbours(seq, pt, pc).1.is_none() {
                return Err(EditError::NoAdjacentClip);
            }
            let mut touched = vec![];
            for id in &group {
                let (ti, ci) = seq.find_clip(*id).unwrap();
                let (_, right) = neighbours(seq, ti, ci);
                seq.tracks[ti].clips[ci].duration = seq.tracks[ti].clips[ci].duration + *delta;
                touched.push((ti, ci));
                if let Some(ri) = right {
                    let r = &mut seq.tracks[ti].clips[ri];
                    r.start = r.start + *delta;
                    r.cut_front(*delta);
                    touched.push((ti, ri));
                }
            }
            check_clips(seq, ctx, &touched)?;
        }
        Command::Slip { clip_id, delta } => {
            check_frame(*delta, seq)?;
            let group = link_group(seq, *clip_id)?;
            check_group_unlocked(seq, &group)?;
            if ai {
                check_locks(seq, seq.clip(*clip_id).unwrap().range())?;
            }
            let mut touched = vec![];
            for id in &group {
                let (ti, ci) = seq.find_clip(*id).unwrap();
                let c = &mut seq.tracks[ti].clips[ci];
                c.source_in = c.source_in + *delta;
                touched.push((ti, ci));
            }
            check_clips(seq, ctx, &touched)?;
        }
        Command::Slide { clip_id, delta } => {
            check_frame(*delta, seq)?;
            let group = link_group(seq, *clip_id)?;
            check_group_unlocked(seq, &group)?;
            let first = seq.clip(*clip_id).unwrap().clone();
            if ai {
                let moved = TimeRange::new(first.start + *delta, first.duration);
                let r = TimeRange::from_bounds(
                    first.start.min(moved.start),
                    first.end().max(moved.end()),
                );
                check_locks(seq, r)?;
            }
            let mut touched = vec![];
            for id in &group {
                let (ti, ci) = seq.find_clip(*id).unwrap();
                let (left, right) = neighbours(seq, ti, ci);
                let cl = &mut seq.tracks[ti].clips;
                cl[ci].start = cl[ci].start + *delta;
                touched.push((ti, ci));
                if let Some(li) = left {
                    cl[li].duration = cl[li].duration + *delta;
                    touched.push((ti, li));
                }
                if let Some(ri) = right {
                    cl[ri].start = cl[ri].start + *delta;
                    cl[ri].cut_front(*delta);
                    touched.push((ti, ri));
                }
            }
            check_clips(seq, ctx, &touched)?;
            // without a neighbour on a side the clip moves into empty space;
            // overlap with anything further away is refused here
            for t in &seq.tracks {
                for w in t.clips.windows(2) {
                    if w[0].end() > w[1].start {
                        return Err(EditError::Overlap(t.name.clone()));
                    }
                }
            }
        }
        Command::Replace {
            clip_id,
            asset_id,
            source_in,
        } => {
            check_frame(*source_in, seq)?;
            let group = vec![*clip_id];
            seq.clip(*clip_id)
                .ok_or(EditError::ClipNotFound(*clip_id))?;
            check_group_unlocked(seq, &group)?;
            if ai {
                check_locks(seq, seq.clip(*clip_id).unwrap().range())?;
            }
            let mut touched = vec![];
            for id in &group {
                let (ti, ci) = seq.find_clip(*id).unwrap();
                let c = &mut seq.tracks[ti].clips[ci];
                c.asset_id = *asset_id;
                c.source_in = *source_in;
                if c.speed.is_negative() {
                    c.source_in = c.source_in - c.duration.mul(c.speed);
                }
                c.nested = None;
                touched.push((ti, ci));
            }
            check_clips(seq, ctx, &touched)?;
        }
        Command::RippleDelete { range } => ripple_delete(seq, *range, &[], ai)?,
        Command::CutRanges { ranges, steady } => {
            let mut ranges = ranges.clone();
            ranges.sort_by_key(|r| r.start);
            if ranges.is_empty() || ranges.windows(2).any(|w| w[0].end() > w[1].start) {
                return Err(EditError::InvalidDuration);
            }
            // from the back, so earlier positions stay valid
            for r in ranges.iter().rev() {
                ripple_delete(seq, *r, steady, ai)?;
            }
        }
        Command::DeleteClip { clip_id, ripple } => {
            let group = link_group(seq, *clip_id)?;
            let c = seq.clip(*clip_id).unwrap().clone();
            if ai {
                check_locks(seq, c.range())?;
            }
            for id in &group {
                let tr = track_of_clip(seq, *id)?;
                if tr.locked {
                    return Err(EditError::TrackLocked(tr.name.clone()));
                }
            }
            if *ripple {
                for t in &seq.tracks {
                    if t.clips
                        .iter()
                        .any(|x| !group.contains(&x.id) && x.range().overlaps(&c.range()))
                    {
                        return Err(EditError::RippleConflict(t.name.clone()));
                    }
                }
                check_ripple_locked(seq, c.start)?;
            }
            for t in seq.tracks.iter_mut() {
                t.clips.retain(|x| !group.contains(&x.id));
            }
            if *ripple {
                for t in seq.tracks.iter_mut().filter(|t| !t.locked) {
                    shift_track(t, c.end(), -c.duration, &[]);
                }
                ripple_delete_metadata(seq, &c.range());
            }
        }
        Command::SetClipGain { clip_id, gain_db } => {
            let (ti, ci) = seq
                .find_clip(*clip_id)
                .ok_or(EditError::ClipNotFound(*clip_id))?;
            if seq.tracks[ti].locked {
                return Err(EditError::TrackLocked(seq.tracks[ti].name.clone()));
            }
            seq.tracks[ti].clips[ci].gain_db = *gain_db;
        }
        Command::SetClipFades {
            clip_id,
            fade_in,
            fade_out,
        } => {
            check_group_unlocked(seq, &[*clip_id])?;
            let (ti, ci) = seq.find_clip(*clip_id).unwrap();
            let c = &mut seq.tracks[ti].clips[ci];
            if fade_in.is_negative() || fade_out.is_negative() || *fade_in + *fade_out > c.duration
            {
                return Err(EditError::BadSetting);
            }
            c.fade_in = *fade_in;
            c.fade_out = *fade_out;
        }
        Command::SetClipGrade { clip_id, grade } => {
            check_group_unlocked(seq, &[*clip_id])?;
            let (ti, ci) = seq.find_clip(*clip_id).unwrap();
            if seq.tracks[ti].kind != StreamKind::Video {
                return Err(EditError::KindMismatch);
            }
            if grade.as_ref().is_some_and(|g| !g.valid()) {
                return Err(EditError::BadSetting);
            }
            seq.tracks[ti].clips[ci].grade = grade.clone();
        }
        Command::SetChromaKey { clip_id, key } => {
            check_group_unlocked(seq, &[*clip_id])?;
            let (ti, ci) = seq.find_clip(*clip_id).unwrap();
            if seq.tracks[ti].kind != StreamKind::Video {
                return Err(EditError::KindMismatch);
            }
            if seq.tracks[ti].clips[ci].nested.is_some() {
                return Err(EditError::BadSetting);
            }
            if key.as_ref().is_some_and(|k| !k.valid()) {
                return Err(EditError::BadSetting);
            }
            seq.tracks[ti].clips[ci].chroma = *key;
        }
        Command::SetClipSpeed { clip_id, speed, ripple } => {
            let group = link_group(seq, *clip_id)?;
            check_group_unlocked(seq, &group)?;
            let first = seq.clip(*clip_id).unwrap().clone();
            let speed = *speed;
            let fast = speed.max(-speed);
            if !speed.is_zero() && !speed_allowed(fast) {
                return Err(EditError::BadSetting);
            }
            if ai {
                check_locks(seq, first.range())?;
            }
            let old_end = first.end();
            let mut touched = vec![];
            let mut end = old_end;
            for id in &group {
                let (ti, ci) = seq.find_clip(*id).unwrap();
                let c = &mut seq.tracks[ti].clips[ci];
                if c.nested.is_some() {
                    return Err(EditError::BadSetting);
                }
                let part = c.source_range();
                let old = c.clone();
                if !speed.is_zero() && !c.speed.is_zero() {
                    // whole frames, never more than the source part holds
                    let n = part.duration.div(fast).mul(seq.frame_rate).floor().max(1);
                    let d = Rational::int(n).div(seq.frame_rate);
                    for k in c.keys.iter_mut() {
                        k.time = k.time.mul(d).div(c.duration);
                    }
                    c.duration = d;
                }
                // backwards starts where the part ends
                c.source_in = if speed.is_negative() {
                    part.end()
                } else if !speed.is_zero() {
                    part.start
                } else if c.speed.is_negative() {
                    // the picture that shows first now
                    c.source_in - crate::time::frames_to_time(1, seq.frame_rate)
                } else {
                    c.source_in
                };
                c.speed = speed;
                c.speed_keys.clear();
                if !old.speed_keys.is_empty() && speed > Rational::ZERO {
                    c.keys = old.keys.clone();
                    move_keys(c, &old);
                }
                c.fade_in = c.fade_in.min(c.duration);
                c.fade_out = c.fade_out.min(c.duration - c.fade_in);
                c.dissolve = c.dissolve.min(c.duration);
                if *id == *clip_id {
                    end = c.end();
                }
                touched.push((ti, ci));
            }
            settle_length(seq, ctx, &group, &touched, (old_end, end), *ripple)?;
        }
        Command::SetClipSpeedRamp { clip_id, from, to, ripple } => {
            let group = link_group(seq, *clip_id)?;
            check_group_unlocked(seq, &group)?;
            let first = seq.clip(*clip_id).unwrap().clone();
            let (from, to) = (*from, *to);
            if !speed_allowed(from) || !speed_allowed(to) || first.speed.is_zero() {
                return Err(EditError::BadSetting);
            }
            if ai {
                check_locks(seq, first.range())?;
            }
            let average = (from + to).div(Rational::int(2));
            let length = first.source_range().duration;
            // whole frames, never more than the source part holds
            let n = length.div(average).mul(seq.frame_rate).floor().max(1);
            let d = Rational::int(n).div(seq.frame_rate);
            let old_end = first.end();
            let mut touched = vec![];
            for id in &group {
                let (ti, ci) = seq.find_clip(*id).unwrap();
                let c = &mut seq.tracks[ti].clips[ci];
                if c.nested.is_some() {
                    return Err(EditError::BadSetting);
                }
                let part = c.source_range();
                // the same curve only fits both when they run side by side
                if c.range() != first.range() || part.duration != length {
                    return Err(EditError::LinkedLengths);
                }
                let old = c.clone();
                c.source_in = part.start;
                c.duration = d;
                c.speed = average;
                c.speed_keys = vec![
                    SpeedKey { time: Rational::ZERO, speed: from },
                    SpeedKey { time: d, speed: to },
                ];
                move_keys(c, &old);
                c.fade_in = c.fade_in.min(c.duration);
                c.fade_out = c.fade_out.min(c.duration - c.fade_in);
                c.dissolve = c.dissolve.min(c.duration);
                touched.push((ti, ci));
            }
            settle_length(seq, ctx, &group, &touched, (old_end, first.start + d), *ripple)?;
        }
        Command::SetPlaceKeys { clip_id, keys, linear } => {
            check_group_unlocked(seq, &[*clip_id])?;
            let (ti, ci) = seq.find_clip(*clip_id).ok_or(EditError::ClipNotFound(*clip_id))?;
            if seq.tracks[ti].kind != StreamKind::Video
                || keys.iter().any(|k| !k.place.valid())
                || keys.windows(2).any(|w| w[0].time >= w[1].time)
            {
                return Err(EditError::BadSetting);
            }
            let c = &mut seq.tracks[ti].clips[ci];
            c.keys = keys.clone();
            c.keys_linear = *linear;
        }
        Command::SetClipPlace { clip_id, place, at } => {
            check_group_unlocked(seq, &[*clip_id])?;
            let (ti, ci) = seq.find_clip(*clip_id).unwrap();
            if seq.tracks[ti].kind != StreamKind::Video {
                return Err(EditError::KindMismatch);
            }
            if place.is_some_and(|p| !p.valid()) {
                return Err(EditError::BadSetting);
            }
            let c = &mut seq.tracks[ti].clips[ci];
            match at {
                Some(t) => {
                    if !c.range().contains(*t) {
                        return Err(EditError::BadSetting);
                    }
                    let time = *t - c.start;
                    c.keys.retain(|k| k.time != time);
                    c.keys.push(PlaceKey { time, place: place.unwrap_or_default() });
                    c.keys.sort_by_key(|k| k.time);
                }
                None => {
                    c.place = place.filter(|p| *p != Place::default());
                    c.keys.clear();
                }
            }
        }
        Command::SetDissolve { clip_id, duration } => {
            check_group_unlocked(seq, &[*clip_id])?;
            let (ti, ci) = seq.find_clip(*clip_id).unwrap();
            let clips = &mut seq.tracks[ti].clips;
            if clips[ci].kind != StreamKind::Video {
                return Err(EditError::KindMismatch);
            }
            let touching =
                ci > 0 && clips[ci - 1].end() == clips[ci].start && clips[ci - 1].nested.is_none();
            if duration.is_negative()
                || *duration > clips[ci].duration
                || (*duration > Rational::ZERO && !touching)
            {
                return Err(EditError::BadSetting);
            }
            clips[ci].dissolve = *duration;
        }
        Command::CopyAttributes { from, to } => {
            let src = seq
                .clip(*from)
                .ok_or(EditError::ClipNotFound(*from))?
                .clone();
            check_group_unlocked(seq, to)?;
            for id in to {
                let (ti, ci) = seq.find_clip(*id).unwrap();
                let c = &mut seq.tracks[ti].clips[ci];
                if c.kind != src.kind {
                    return Err(EditError::KindMismatch);
                }
                if c.kind == StreamKind::Video {
                    c.grade = src.grade.clone();
                } else {
                    c.gain_db = src.gain_db;
                    // a shorter clip keeps its fades from overlapping
                    let half = c.duration.div(Rational::int(2));
                    c.fade_in = src.fade_in.min(half);
                    c.fade_out = src.fade_out.min(half);
                }
            }
        }
        Command::SetTrackMix {
            track_id,
            gain_db,
            pan,
            fx,
        } => {
            let t = seq
                .track_mut(*track_id)
                .ok_or(EditError::TrackNotFound(*track_id))?;
            if t.kind != StreamKind::Audio {
                return Err(EditError::KindMismatch);
            }
            if gain_db.is_some_and(|g| !(-96.0..=12.0).contains(&g))
                || pan.is_some_and(|p| !(-1.0..=1.0).contains(&p))
                || fx.as_ref().is_some_and(|f| !f.valid())
            {
                return Err(EditError::BadSetting);
            }
            if let Some(g) = gain_db {
                t.gain_db = *g;
            }
            if let Some(p) = pan {
                t.pan = *p;
            }
            if let Some(f) = fx {
                t.fx = f.clone();
            }
        }
        Command::SetMaster { master } => {
            if !master.valid() {
                return Err(EditError::BadSetting);
            }
            seq.master = *master;
        }
        Command::SetReframe { reframe } => {
            let ok = |v: f32| (0.0..=1.0).contains(&v);
            if reframe.width == 0 || reframe.height == 0 || !ok(reframe.x) || !ok(reframe.y) {
                return Err(EditError::BadSetting);
            }
            let same = |r: &Reframe| r.width == reframe.width && r.height == reframe.height;
            seq.reframes.retain(|r| !same(r));
            seq.reframes.push(reframe.clone());
        }
        Command::SetFrame { width, height, fit } => {
            let ok = |v: u32| (16..=7680).contains(&v) && v % 2 == 0;
            if !ok(*width) || !ok(*height) {
                return Err(EditError::BadSetting);
            }
            let ratio = *width as f32 / *height as f32;
            let chosen = seq
                .reframes
                .iter()
                .find(|r| *fit == Fit::Fill && (r.width as f32 / r.height as f32 - ratio).abs() < 0.01)
                .map(|r| Framing { fit: Fit::Fill, x: r.x, y: r.y });
            let inner = seq.nested.values_mut().flat_map(|n| n.tracks.iter_mut());
            let clips = seq.tracks.iter_mut().chain(inner).flat_map(|t| t.clips.iter_mut());
            for c in clips.filter(|c| c.kind == StreamKind::Video && c.nested.is_none() && c.framing.is_none()) {
                let small = |p: &Place| p.scale < 1.0;
                let is_small = if c.keys.is_empty() { c.place.as_ref().is_some_and(small) } else { c.keys.iter().any(|k| small(&k.place)) };
                c.framing = if is_small { Some(Framing::of(Fit::Whole)) } else { chosen };
            }
            (seq.width, seq.height, seq.fit) = (*width, *height, *fit);
        }
        Command::SetClipFraming { clip_id, framing } => {
            check_group_unlocked(seq, &[*clip_id])?;
            let (ti, ci) = seq.find_clip(*clip_id).ok_or(EditError::ClipNotFound(*clip_id))?;
            let c = &mut seq.tracks[ti].clips[ci];
            if c.kind != StreamKind::Video {
                return Err(EditError::KindMismatch);
            }
            if c.nested.is_some() || framing.is_some_and(|f| !f.valid()) {
                return Err(EditError::BadSetting);
            }
            c.framing = *framing;
        }
        Command::SetTrackState {
            track_id,
            locked,
            muted,
            solo,
        } => {
            let t = seq
                .track_mut(*track_id)
                .ok_or(EditError::TrackNotFound(*track_id))?;
            if let Some(v) = locked {
                t.locked = *v;
            }
            if let Some(v) = muted {
                t.muted = *v;
            }
            if let Some(v) = solo {
                t.solo = *v;
            }
        }
        Command::SelectAngle {
            track_id,
            range,
            sync_group,
            angle_asset,
        } => {
            check_frame(range.start, seq)?;
            check_frame(range.duration, seq)?;
            let g = ctx
                .sync_groups
                .get(sync_group)
                .ok_or(EditError::SyncGroupNotFound(*sync_group))?;
            let new_off = *g
                .offsets
                .get(angle_asset)
                .ok_or(EditError::AssetNotFound(*angle_asset))?;
            let tr = seq
                .track(*track_id)
                .ok_or(EditError::TrackNotFound(*track_id))?;
            if tr.locked {
                return Err(EditError::TrackLocked(tr.name.clone()));
            }
            if tr.kind != StreamKind::Video {
                return Err(EditError::KindMismatch);
            }
            // sound linked to a multicam clip is cut at the same places, so
            // each piece of picture keeps its own piece of the master sound
            let multicam = |c: &Clip| c.multicam == Some(*sync_group);
            let partners: Vec<Id> = tr
                .clips
                .iter()
                .filter(|c| multicam(c) && c.range().overlaps(range))
                .filter_map(|c| c.link)
                .collect();
            for at in [range.start, range.end()] {
                let mut lm = HashMap::new();
                for t in seq.tracks.iter_mut() {
                    let under = t.clips.iter().find(|c| c.start < at && at < c.end());
                    let linked = under
                        .and_then(|c| c.link)
                        .is_some_and(|l| partners.contains(&l));
                    if t.id == *track_id || linked {
                        split_track_at(t, at, &mut lm);
                    }
                }
            }
            // linked master sound tells the time even after an offset was
            // corrected by hand; the picture's own offset may be the old one
            let clock: HashMap<Id, Time> = match g.offsets.get(&g.master_audio) {
                None => HashMap::new(),
                Some(o) => seq
                    .tracks
                    .iter()
                    .flat_map(|t| t.clips.iter())
                    .filter(|c| c.kind == StreamKind::Audio && c.asset_id == g.master_audio)
                    .filter_map(|c| c.link.map(|l| (l, c.source_in - *o)))
                    .collect(),
            };
            let t = seq.track_mut(*track_id).unwrap();
            for c in t
                .clips
                .iter_mut()
                .filter(|c| c.start >= range.start && c.end() <= range.end())
            {
                let Some(old_off) = g.offsets.get(&c.asset_id) else {
                    continue;
                };
                let by_sound = c.link.filter(|_| multicam(c)).and_then(|l| clock.get(&l));
                let master = by_sound.copied().unwrap_or(c.source_in - *old_off);
                c.source_in = master + new_off;
                c.asset_id = *angle_asset;
                // a plain clip was linked to the old camera's own sound, which
                // no longer belongs to the picture
                if !multicam(c) {
                    c.link = None;
                }
                check_source(ctx, c.asset_id, c.kind, c.source_range())?;
            }
            join_multicam(seq, *track_id, *sync_group);
        }
        Command::SetMulticam {
            clip_id,
            sync_group,
        } => {
            check_group_unlocked(seq, &[*clip_id])?;
            let (ti, ci) = seq.find_clip(*clip_id).unwrap();
            let c = &mut seq.tracks[ti].clips[ci];
            if let Some(g) = sync_group {
                let known = ctx
                    .sync_groups
                    .get(g)
                    .ok_or(EditError::SyncGroupNotFound(*g))?;
                if c.kind != StreamKind::Video || !known.offsets.contains_key(&c.asset_id) {
                    return Err(EditError::KindMismatch);
                }
            }
            c.multicam = *sync_group;
        }
        Command::ShiftSource { clip_id, delta } => {
            check_group_unlocked(seq, &[*clip_id])?;
            let (ti, ci) = seq.find_clip(*clip_id).unwrap();
            let c = &mut seq.tracks[ti].clips[ci];
            c.source_in = c.source_in + *delta;
            let c = c.clone();
            check_clip_source(seq, ctx, &c)?;
        }
        Command::SetRundown { items } => {
            let mut seen = std::collections::HashSet::new();
            let mut out = items.clone();
            for i in out.iter_mut() {
                i.title = story_title(&i.title)?;
                if !seen.insert(i.id) {
                    return Err(EditError::DuplicateId(i.id));
                }
            }
            seq.rundown = out;
        }
        Command::SetSubtitles { subtitles } => {
            if subtitles
                .iter()
                .any(|s| s.range.start.is_negative() || s.range.duration <= Rational::ZERO)
            {
                return Err(EditError::InvalidDuration);
            }
            seq.subtitles = subtitles.clone();
            seq.subtitles.sort_by_key(|s| s.range.start);
        }
        Command::RemoveMarker { marker_id } => {
            let n = seq.markers.len();
            seq.markers.retain(|m| m.id != *marker_id);
            if seq.markers.len() == n {
                return Err(EditError::MarkerNotFound(*marker_id));
            }
        }
        Command::CompoundClip {
            clip_id,
            compound_id,
            name,
        } => {
            let (ti, ci) = seq
                .find_clip(*clip_id)
                .ok_or(EditError::ClipNotFound(*clip_id))?;
            let first = seq.tracks[ti].clips[ci].clone();
            if ai {
                check_locks(seq, first.range())?;
            }
            let group = link_group(seq, *clip_id)?;
            check_group_unlocked(seq, &group)?;
            if seq.nested.contains_key(compound_id) {
                return Err(EditError::DuplicateId(*compound_id));
            }
            if group
                .iter()
                .any(|id| seq.clip(*id).unwrap().nested == Some(*compound_id))
            {
                return Err(EditError::NestingCycle(*compound_id));
            }
            let members: Vec<(usize, Clip)> = group
                .iter()
                .map(|id| {
                    let (t, c) = seq.find_clip(*id).unwrap();
                    (t, seq.tracks[t].clips[c].clone())
                })
                .collect();
            if members
                .iter()
                .any(|(_, c)| c.start != first.start || c.duration != first.duration)
            {
                return Err(EditError::Invariant("linked clips out of sync".into()));
            }
            // inner tracks keep the parent track ids so expanding restores
            // the same layout
            let mut inner_tracks: Vec<Track> = vec![];
            for (pti, c) in &members {
                let pt = &seq.tracks[*pti];
                let pos = match inner_tracks.iter().position(|t| t.id == pt.id) {
                    Some(p) => p,
                    None => {
                        inner_tracks.push(Track {
                            id: pt.id,
                            name: pt.name.clone(),
                            kind: pt.kind,
                            locked: false,
                            muted: false,
                            solo: false,
                            gain_db: 0.0,
                            pan: 0.0,
                            fx: TrackFx::default(),
                            clips: vec![],
                        });
                        inner_tracks.len() - 1
                    }
                };
                let mut inner = c.clone();
                inner.id = derive_id(c.id, "nested");
                inner.start = c.start - first.start;
                inner_tracks[pos].clips.push(inner);
            }
            for t in inner_tracks.iter_mut() {
                t.clips.sort_by_key(|c| c.start);
            }
            let kind = if members.iter().any(|(_, c)| c.kind == StreamKind::Video) {
                StreamKind::Video
            } else {
                StreamKind::Audio
            };
            // the compound clip lands on a video member's track when there is
            // one (picture on top), otherwise where the clip was selected
            let owner_ti = members
                .iter()
                .find(|(_, c)| c.kind == StreamKind::Video)
                .map(|(t, _)| *t)
                .unwrap_or(ti);
            let ids: Vec<Id> = group.clone();
            for t in seq.tracks.iter_mut() {
                t.clips.retain(|c| !ids.contains(&c.id));
            }
            seq.nested.insert(
                *compound_id,
                NestedSequence {
                    id: *compound_id,
                    name: name.clone(),
                    tracks: inner_tracks,
                },
            );
            let compound = Clip {
                id: derive_id(*compound_id, "compound-clip"),
                asset_id: *compound_id,
                kind,
                start: first.start,
                source_in: Rational::ZERO,
                duration: first.duration,
                link: None,
                gain_db: 0.0,
                enabled: first.enabled,
                nested: Some(*compound_id),
                fade_in: Rational::ZERO,
                fade_out: Rational::ZERO,
                grade: None,
                place: None,
                framing: None,
                chroma: None,
                keys: vec![],
                keys_linear: false,
                speed: Rational::int(1),
                speed_keys: vec![],
                dissolve: Rational::ZERO,
                multicam: None,
            };
            insert_sorted(&mut seq.tracks[owner_ti], compound)?;
        }
        Command::ExpandCompound { clip_id } => {
            let (ti, ci) = seq
                .find_clip(*clip_id)
                .ok_or(EditError::ClipNotFound(*clip_id))?;
            let clip = seq.tracks[ti].clips[ci].clone();
            if seq.tracks[ti].locked {
                return Err(EditError::TrackLocked(seq.tracks[ti].name.clone()));
            }
            let nid = clip.nested.ok_or(EditError::NotCompound(*clip_id))?;
            let ns = seq
                .nested
                .get(&nid)
                .ok_or(EditError::NestedNotFound(nid))?
                .clone();
            if ai {
                check_locks(seq, clip.range())?;
            }
            let src0 = clip.source_in;
            let src1 = clip.source_in + clip.duration;
            let mut restored: Vec<(usize, Clip)> = vec![];
            for t in &ns.tracks {
                let pti = seq
                    .tracks
                    .iter()
                    .position(|x| x.id == t.id)
                    .ok_or(EditError::TrackNotFound(t.id))?;
                if seq.tracks[pti].locked {
                    return Err(EditError::TrackLocked(seq.tracks[pti].name.clone()));
                }
                if seq.tracks[pti].kind != t.kind {
                    return Err(EditError::KindMismatch);
                }
                for c in &t.clips {
                    let s = c.start.max(src0);
                    let e = c.end().min(src1);
                    if e <= s {
                        continue;
                    }
                    let mut nc = c.clone();
                    nc.id = derive_id(c.id, &format!("expand@{}", clip.start));
                    nc.start = clip.start + (s - src0);
                    nc.cut_front(s - c.start);
                    nc.duration = e - s;
                    restored.push((pti, nc));
                }
            }
            for (_, c) in &restored {
                check_clip_source(seq, ctx, c)?;
            }
            seq.tracks[ti].clips.remove(ci);
            for (pti, c) in restored {
                insert_sorted(&mut seq.tracks[pti], c)?;
            }
            seq.nested.remove(&nid);
        }
        Command::AddStoryLock {
            lock_id,
            label,
            range,
        } => {
            seq.locks.push(StoryLock {
                id: *lock_id,
                label: label.clone(),
                range: *range,
            });
        }
        Command::RemoveStoryLock { lock_id } => {
            seq.locks.retain(|l| l.id != *lock_id);
        }
        Command::AddSubtitle {
            subtitle_id,
            range,
            text,
        } => {
            seq.subtitles.push(Subtitle {
                id: *subtitle_id,
                range: *range,
                text: text.clone(),
                style: TextStyle::Caption,
                motion: Motion::None,
                accent: ACCENT,
            });
            seq.subtitles.sort_by_key(|s| s.range.start);
        }
        Command::AddMarker {
            marker_id,
            time,
            label,
            anchor,
        } => {
            seq.markers.push(Marker {
                id: *marker_id,
                time: *time,
                label: label.clone(),
                anchor: *anchor,
            });
        }
        Command::AddStoryBeat {
            beat_id,
            time,
            title,
        } => {
            check_frame(*time, seq)?;
            if time.is_negative() {
                return Err(EditError::InvalidDuration);
            }
            let title = story_title(title)?;
            if seq.story.iter().any(|b| b.id == *beat_id) {
                return Err(EditError::DuplicateId(*beat_id));
            }
            if seq.story.iter().any(|b| b.time == *time) {
                return Err(EditError::StoryBeatTaken);
            }
            seq.story.push(StoryBeat {
                id: *beat_id,
                time: *time,
                title,
            });
            seq.story.sort_by_key(|b| b.time);
        }
        Command::RenameStoryBeat { beat_id, title } => {
            let title = story_title(title)?;
            seq.story
                .iter_mut()
                .find(|b| b.id == *beat_id)
                .ok_or(EditError::StoryBeatNotFound(*beat_id))?
                .title = title;
        }
        Command::RemoveStoryBeat { beat_id } => {
            let n = seq.story.len();
            seq.story.retain(|b| b.id != *beat_id);
            if seq.story.len() == n {
                return Err(EditError::StoryBeatNotFound(*beat_id));
            }
        }
    }
    Ok(())
}

fn story_title(t: &str) -> EditResult<String> {
    let t = t.trim();
    if t.is_empty() {
        return Err(EditError::EmptyTitle);
    }
    Ok(t.to_string())
}

/// Structural invariants checked after every transaction.
pub fn check_invariants(seq: &Sequence) -> EditResult {
    check_nesting(seq)?;
    for t in &seq.tracks {
        for w in t.clips.windows(2) {
            if w[0].start > w[1].start {
                return Err(EditError::Invariant(format!(
                    "track '{}' not sorted",
                    t.name
                )));
            }
            if w[0].end() > w[1].start {
                return Err(EditError::Overlap(t.name.clone()));
            }
        }
        for c in &t.clips {
            if c.duration <= Rational::ZERO || c.start.is_negative() {
                return Err(EditError::Invariant(format!(
                    "bad clip {} on '{}'",
                    c.id, t.name
                )));
            }
            if c.kind != t.kind {
                return Err(EditError::KindMismatch);
            }
            if !is_on_frame_boundary(c.start, seq.frame_rate)
                || !is_on_frame_boundary(c.duration, seq.frame_rate)
            {
                return Err(EditError::Invariant(format!(
                    "clip {} off frame grid",
                    c.id
                )));
            }
            if !speed_keys_valid(&c.speed_keys) {
                return Err(EditError::Invariant(format!(
                    "clip {} has an invalid speed ramp",
                    c.id
                )));
            }
            if let Some(nid) = c.nested {
                if nid != c.asset_id {
                    return Err(EditError::Invariant(format!(
                        "compound clip {} asset mismatch",
                        c.id
                    )));
                }
                let ns = seq.nested.get(&nid).ok_or(EditError::NestedNotFound(nid))?;
                if c.source_range().start.is_negative() || c.source_range().end() > ns.duration() {
                    return Err(EditError::SourceOutOfRange {
                        range: c.source_range(),
                        media: ns.duration(),
                    });
                }
            }
        }
    }
    // linked clips must stay aligned
    let mut links: HashMap<Id, (Time, Time)> = HashMap::new();
    for c in seq.tracks.iter().flat_map(|t| t.clips.iter()) {
        if let Some(l) = c.link {
            if let Some(&(s, d)) = links.get(&l) {
                if s != c.start || d != c.duration {
                    return Err(EditError::Invariant(format!(
                        "linked clips out of sync ({l})"
                    )));
                }
            } else {
                links.insert(l, (c.start, c.duration));
            }
        }
    }
    Ok(())
}
