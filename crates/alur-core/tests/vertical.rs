//! Sequences in other shapes: changing one, copying one, and what clips do.

use alur_core::edit::{ClipSpec, Command, Origin, PlaceMode};
use alur_core::history::{same_content, Editor, Transaction, TxError};
use alur_core::look::{Fit, Framing, Place};
use alur_core::model::*;
use alur_core::persist;
use alur_core::render;
use alur_core::time::Rational;

fn int(v: i64) -> Rational {
    Rational::int(v)
}

/// Two full clips and a small picture on the track above.
fn setup() -> (Editor, Id, [Id; 3]) {
    let mut p = Project::new("p");
    let asset = new_id();
    let video = MediaStream {
        index: 0,
        kind: StreamKind::Video,
        codec: "h264".into(),
        frame_rate: Some(int(25)),
        width: Some(1920),
        height: Some(1080),
        sample_rate: None,
        channels: None,
        duration: int(60),
        vfr_suspected: false,
        rotation_deg: 0,
        color: None,
        alpha: false,
    };
    p.assets.insert(
        asset,
        Asset { id: asset, name: "a".into(), path: "a.mp4".into(), fingerprint: "f".into(), size_bytes: 1, container: "mp4".into(), streams: vec![video], proxies: vec![], offline: false, bin: String::new(), favorite: false, transcript: vec![] },
    );
    let mut seq = Sequence::new("Utama", int(25), 1920, 1080, 48_000);
    let (v1, v2) = (Track::new("V1", StreamKind::Video), Track::new("V2", StreamKind::Video));
    let (t1, t2, id) = (v1.id, v2.id, seq.id);
    seq.tracks = vec![v1, v2];
    p.sequences.insert(id, seq);
    let clips = [new_id(), new_id(), new_id()];
    let place = |clip_id, track_id, at| Command::PlaceClips {
        clips: vec![ClipSpec { clip_id, track_id, asset_id: asset, kind: StreamKind::Video, source_in: int(0) }],
        at: int(at),
        duration: int(4),
        mode: PlaceMode::Overwrite,
    };
    let mut ed = Editor::new(p);
    go(&mut ed, id, vec![
        place(clips[0], t1, 0),
        place(clips[1], t1, 4),
        place(clips[2], t2, 0),
        Command::SetClipPlace { clip_id: clips[2], place: Some(Place { x: 0.3, scale: 0.3, ..Place::default() }), at: None },
    ])
    .unwrap();
    (ed, id, clips)
}

fn go(ed: &mut Editor, sequence_id: Id, commands: Vec<Command>) -> Result<u64, TxError> {
    ed.commit(Transaction { sequence_id, label: "x".into(), origin: Origin::User, commands })
}

fn framing_at(seq: &Sequence, frame: i64) -> Vec<Framing> {
    let p = render::plan(seq);
    p.video.iter().find(|s| frame >= s.start_frame && frame < s.start_frame + s.frames).unwrap().layers.iter().map(|l| l.framing).collect()
}

#[test]
fn vertical_copy_leaves_the_original_alone_and_can_be_undone() {
    let (mut ed, id, clips) = setup();
    go(&mut ed, id, vec![Command::SetReframe { reframe: Reframe { width: 9, height: 16, x: 0.8, y: 0.5 } }]).unwrap();
    let before = ed.sequence(id).unwrap().clone();
    let tall = ed.copy_in_shape(id, "Utama 9:16", (1080, 1920), Fit::Fill).unwrap();
    assert_eq!(ed.sequence(id), Some(&before));
    let seq = ed.sequence(tall).unwrap();
    assert_eq!((seq.width, seq.height, seq.name.as_str()), (1080, 1920, "Utama 9:16"));
    // the position chosen on the Deliver screen comes along, the small
    // picture stays whole
    assert_eq!(framing_at(seq, 0), [Framing { fit: Fit::Fill, x: 0.8, y: 0.5 }, Framing::of(Fit::Whole)]);
    assert_eq!(render::plan(seq).size, (1080, 1920));

    // every clip has its own position
    let own = Framing { fit: Fit::Fill, x: 0.1, y: 0.5 };
    go(&mut ed, tall, vec![Command::SetClipFraming { clip_id: clips[1], framing: Some(own) }]).unwrap();
    assert_eq!(framing_at(ed.sequence(tall).unwrap(), 100), [own]);
    assert_eq!(framing_at(ed.sequence(id).unwrap(), 100), [Framing::of(Fit::Whole)]);
    // both halves of a cut clip keep it
    go(&mut ed, tall, vec![Command::Blade { at: int(6), track_ids: None }]).unwrap();
    assert_eq!(framing_at(ed.sequence(tall).unwrap(), 170), [own]);

    let made = ed.sequence(tall).unwrap().clone();
    for _ in 0..3 {
        ed.undo().unwrap();
        assert_eq!(ed.touched(), Some(tall));
    }
    assert!(ed.sequence(tall).is_none());
    for _ in 0..3 {
        ed.redo().unwrap();
    }
    assert!(same_content(ed.sequence(tall).unwrap(), &made));
    assert_eq!(ed.sequence(id), Some(&before));
}

#[test]
fn copies_get_names_of_their_own_and_the_last_sequence_stays() {
    let (mut ed, id, _) = setup();
    let a = ed.copy_in_shape(id, "V", (1080, 1920), Fit::Blur).unwrap();
    let b = ed.copy_in_shape(id, "V", (1080, 1920), Fit::Blur).unwrap();
    assert_eq!(ed.sequence(b).unwrap().name, "V (2)");
    ed.remove_sequence(a).unwrap();
    ed.undo().unwrap();
    assert!(ed.sequence(a).is_some());
    ed.remove_sequence(a).unwrap();
    ed.remove_sequence(b).unwrap();
    assert_eq!(ed.remove_sequence(id), Err(TxError::LastSequence));
}

#[test]
fn shape_changes_in_place_with_one_undo_and_odd_sizes_are_refused() {
    let (mut ed, id, _) = setup();
    let before = ed.sequence(id).unwrap().clone();
    for (width, height) in [(1081, 1920), (0, 1920), (8000, 1080)] {
        assert!(go(&mut ed, id, vec![Command::SetFrame { width, height, fit: Fit::Fill }]).is_err());
    }
    go(&mut ed, id, vec![Command::SetFrame { width: 1080, height: 1350, fit: Fit::Blur }]).unwrap();
    assert_eq!(framing_at(ed.sequence(id).unwrap(), 0), [Framing::of(Fit::Blur), Framing::of(Fit::Whole)]);
    ed.undo().unwrap();
    assert!(same_content(ed.sequence(id).unwrap(), &before));
}

#[test]
fn projects_from_before_shapes_open_as_they_were() {
    let (mut ed, id, _) = setup();
    let dir = std::env::temp_dir().join(format!("alur-old-{}", new_id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("old.alur");
    persist::save(&path, &mut ed).unwrap();
    // take out every field that is new
    let mut v: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    v.as_object_mut().unwrap().remove("open_sequence").unwrap();
    for s in v["sequences"].as_object_mut().unwrap().values_mut() {
        s.as_object_mut().unwrap().remove("fit").unwrap();
        for c in s["tracks"].as_array_mut().unwrap().iter_mut().flat_map(|t| t["clips"].as_array_mut().unwrap()) {
            c.as_object_mut().unwrap().remove("framing").unwrap();
        }
    }
    std::fs::write(&path, serde_json::to_vec(&v).unwrap()).unwrap();
    let (old, _) = persist::open_with_recovery(&path).unwrap();
    assert_eq!(old.sequence(id), ed.sequence(id));
    assert_eq!(render::plan(old.sequence(id).unwrap()).video[0].layers[0].framing, Framing::of(Fit::Whole));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn transparent_media_stays_whole_unless_told_otherwise() {
    let (mut ed, id, clips) = setup();
    ed.project.assets.values_mut().next().unwrap().streams[0].alpha = true;
    go(&mut ed, id, vec![Command::SetFrame { width: 1080, height: 1920, fit: Fit::Fill }]).unwrap();
    let fit = |ed: &Editor| render::plan_in(ed.sequence(id).unwrap(), &ed.project.assets).video.last().unwrap().layers[0].framing.fit;
    assert_eq!(fit(&ed), Fit::Whole);
    go(&mut ed, id, vec![Command::SetClipFraming { clip_id: clips[1], framing: Some(Framing::of(Fit::Fill)) }]).unwrap();
    assert_eq!(fit(&ed), Fit::Fill);
}
