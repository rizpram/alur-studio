//! Automatic cutting and mixing. Both start from what `listen` heard and end
//! in ordinary timeline commands, so everything can be changed or undone.

use crate::export::{self, MediaRef};
use crate::listen::{together, Heard, Moment, PER_SEC};
use crate::loudness::Loudness;
use alur_core::edit::Command;
use alur_core::look::{Compressor, Master, TrackFx};
use alur_core::model::{Clip, Id, Sequence, StreamKind, Track};
use alur_core::render::{self, RenderPlan};
use alur_core::time::{Rational, TimeRange};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

/// Certain enough to measure how loud someone speaks.
const VOICE: f32 = 0.5;
/// Enough doubt to leave a moment alone.
const MAYBE_VOICE: f32 = 0.35;
/// Below this nothing is worth keeping, in LUFS.
const INAUDIBLE: f32 = -70.0;
/// `Moment::tone` above this is music or another held note; room noise
/// stays under 0.5.
const TONAL: f32 = 0.8;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Speech,
    Music,
    Ambience,
    /// leave this track as it is
    Off,
}

pub type Hearing = HashMap<Id, Heard>;

/// What plays on one track, 10 ms at a time, with clip volume but before
/// effects and fader. `None` where no clip lies.
fn on_track(plan: &RenderPlan, heard: &Hearing, index: usize) -> Vec<Option<Moment>> {
    let hop = |t: Rational| (t.to_f64() * PER_SEC as f64).ceil() as usize;
    let end = plan.audio.iter().map(|s| hop(s.start + s.duration)).max().unwrap_or(0);
    let mut out = vec![None; end];
    for s in plan.audio.iter().filter(|s| s.track_index == index) {
        let Some(h) = heard.get(&s.asset_id) else { continue };
        for (i, o) in out.iter_mut().enumerate().take(hop(s.start + s.duration)).skip(hop(s.start)) {
            let t = Rational::new(i as i64, PER_SEC as i64) - s.start;
            let at = (s.source_at(t).to_f64() * PER_SEC as f64).max(0.0) as usize;
            *o = h.at(at).map(|m| Moment { level: m.level + s.gain_db, ..m });
        }
    }
    out
}

/// Names people give their tracks say more than any measurement.
fn role_of(name: &str, sound: &[Option<Moment>]) -> Role {
    let loud: Vec<Moment> = sound.iter().flatten().filter(|m| m.level > INAUDIBLE).copied().collect();
    let voiced = loud.iter().filter(|m| m.voice >= VOICE).count() as f32 / loud.len().max(1) as f32;
    let name = name.to_lowercase();
    let says = |words: &[&str]| words.iter().any(|w| name.contains(w));
    if says(&["musik", "music", "lagu", "song", "bgm"]) {
        return Role::Music;
    }
    if says(&["suasana", "ambien", "efek", "sfx", "atmos"]) {
        return Role::Ambience;
    }
    let spoken = if says(&["dialog", "suara", "vokal", "vocal", "voice", "narasi", "host"]) { 0.03 } else { 0.15 };
    if voiced >= spoken {
        return Role::Speech;
    }
    let mut tones: Vec<f32> = loud.iter().map(|m| m.tone).collect();
    tones.sort_by(f32::total_cmp);
    if tones.get(tones.len() / 2).is_some_and(|t| *t >= TONAL) {
        Role::Music
    } else {
        Role::Ambience
    }
}

fn sounding(plan: &RenderPlan, seq: &Sequence) -> Vec<usize> {
    let plays = |i: &usize| plan.audio.iter().any(|a| a.track_index == *i);
    (0..seq.tracks.len()).filter(|i| seq.tracks[*i].kind == StreamKind::Audio).filter(plays).collect()
}

// ---------- cutting ----------

#[derive(Clone, Copy, Debug, Deserialize)]
pub struct CutOptions {
    /// shortest pause that counts, seconds
    pub min_s: f64,
    /// how much of a pause stays, seconds
    pub keep_s: f64,
    /// dB above the room noise that still counts as quiet
    pub quiet_db: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Dead {
    /// quiet and nobody speaks
    Pause,
    /// nobody speaks, but there is applause, music or another sound
    Sound,
}

/// A stretch that can go, in timeline frames.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Slice {
    pub start: i64,
    pub end: i64,
    pub kind: Dead,
}

#[derive(Clone, Debug, Serialize)]
pub struct Slices {
    pub slices: Vec<Slice>,
    /// tracks whose sound can play on when pauses go
    pub music: Vec<Id>,
    /// nobody was heard speaking, so the pauses may be part of the music
    pub no_speech: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum State {
    /// no speech track has a clip here
    Outside,
    Quiet,
    Sound,
    Voice,
}

/// Runs of equal value as (value, from, to).
fn runs<T: Copy + PartialEq>(v: &[T]) -> Vec<(T, usize, usize)> {
    let mut out: Vec<(T, usize, usize)> = vec![];
    for (i, x) in v.iter().enumerate() {
        match out.last_mut() {
            Some(r) if r.0 == *x => r.2 = i + 1,
            _ => out.push((*x, i, i + 1)),
        }
    }
    out
}

/// Level under which a speech track counts as quiet.
fn quiet_limit(sound: &[Option<Moment>], quiet_db: f32) -> f32 {
    let mut all: Vec<f32> = sound.iter().flatten().map(|m| m.level.max(INAUDIBLE)).collect();
    all.sort_by(f32::total_cmp);
    let room = all.get(all.len() / 20).copied().unwrap_or(INAUDIBLE);
    // in a recording without pauses the softest part is not room noise
    let speech = together(sound.iter().flatten().filter(|m| m.voice >= VOICE).map(|m| m.level)).unwrap_or(-20.0);
    (room + quiet_db).min(speech - 12.0)
}

/// Stretches of the speech tracks where nobody speaks.
pub fn find_slices(seq: &Sequence, heard: &Hearing, o: CutOptions) -> Slices {
    let plan = render::plan(seq);
    let tracks: Vec<(usize, Role, Vec<Option<Moment>>)> = sounding(&plan, seq)
        .into_iter()
        .map(|i| {
            let s = on_track(&plan, heard, i);
            (i, role_of(&seq.tracks[i].name, &s), s)
        })
        .collect();
    let mut lead: Vec<usize> = tracks.iter().filter(|t| t.1 == Role::Speech).map(|t| t.0).collect();
    let no_speech = lead.is_empty();
    if no_speech {
        lead.extend(tracks.first().map(|t| t.0));
    }
    let len = tracks.iter().map(|t| t.2.len()).max().unwrap_or(0);
    let mut state = vec![State::Outside; len];
    for (i, _, sound) in tracks.iter().filter(|t| lead.contains(&t.0)) {
        let mut limits = vec![f32::MAX; len];
        // every recording has its own room
        let mut assets: Vec<Id> = plan.audio.iter().filter(|s| s.track_index == *i).map(|s| s.asset_id).collect();
        assets.sort();
        assets.dedup();
        for a in assets {
            let mut mine = vec![None; len];
            for s in plan.audio.iter().filter(|s| s.track_index == *i && s.asset_id == a) {
                let hop = |t: Rational| ((t.to_f64() * PER_SEC as f64).ceil() as usize).min(len);
                let (from, to) = (hop(s.start), hop(s.start + s.duration));
                mine[from..to].copy_from_slice(&sound[from..to]);
            }
            let limit = quiet_limit(&mine, o.quiet_db);
            for (l, _) in limits.iter_mut().zip(&mine).filter(|(_, m)| m.is_some()) {
                *l = limit;
            }
        }
        // a flicker of doubt inside applause is still applause
        let maybe: Vec<bool> = sound.iter().map(|m| m.is_some_and(|m| m.voice >= MAYBE_VOICE && m.level > INAUDIBLE)).collect();
        let mut voiced = maybe.clone();
        for (_, from, to) in runs(&maybe).into_iter().filter(|r| r.0) {
            let sure = sound[from..to].iter().flatten().filter(|m| m.voice >= VOICE).count();
            voiced[from..to].fill(sure >= PER_SEC / 20);
        }
        for (i, ((s, m), limit)) in state.iter_mut().zip(sound).zip(limits).enumerate() {
            let Some(m) = m else { continue };
            let now = if voiced[i] {
                State::Voice
            } else if maybe[i] || m.level > limit.max(INAUDIBLE) || (m.tone >= TONAL && m.level > INAUDIBLE) {
                State::Sound
            } else {
                State::Quiet
            };
            if *s == State::Outside || (now != State::Quiet && *s != State::Voice) {
                *s = now;
            }
        }
    }
    // someone on another track, such as an off-camera question
    for (_, _, sound) in tracks.iter().filter(|t| !lead.contains(&t.0) && t.1 != Role::Music) {
        for (s, m) in state.iter_mut().zip(sound) {
            if *s != State::Outside && m.is_some_and(|m| m.voice >= VOICE && m.level > INAUDIBLE) {
                *s = State::Voice;
            }
        }
    }
    let secs = |s: f64| (s * PER_SEC as f64).round() as usize;
    // a lone click or a creaking chair does not interrupt a pause; claps come
    // closer together than this
    let all = runs(&state);
    for w in all.windows(3) {
        let [a, (State::Sound, from, to), b] = w else { continue };
        let calm = |r: &(State, usize, usize)| r.0 == State::Quiet && r.2 - r.1 >= secs(0.5);
        if to - from <= secs(0.15) && calm(a) && calm(b) {
            state[*from..*to].fill(State::Quiet);
        }
    }
    // the moments between claps belong to the applause
    let all = runs(&state);
    for w in all.windows(3) {
        if let [(State::Sound, ..), (State::Quiet, from, to), (State::Sound, ..)] = w {
            if to - from < secs(0.5) {
                state[*from..*to].fill(State::Sound);
            }
        }
    }
    // room for the soft start and end of words
    for (_, from, to) in runs(&state).into_iter().filter(|r| r.0 == State::Voice) {
        for s in &mut state[from.saturating_sub(secs(0.1))..(to + secs(0.15)).min(len)] {
            if *s != State::Outside {
                *s = State::Voice;
            }
        }
    }
    let fps = seq.frame_rate.to_f64();
    let all = runs(&state);
    let mut slices = vec![];
    for (n, (s, from, to)) in all.iter().enumerate() {
        let kind = match s {
            State::Quiet => Dead::Pause,
            State::Sound => Dead::Sound,
            _ => continue,
        };
        if ((to - from) as f64) < o.min_s * PER_SEC as f64 {
            continue;
        }
        // nothing to breathe next to where the recording starts or stops
        let beside = |r: Option<&(State, usize, usize)>| r.is_some_and(|r| r.0 != State::Outside);
        let air = |yes: bool| if yes { o.keep_s / 2.0 } else { 0.0 };
        let a = *from as f64 / PER_SEC as f64 + air(n > 0 && beside(all.get(n - 1)));
        let b = *to as f64 / PER_SEC as f64 - air(beside(all.get(n + 1)));
        let (start, end) = ((a * fps - 1e-6).ceil() as i64, ((b * fps + 1e-6).floor() as i64).min(plan.total_frames));
        let r = TimeRange::from_bounds(Rational::int(start).div(seq.frame_rate), Rational::int(end.max(start)).div(seq.frame_rate));
        if end > start && !seq.locks.iter().any(|l| l.range.overlaps(&r)) {
            slices.push(Slice { start, end, kind });
        }
    }
    let music = tracks.iter().filter(|t| t.1 == Role::Music && !lead.contains(&t.0)).map(|t| seq.tracks[t.0].id).collect();
    Slices { slices, music, no_speech }
}

// ---------- mixing ----------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// podcast, interview, narration
    Talk,
    /// seminar or stage: the audience stays present
    Event,
    /// concert or DJ set: only loudness, no processing of the music
    Music,
}

#[derive(Clone, Debug, Serialize)]
pub struct TrackReport {
    pub track: Id,
    pub role: Role,
    /// lowest and highest clip volume set, dB
    pub clips: Option<(f32, f32)>,
    pub gain_db: f32,
    pub duck_db: Option<f32>,
}

pub struct Mixed {
    pub commands: Vec<Command>,
    pub tracks: Vec<TrackReport>,
    pub loudness: Loudness,
}

/// Most times the finished mix is measured.
const PASSES: usize = 8;
/// How far music stays under speech while nobody speaks, dB.
const UNDER: f32 = -7.0;

fn speech_fx(old: &TrackFx, target: f32) -> TrackFx {
    TrackFx {
        bypass: false,
        low_cut: Some(80.0),
        // peaks of speech at the target loudness pass this now and then
        compressor: Some(Compressor { threshold_db: (target + 1.0).clamp(-48.0, 0.0), ratio: 3.0, makeup_db: 0.0 }),
        duck_db: None,
        speech: true,
        ..old.clone()
    }
}

/// Loudness of what sounds, leaving out its quiet parts.
fn body(levels: &[f32]) -> Option<f32> {
    let all = together(levels.iter().copied().filter(|l| *l > INAUDIBLE))?;
    together(levels.iter().copied().filter(|l| *l > INAUDIBLE.max(all - 10.0)))
}

/// Volume for every clip of a track so that its loudness is `target`.
fn level_clips(t: &Track, sound: &[Option<Moment>], role: Role, target: f32, most: f32) -> Vec<(Id, f32)> {
    let in_clip = |c: &Clip| {
        let hop = |t: Rational| ((t.to_f64() * PER_SEC as f64).ceil() as usize).min(sound.len());
        let gain = c.gain_db;
        sound[hop(c.start)..hop(c.end())]
            .iter()
            .flatten()
            .filter(|m| role != Role::Speech || m.voice >= VOICE)
            .map(|m| m.level - gain)
            .collect::<Vec<f32>>()
    };
    let loud = |v: &[f32]| if role == Role::Speech { together(v.iter().copied()) } else { body(v) };
    let mut by_asset: BTreeMap<Id, Vec<f32>> = BTreeMap::new();
    let parts: Vec<Vec<f32>> = t.clips.iter().map(in_clip).collect();
    for (c, p) in t.clips.iter().zip(&parts) {
        by_asset.entry(c.asset_id).or_default().extend(p);
    }
    let by_asset: BTreeMap<Id, Option<f32>> = by_asset.iter().map(|(id, v)| (*id, loud(v))).collect();
    let whole = loud(&parts.concat());
    let mut out = vec![];
    let mut i = 0;
    while i < t.clips.len() {
        // pieces that play on without a jump keep one volume
        let mut end = i + 1;
        while end < t.clips.len() {
            let (a, b) = (&t.clips[end - 1], &t.clips[end]);
            if a.end() != b.start || a.asset_id != b.asset_id || a.to_source(a.end()) != b.source_in {
                break;
            }
            end += 1;
        }
        let part = parts[i..end].concat();
        let base = by_asset[&t.clips[i].asset_id].or(whole);
        // one speaker may be softer than another in the same recording; a
        // word or two is too little to judge, and songs keep their dynamics
        let own = loud(&part).filter(|_| role == Role::Speech && part.len() >= PER_SEC);
        if let Some(l) = own.map(|l| base.map_or(l, |b| l.clamp(b - 6.0, b + 6.0))).or(base) {
            let g = ((target - l).clamp(-40.0, most) * 10.0).round() / 10.0;
            out.extend(t.clips[i..end].iter().map(|c| (c.id, g)));
        }
        i = end;
    }
    out
}

/// Level speech, put music and ambience under it, and bring the whole to
/// `target` LUFS. Nothing is changed here; the commands do that.
pub fn mix(
    seq: &Sequence,
    heard: &Hearing,
    media: &HashMap<Id, MediaRef>,
    kind: Kind,
    target: f64,
    roles: &HashMap<Id, Role>,
    mut progress: impl FnMut(f64) -> bool,
) -> Result<Mixed> {
    let mut seq = seq.clone();
    for t in seq.tracks.iter_mut() {
        t.solo = false;
    }
    let plan = render::plan(&seq);
    let level = target as f32;
    let (mut commands, mut tracks, mut speech) = (vec![], vec![], vec![]);
    for i in sounding(&plan, &seq) {
        let sound = on_track(&plan, heard, i);
        let t = &mut seq.tracks[i];
        let role = match roles.get(&t.id) {
            Some(r) => *r,
            None if t.locked => Role::Off,
            None if kind == Kind::Music => Role::Music,
            None => role_of(&t.name, &sound),
        };
        let role = if t.locked { Role::Off } else { role };
        let ambience = if kind == Kind::Event { -8.0 } else { -14.0 };
        let (gain_db, fx, most) = match role {
            Role::Off => {
                tracks.push(TrackReport { track: t.id, role, clips: None, gain_db: t.gain_db, duck_db: t.fx.duck_db });
                continue;
            }
            Role::Speech => (0.0, speech_fx(&t.fx, level), 18.0),
            _ => {
                let duck = match (role, kind) {
                    (Role::Music, Kind::Talk) => Some(12.0),
                    (Role::Music, Kind::Event) => Some(10.0),
                    _ => None,
                };
                let fx = TrackFx { bypass: false, low_cut: None, compressor: None, duck_db: duck, speech: false, ..t.fx.clone() };
                match role {
                    Role::Music if kind == Kind::Music => (0.0, fx, 18.0),
                    Role::Music => (UNDER, fx, 18.0),
                    // raising ambience only raises its noise
                    _ => (ambience, fx, -ambience),
                }
            }
        };
        let clips = level_clips(t, &sound, role, level, most);
        for (id, g) in &clips {
            t.clips.iter_mut().filter(|c| c.id == *id).for_each(|c| c.gain_db = *g);
        }
        t.gain_db = gain_db;
        t.fx = fx;
        if role == Role::Speech {
            speech.push((i, sound));
        }
        let range = clips.iter().map(|c| c.1).fold(None, |r: Option<(f32, f32)>, g| Some(r.map_or((g, g), |(a, b)| (a.min(g), b.max(g)))));
        tracks.push(TrackReport { track: t.id, role, clips: range, gain_db, duck_db: t.fx.duck_db });
        commands.extend(clips.into_iter().map(|(clip_id, gain_db)| Command::SetClipGain { clip_id, gain_db }));
    }
    let full = (0, plan.total_frames);
    let passes = speech.len() as f64 + PASSES as f64;
    let mut done = 0.0;
    // give back what the compressor took, so speech is where it should be
    for (i, sound) in &speech {
        let voiced: Vec<bool> = sound.iter().map(|m| m.is_some_and(|m| m.voice >= VOICE)).collect();
        let now = export::stem_level(&render::plan(&seq), media, *i, &voiced, |p| progress((done + p) / passes))?;
        if let (Some(l), Some(c)) = (now, seq.tracks[*i].fx.compressor.as_mut()) {
            c.makeup_db = ((level - l).clamp(0.0, 12.0) * 10.0).round() / 10.0;
        }
        done += 1.0;
    }
    seq.master = Master { gain_db: 0.0, limiter_db: Some(-1.0) };
    let mut loudness = Loudness::default();
    // A limiter gives back less than it is asked for, both in loudness and in
    // peaks between samples, so measure again until both are right.
    for pass in 0..PASSES {
        loudness = export::measure(&render::plan(&seq), media, full, |p| progress((done + p) / passes))?;
        done += 1.0;
        let off = loudness.integrated.map_or(0.0, |l| target - l) as f32;
        let over = loudness.true_peak.map_or(0.0, |p| p + 1.0) as f32;
        let now = seq.master;
        let mut next = now;
        // the peak limit has the last word: late passes only make it quieter
        if off.abs() > 0.2 && (off < 0.0 || pass < PASSES / 2) {
            next.gain_db = ((now.gain_db + off).clamp(-24.0, 6.0) * 10.0).round() / 10.0;
        }
        if over > 0.0 {
            let ceiling = now.limiter_db.unwrap_or(-1.0);
            next.limiter_db = Some((((ceiling - over * 1.5 - 0.1) * 10.0).floor() / 10.0).max(-12.0));
        }
        if next == now || pass + 1 == PASSES {
            break;
        }
        seq.master = next;
    }
    for r in tracks.iter().filter(|r| r.role != Role::Off) {
        let t = seq.track(r.track).unwrap();
        commands.push(Command::SetTrackMix { track_id: t.id, gain_db: Some(t.gain_db), pan: None, fx: Some(t.fx.clone()) });
    }
    commands.push(Command::SetMaster { master: seq.master });
    Ok(Mixed { commands, tracks, loudness })
}
