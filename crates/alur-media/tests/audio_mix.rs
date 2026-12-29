//! Preview audio: the mixer must put source samples at the right timeline
//! sample, across seeks and block-by-block reads, for WAV and AAC sources.

use alur_core::model::new_id;
use alur_core::render::{AudioSegment, RenderPlan};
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
        frame_rate: Rational::int(25),
        total_frames: 500,
        video: vec![],
        audio: vec![AudioSegment { track_index: 1, start: Rational::int(2), duration: Rational::int(15), asset_id: asset, source_in: Rational::int(1), gain_db: 0.0 }],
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
    let mut all = vec![];
    for b in 0..(18 * RATE as i64 / 1920) {
        all.extend(mix.render(&p, b * 1920, 1920).unwrap());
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
        let block = mix.render(&p, start, RATE as usize / 2).unwrap();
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
    std::fs::remove_file(gone).unwrap();
}
