use alur_core::edit::*;
use alur_core::history::*;
use alur_core::model::*;
use alur_core::persist;
use alur_core::time::*;

fn s(n: i64) -> Rational {
    Rational::int(n)
}

fn asset(name: &str, secs: i64) -> Asset {
    Asset {
        id: new_id(),
        name: name.into(),
        path: format!("media/{name}.mp4"),
        fingerprint: "x".into(),
        size_bytes: 1,
        container: "mp4".into(),
        streams: vec![MediaStream {
            index: 0,
            kind: StreamKind::Video,
            codec: "h264".into(),
            frame_rate: Some(s(25)),
            width: Some(1920),
            height: Some(1080),
            sample_rate: None,
            channels: None,
            duration: s(secs),
            vfr_suspected: false,
            rotation_deg: 0,
            color: None,
            alpha: false,
        }],
        proxies: vec![],
        offline: false,
        bin: String::new(),
        favorite: false,
        transcript: vec![],
    }
}

struct Fx {
    ed: Editor,
    seq: Id,
    v1: Id,
    asset: Id,
}

fn tx(seq: Id, commands: Vec<Command>) -> Transaction {
    Transaction {
        sequence_id: seq,
        label: "t".into(),
        origin: Origin::User,
        commands,
    }
}

fn fixture() -> Fx {
    let mut p = Project::new("snap test");
    let a = asset("camA", 120);
    let asset_id = a.id;
    p.assets.insert(a.id, a);
    let seq = Sequence::new("main", s(25), 1920, 1080, 48000);
    let seq_id = seq.id;
    p.sequences.insert(seq.id, seq);
    let mut ed = Editor::new(p);
    let v1 = new_id();
    ed.commit(tx(
        seq_id,
        vec![Command::AddTrack {
            track_id: v1,
            name: "V1".into(),
            kind: StreamKind::Video,
        }],
    ))
    .unwrap();
    Fx {
        ed,
        seq: seq_id,
        v1,
        asset: asset_id,
    }
}

fn place(fx: &mut Fx, at: i64, dur: i64) {
    fx.ed
        .commit(tx(
            fx.seq,
            vec![Command::PlaceClips {
                clips: vec![ClipSpec {
                    clip_id: new_id(),
                    track_id: fx.v1,
                    asset_id: fx.asset,
                    kind: StreamKind::Video,
                    source_in: s(0),
                }],
                at: s(at),
                duration: s(dur),
                mode: PlaceMode::Overwrite,
            }],
        ))
        .unwrap();
}

fn seq(fx: &Fx) -> &Sequence {
    fx.ed.sequence(fx.seq).unwrap()
}

#[test]
fn snapshot_restores_as_new_revision_without_rewinding_history() {
    let mut fx = fixture();
    place(&mut fx, 0, 5);
    let at_snapshot = seq(&fx).clone();
    let rev_before = at_snapshot.revision;
    let snap = fx
        .ed
        .create_snapshot(fx.seq, "  Rough cut  ", Some(" before notes ".into()))
        .unwrap();
    assert_eq!(
        seq(&fx).revision,
        rev_before,
        "taking a snapshot is not an edit"
    );
    let list = fx.ed.snapshots(fx.seq);
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].id, snap);
    assert_eq!(list[0].name, "Rough cut");
    assert_eq!(list[0].note.as_deref(), Some("before notes"));
    assert_eq!(list[0].revision, rev_before);

    // keep editing afterwards: the snapshot must not follow
    place(&mut fx, 5, 5);
    fx.ed
        .commit(tx(fx.seq, vec![Command::Blade { at: s(2), track_ids: None }]))
        .unwrap();
    assert_ne!(seq(&fx).duration(), at_snapshot.duration());
    assert_eq!(fx.ed.project.snapshots[&snap].sequence, at_snapshot);

    // restore: content comes back, revision moves forward, redo is gone
    let rev_before_restore = seq(&fx).revision;
    let new_rev = fx.ed.restore_snapshot(snap).unwrap();
    assert_eq!(new_rev, rev_before_restore + 1);
    assert!(
        new_rev > at_snapshot.revision,
        "revision never moves backwards"
    );
    assert!(same_content(seq(&fx), &at_snapshot));
    assert!(!fx.ed.can_redo());

    // a later transaction builds on the restored content at the next revision
    place(&mut fx, 5, 2);
    assert_eq!(seq(&fx).revision, new_rev + 1);
    assert_eq!(seq(&fx).duration(), s(7));
}

#[test]
fn restore_is_undoable_and_undo_returns_to_pre_restore_content() {
    let mut fx = fixture();
    place(&mut fx, 0, 5);
    let snap = fx.ed.create_snapshot(fx.seq, "v1", None).unwrap();
    place(&mut fx, 5, 10);
    let edited = seq(&fx).clone();

    fx.ed.restore_snapshot(snap).unwrap();
    assert_eq!(seq(&fx).duration(), s(5));
    let label = fx.ed.undo().unwrap();
    assert_eq!(label, "Pulihkan snapshot \"v1\"");
    assert!(same_content(seq(&fx), &edited));
    assert!(fx.ed.can_redo());
    let rev_after_undo = seq(&fx).revision;
    fx.ed.redo().unwrap();
    assert_eq!(seq(&fx).duration(), s(5));
    assert_eq!(seq(&fx).revision, rev_after_undo + 1);
}

#[test]
fn snapshots_survive_save_reload_and_journal_replay() {
    let mut fx = fixture();
    place(&mut fx, 0, 5);
    let snap = fx.ed.create_snapshot(fx.seq, "Locked cut", None).unwrap();
    let dir = std::env::temp_dir().join(format!("alur-snap-{}", new_id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("p.alur");
    persist::save(&path, &mut fx.ed).unwrap();

    // new edit goes to the journal only
    place(&mut fx, 5, 5);
    persist::append_journal(&path, &mut fx.ed).unwrap();

    let (mut ed2, rep) = persist::open_with_recovery(&path).unwrap();
    assert_eq!(rep.replayed, 1);
    assert_eq!(ed2.sequence(fx.seq).unwrap().duration(), s(10));
    assert_eq!(ed2.snapshots(fx.seq).len(), 1);
    assert_eq!(ed2.snapshots(fx.seq)[0].name, "Locked cut");

    ed2.restore_snapshot(snap).unwrap();
    persist::save(&path, &mut ed2).unwrap();
    let (ed3, rep) = persist::open_with_recovery(&path).unwrap();
    assert_eq!(rep.replayed, 0);
    assert!(same_content(
        ed3.sequence(fx.seq).unwrap(),
        &fx.ed.project.snapshots[&snap].sequence
    ));
    assert_eq!(ed3.snapshots(fx.seq).len(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn snapshot_validation_rejects_bad_input_and_corrupt_content() {
    let mut fx = fixture();
    place(&mut fx, 0, 5);
    assert_eq!(
        fx.ed.create_snapshot(fx.seq, "   ", None),
        Err(SnapshotError::EmptyName)
    );
    let missing = new_id();
    assert_eq!(
        fx.ed.create_snapshot(missing, "x", None),
        Err(SnapshotError::SequenceNotFound(missing))
    );
    assert_eq!(
        fx.ed.restore_snapshot(missing),
        Err(SnapshotError::SnapshotNotFound(missing))
    );
    let snap = fx.ed.create_snapshot(fx.seq, "ok", None).unwrap();
    assert_eq!(
        fx.ed.delete_snapshot(missing),
        Err(SnapshotError::SnapshotNotFound(missing))
    );
    assert_eq!(fx.ed.snapshots(fx.seq).len(), 1);

    // an edited snapshot body is refused instead of corrupting the timeline
    let bad = fx.ed.project.snapshots.get_mut(&snap).unwrap();
    bad.sequence.tracks[0].clips[0].duration = s(0);
    let before = seq(&fx).clone();
    assert!(matches!(
        fx.ed.restore_snapshot(snap),
        Err(SnapshotError::Invalid(_))
    ));
    assert_eq!(seq(&fx), &before);

    fx.ed.delete_snapshot(snap).unwrap();
    assert!(fx.ed.snapshots(fx.seq).is_empty());
    assert!(fx.ed.project.snapshots.is_empty());
}
