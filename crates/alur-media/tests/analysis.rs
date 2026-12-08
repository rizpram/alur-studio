use alur_media::{fixture, sync, verify};

#[test]
fn frame_code_roundtrip_and_checksum() {
    for (f, c) in [(0, 1), (12345, 2), (0xFFFFF, 15)] {
        let w = fixture::code_word(f, c);
        assert_eq!(fixture::decode_word(w), Some((f, c)));
        assert_eq!(fixture::decode_word(w ^ (1 << 3)), None, "single bit flip is detected");
    }
}

#[test]
fn sync_finds_subframe_offset() {
    let (master, _, _) = fixture::master_signal(40.0, 3);
    let spec = fixture::CameraSpec { id: 1, name: "t".into(), offset_s: 1.2345, drift_ppm: 0.0, duration_s: 35.0, fps: 25, width: 0, height: 0, audio_rate: 48_000, luma: 0, tint: (0, 0) };
    let st = fixture::camera_audio_with_noise(&master, &spec, 1, 0.05);
    let mono: Vec<f32> = st.chunks(2).map(|c| c[0]).collect();
    let r = sync::find_offset(&master, &mono, 48_000, 10.0);
    assert!((r.offset_s - 1.2345).abs() < 0.0001, "{r:?}");
    assert!(!r.needs_review);
}

#[test]
fn markers_detected_within_a_millisecond() {
    let (master, markers, _) = fixture::master_signal(60.0, 11);
    let found = verify::find_markers(&master, 48_000);
    assert_eq!(found.len(), markers.len());
    for (f, m) in found.iter().zip(&markers) {
        assert!((f - m).abs() < 48, "{f} vs {m}");
    }
}

#[test]
fn probe_reads_rotation_and_streams() {
    let dir = std::env::temp_dir().join(format!("alur-probe-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let src = dir.join("src.mov");
    let rot = dir.join("rot.mov");
    let ok = std::process::Command::new("ffmpeg")
        .args(["-y", "-v", "error", "-f", "lavfi", "-i", "testsrc=d=1:s=320x240:r=25", "-c:v", "mjpeg"])
        .arg(&src)
        .status()
        .unwrap()
        .success();
    assert!(ok);
    let ok = std::process::Command::new("ffmpeg")
        .args(["-y", "-v", "error", "-display_rotation", "90", "-i"])
        .arg(&src)
        .args(["-c", "copy"])
        .arg(&rot)
        .status()
        .unwrap()
        .success();
    assert!(ok);
    let a = alur_media::probe::probe(&rot).unwrap();
    let v = a.stream(alur_core::model::StreamKind::Video).unwrap();
    assert_eq!((v.width, v.height), (Some(320), Some(240)));
    assert_eq!(v.frame_rate, Some(alur_core::time::Rational::int(25)));
    assert_eq!(v.rotation_deg.rem_euclid(360), 270, "display matrix read (90 ccw = 270 cw)");
    std::fs::remove_dir_all(dir).ok();
}
