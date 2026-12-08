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
