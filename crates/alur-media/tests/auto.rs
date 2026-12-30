//! Automatic cutting and mixing on real Indonesian speech (see
//! `data/README.md`), with made applause, music and room noise around it.

use alur_core::edit::{ClipSpec, Command, Origin, PlaceMode};
use alur_core::history::{Editor, Transaction};
use alur_core::model::*;
use alur_core::time::{Rational, TimeRange};
use alur_media::auto::{find_slices, mix, CutOptions, Dead, Hearing, Kind, Role};
use alur_media::export::MediaRef;
use alur_media::{decode, fixture, listen, probe};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

const RATE: usize = 48_000;
const ROOM: f32 = 0.0012;

struct Noise(u64);
impl Noise {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1u64 << 23) as f32 - 1.0
    }
}

fn speech(name: &str, rms: f32) -> Vec<f32> {
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data").join(name);
    let v = decode::decode_audio_mono(&p, RATE as u32).unwrap();
    // only the words: the recordings start and end with silence
    let loud = |b: &[f32]| b.iter().fold(0f32, |m, x| m.max(x.abs())) > 0.03;
    let on: Vec<usize> = v.chunks(480).enumerate().filter(|(_, b)| loud(b)).map(|(i, _)| i * 480).collect();
    let v = &v[on[0]..on[on.len() - 1]];
    let now = (v.iter().map(|x| x * x).sum::<f32>() / v.len() as f32).sqrt();
    v.iter().map(|x| x / now * rms).collect()
}

fn claps(secs: usize) -> Vec<f32> {
    let mut n = Noise(77);
    let mut v = vec![0f32; secs * RATE];
    for _ in 0..secs * 60 {
        let at = ((n.next() + 1.0) / 2.0 * (v.len() - 900) as f32) as usize;
        let loud = 0.05 + 0.1 * n.next().abs();
        for i in 0..900 {
            v[at + i] += n.next() * loud * (-(i as f32) / 180.0).exp();
        }
    }
    v
}

/// Chords that change every half second.
fn song(secs: usize, amp: f32) -> Vec<f32> {
    let chords = [[262.0, 330.0, 392.0], [220.0, 262.0, 330.0], [349.0, 440.0, 523.0], [294.0, 392.0, 494.0]];
    (0..secs * RATE)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            let fall = (-(t * 2.0).fract() * 2.0).exp();
            let c = chords[(t * 2.0) as usize % 4];
            c.iter().flat_map(|f| [1.0, 2.0, 3.0].map(|h| (std::f32::consts::TAU * f * h * t).sin() / h)).sum::<f32>() * amp * fall
        })
        .collect()
}

struct Fx {
    dir: PathBuf,
    ed: Editor,
    seq: Id,
    heard: Hearing,
    media: HashMap<Id, MediaRef>,
}
impl Drop for Fx {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl Fx {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("alur-auto-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut p = Project::new("t");
        let s = Sequence::new("s", Rational::int(25), 1280, 720, RATE as u32);
        let seq = s.id;
        p.sequences.insert(seq, s);
        Fx { dir, ed: Editor::new(p), seq, heard: HashMap::new(), media: HashMap::new() }
    }
    fn media(&mut self, x: &[f32]) -> Id {
        let path = self.dir.join(format!("{}.wav", self.media.len()));
        // even the quietest room has some noise
        let mut n = Noise(5 + self.media.len() as u64);
        let x: Vec<f32> = x.iter().map(|v| v + n.next() * ROOM).collect();
        fixture::write_wav(&path, RATE as u32, 1, &x).unwrap();
        let a = probe::probe(&path).unwrap();
        let id = a.id;
        let d = a.duration(StreamKind::Audio).unwrap().to_f64();
        self.heard.insert(id, listen::listen(&path, d, |_| true).unwrap());
        self.media.insert(id, MediaRef { path, fps: Rational::int(25) });
        self.ed.project.assets.insert(id, a);
        id
    }
    fn run(&mut self, commands: Vec<Command>) {
        self.ed.commit(Transaction { sequence_id: self.seq, label: "t".into(), origin: Origin::User, commands }).unwrap();
    }
    fn track(&mut self, name: &str) -> Id {
        let track_id = new_id();
        self.run(vec![Command::AddTrack { track_id, name: name.into(), kind: StreamKind::Audio }]);
        track_id
    }
    fn clip(&mut self, track_id: Id, asset_id: Id, at: i64, frames: i64) -> Id {
        let clip_id = new_id();
        let t = |f| Rational::new(f, 25);
        let clips = vec![ClipSpec { clip_id, track_id, asset_id, kind: StreamKind::Audio, source_in: Rational::ZERO }];
        self.run(vec![Command::PlaceClips { clips, at: t(at), duration: t(frames), mode: PlaceMode::Overwrite }]);
        clip_id
    }
    fn seq(&self) -> &Sequence {
        self.ed.sequence(self.seq).unwrap()
    }
}

fn frames(n: usize) -> i64 {
    (n / (RATE / 25)) as i64
}

const CUT: CutOptions = CutOptions { min_s: 1.5, keep_s: 0.4, quiet_db: 10.0 };

#[test]
fn pauses_go_but_soft_words_applause_and_music_stay() {
    let rest = vec![0f32; 2 * RATE];
    let parts: Vec<(&str, Vec<f32>)> = vec![
        ("speech", speech("ucapan-a.ogg", 0.1)),
        ("rest", rest.clone()),
        // 26 dB softer than the first speaker
        ("speech", speech("ucapan-b.ogg", 0.005)),
        ("rest", rest.clone()),
        ("claps", claps(3)),
        ("rest", rest.clone()),
        ("song", song(4, 0.004)),
        ("rest", rest.clone()),
        ("speech", speech("ucapan-b.ogg", 0.1)),
    ];
    let mut fx = Fx::new("cut");
    let x = parts.iter().flat_map(|p| p.1.clone()).collect::<Vec<_>>();
    let asset = fx.media(&x);
    let a1 = fx.track("A1 Dialog");
    fx.clip(a1, asset, 0, frames(x.len()));
    let found = find_slices(fx.seq(), &fx.heard, CUT);
    assert!(!found.no_speech);
    let mut at = 0;
    for (name, p) in &parts {
        let (a, b) = (frames(at), frames(at + p.len()));
        at += p.len();
        let hit: Vec<_> = found.slices.iter().filter(|s| s.start < b && s.end > a).collect();
        match *name {
            "rest" => {
                let p = hit.iter().find(|s| s.kind == Dead::Pause).unwrap_or_else(|| panic!("a pause at {a}: {found:?}"));
                assert!((p.start - a - 5).abs() <= 8 && (b - 5 - p.end).abs() <= 8, "{p:?} in {a}..{b}");
            }
            // sounds are only named, and never as a pause
            "claps" | "song" => assert!(hit.iter().any(|s| s.kind == Dead::Sound) && hit.iter().all(|s| s.kind == Dead::Sound || s.end <= a + 5 || s.start >= b - 5), "{name}: {hit:?}"),
            _ => assert!(hit.iter().all(|s| s.end - s.start.max(a) <= 5), "{name} {a}..{b}: {hit:?}"),
        }
    }
    // a protected part keeps its pause
    let first = found.slices[0];
    let t = |f| Rational::new(f, 25);
    fx.run(vec![Command::AddStoryLock { lock_id: new_id(), label: "x".into(), range: TimeRange::from_bounds(t(first.start), t(first.end)) }]);
    assert_eq!(find_slices(fx.seq(), &fx.heard, CUT).slices.len(), found.slices.len() - 1);
}

#[test]
fn a_pause_is_found_where_a_speed_ramp_puts_it() {
    let (a, b) = (speech("ucapan-a.ogg", 0.1), speech("ucapan-b.ogg", 0.1));
    let mut fx = Fx::new("ramp");
    let x = [a.clone(), vec![0f32; 4 * RATE], b].concat();
    let asset = fx.media(&x);
    let a1 = fx.track("A1 Dialog");
    let clip = fx.clip(a1, asset, 0, frames(x.len()));
    fx.run(vec![Command::SetClipSpeedRamp { clip_id: clip, from: Rational::new(1, 2), to: Rational::int(2), ripple: true }]);
    let found = find_slices(fx.seq(), &fx.heard, CUT);
    assert_eq!(found.slices.len(), 1, "{found:?}");
    let c = fx.seq().clip(clip).unwrap();
    let source = |f| c.to_source(Rational::new(f, 25)).to_f64();
    let (from, to) = (source(found.slices[0].start), source(found.slices[0].end));
    let rest = a.len() as f64 / RATE as f64;
    // the edges leave some air, which is up to twice as long in the source
    assert!((rest..rest + 0.9).contains(&from) && (rest + 3.1..rest + 4.0).contains(&to), "{from}..{to} in {rest}..{}", rest + 4.0);
}

/// Loud music can sound like a voice to the detector, which only protects it.
#[test]
fn music_on_the_dialog_track_is_never_a_pause() {
    let mut fx = Fx::new("tune");
    let x = [song(6, 0.1), vec![0f32; 2 * RATE], song(6, 0.1)].concat();
    let asset = fx.media(&x);
    let a1 = fx.track("A1 Dialog");
    fx.clip(a1, asset, 0, frames(x.len()));
    let (a, b) = (frames(6 * RATE), frames(8 * RATE));
    let found = find_slices(fx.seq(), &fx.heard, CUT);
    assert!(found.slices.iter().all(|s| s.kind == Dead::Sound || (s.start >= a - 15 && s.end <= b)), "{found:?}");
}

#[test]
fn a_question_on_another_microphone_is_not_a_pause() {
    let (a, b) = (speech("ucapan-a.ogg", 0.1), speech("ucapan-b.ogg", 0.1));
    let mut fx = Fx::new("two");
    let gap = vec![0f32; b.len() + RATE];
    let one = fx.media(&[a.clone(), gap.clone(), a.clone()].concat());
    let two = fx.media(&[vec![0f32; a.len() + RATE / 2], b.clone(), vec![0f32; a.len() + RATE / 2]].concat());
    let len = frames(a.len() * 2 + gap.len());
    let (t1, t2) = (fx.track("A1 Dialog"), fx.track("A2"));
    fx.clip(t1, one, 0, len);
    assert_eq!(find_slices(fx.seq(), &fx.heard, CUT).slices.len(), 1);
    fx.clip(t2, two, 0, len);
    assert!(find_slices(fx.seq(), &fx.heard, CUT).slices.is_empty());
}

#[test]
fn mixing_levels_speakers_puts_music_under_and_reaches_the_target() {
    let (loud, soft) = (speech("ucapan-a.ogg", 0.2), speech("ucapan-b.ogg", 0.02));
    let mut fx = Fx::new("mix");
    let (one, two, music) = (fx.media(&loud), fx.media(&soft), fx.media(&song(30, 0.2)));
    let (a1, a2, a3) = (fx.track("A1 Dialog"), fx.track("A2 Suasana"), fx.track("A3 Musik"));
    let (fa, fb) = (frames(loud.len()), frames(soft.len()));
    let first = fx.clip(a1, one, 0, fa);
    let second = fx.clip(a1, two, fa + 50, fb);
    fx.clip(a3, music, 0, fa + fb + 150);
    let before = fx.seq().clone();
    let mut last = 0.0;
    let m = mix(fx.seq(), &fx.heard, &fx.media, Kind::Talk, -16.0, &HashMap::new(), |p| {
        assert!(p >= last - 1e-9 && p <= 1.0, "{last} {p}");
        last = p;
        true
    })
    .unwrap();
    assert!((m.loudness.integrated.unwrap() + 16.0).abs() < 0.5, "{:?}", m.loudness);
    assert!(m.loudness.true_peak.unwrap() <= -0.9, "{:?}", m.loudness);
    let roles: Vec<(Id, Role)> = m.tracks.iter().map(|t| (t.track, t.role)).collect();
    assert_eq!(roles, [(a1, Role::Speech), (a3, Role::Music)], "the empty track is left alone");
    fx.run(m.commands.clone());
    let s = fx.seq();
    let gain = |id| s.clip(id).unwrap().gain_db;
    assert!((gain(second) - gain(first) - 20.0).abs() < 4.0, "{} {}", gain(first), gain(second));
    assert_eq!(s.track(a2), before.track(a2));
    let fx3 = &s.track(a3).unwrap().fx;
    assert!(fx3.duck_db.is_some() && fx3.compressor.is_none() && s.track(a1).unwrap().fx.speech);
    // what is heard: music at least 15 dB under the words
    let plan = alur_core::render::plan(s);
    let h = &fx.heard[&one];
    let voiced: Vec<bool> = (0..h.len()).map(|i| h.at(i).unwrap().voice > 0.5).collect();
    let level = |ti: usize| alur_media::export::stem_level(&plan, &fx.media, ti, &voiced, |_| true).unwrap().unwrap();
    assert!(level(0) - level(2) > 15.0, "{} {}", level(0), level(2));
    // doing it again changes nothing, and one undo takes it all back
    let again = mix(fx.seq(), &fx.heard, &fx.media, Kind::Talk, -16.0, &HashMap::new(), |_| true).unwrap();
    let mut twice = Editor::new(fx.ed.project.clone());
    twice.commit(Transaction { sequence_id: fx.seq, label: "t".into(), origin: Origin::User, commands: again.commands }).unwrap();
    for (x, y) in twice.sequence(fx.seq).unwrap().tracks.iter().zip(&fx.seq().tracks) {
        assert_eq!(x.gain_db, y.gain_db);
        assert!(x.clips.iter().zip(&y.clips).all(|(a, b)| (a.gain_db - b.gain_db).abs() <= 1.0));
    }
    fx.ed.undo().unwrap();
    assert!(alur_core::history::same_content(fx.seq(), &before));
    // a set is only made as loud as asked, without touching its sound
    let set = mix(fx.seq(), &fx.heard, &fx.media, Kind::Music, -14.0, &HashMap::from([(a1, Role::Off)]), |_| true).unwrap();
    let own = set.commands.iter().find_map(|c| match c {
        Command::SetTrackMix { track_id, fx: Some(f), .. } if *track_id == a3 => Some(f.clone()),
        _ => None,
    });
    let own = own.unwrap();
    assert!(own.low_cut.is_none() && own.compressor.is_none() && own.duck_db.is_none() && own.eq.is_none());
    assert!(!set.commands.iter().any(|c| matches!(c, Command::SetTrackMix { track_id, .. } if *track_id == a1)));
}

#[test]
fn sharp_applause_does_not_push_the_mix_over_the_peak_limit() {
    let mut fx = Fx::new("peak");
    let x = [speech("ucapan-a.ogg", 0.1), vec![0f32; RATE], speech("ucapan-b.ogg", 0.02), claps(3)].concat();
    let (talk, music) = (fx.media(&x), fx.media(&song(20, 0.2)));
    let (a1, a3) = (fx.track("A1 Dialog"), fx.track("A3 Musik"));
    fx.clip(a1, talk, 0, frames(x.len()));
    fx.clip(a3, music, 0, 500);
    let m = mix(fx.seq(), &fx.heard, &fx.media, Kind::Talk, -14.0, &HashMap::new(), |_| true).unwrap();
    fx.run(m.commands);
    let l = alur_media::export::measure(&alur_core::render::plan(fx.seq()), &fx.media, (0, 500), |_| true).unwrap();
    assert!(l.true_peak.unwrap() <= -0.9, "{l:?}");
    // the peak limit wins where both cannot be had
    assert!((l.integrated.unwrap() + 14.0).abs() < 1.5, "{l:?}");
}
