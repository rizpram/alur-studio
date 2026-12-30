//! Preview audio: the mixer must put source samples at the right timeline
//! sample, across seeks and block-by-block reads, for WAV and AAC sources.

use alur_core::model::new_id;
use alur_core::render::{AudioSegment, Fade, RenderPlan, TrackMix};
use alur_core::time::Rational;
use alur_media::audio::AudioMix;
use alur_media::{fixture, verify};
use std::path::PathBuf;
use std::process::Command;

const RATE: u32 = 48_000;

fn sources() -> (PathBuf, PathBuf, Vec<i64>) {
    let dir = std::env::temp_dir().join(format!("alur-audio-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (x, markers, _) = fixture::master_signal(20.0, 7);
    let wav = dir.join("master.wav");
    fixture::write_wav(&wav, RATE, 1, &x).unwrap();
    let m4a = dir.join("master.m4a");
    let ok = Command::new("ffmpeg")
        .args(["-y", "-hide_banner", "-loglevel", "error", "-i"])
        .arg(&wav)
        .args(["-c:a", "aac", "-b:a", "192k"])
        .arg(&m4a)
        .status()
        .unwrap()
        .success();
    assert!(ok, "ffmpeg aac encode");
    (wav, m4a, markers)
}

/// rec placed at timeline 2 s with source_in 1 s; returns the plan
fn plan(asset: alur_core::model::Id) -> RenderPlan {
    RenderPlan {
        size: (1920, 1080),
        frame_rate: Rational::int(25),
        total_frames: 500,
        video: vec![],
        audio: vec![AudioSegment { track_index: 1, start: Rational::int(2), duration: Rational::int(15), asset_id: asset, source_in: Rational::int(1), speed: Rational::int(1), speed_keys: vec![], gain_db: 0.0, fades: vec![], joined_in: false, joined_out: false }],
        texts: vec![],
        see_through: Default::default(),
        tracks: vec![],
        master: Default::default(),
    }
}

fn check(path: PathBuf, markers: &[i64], tol: i64) {
    let id = new_id();
    let mut mix = AudioMix::new(RATE);
    mix.set_source(id, path.clone());
    let p = plan(id);
    // expected timeline positions of the markers inside the clip
    let expect: Vec<i64> = markers.iter().map(|m| m - RATE as i64 + 2 * RATE as i64).filter(|t| *t >= 2 * RATE as i64 && *t < 17 * RATE as i64).collect();
    assert!(!expect.is_empty());

    // 1. block-by-block, one video frame (1920 samples) at a time, from 0
    let left = |v: Vec<f32>| -> Vec<f32> { v.chunks(2).map(|f| f[0]).collect() };
    let mut all = vec![];
    for b in 0..(18 * RATE as i64 / 1920) {
        all.extend(left(mix.render(&p, b * 1920, 1920).unwrap()));
    }
    // silence before the clip starts
    assert!(all[..2 * RATE as usize - 10].iter().all(|v| *v == 0.0), "{path:?}: audio before clip start");
    let found = verify::find_markers(&all, RATE);
    assert_eq!(found.len(), expect.len(), "{path:?}: found {found:?} expected {expect:?}");
    for (f, e) in found.iter().zip(&expect) {
        assert!((f - e).abs() <= tol, "{path:?}: sequential marker at {f}, expected {e} (tol {tol})");
    }

    // 2. jump backwards and forwards: each marker read in isolation
    for e in expect.iter().rev() {
        let start = e - RATE as i64 / 4;
        let block = left(mix.render(&p, start, RATE as usize / 2).unwrap());
        let f = verify::find_markers(&block, RATE);
        assert_eq!(f.len(), 1, "{path:?}: one marker near {e}");
        assert!((start + f[0] - e).abs() <= tol, "{path:?}: after seek marker at {}, expected {e}", start + f[0]);
    }
}

#[test]
fn mixer_places_wav_and_aac_samples_on_the_timeline() {
    let (wav, m4a, markers) = sources();
    check(wav, &markers, 48); // 1 ms
    check(m4a, &markers, 48);
}

#[test]
fn a_missing_file_plays_as_silence_until_it_is_relinked() {
    let id = new_id();
    let mut mix = AudioMix::new(RATE);
    let p = plan(id);
    let gone = std::env::temp_dir().join(format!("alur-gone-{}.wav", std::process::id()));
    mix.set_source(id, gone.clone());
    let at = 4 * RATE as i64;
    assert!(mix.render(&p, at, 1920).unwrap().iter().all(|v| *v == 0.0));
    fixture::write_wav(&gone, RATE, 1, &vec![0.5; 20 * RATE as usize]).unwrap();
    mix.set_source(id, gone.clone());
    let back = mix.render(&p, at, 1920).unwrap();
    assert!(back.iter().all(|v| (v - 0.5).abs() < 0.01), "{:?}", &back[..4]);
    drop(mix); // Windows refuses to delete a file that is still open
    std::fs::remove_file(gone).unwrap();
}

fn wav(name: &str, ch: u16, x: &[f32]) -> PathBuf {
    let p = std::env::temp_dir().join(format!("alur-{name}-{}.wav", std::process::id()));
    fixture::write_wav(&p, RATE, ch, x).unwrap();
    p
}

fn seg(asset: alur_core::model::Id, track: usize, start: i64, len: i64, src: i64) -> AudioSegment {
    let int = Rational::int;
    AudioSegment { track_index: track, start: int(start), duration: int(len), asset_id: asset, source_in: int(src), speed: int(1), speed_keys: vec![], gain_db: 0.0, fades: vec![], joined_in: false, joined_out: false }
}

#[test]
fn stereo_pan_faders_and_fades_reach_the_output() {
    let n = 6 * RATE as usize;
    let stereo: Vec<f32> = (0..n).flat_map(|_| [0.4, 0.1]).collect();
    let (a, b) = (new_id(), new_id());
    let (pa, pb) = (wav("stereo", 2, &stereo), wav("mono", 1, &vec![0.2; n]));
    let mut mix = AudioMix::new(RATE);
    mix.set_source(a, pa.clone());
    mix.set_source(b, pb.clone());
    let mut p = plan(a);
    p.master.limiter_db = None;
    p.audio = vec![seg(a, 0, 0, 4, 0), seg(b, 1, 0, 4, 0)];
    p.audio[1].fades = vec![Fade { start: Rational::ZERO, end: Rational::int(4), fade_in: Rational::int(2), fade_out: Rational::int(1) }];
    p.tracks = vec![TrackMix { index: 0, gain_db: -6.0206, ..Default::default() }, TrackMix { index: 1, pan: -1.0, ..Default::default() }];
    let v = mix.render(&p, 0, 4 * RATE as usize).unwrap();
    let at = |s: f64| { let i = (s * RATE as f64) as usize * 2; (v[i], v[i + 1]) };
    let near = |x: (f32, f32), y: (f32, f32)| assert!((x.0 - y.0).abs() < 2e-3 && (x.1 - y.1).abs() < 2e-3, "{x:?} {y:?}");
    near(at(1.0), (0.2 + 0.1, 0.05)); // mono half faded in, all on the left
    near(at(2.5), (0.2 + 0.2, 0.05));
    near(at(3.5), (0.2 + 0.1, 0.05));
    let stem = mix.render_stem(&p, 1, 2 * RATE as i64 + 100, 64).unwrap();
    near((stem[0], stem[1]), (0.2, 0.0));
    drop(mix);
    for f in [pa, pb] {
        std::fs::remove_file(f).unwrap();
    }
}

#[test]
fn cuts_do_not_click_and_unbroken_sound_stays_unbroken() {
    let id = new_id();
    let path = wav("dc", 1, &vec![0.5; 6 * RATE as usize]);
    let mut mix = AudioMix::new(RATE);
    mix.set_source(id, path.clone());
    let mut p = plan(id);
    p.audio = vec![seg(id, 0, 0, 2, 0), seg(id, 0, 2, 2, 2)];
    let jump = |v: &[f32]| v.chunks(2).map(|f| f[0]).collect::<Vec<_>>().windows(2).map(|w| (w[1] - w[0]).abs()).fold(0f32, f32::max);
    let v = mix.render(&p, RATE as i64, 4 * RATE as usize).unwrap();
    assert!(jump(&v) < 0.01, "{}", jump(&v));
    p.audio[0].joined_out = true;
    p.audio[1].joined_in = true;
    let v = mix.render(&p, RATE as i64, 2 * RATE as usize).unwrap();
    assert!(v.iter().all(|x| (x - 0.5).abs() < 1e-3), "a blade cut must not be heard");
    drop(mix);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn retimed_sound_is_found_where_the_picture_is() {
    // a tone that starts at 2 s in the source, 440 Hz
    let n = 6 * RATE as usize;
    let x: Vec<f32> = (0..n).map(|i| if i < 2 * RATE as usize { 0.0 } else { (i as f32 * 440.0 * std::f32::consts::TAU / RATE as f32).sin() * 0.5 }).collect();
    let id = new_id();
    let path = wav("speed", 1, &x);
    let mut mix = AudioMix::new(RATE);
    mix.set_source(id, path.clone());
    let mut p = plan(id);
    p.master.limiter_db = None;
    let mut run = |speed: Rational, source: i64, len: i64| {
        p.audio = vec![AudioSegment { speed, ..seg(id, 0, 0, len, source) }];
        let mut v = vec![];
        for b in 0..len * RATE as i64 / 1920 {
            v.extend(mix.render(&p, b * 1920, 1920).unwrap().chunks(2).map(|f| f[0]));
        }
        v
    };
    let edge = |v: &[f32]| v.iter().position(|s| s.abs() > 0.05).unwrap() as f64 / RATE as f64;
    let hz = |v: &[f32]| v.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count() as f64 / (v.len() as f64 / RATE as f64);
    let r = RATE as usize;
    let fast = run(Rational::int(2), 0, 3);
    assert!((edge(&fast) - 1.0).abs() < 0.002, "{}", edge(&fast));
    assert!((hz(&fast[2 * r..3 * r]) - 880.0).abs() < 3.0);
    let slow = run(Rational::new(1, 2), 1, 4);
    assert!((edge(&slow) - 2.0).abs() < 0.002, "{}", edge(&slow));
    assert!((hz(&slow[3 * r..4 * r]) - 220.0).abs() < 3.0);
    // backwards from 6 s: sound for four seconds, then silence
    let back = run(Rational::int(-1), 6, 6);
    let last = back.iter().rposition(|s| s.abs() > 0.05).unwrap() as f64 / RATE as f64;
    assert!((last - 4.0).abs() < 0.002, "{last}");
    assert!((hz(&back[r..2 * r]) - 440.0).abs() < 3.0);
    drop(mix);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn a_speed_ramp_is_heard_where_the_picture_is() {
    use alur_core::model::{ramp_offset, shift_speed_keys, SpeedKey};
    // 440 Hz with a burst of loudness starting at 2 s in the source
    let n = 8 * RATE as usize;
    let x: Vec<f32> = (0..n).map(|i| (i as f32 * 440.0 * std::f32::consts::TAU / RATE as f32).sin() * if i < 2 * RATE as usize { 0.02 } else { 0.5 }).collect();
    let id = new_id();
    let path = wav("ramp", 1, &x);
    let mut mix = AudioMix::new(RATE);
    mix.set_source(id, path.clone());
    let mut p = plan(id);
    p.master.limiter_db = None;
    // 50 % to 200 % in four seconds: 2 s of source have played after t where
    // 0.5 t + 0.1875 t² = 2
    let key = |t: i64, a, b| SpeedKey { time: Rational::int(t), speed: Rational::new(a, b) };
    let keys = vec![key(0, 1, 2), key(4, 2, 1)];
    let speed = Rational::new(5, 4);
    let mut run = |audio: Vec<AudioSegment>, block: i64| {
        p.audio = audio;
        (0..4 * RATE as i64 / block).flat_map(|b| mix.render(&p, b * block, block as usize).unwrap()).step_by(2).collect::<Vec<f32>>()
    };
    let whole = AudioSegment { speed, speed_keys: keys.clone(), ..seg(id, 0, 0, 4, 0) };
    let one = run(vec![whole.clone()], 1920);
    let heard = one.iter().position(|s| s.abs() > 0.1).unwrap() as f64 / RATE as f64;
    let want = (-0.5 + (0.25f64 + 4.0 * 0.1875 * 2.0).sqrt()) / 0.375;
    assert!((heard - want).abs() < 0.002, "{heard} is not {want}");
    let r = RATE as usize;
    let hz = |v: &[f32]| v.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count() as f64 / (v.len() as f64 / RATE as f64);
    // around 3 s the speed is 162.5 %
    assert!((hz(&one[5 * r / 2..7 * r / 2]) - 440.0 * 1.625).abs() < 4.0);
    // no jump between samples beyond what the tone itself does
    let step = one.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
    assert!(step < 0.5 * std::f32::consts::TAU * 880.0 / RATE as f32 * 1.05, "{step}");
    // other block sizes and a cut inside the ramp change nothing
    for (u, v) in one.iter().zip(run(vec![whole.clone()], 1000)) {
        assert!((u - v).abs() < 1e-4);
    }
    let cut = Rational::int(1);
    let left = AudioSegment { duration: cut, joined_out: true, ..whole.clone() };
    let right = AudioSegment {
        start: cut,
        duration: Rational::int(3),
        source_in: ramp_offset(&keys, speed, cut),
        speed_keys: shift_speed_keys(&keys, cut),
        joined_in: true,
        ..whole
    };
    for (u, v) in one.iter().zip(run(vec![left, right], 1920)) {
        assert!((u - v).abs() < 1e-3, "{u} {v}");
    }
    drop(mix);
    std::fs::remove_file(path).unwrap();
}
