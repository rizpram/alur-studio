use alur_core::edit::*;
use alur_core::history::*;
use alur_core::model::*;
use alur_core::time::*;

fn f(n: i64) -> Rational {
    frames_to_time(n, Rational::int(25))
}

fn setup() -> (Editor, Id, Id, Id) {
    let mut p = Project::new("cerita");
    let a = Asset {
        id: new_id(),
        name: "cam".into(),
        path: "cam.mp4".into(),
        fingerprint: "x".into(),
        size_bytes: 1,
        container: "mp4".into(),
        streams: vec![MediaStream {
            index: 0,
            kind: StreamKind::Video,
            codec: "h264".into(),
            frame_rate: Some(Rational::int(25)),
            width: Some(1920),
            height: Some(1080),
            sample_rate: None,
            channels: None,
            duration: Rational::int(100),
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
    };
    let aid = a.id;
    p.assets.insert(aid, a);
    let mut s = Sequence::new("s", Rational::int(25), 1920, 1080, 48_000);
    s.tracks.push(Track::new("V1", StreamKind::Video));
    let (sid, v1) = (s.id, s.tracks[0].id);
    p.sequences.insert(sid, s);
    let mut ed = Editor::new(p);
    run(&mut ed, sid, vec![place(v1, aid, 0, 1000)]).unwrap();
    (ed, sid, v1, aid)
}

fn place(track_id: Id, asset_id: Id, at: i64, frames: i64) -> Command {
    Command::PlaceClips {
        clips: vec![ClipSpec {
            clip_id: new_id(),
            track_id,
            asset_id,
            kind: StreamKind::Video,
            source_in: Rational::ZERO,
        }],
        at: f(at),
        duration: f(frames),
        mode: PlaceMode::Insert,
    }
}

fn run(ed: &mut Editor, seq: Id, commands: Vec<Command>) -> Result<u64, TxError> {
    ed.commit(Transaction {
        sequence_id: seq,
        label: "t".into(),
        origin: Origin::User,
        commands,
    })
}

fn beat(at: i64, title: &str) -> Command {
    Command::AddStoryBeat {
        beat_id: new_id(),
        time: f(at),
        title: title.into(),
    }
}

fn beats(ed: &Editor, seq: Id) -> Vec<(i64, String)> {
    ed.sequence(seq)
        .unwrap()
        .story
        .iter()
        .map(|b| (time_to_frame(b.time, Rational::int(25)), b.title.clone()))
        .collect()
}

fn list(v: &[(i64, &str)]) -> Vec<(i64, String)> {
    v.iter().map(|(t, s)| (*t, s.to_string())).collect()
}

#[test]
fn story_sections_follow_ripple_edits_and_undo() {
    let (mut ed, s, v1, a) = setup();
    run(
        &mut ed,
        s,
        vec![beat(500, "Penutup"), beat(0, "Pembuka"), beat(200, "Isi")],
    )
    .unwrap();
    let start = list(&[(0, "Pembuka"), (200, "Isi"), (500, "Penutup")]);
    assert_eq!(beats(&ed, s), start);

    // inserting exactly at a section start keeps that start in place
    run(&mut ed, s, vec![place(v1, a, 200, 50)]).unwrap();
    assert_eq!(
        beats(&ed, s),
        list(&[(0, "Pembuka"), (200, "Isi"), (550, "Penutup")])
    );
    ed.undo().unwrap();
    assert_eq!(beats(&ed, s), start);

    // removing all of "Isi" drops that section, the next one takes its place
    run(
        &mut ed,
        s,
        vec![Command::RippleDelete {
            range: TimeRange::from_bounds(f(200), f(500)),
        }],
    )
    .unwrap();
    assert_eq!(beats(&ed, s), list(&[(0, "Pembuka"), (200, "Penutup")]));
    ed.undo().unwrap();

    // a cut across a boundary keeps both sections
    run(
        &mut ed,
        s,
        vec![Command::RippleDelete {
            range: TimeRange::from_bounds(f(150), f(300)),
        }],
    )
    .unwrap();
    assert_eq!(
        beats(&ed, s),
        list(&[(0, "Pembuka"), (150, "Isi"), (350, "Penutup")])
    );
}

#[test]
fn story_commands_validate_input_and_are_user_only() {
    let (mut ed, s, _, _) = setup();
    run(&mut ed, s, vec![beat(0, "  Pembuka  ")]).unwrap();
    assert_eq!(beats(&ed, s), list(&[(0, "Pembuka")]));
    let err = |r: Result<u64, TxError>| match r {
        Err(TxError::Command { source, .. }) => source,
        x => panic!("{x:?}"),
    };
    assert_eq!(
        err(run(&mut ed, s, vec![beat(0, "Lagi")])),
        EditError::StoryBeatTaken
    );
    assert_eq!(
        err(run(&mut ed, s, vec![beat(10, " ")])),
        EditError::EmptyTitle
    );
    let ghost = new_id();
    assert_eq!(
        err(run(
            &mut ed,
            s,
            vec![Command::RemoveStoryBeat { beat_id: ghost }]
        )),
        EditError::StoryBeatNotFound(ghost)
    );
    let id = ed.sequence(s).unwrap().story[0].id;
    run(
        &mut ed,
        s,
        vec![Command::RenameStoryBeat {
            beat_id: id,
            title: "Awal".into(),
        }],
    )
    .unwrap();
    assert_eq!(beats(&ed, s), list(&[(0, "Awal")]));
    run(&mut ed, s, vec![Command::RemoveStoryBeat { beat_id: id }]).unwrap();
    assert!(beats(&ed, s).is_empty());
    assert!(!beat(0, "x").allowed_for_ai());
}

#[test]
fn projects_saved_before_story_sections_still_load() {
    let (ed, s, _, _) = setup();
    let mut v = serde_json::to_value(ed.sequence(s).unwrap()).unwrap();
    v.as_object_mut().unwrap().remove("story");
    let q: Sequence = serde_json::from_value(v).unwrap();
    assert!(q.story.is_empty());
}
