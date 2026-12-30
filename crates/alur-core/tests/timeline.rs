use alur_core::edit::*;
use alur_core::history::*;
use alur_core::model::*;
use alur_core::persist;
use alur_core::proposal::*;
use alur_core::render;
use alur_core::time::*;
use std::collections::BTreeMap;

fn r(n: i64, d: i64) -> Rational {
    Rational::new(n, d)
}
fn s(n: i64) -> Rational {
    Rational::int(n)
}
fn f(n: i64) -> Rational {
    frames_to_time(n, s(25))
}

fn asset(name: &str, secs: i64) -> Asset {
    Asset {
        id: new_id(),
        name: name.into(),
        path: format!("media/{name}.mp4"),
        fingerprint: "x".into(),
        size_bytes: 1,
        container: "mp4".into(),
        streams: vec![
            MediaStream {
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
            },
            MediaStream {
                index: 1,
                kind: StreamKind::Audio,
                codec: "aac".into(),
                frame_rate: None,
                width: None,
                height: None,
                sample_rate: Some(48000),
                channels: Some(2),
                duration: s(secs),
                vfr_suspected: false,
                rotation_deg: 0,
                color: None,
                alpha: false,
            },
        ],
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
    a1: Id,
    a2: Id,
    cam_a: Id,
    cam_b: Id,
    rec: Id,
    group: Id,
}

fn tx(seq: Id, origin: Origin, commands: Vec<Command>) -> Transaction {
    Transaction {
        sequence_id: seq,
        label: "t".into(),
        origin,
        commands,
    }
}

fn fixture() -> Fx {
    let mut p = Project::new("HER IMPACT test");
    let (ca, cb, rec) = (asset("camA", 120), asset("camB", 120), asset("rec", 130));
    let (cam_a, cam_b, rec_id) = (ca.id, cb.id, rec.id);
    for a in [ca, cb, rec] {
        p.assets.insert(a.id, a);
    }
    let group = new_id();
    let mut offsets = BTreeMap::new();
    offsets.insert(cam_a, r(3, 2)); // camA started 1.5 s before master
    offsets.insert(cam_b, r(-1, 4));
    offsets.insert(rec_id, s(0));
    p.sync_groups.insert(
        group,
        SyncGroup {
            id: group,
            name: "interview".into(),
            master_audio: rec_id,
            offsets,
            confidence: BTreeMap::new(),
            checks: BTreeMap::new(),
        },
    );
    let seq = Sequence::new("main", s(25), 1920, 1080, 48000);
    let seq_id = seq.id;
    p.sequences.insert(seq.id, seq);
    let mut ed = Editor::new(p);
    let (v1, a1, a2) = (new_id(), new_id(), new_id());
    ed.commit(tx(
        seq_id,
        Origin::User,
        vec![
            Command::AddTrack {
                track_id: v1,
                name: "V1".into(),
                kind: StreamKind::Video,
            },
            Command::AddTrack {
                track_id: a1,
                name: "A1 master".into(),
                kind: StreamKind::Audio,
            },
            Command::AddTrack {
                track_id: a2,
                name: "A2".into(),
                kind: StreamKind::Audio,
            },
        ],
    ))
    .unwrap();
    Fx {
        ed,
        seq: seq_id,
        v1,
        a1,
        a2,
        cam_a,
        cam_b,
        rec: rec_id,
        group,
    }
}

/// camA picture linked with master recorder audio, 0..20 s of master time
fn place_main(fx: &mut Fx) -> (Id, Id) {
    let (vc, ac) = (new_id(), new_id());
    fx.ed
        .commit(tx(
            fx.seq,
            Origin::User,
            vec![Command::PlaceClips {
                clips: vec![
                    ClipSpec {
                        clip_id: vc,
                        track_id: fx.v1,
                        asset_id: fx.cam_a,
                        kind: StreamKind::Video,
                        source_in: r(3, 2),
                    },
                    ClipSpec {
                        clip_id: ac,
                        track_id: fx.a1,
                        asset_id: fx.rec,
                        kind: StreamKind::Audio,
                        source_in: s(0),
                    },
                ],
                at: s(0),
                duration: s(20),
                mode: PlaceMode::Overwrite,
            }],
        ))
        .unwrap();
    (vc, ac)
}

fn seq(fx: &Fx) -> &Sequence {
    fx.ed.sequence(fx.seq).unwrap()
}

#[test]
fn insert_ripples_and_undo_restores_identical_state() {
    let mut fx = fixture();
    place_main(&mut fx);
    let before = seq(&fx).clone();
    fx.ed
        .commit(tx(
            fx.seq,
            Origin::User,
            vec![Command::PlaceClips {
                clips: vec![ClipSpec {
                    clip_id: new_id(),
                    track_id: fx.v1,
                    asset_id: fx.cam_b,
                    kind: StreamKind::Video,
                    source_in: s(10),
                }],
                at: s(5),
                duration: s(2),
                mode: PlaceMode::Insert,
            }],
        ))
        .unwrap();
    let sq = seq(&fx);
    assert_eq!(sq.duration(), s(22));
    // audio track was rippled too, so A/V stays in sync after the insert
    let a = &sq.track(fx.a1).unwrap().clips;
    assert_eq!(a.len(), 2);
    assert_eq!(a[1].start, s(7));
    assert_eq!(a[1].source_in, s(5));
    let v = &sq.track(fx.v1).unwrap().clips;
    assert_eq!(v[2].start, s(7));
    assert_eq!(v[2].source_in, r(3, 2) + s(5));
    assert_eq!(v[2].link, a[1].link, "right halves stay linked");
    fx.ed.undo().unwrap();
    assert!(same_content(seq(&fx), &before));
    fx.ed.redo().unwrap();
    assert_eq!(seq(&fx).duration(), s(22));
}

#[test]
fn overwrite_replaces_only_its_track() {
    let mut fx = fixture();
    place_main(&mut fx);
    fx.ed
        .commit(tx(
            fx.seq,
            Origin::User,
            vec![Command::PlaceClips {
                clips: vec![ClipSpec {
                    clip_id: new_id(),
                    track_id: fx.v1,
                    asset_id: fx.cam_b,
                    kind: StreamKind::Video,
                    source_in: s(10),
                }],
                at: s(5),
                duration: s(2),
                mode: PlaceMode::Overwrite,
            }],
        ))
        .unwrap();
    let sq = seq(&fx);
    assert_eq!(sq.duration(), s(20));
    assert_eq!(sq.track(fx.v1).unwrap().clips.len(), 3);
    assert_eq!(sq.track(fx.a1).unwrap().clips.len(), 1);
}

#[test]
fn ripple_delete_keeps_sync_and_moves_subtitles() {
    let mut fx = fixture();
    place_main(&mut fx);
    fx.ed
        .commit(tx(
            fx.seq,
            Origin::User,
            vec![
                Command::AddSubtitle {
                    subtitle_id: new_id(),
                    range: TimeRange::new(s(1), s(2)),
                    text: "halo".into(),
                },
                Command::AddSubtitle {
                    subtitle_id: new_id(),
                    range: TimeRange::new(s(4), s(2)),
                    text: "dipotong".into(),
                },
                Command::AddSubtitle {
                    subtitle_id: new_id(),
                    range: TimeRange::new(s(12), s(2)),
                    text: "geser".into(),
                },
                Command::AddMarker {
                    marker_id: new_id(),
                    time: s(15),
                    label: "konten".into(),
                    anchor: MarkerAnchor::Content,
                },
                Command::AddMarker {
                    marker_id: new_id(),
                    time: s(15),
                    label: "absolut".into(),
                    anchor: MarkerAnchor::Absolute,
                },
            ],
        ))
        .unwrap();
    fx.ed
        .commit(tx(
            fx.seq,
            Origin::User,
            vec![Command::RippleDelete {
                range: TimeRange::new(s(5), s(4)),
            }],
        ))
        .unwrap();
    let sq = seq(&fx);
    assert_eq!(sq.duration(), s(16));
    for t in [fx.v1, fx.a1] {
        let c = &sq.track(t).unwrap().clips;
        assert_eq!(c.len(), 2);
        assert_eq!(c[1].start, s(5));
    }
    // video and audio source points still describe the same master time
    let v = &sq.track(fx.v1).unwrap().clips[1];
    let a = &sq.track(fx.a1).unwrap().clips[1];
    assert_eq!(v.source_in - r(3, 2), a.source_in);
    assert_eq!(sq.subtitles.len(), 3);
    assert_eq!(
        sq.subtitles[1].range,
        TimeRange::new(s(4), s(1)),
        "partly removed subtitle shrinks"
    );
    assert_eq!(sq.subtitles[2].range.start, s(8));
    let m: Vec<_> = sq
        .markers
        .iter()
        .map(|m| (m.label.as_str(), m.time))
        .collect();
    assert!(m.contains(&("konten", s(11))) && m.contains(&("absolut", s(15))));
}

#[test]
fn locked_track_is_respected() {
    let mut fx = fixture();
    place_main(&mut fx);
    fx.ed
        .commit(tx(
            fx.seq,
            Origin::User,
            vec![Command::SetTrackState {
                track_id: fx.a1,
                locked: Some(true),
                muted: None,
                solo: None,
            }],
        ))
        .unwrap();
    let e = fx
        .ed
        .commit(tx(
            fx.seq,
            Origin::User,
            vec![Command::RippleDelete {
                range: TimeRange::new(s(5), s(4)),
            }],
        ))
        .unwrap_err();
    assert!(matches!(
        e,
        TxError::Command {
            source: EditError::RippleWouldDesyncLockedTrack(_),
            ..
        }
    ));
    let vc = seq(&fx).track(fx.v1).unwrap().clips[0].id;
    let e = fx
        .ed
        .commit(tx(
            fx.seq,
            Origin::User,
            vec![Command::Trim {
                clip_id: vc,
                edge: Edge::Out,
                delta: s(-1),
                ripple: false,
            }],
        ))
        .unwrap_err();
    assert!(
        matches!(
            e,
            TxError::Command {
                source: EditError::TrackLocked(_),
                ..
            }
        ),
        "linked clip on locked track blocks trim"
    );
}

#[test]
fn transaction_is_atomic() {
    let mut fx = fixture();
    place_main(&mut fx);
    let before = seq(&fx).clone();
    let e = fx.ed.commit(tx(
        fx.seq,
        Origin::User,
        vec![
            Command::RippleDelete {
                range: TimeRange::new(s(1), s(1)),
            },
            Command::Blade {
                at: r(1, 50),
                track_ids: None,
            }, // half frame: invalid
        ],
    ));
    assert!(e.is_err());
    assert_eq!(seq(&fx), &before, "failed transaction leaves no trace");
}

#[test]
fn trim_validates_source_bounds_and_ripples() {
    let mut fx = fixture();
    let (vc, ac) = place_main(&mut fx);
    let e = fx.ed.commit(tx(
        fx.seq,
        Origin::User,
        vec![Command::Trim {
            clip_id: vc,
            edge: Edge::In,
            delta: s(-2),
            ripple: false,
        }],
    ));
    assert!(
        matches!(
            e,
            Err(TxError::Command {
                source: EditError::SourceOutOfRange { .. },
                ..
            })
        ),
        "{e:?}"
    );
    fx.ed
        .commit(tx(
            fx.seq,
            Origin::User,
            vec![Command::Trim {
                clip_id: vc,
                edge: Edge::In,
                delta: f(25),
                ripple: true,
            }],
        ))
        .unwrap();
    let sq = seq(&fx);
    let (v, a) = (sq.clip(vc).unwrap(), sq.clip(ac).unwrap());
    assert_eq!((v.start, v.duration, v.source_in), (s(0), s(19), r(5, 2)));
    assert_eq!((a.start, a.duration, a.source_in), (s(0), s(19), s(1)));
}

#[test]
fn select_angle_maps_source_and_keeps_master_audio() {
    let mut fx = fixture();
    let (_, ac) = place_main(&mut fx);
    fx.ed
        .commit(tx(
            fx.seq,
            Origin::User,
            vec![Command::SelectAngle {
                track_id: fx.v1,
                range: TimeRange::new(s(4), s(6)),
                sync_group: fx.group,
                angle_asset: fx.cam_b,
            }],
        ))
        .unwrap();
    let sq = seq(&fx);
    let v = &sq.track(fx.v1).unwrap().clips;
    assert_eq!(v.len(), 3);
    assert_eq!(v[1].asset_id, fx.cam_b);
    // master time 4 s -> camB time 4 - 0.25
    assert_eq!(v[1].source_in, s(4) - r(1, 4));
    assert_eq!(
        sq.clip(ac).unwrap().duration,
        s(20),
        "master audio untouched"
    );
    let plan = render::plan(sq);
    assert_eq!(plan.video.len(), 3);
    assert_eq!(
        (plan.video[1].start_frame, plan.video[1].frames),
        (100, 150)
    );
}

fn proposal(fx: &Fx, ops: Vec<Command>) -> AiProposal {
    AiProposal {
        id: new_id(),
        project_id: fx.ed.project.id,
        sequence_id: fx.seq,
        base_revision: seq(fx).revision,
        source_refs: vec![SourceRef {
            asset_id: fx.rec,
            kind: StreamKind::Audio,
            range: TimeRange::new(s(0), s(5)),
            note: Some("kutipan".into()),
        }],
        operations: ops
            .into_iter()
            .map(|c| ProposedOp {
                op_id: new_id(),
                enabled: true,
                command: c,
                rationale: None,
            })
            .collect(),
        warnings: vec![],
    }
}

#[test]
fn ai_proposals_respect_lock_revision_and_allowlist() {
    let mut fx = fixture();
    place_main(&mut fx);
    let lock = new_id();
    fx.ed
        .commit(tx(
            fx.seq,
            Origin::User,
            vec![Command::AddStoryLock {
                lock_id: lock,
                label: "pesan wajib".into(),
                range: TimeRange::new(s(8), s(4)),
            }],
        ))
        .unwrap();

    // touches the locked range -> invalid
    let p = proposal(
        &fx,
        vec![Command::RippleDelete {
            range: TimeRange::new(s(10), s(1)),
        }],
    );
    let rep = validate(&fx.ed, &p);
    assert_eq!(rep.state, ProposalState::Invalid);
    assert!(rep.errors[0].contains("pesan wajib"));
    // a user can still do it manually
    assert!(fx
        .ed
        .check(&tx(
            fx.seq,
            Origin::User,
            vec![Command::RippleDelete {
                range: TimeRange::new(s(10), s(1))
            }]
        ))
        .is_ok());

    // AI may not remove locks
    let p = proposal(&fx, vec![Command::RemoveStoryLock { lock_id: lock }]);
    assert_eq!(validate(&fx.ed, &p).state, ProposalState::Invalid);

    // source reference outside the media -> invalid
    let mut p = proposal(&fx, vec![]);
    p.source_refs[0].range = TimeRange::new(s(129), s(5));
    assert_eq!(validate(&fx.ed, &p).state, ProposalState::Invalid);

    // valid cut before the lock; lock shifts with content
    let p = proposal(
        &fx,
        vec![
            Command::RippleDelete {
                range: TimeRange::new(s(2), s(1)),
            },
            Command::RippleDelete {
                range: TimeRange::new(s(14), s(2)),
            },
        ],
    );
    let stale = p.clone();
    assert_eq!(validate(&fx.ed, &p).state, ProposalState::Ready);
    let before = seq(&fx).clone();
    apply_proposal(&mut fx.ed, &p).unwrap();
    assert_eq!(seq(&fx).locks[0].range, TimeRange::new(s(7), s(4)));
    assert_eq!(seq(&fx).duration(), s(17));
    // stale now
    assert!(matches!(
        apply_proposal(&mut fx.ed, &stale),
        Err(ApplyError::NotReady(ProposalState::Stale, _))
    ));
    // whole proposal is one undo step
    fx.ed.undo().unwrap();
    assert!(same_content(seq(&fx), &before));
    // undo bumps revision, so the old proposal is still stale
    assert_eq!(validate(&fx.ed, &stale).state, ProposalState::Stale);
}

#[test]
fn save_journal_crash_recover() {
    let dir = std::env::temp_dir().join(format!("alur-test-{}", new_id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("proj.alur");
    let mut fx = fixture();
    place_main(&mut fx);
    persist::save(&path, &mut fx.ed).unwrap();
    fx.ed
        .commit(tx(
            fx.seq,
            Origin::User,
            vec![Command::RippleDelete {
                range: TimeRange::new(s(1), s(1)),
            }],
        ))
        .unwrap();
    persist::append_journal(&path, &mut fx.ed).unwrap();
    fx.ed
        .commit(tx(
            fx.seq,
            Origin::User,
            vec![Command::RippleDelete {
                range: TimeRange::new(s(1), s(1)),
            }],
        ))
        .unwrap();
    persist::append_journal(&path, &mut fx.ed).unwrap();
    let expected = seq(&fx).clone();
    // simulate a crash in the middle of writing a third entry
    use std::io::Write;
    let mut j = std::fs::OpenOptions::new()
        .append(true)
        .open(persist::journal_path(&path))
        .unwrap();
    j.write_all(b"{\"sequence_id\":\"trunc").unwrap();
    drop(j);
    let (ed2, rep) = persist::open_with_recovery(&path).unwrap();
    assert_eq!(rep.replayed, 2);
    assert_eq!(rep.skipped_torn_lines, 1);
    assert!(same_content(ed2.sequence(fx.seq).unwrap(), &expected));

    // corrupt manifest falls back to .bak after a second save
    persist::save(&path, &mut fx.ed).unwrap();
    std::fs::write(&path, b"{ not json").unwrap();
    let (_, rep) = persist::open_with_recovery(&path).unwrap();
    assert!(rep.used_backup);

    // newer format is refused, not silently downgraded
    let mut v: serde_json::Value =
        serde_json::from_slice(&std::fs::read(dir.join("proj.alur.bak")).unwrap()).unwrap();
    v["format_version"] = 99.into();
    let newer = dir.join("newer.alur");
    std::fs::write(&newer, serde_json::to_vec(&v).unwrap()).unwrap();
    assert!(matches!(
        persist::open_with_recovery(&newer),
        Err(persist::PersistError::NewerFormat { found: 99, .. })
    ));
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn half_frame_edits_rejected() {
    let mut fx = fixture();
    place_main(&mut fx);
    let e = fx.ed.commit(tx(
        fx.seq,
        Origin::User,
        vec![Command::Blade {
            at: r(1, 50),
            track_ids: None,
        }],
    ));
    assert!(matches!(
        e,
        Err(TxError::Command {
            source: EditError::NotOnFrameBoundary(_),
            ..
        })
    ));
    let _ = fx.a2;
}

// ---------- roll / slip / slide / replace ----------

/// place_main, then cut at the given seconds; returns (video, audio) ids of
/// each piece in timeline order.
fn pieces(fx: &mut Fx, cuts: &[i64]) -> Vec<(Id, Id)> {
    place_main(fx);
    for c in cuts {
        fx.ed
            .commit(tx(
                fx.seq,
                Origin::User,
                vec![Command::Blade {
                    at: s(*c),
                    track_ids: None,
                }],
            ))
            .unwrap();
    }
    let sq = seq(fx);
    let v = &sq.tracks.iter().find(|t| t.id == fx.v1).unwrap().clips;
    let a = &sq.tracks.iter().find(|t| t.id == fx.a1).unwrap().clips;
    v.iter().zip(a.iter()).map(|(x, y)| (x.id, y.id)).collect()
}

fn span(fx: &Fx, id: Id) -> (Time, Time, Time) {
    let c = seq(fx).clip(id).unwrap();
    (c.start, c.duration, c.source_in)
}

#[test]
fn roll_moves_the_cut_on_linked_tracks_only() {
    let mut fx = fixture();
    let p = pieces(&mut fx, &[10]);
    let before = seq(&fx).duration();
    fx.ed
        .commit(tx(
            fx.seq,
            Origin::User,
            vec![Command::Roll {
                clip_id: p[0].0,
                delta: s(1),
            }],
        ))
        .unwrap();
    assert_eq!(span(&fx, p[0].0), (s(0), s(11), r(3, 2)));
    assert_eq!(span(&fx, p[1].0), (s(11), s(9), r(3, 2) + s(11)));
    // linked master audio rolled the same way, still linked
    assert_eq!(span(&fx, p[0].1), (s(0), s(11), s(0)));
    assert_eq!(span(&fx, p[1].1), (s(11), s(9), s(11)));
    assert!(seq(&fx).clip(p[1].0).unwrap().link.is_some());
    assert_eq!(seq(&fx).duration(), before);
    // rolling past the end of the next clip is refused, state unchanged
    let rev = seq(&fx).revision;
    let e = fx.ed.commit(tx(
        fx.seq,
        Origin::User,
        vec![Command::Roll {
            clip_id: p[0].0,
            delta: s(9),
        }],
    ));
    assert!(
        matches!(
            e,
            Err(TxError::Command {
                source: EditError::InvalidDuration,
                ..
            })
        ),
        "{e:?}"
    );
    assert_eq!(seq(&fx).revision, rev);
    // the last clip has nothing to roll against
    let e = fx.ed.commit(tx(
        fx.seq,
        Origin::User,
        vec![Command::Roll {
            clip_id: p[1].0,
            delta: s(1),
        }],
    ));
    assert!(
        matches!(
            e,
            Err(TxError::Command {
                source: EditError::NoAdjacentClip,
                ..
            })
        ),
        "{e:?}"
    );
    // undo gives back the cut at 10 s
    fx.ed.undo().unwrap();
    assert_eq!(span(&fx, p[1].0), (s(10), s(10), r(3, 2) + s(10)));
}

#[test]
fn slip_changes_source_only_and_respects_media_bounds() {
    let mut fx = fixture();
    let p = pieces(&mut fx, &[10]);
    fx.ed
        .commit(tx(
            fx.seq,
            Origin::User,
            vec![Command::Slip {
                clip_id: p[1].0,
                delta: s(2),
            }],
        ))
        .unwrap();
    assert_eq!(span(&fx, p[1].0), (s(10), s(10), r(3, 2) + s(12)));
    assert_eq!(span(&fx, p[1].1), (s(10), s(10), s(12)));
    // neighbours untouched
    assert_eq!(span(&fx, p[0].0), (s(0), s(10), r(3, 2)));
    let e = fx.ed.commit(tx(
        fx.seq,
        Origin::User,
        vec![Command::Slip {
            clip_id: p[0].0,
            delta: s(-2),
        }],
    ));
    assert!(
        matches!(
            e,
            Err(TxError::Command {
                source: EditError::SourceOutOfRange { .. },
                ..
            })
        ),
        "{e:?}"
    );
    let e = fx.ed.commit(tx(
        fx.seq,
        Origin::User,
        vec![Command::Slip {
            clip_id: p[0].0,
            delta: r(1, 50),
        }],
    ));
    assert!(
        matches!(
            e,
            Err(TxError::Command {
                source: EditError::NotOnFrameBoundary(_),
                ..
            })
        ),
        "{e:?}"
    );
}

#[test]
fn slide_moves_clip_and_neighbours_absorb_it() {
    let mut fx = fixture();
    let p = pieces(&mut fx, &[5, 15]);
    fx.ed
        .commit(tx(
            fx.seq,
            Origin::User,
            vec![Command::Slide {
                clip_id: p[1].0,
                delta: s(1),
            }],
        ))
        .unwrap();
    assert_eq!(span(&fx, p[0].0), (s(0), s(6), r(3, 2)));
    // the slid clip keeps its content
    assert_eq!(span(&fx, p[1].0), (s(6), s(10), r(3, 2) + s(5)));
    assert_eq!(span(&fx, p[2].0), (s(16), s(4), r(3, 2) + s(16)));
    assert_eq!(span(&fx, p[1].1), (s(6), s(10), s(5)));
    assert_eq!(seq(&fx).duration(), s(20));
    // sliding further than the next clip is long is refused
    let e = fx.ed.commit(tx(
        fx.seq,
        Origin::User,
        vec![Command::Slide {
            clip_id: p[1].0,
            delta: s(4),
        }],
    ));
    assert!(
        matches!(
            e,
            Err(TxError::Command {
                source: EditError::InvalidDuration,
                ..
            })
        ),
        "{e:?}"
    );
}

#[test]
fn slide_into_gap_and_overlap_refused() {
    let mut fx = fixture();
    let p = pieces(&mut fx, &[5, 15]);
    // open a gap: delete the middle piece without ripple
    fx.ed
        .commit(tx(
            fx.seq,
            Origin::User,
            vec![Command::DeleteClip {
                clip_id: p[1].0,
                ripple: false,
            }],
        ))
        .unwrap();
    // the last piece has no left neighbour now; it slides into the gap
    fx.ed
        .commit(tx(
            fx.seq,
            Origin::User,
            vec![Command::Slide {
                clip_id: p[2].0,
                delta: s(-5),
            }],
        ))
        .unwrap();
    assert_eq!(span(&fx, p[2].0), (s(10), s(5), r(3, 2) + s(15)));
    let e = fx.ed.commit(tx(
        fx.seq,
        Origin::User,
        vec![Command::Slide {
            clip_id: p[2].0,
            delta: s(-6),
        }],
    ));
    assert!(e.is_err(), "slide over the first piece must be refused");
}

#[test]
fn replace_swaps_picture_and_keeps_master_audio() {
    let mut fx = fixture();
    let p = pieces(&mut fx, &[10]);
    fx.ed
        .commit(tx(
            fx.seq,
            Origin::User,
            vec![Command::Replace {
                clip_id: p[1].0,
                asset_id: fx.cam_b,
                source_in: s(30),
            }],
        ))
        .unwrap();
    let sq = seq(&fx);
    let (v, a) = (sq.clip(p[1].0).unwrap(), sq.clip(p[1].1).unwrap());
    assert_eq!(
        (v.asset_id, v.start, v.duration, v.source_in),
        (fx.cam_b, s(10), s(10), s(30))
    );
    assert_eq!((a.asset_id, a.source_in), (fx.rec, s(10)));
    assert!(v.link.is_some() && v.link == a.link);
    let e = fx.ed.commit(tx(
        fx.seq,
        Origin::User,
        vec![Command::Replace {
            clip_id: p[1].0,
            asset_id: fx.cam_b,
            source_in: s(115),
        }],
    ));
    assert!(
        matches!(
            e,
            Err(TxError::Command {
                source: EditError::SourceOutOfRange { .. },
                ..
            })
        ),
        "{e:?}"
    );
}

#[test]
fn ai_roll_slide_respect_story_lock() {
    let mut fx = fixture();
    let p = pieces(&mut fx, &[5, 15]);
    fx.ed
        .commit(tx(
            fx.seq,
            Origin::User,
            vec![Command::AddStoryLock {
                lock_id: new_id(),
                label: "kutipan".into(),
                range: TimeRange::new(s(4), s(2)),
            }],
        ))
        .unwrap();
    let e = fx.ed.commit(tx(
        fx.seq,
        Origin::Ai,
        vec![Command::Roll {
            clip_id: p[0].0,
            delta: s(1),
        }],
    ));
    assert!(
        matches!(
            e,
            Err(TxError::Command {
                source: EditError::StoryLockViolation(_),
                ..
            })
        ),
        "{e:?}"
    );
    let e = fx.ed.commit(tx(
        fx.seq,
        Origin::Ai,
        vec![Command::Slide {
            clip_id: p[1].0,
            delta: s(1),
        }],
    ));
    assert!(
        matches!(
            e,
            Err(TxError::Command {
                source: EditError::StoryLockViolation(_),
                ..
            })
        ),
        "{e:?}"
    );
    // the user may still roll there
    fx.ed
        .commit(tx(
            fx.seq,
            Origin::User,
            vec![Command::Roll {
                clip_id: p[0].0,
                delta: s(1),
            }],
        ))
        .unwrap();
}

// ---------- compound / nested sequences ----------

#[test]
fn compound_clip_nests_linked_content_and_expands_back() {
    let mut fx = fixture();
    let (vc, _ac) = place_main(&mut fx);
    let cid = new_id();
    fx.ed
        .commit(tx(
            fx.seq,
            Origin::User,
            vec![Command::CompoundClip {
                clip_id: vc,
                compound_id: cid,
                name: "Bagian 1".into(),
            }],
        ))
        .unwrap();
    let sq = seq(&fx);
    assert_eq!(sq.duration(), s(20));
    let v = &sq.track(fx.v1).unwrap().clips;
    assert_eq!(v.len(), 1);
    assert_eq!(v[0].nested, Some(cid));
    assert_eq!(v[0].asset_id, cid);
    assert_eq!(v[0].link, None);
    assert_eq!(
        (v[0].start, v[0].duration, v[0].source_in),
        (s(0), s(20), s(0))
    );
    assert!(
        sq.track(fx.a1).unwrap().clips.is_empty(),
        "audio moved into the compound"
    );
    let ns = sq.nested.get(&cid).unwrap();
    assert_eq!(ns.name, "Bagian 1");
    assert_eq!(ns.tracks.len(), 2);
    assert_eq!(ns.tracks[0].clips[0].asset_id, fx.cam_a);
    assert_eq!(ns.tracks[0].clips[0].source_in, r(3, 2));
    assert_eq!(ns.tracks[1].clips[0].asset_id, fx.rec);
    // preview/export flatten sees the original media at the same place
    let plan = render::plan(sq);
    assert_eq!(plan.video.len(), 1);
    assert_eq!(plan.video[0].asset_id(), Some(fx.cam_a));
    assert_eq!(plan.video[0].layers[0].source_in, r(3, 2));
    assert_eq!(plan.video[0].frames, 500);
    assert_eq!(plan.audio.len(), 1);
    assert_eq!(plan.audio[0].asset_id, fx.rec);
    assert_eq!(plan.audio[0].start, s(0));

    // expand restores the linked pair exactly and forgets the nested sequence
    let compound_clip = v[0].id;
    fx.ed
        .commit(tx(
            fx.seq,
            Origin::User,
            vec![Command::ExpandCompound {
                clip_id: compound_clip,
            }],
        ))
        .unwrap();
    let sq = seq(&fx);
    assert!(sq.nested.is_empty());
    assert_eq!(sq.track(fx.v1).unwrap().clips.len(), 1);
    assert_eq!(sq.track(fx.a1).unwrap().clips.len(), 1);
    let rv = &sq.track(fx.v1).unwrap().clips[0];
    let ra = &sq.track(fx.a1).unwrap().clips[0];
    assert_eq!(
        (rv.start, rv.duration, rv.source_in, rv.asset_id),
        (s(0), s(20), r(3, 2), fx.cam_a)
    );
    assert_eq!(
        (ra.start, ra.duration, ra.source_in, ra.asset_id),
        (s(0), s(20), s(0), fx.rec)
    );
    assert!(
        rv.link.is_some() && rv.link == ra.link,
        "expand relinks picture and audio"
    );
    assert_ne!(rv.id, compound_clip, "expanded clips get fresh ids");

    // undo brings the compound clip back
    fx.ed.undo().unwrap();
    assert_eq!(seq(&fx).track(fx.v1).unwrap().clips.len(), 1);
    assert!(seq(&fx).nested.contains_key(&cid));
}

#[test]
fn compound_respects_track_locks_story_locks_and_ripple() {
    let mut fx = fixture();
    let (vc, _ac) = place_main(&mut fx);
    let cid = new_id();
    // locked linked track refuses the whole compound
    fx.ed
        .commit(tx(
            fx.seq,
            Origin::User,
            vec![Command::SetTrackState {
                track_id: fx.a1,
                locked: Some(true),
                muted: None,
                solo: None,
            }],
        ))
        .unwrap();
    let e = fx.ed.commit(tx(
        fx.seq,
        Origin::User,
        vec![Command::CompoundClip {
            clip_id: vc,
            compound_id: cid,
            name: "x".into(),
        }],
    ));
    assert!(
        matches!(
            e,
            Err(TxError::Command {
                source: EditError::TrackLocked(_),
                ..
            })
        ),
        "{e:?}"
    );
    fx.ed
        .commit(tx(
            fx.seq,
            Origin::User,
            vec![Command::SetTrackState {
                track_id: fx.a1,
                locked: Some(false),
                muted: None,
                solo: None,
            }],
        ))
        .unwrap();

    // AI cannot nest, and a user cannot nest across a Story Lock
    let lock = new_id();
    fx.ed
        .commit(tx(
            fx.seq,
            Origin::User,
            vec![Command::AddStoryLock {
                lock_id: lock,
                label: "naskah".into(),
                range: TimeRange::new(s(5), s(5)),
            }],
        ))
        .unwrap();
    let p = proposal(
        &fx,
        vec![Command::CompoundClip {
            clip_id: vc,
            compound_id: cid,
            name: "x".into(),
        }],
    );
    let rep = validate(&fx.ed, &p);
    assert_eq!(rep.state, ProposalState::Invalid);
    assert!(
        rep.errors[0].contains("not allowed for AI"),
        "{:?}",
        rep.errors
    );
    // Story Locks restrain AI, not the user: a user compound across one is fine
    fx.ed
        .commit(tx(
            fx.seq,
            Origin::User,
            vec![Command::RemoveStoryLock { lock_id: lock }],
        ))
        .unwrap();

    // user compound, then normal ripple/blade work on the compound clip
    fx.ed
        .commit(tx(
            fx.seq,
            Origin::User,
            vec![Command::CompoundClip {
                clip_id: vc,
                compound_id: cid,
                name: "Bagian 1".into(),
            }],
        ))
        .unwrap();
    fx.ed
        .commit(tx(
            fx.seq,
            Origin::User,
            vec![Command::Blade {
                at: s(10),
                track_ids: None,
            }],
        ))
        .unwrap();
    let sq = seq(&fx);
    let v = &sq.track(fx.v1).unwrap().clips;
    assert_eq!(v.len(), 2);
    assert_eq!((v[1].nested, v[1].source_in), (Some(cid), s(10)));
    fx.ed
        .commit(tx(
            fx.seq,
            Origin::User,
            vec![Command::RippleDelete {
                range: TimeRange::new(s(0), s(4)),
            }],
        ))
        .unwrap();
    let sq = seq(&fx);
    assert_eq!(sq.duration(), s(16));
    let v = &sq.track(fx.v1).unwrap().clips;
    assert_eq!(
        (v[0].start, v[0].duration, v[0].source_in),
        (s(0), s(6), s(4))
    );
    assert_eq!(
        (v[1].start, v[1].duration, v[1].source_in),
        (s(6), s(10), s(10)),
        "nested source is trimmed, not reset"
    );
}

#[test]
fn nesting_rejects_duplicates_and_cycles() {
    let mut fx = fixture();
    let (vc, _) = place_main(&mut fx);
    let cid = new_id();
    fx.ed
        .commit(tx(
            fx.seq,
            Origin::User,
            vec![Command::CompoundClip {
                clip_id: vc,
                compound_id: cid,
                name: "A".into(),
            }],
        ))
        .unwrap();
    // reusing a nested id is refused, nothing changes
    let rev = seq(&fx).revision;
    let other = new_id();
    fx.ed
        .commit(tx(
            fx.seq,
            Origin::User,
            vec![Command::PlaceClips {
                clips: vec![ClipSpec {
                    clip_id: other,
                    track_id: fx.v1,
                    asset_id: fx.cam_b,
                    kind: StreamKind::Video,
                    source_in: s(0),
                }],
                at: s(20),
                duration: s(5),
                mode: PlaceMode::Overwrite,
            }],
        ))
        .unwrap();
    let e = fx.ed.commit(tx(
        fx.seq,
        Origin::User,
        vec![Command::CompoundClip {
            clip_id: other,
            compound_id: cid,
            name: "dup".into(),
        }],
    ));
    assert!(
        matches!(
            e,
            Err(TxError::Command {
                source: EditError::DuplicateId(_),
                ..
            })
        ),
        "{e:?}"
    );
    assert_eq!(seq(&fx).nested.len(), 1);
    assert_eq!(seq(&fx).revision, rev + 1);

    // a hand-built cycle (nested sequence containing itself) is rejected
    let mut cyclic = seq(&fx).clone();
    let outer = *cyclic.nested.keys().next().unwrap();
    let nested_self = Clip {
        id: new_id(),
        asset_id: outer,
        kind: StreamKind::Video,
        start: Rational::ZERO,
        source_in: Rational::ZERO,
        duration: s(1),
        link: None,
        gain_db: 0.0,
        enabled: true,
        nested: Some(outer),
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
    cyclic.nested.get_mut(&outer).unwrap().tracks[0]
        .clips
        .push(nested_self);
    assert!(matches!(
        check_nesting(&cyclic),
        Err(EditError::NestingCycle(_))
    ));
    assert!(matches!(
        check_invariants(&cyclic),
        Err(EditError::NestingCycle(_))
    ));

    // missing nested sequence is reported as such
    let mut orphan = seq(&fx).clone();
    let ghost = new_id();
    let mut c = orphan.track(fx.v1).unwrap().clips[0].clone();
    c.nested = Some(ghost);
    c.asset_id = ghost;
    orphan.track_mut(fx.v1).unwrap().clips = vec![c];
    assert!(matches!(
        check_nesting(&orphan),
        Err(EditError::NestedNotFound(_))
    ));
}

#[test]
fn expand_trims_to_visible_window_and_refuses_overlap() {
    let mut fx = fixture();
    let (vc, _) = place_main(&mut fx);
    let cid = new_id();
    fx.ed
        .commit(tx(
            fx.seq,
            Origin::User,
            vec![Command::CompoundClip {
                clip_id: vc,
                compound_id: cid,
                name: "B".into(),
            }],
        ))
        .unwrap();
    let compound = seq(&fx).track(fx.v1).unwrap().clips[0].id;
    // trim 5 s off the end, then slide source in by 2 s so the visible window
    // is nested time 2..17 s
    fx.ed
        .commit(tx(
            fx.seq,
            Origin::User,
            vec![
                Command::Trim {
                    clip_id: compound,
                    edge: Edge::Out,
                    delta: s(-5),
                    ripple: false,
                },
                Command::Slip {
                    clip_id: compound,
                    delta: s(2),
                },
            ],
        ))
        .unwrap();
    fx.ed
        .commit(tx(
            fx.seq,
            Origin::User,
            vec![Command::ExpandCompound { clip_id: compound }],
        ))
        .unwrap();
    let sq = seq(&fx);
    let v = &sq.track(fx.v1).unwrap().clips[0];
    let a = &sq.track(fx.a1).unwrap().clips[0];
    assert_eq!(
        (v.start, v.duration, v.source_in),
        (s(0), s(15), r(3, 2) + s(2))
    );
    assert_eq!((a.start, a.duration, a.source_in), (s0(), s(15), s(2)));

    // expand is refused when inner clips would overlap existing material
    let (vc2, _) = place_main(&mut fx);
    let cid2 = new_id();
    fx.ed
        .commit(tx(
            fx.seq,
            Origin::User,
            vec![Command::CompoundClip {
                clip_id: vc2,
                compound_id: cid2,
                name: "C".into(),
            }],
        ))
        .unwrap();
    let compound2 = seq(&fx)
        .track(fx.v1)
        .unwrap()
        .clips
        .iter()
        .find(|c| c.nested == Some(cid2))
        .unwrap()
        .id;
    fx.ed
        .commit(tx(
            fx.seq,
            Origin::User,
            vec![Command::PlaceClips {
                clips: vec![ClipSpec {
                    clip_id: new_id(),
                    track_id: fx.a1,
                    asset_id: fx.cam_b,
                    kind: StreamKind::Audio,
                    source_in: s(0),
                }],
                at: s(0),
                duration: s(3),
                mode: PlaceMode::Overwrite,
            }],
        ))
        .unwrap();
    let e = fx.ed.commit(tx(
        fx.seq,
        Origin::User,
        vec![Command::ExpandCompound { clip_id: compound2 }],
    ));
    assert!(
        matches!(
            e,
            Err(TxError::Command {
                source: EditError::Overlap(_),
                ..
            })
        ),
        "{e:?}"
    );
    // and on a non-compound clip it is a clear error
    let e = fx.ed.commit(tx(
        fx.seq,
        Origin::User,
        vec![Command::ExpandCompound { clip_id: new_id() }],
    ));
    assert!(
        matches!(
            e,
            Err(TxError::Command {
                source: EditError::ClipNotFound(_),
                ..
            })
        ),
        "{e:?}"
    );
}

fn s0() -> Rational {
    Rational::ZERO
}

#[test]
fn multicam_switches_keep_sound_linked_and_heal_when_switched_back() {
    let mut fx = fixture();
    let (vc, ac) = (new_id(), new_id());
    let spec = |clip_id, track_id, asset_id, kind, source_in| ClipSpec {
        clip_id,
        track_id,
        asset_id,
        kind,
        source_in,
    };
    let place = Command::PlaceClips {
        clips: vec![
            spec(vc, fx.v1, fx.cam_a, StreamKind::Video, s(1) + r(3, 2)),
            spec(ac, fx.a1, fx.rec, StreamKind::Audio, s(1)),
        ],
        at: s(0),
        duration: s(20),
        mode: PlaceMode::Insert,
    };
    let mark = Command::SetMulticam {
        clip_id: vc,
        sync_group: Some(fx.group),
    };
    let angle = |fx: &Fx, cam, a, b| Command::SelectAngle {
        track_id: fx.v1,
        range: TimeRange::from_bounds(s(a), s(b)),
        sync_group: fx.group,
        angle_asset: cam,
    };
    let run = |fx: &mut Fx, c| {
        fx.ed
            .commit(tx(fx.seq, Origin::User, c))
            .map(|_| ())
    };
    run(&mut fx, vec![place, mark]).unwrap();
    let first = seq(&fx).clone();
    let c = angle(&fx, fx.cam_b, 5, 20);
    run(&mut fx, vec![c]).unwrap();
    let c = angle(&fx, fx.cam_a, 12, 20);
    run(&mut fx, vec![c]).unwrap();
    {
        let sq = seq(&fx);
        let (v, a) = (&sq.track(fx.v1).unwrap().clips, &sq.track(fx.a1).unwrap().clips);
        assert_eq!((v.len(), a.len()), (3, 3));
        for (x, y) in v.iter().zip(a) {
            assert!(x.link.is_some() && x.link == y.link && x.range() == y.range());
            assert_eq!(y.source_in, y.start + s(1), "master sound never moves");
        }
        assert_eq!(v[1].source_in, s(5) + s(1) - r(1, 4));
        let plan = render::plan(sq);
        assert!(plan.audio[1].joined_in && plan.audio[1].joined_out);
    }
    // back to one camera: the cuts disappear again
    let c = angle(&fx, fx.cam_a, 5, 12);
    run(&mut fx, vec![c]).unwrap();
    assert_eq!(seq(&fx).tracks, first.tracks);
    // a picture without a sync group cannot become multicam
    let bad = Command::SetMulticam {
        clip_id: ac,
        sync_group: Some(fx.group),
    };
    assert!(run(&mut fx, vec![bad]).is_err());
}

#[test]
fn placed_and_dissolving_pictures_keep_what_is_under_them() {
    use alur_core::look::Place;
    let mut fx = fixture();
    place_main(&mut fx);
    fn go(fx: &mut Fx, c: Command) -> bool {
        let t = tx(fx.seq, Origin::User, vec![c]);
        fx.ed.commit(t).is_ok()
    }
    let v1 = fx.v1;
    let seq = fx.ed.sequence(fx.seq).unwrap();
    let first = seq.track(v1).unwrap().clips[0].clone();
    let at = first.start + s(4);
    assert!(go(&mut fx, Command::Blade {
        at,
        track_ids: Some(vec![v1]),
    }));
    let second = fx.ed.sequence(fx.seq).unwrap().track(v1).unwrap().clips[1].id;
    // a dissolve needs a touching clip in front
    assert!(!go(&mut fx, Command::SetDissolve {
            clip_id: first.id,
            duration: s(1)
        }));
    assert!(go(&mut fx, Command::SetDissolve {
        clip_id: second,
        duration: s(1),
    }));
    let plan = render::plan(fx.ed.sequence(fx.seq).unwrap());
    let seg = plan.video.iter().find(|v| v.layers.len() == 2).unwrap();
    assert_eq!((seg.start_frame, seg.frames), (time_to_frame(at, r(25, 1)), 25));
    // the clip in front runs on past its cut
    assert_eq!(seg.layers[0].source_in, first.source_in + s(4));
    assert!((seg.layers[1].opacity(at + r(1, 2)) - 0.5).abs() < 1e-6);
    // after it, the second clip hides everything again
    let after = plan.video.iter().find(|v| v.start_frame == seg.start_frame + 25).unwrap();
    assert!(after.layers.len() == 1 && after.layers[0].covers());

    let small = Place {
        scale: 0.5,
        ..Place::default()
    };
    assert!(go(&mut fx, Command::SetClipPlace {
        clip_id: second,
        place: Some(small),
        at: None,
    }));
    let plan = render::plan(fx.ed.sequence(fx.seq).unwrap());
    assert!(plan.video.iter().any(|v| v.layers.iter().any(|l| l.places.len() == 1 && l.places[0].at(s(0)) == small)));
    assert!(!go(&mut fx, Command::SetClipPlace {
            clip_id: second,
            place: Some(Place {
                scale: 0.0,
                ..small
            }),
            at: None,
        }));
}

#[test]
fn old_projects_read_their_subtitles_and_text_reaches_the_plan() {
    let mut fx = fixture();
    let range = TimeRange::from_bounds(Rational::int(1), Rational::int(3));
    let style = |text: &str| serde_json::from_str::<Subtitle>(text).map(|s| s.style);
    let mut json = serde_json::to_value(Subtitle::still(range, "Halo".into(), TextStyle::Title)).unwrap();
    json.as_object_mut().unwrap().remove("style");
    assert_eq!(style(&json.to_string()).unwrap(), TextStyle::Caption);
    let t = Subtitle::still(range, "Judul".into(), TextStyle::Title);
    fx.ed.commit(tx(fx.seq, Origin::User, vec![Command::SetSubtitles { subtitles: vec![t] }])).unwrap();
    let plan = render::plan(fx.ed.sequence(fx.seq).unwrap());
    assert_eq!((plan.texts[0].start_frame, plan.texts[0].end_frame, plan.texts[0].style), (25, 75, TextStyle::Title));
}

#[test]
fn moves_stay_with_the_picture_through_split_and_trim() {
    use alur_core::look::*;
    let mut fx = fixture();
    place_main(&mut fx);
    fn run(fx: &mut Fx, c: Vec<Command>) -> Result<(), String> {
        let seq = fx.seq;
        fx.ed.commit(tx(seq, Origin::User, c)).map(|_| ()).map_err(|e| format!("{e:?}"))
    }
    let seq = |fx: &Fx| fx.ed.sequence(fx.seq).unwrap().clone();
    let track = seq(&fx).tracks.iter().position(|t| t.kind == StreamKind::Video && !t.clips.is_empty()).unwrap();
    let c = seq(&fx).tracks[track].clips[0].clone();
    let key = |at: Time, scale: f32| Command::SetClipPlace {
        clip_id: c.id,
        place: Some(Place { scale, ..Place::default() }),
        at: Some(at),
    };
    run(&mut fx, vec![key(c.start, 1.0), key(c.start + s(4), 3.0)]).unwrap();
    let scale = |fx: &Fx, t: Time| {
        let q = seq(fx);
        let p = render::plan(&q);
        let k = time_to_frame(t, p.frame_rate);
        let v = p.video.iter().find(|v| k >= v.start_frame && k < v.start_frame + v.frames).unwrap();
        v.layers.last().unwrap().places[0].at(t).scale
    };
    assert_eq!(scale(&fx, c.start + s(2)), 2.0);
    let soft = scale(&fx, c.start + s(1));
    assert!(soft < 1.4 && soft > 1.0, "starts softly: {soft}");
    run(&mut fx, vec![Command::Blade { track_ids: None, at: c.start + s(1) }]).unwrap();
    assert_eq!(scale(&fx, c.start + s(1)), soft);
    assert_eq!(scale(&fx, c.start + s(2)), 2.0);
    let keys = seq(&fx).tracks[track].clips[0].keys.clone();
    run(&mut fx, vec![Command::SetPlaceKeys { clip_id: c.id, keys: keys.clone(), linear: true }]).unwrap();
    assert_eq!(scale(&fx, c.start + r(1, 2)), 1.25);
    // out of order, and outside the clip
    let turned = keys.into_iter().rev().collect();
    assert!(run(&mut fx, vec![Command::SetPlaceKeys { clip_id: c.id, keys: turned, linear: true }]).is_err());
    assert!(run(&mut fx, vec![key(c.start + s(3), 1.0)]).is_err());
    // one place for the whole clip again
    run(&mut fx, vec![Command::SetClipPlace { clip_id: c.id, place: None, at: None }]).unwrap();
    assert!(seq(&fx).tracks[track].clips[0].keys.is_empty());
}

#[test]
fn chroma_key_is_per_picture_clip_and_reaches_the_render_plan() {
    use alur_core::look::ChromaKey;
    let mut fx = fixture();
    let (v, a) = place_main(&mut fx);
    let seq_id = fx.seq;
    let key = ChromaKey { color: [0, 255, 0], similarity: 0.3, smoothness: 0.2 };
    let go = |fx: &mut Fx, c: Command| fx.ed.commit(tx(seq_id, Origin::User, vec![c])).map(|_| ());
    go(&mut fx, Command::SetChromaKey { clip_id: v, key: Some(key) }).unwrap();
    let cur = seq(&fx).clone();
    assert_eq!(cur.clip(v).unwrap().chroma, Some(key));
    assert_eq!(cur.clip(a).unwrap().chroma, None, "linked sound is untouched");
    let plan = render::plan(&cur);
    let layer = plan.video[0].layers.last().unwrap();
    assert_eq!(layer.chroma, Some(key));
    assert!(!layer.covers(), "a keyed picture cannot hide what is below it");
    assert!(go(&mut fx, Command::SetChromaKey { clip_id: a, key: Some(key) }).is_err());
    assert!(go(&mut fx, Command::SetChromaKey {
        clip_id: v,
        key: Some(ChromaKey { similarity: 1.5, ..key }),
    }).is_err());
    go(&mut fx, Command::SetChromaKey { clip_id: v, key: None }).unwrap();
    assert_eq!(seq(&fx).clip(v).unwrap().chroma, None);
}

#[test]
fn a_key_stays_with_its_own_clip() {
    use alur_core::look::{ChromaKey, Grade};
    let mut fx = fixture();
    let (v, _) = place_main(&mut fx);
    let q = fx.seq;
    let go = |fx: &mut Fx, c: Vec<Command>| fx.ed.commit(tx(q, Origin::User, c)).map(|_| ()).unwrap();
    let key = Some(ChromaKey::default());
    let clips = |fx: &Fx| seq(fx).track(fx.v1).unwrap().clips.clone();
    // copying a correction neither adds nor removes a key, also on a compound
    go(&mut fx, vec![Command::Blade { track_ids: None, at: s(10) }]);
    let second = clips(&fx)[1].id;
    let look = Grade { exposure: 1.0, ..Grade::default() };
    go(&mut fx, vec![
        Command::SetChromaKey { clip_id: v, key },
        Command::SetClipGrade { clip_id: v, grade: Some(look) },
        Command::CopyAttributes { from: v, to: vec![second] },
    ]);
    assert!(clips(&fx)[1].grade.is_some() && clips(&fx)[1].chroma.is_none());
    go(&mut fx, vec![Command::CopyAttributes { from: second, to: vec![v] }]);
    assert_eq!(clips(&fx)[0].chroma, key);
    go(&mut fx, vec![Command::CompoundClip { clip_id: second, compound_id: new_id(), name: "x".into() }]);
    let compound = clips(&fx)[1].id;
    go(&mut fx, vec![Command::CopyAttributes { from: v, to: vec![compound] }]);
    assert_eq!(clips(&fx)[1].chroma, None);

    // switching a keyed part back to the first camera does not spread the key
    let mut fx = fixture();
    let (v, _) = place_main(&mut fx);
    let q = fx.seq;
    let go = |fx: &mut Fx, c: Vec<Command>| fx.ed.commit(tx(q, Origin::User, c)).map(|_| ()).unwrap();
    let angle = |fx: &Fx, cam| Command::SelectAngle {
        track_id: fx.v1,
        range: TimeRange::from_bounds(s(5), s(12)),
        sync_group: fx.group,
        angle_asset: cam,
    };
    let mark = Command::SetMulticam { clip_id: v, sync_group: Some(fx.group) };
    let to_b = angle(&fx, fx.cam_b);
    go(&mut fx, vec![mark, to_b]);
    let mid = clips(&fx)[1].id;
    let to_a = angle(&fx, fx.cam_a);
    go(&mut fx, vec![Command::SetChromaKey { clip_id: mid, key }, to_a]);
    let got: Vec<_> = clips(&fx).iter().map(|c| (c.start, c.duration, c.chroma.is_some())).collect();
    assert_eq!(got, [(s(0), s(5), false), (s(5), s(7), true), (s(12), s(8), false)]);
}

#[test]
fn projects_without_a_key_still_open() {
    let mut fx = fixture();
    let (v, _) = place_main(&mut fx);
    let mut json = serde_json::to_value(seq(&fx).clip(v).unwrap()).unwrap();
    assert!(json.as_object_mut().unwrap().remove("chroma").is_some());
    assert_eq!(serde_json::from_value::<Clip>(json).unwrap().chroma, None);
}

#[test]
fn speed_keeps_the_source_part_and_ripples_the_rest() {
    let mut fx = fixture();
    let (v, a) = place_main(&mut fx);
    let id = |fx: &Fx| fx.ed.sequence(fx.seq).unwrap().clone();
    let seq = fx.seq;
    let go = |fx: &mut Fx, c: Vec<Command>| fx.ed.commit(tx(seq, Origin::User, c)).map(|_| ());
    let whole = id(&fx).clip(v).unwrap().clone();
    go(&mut fx, vec![Command::Blade { at: whole.start + s(4), track_ids: None }]).unwrap();
    let part = id(&fx).clip(v).unwrap().source_range();
    let next = |fx: &Fx| {
        let q = fx.ed.sequence(seq).unwrap();
        let t = &q.tracks[q.find_clip(v).unwrap().0];
        (t.clips[0].clone(), t.clips[1].clone())
    };
    let old_next = next(&fx).1;
    let speed = |n: i64, d: i64| Command::SetClipSpeed { clip_id: v, speed: r(n, d), ripple: true };
    go(&mut fx, vec![speed(2, 1)]).unwrap();
    let (c, n) = next(&fx);
    assert_eq!((c.duration, c.source_range(), n.start), (s(2), part, c.end()));
    assert_eq!(n.source_range(), old_next.source_range());
    assert_eq!(id(&fx).clip(a).unwrap().duration, s(2), "linked sound follows");
    // cutting it later keeps source and picture together, first to last frame
    go(&mut fx, vec![speed(-1, 1)]).unwrap();
    let (c, n) = next(&fx);
    assert_eq!((c.duration, c.source_range(), n.start), (s(4), part, c.end()));
    let shown = |fx: &Fx, t: Time| {
        let p = render::plan(fx.ed.sequence(seq).unwrap());
        let k = time_to_frame(t, p.frame_rate);
        let g = p.video.iter().find(|g| k >= g.start_frame && k < g.start_frame + g.frames).unwrap();
        g.layers.last().unwrap().source_time(k - g.start_frame, p.frame_rate)
    };
    assert_eq!(shown(&fx, c.start), part.end() - f(1));
    assert_eq!(shown(&fx, c.end() - f(1)), part.start);
    go(&mut fx, vec![Command::Blade { at: c.start + s(1), track_ids: None }]).unwrap();
    assert_eq!(shown(&fx, c.start + s(1)), part.end() - s(1) - f(1));
    // a held picture lasts as long as the clip and makes no sound
    go(&mut fx, vec![speed(0, 1)]).unwrap();
    let c = id(&fx).clip(v).unwrap().clone();
    assert_eq!((c.duration, shown(&fx, c.start), shown(&fx, c.end() - f(1))), (s(1), part.end() - f(1), part.end() - f(1)));
    let p = render::plan(&id(&fx));
    assert!(p.audio.iter().all(|x| x.start >= c.end()));
    assert!(go(&mut fx, vec![speed(20, 1)]).is_err());
}

#[test]
fn a_ramp_keeps_picture_and_sound_together_through_cuts() {
    let mut fx = fixture();
    let (v, a) = place_main(&mut fx);
    let q = fx.seq;
    let go = |fx: &mut Fx, c: Vec<Command>| fx.ed.commit(tx(q, Origin::User, c)).map(|_| ());
    go(&mut fx, vec![Command::Blade { at: s(4), track_ids: None }]).unwrap();
    let part = seq(&fx).clip(v).unwrap().source_range();
    let ramp = |id, from: Rational, to: Rational| Command::SetClipSpeedRamp { clip_id: id, from, to, ripple: true };
    go(&mut fx, vec![ramp(v, r(1, 2), s(2))]).unwrap();
    let (c, d) = (seq(&fx).clip(v).unwrap().clone(), seq(&fx).clip(a).unwrap().clone());
    // four seconds at 125 % on average
    assert_eq!((c.duration, c.source_range()), (f(80), part));
    assert_eq!((d.duration, &d.speed_keys), (c.duration, &c.speed_keys));
    assert_eq!(c.to_source(c.start + f(40)), part.start + r(7, 5));
    let track = |fx: &Fx, id| seq(fx).track(id).unwrap().clips.clone();
    assert_eq!(track(&fx, fx.v1)[1].start, c.end(), "the rest moves along");
    let ramp_f = c.ramp();
    for k in 0..=80 {
        let t = k as f64 / 25.0;
        let exact = (c.to_source(c.start + f(k)) - c.source_in).to_f64();
        assert!((ramp_f.offset(t) - exact).abs() < 1e-7 && (ramp_f.time_at(exact) - t).abs() < 1e-6, "{k}");
    }

    let shown = |fx: &Fx| -> Vec<Rational> {
        let p = render::plan(seq(fx));
        (0..80)
            .map(|k| {
                let g = p.video.iter().find(|g| k >= g.start_frame && k < g.start_frame + g.frames).unwrap();
                g.layers[0].source_time(k - g.start_frame, p.frame_rate)
            })
            .collect()
    };
    let whole = shown(&fx);
    assert!(whole.windows(2).all(|w| w[1] > w[0]));
    for at in [20, 33, 71] {
        go(&mut fx, vec![Command::Blade { at: f(at), track_ids: None }]).unwrap();
    }
    for (x, y) in whole.iter().zip(shown(&fx)) {
        assert!((*x - y).to_f64().abs() < 1e-7, "cutting moved the picture: {x} {y}");
    }
    let p = render::plan(seq(&fx));
    assert!(p.audio[..4].iter().skip(1).all(|x| x.joined_in), "no click where a ramp is cut");

    // an edge taken off and put back
    let before = track(&fx, fx.v1)[0].clone();
    let trim = |n: i64| Command::Trim { clip_id: v, edge: Edge::In, delta: f(n), ripple: false };
    go(&mut fx, vec![trim(7)]).unwrap();
    go(&mut fx, vec![trim(-7)]).unwrap();
    assert_eq!(track(&fx, fx.v1)[0], before);

    // one speed again
    go(&mut fx, vec![Command::SetClipSpeed { clip_id: v, speed: s(1), ripple: true }]).unwrap();
    assert!(seq(&fx).clip(v).unwrap().speed_keys.is_empty() && seq(&fx).clip(a).unwrap().speed_keys.is_empty());
    assert!(go(&mut fx, vec![ramp(v, r(1, 20), s(1))]).is_err());
}

#[test]
fn a_ramp_needs_linked_clips_of_one_length_and_old_projects_have_none() {
    let mut fx = fixture();
    let (v, a) = place_main(&mut fx);
    let q = fx.seq;
    let mut json = serde_json::to_value(seq(&fx).clip(v).unwrap()).unwrap();
    assert!(json.as_object_mut().unwrap().remove("speed_keys").is_some());
    assert!(serde_json::from_value::<Clip>(json).unwrap().speed_keys.is_empty());
    let mut one = seq(&fx).clone();
    let ti = one.find_clip(a).unwrap().0;
    one.tracks[ti].clips[0].duration = s(10);
    let ramp = Command::SetClipSpeedRamp { clip_id: v, from: s(1), to: s(2), ripple: true };
    let ctx = Ctx { assets: &fx.ed.project.assets, sync_groups: &fx.ed.project.sync_groups };
    assert!(matches!(apply(&mut one, &ctx, &ramp, Origin::User), Err(EditError::LinkedLengths)));

    // cut and ramped over and over: exact fractions would overflow here
    let mut x = 7u64;
    let mut next = |n: u64| { x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (x >> 33) % n };
    for _ in 0..150 {
        let clips = seq(&fx).track(fx.v1).unwrap().clips.clone();
        let c = &clips[next(clips.len() as u64) as usize];
        let n = time_to_frame(c.duration, s(25));
        if n > 4 {
            let at = c.start + f(1 + next(n as u64 - 2) as i64);
            fx.ed.commit(tx(q, Origin::User, vec![Command::Blade { at, track_ids: None }])).unwrap();
        }
        let speed = |v: u64| Rational::new(100 + v as i64, 1000);
        let cmd = Command::SetClipSpeedRamp { clip_id: c.id, from: speed(next(3000)), to: speed(next(3000)), ripple: true };
        fx.ed.commit(tx(q, Origin::User, vec![cmd])).unwrap();
        for (p, w) in seq(&fx).track(fx.v1).unwrap().clips.iter().zip(&seq(&fx).track(fx.a1).unwrap().clips) {
            assert_eq!((p.range(), &p.speed_keys), (w.range(), &w.speed_keys));
        }
        render::plan(seq(&fx));
    }
    let mut ids: Vec<Id> = seq(&fx).tracks.iter().flat_map(|t| t.clips.iter().map(|c| c.id)).collect();
    let n = ids.len();
    ids.sort();
    ids.dedup();
    assert!(n > 50 && ids.len() == n, "every piece is its own clip");
}

#[test]
fn automatic_motion_moves_still_texts_and_titles_the_sections_in_one_step() {
    use alur_core::motion::auto;
    let mut fx = fixture();
    place_main(&mut fx);
    let range = |a, b| TimeRange::from_bounds(Rational::int(a), Rational::int(b));
    let kept = Subtitle { motion: Motion::Type, ..Subtitle::still(range(4, 6), "Dipilih sendiri".into(), TextStyle::Title) };
    let said = Subtitle::still(range(0, 2), "Halo semua".into(), TextStyle::Caption);
    let beat = |t: i64, title: &str| Command::AddStoryBeat { beat_id: new_id(), time: Rational::int(t), title: title.into() };
    fx.ed.commit(tx(fx.seq, Origin::User, vec![beat(0, "Pembuka"), beat(4, "Isi"), Command::SetSubtitles { subtitles: vec![said, kept.clone()] }])).unwrap();
    let seq = fx.ed.sequence(fx.seq).unwrap();
    let a = auto(seq, true, true);
    assert_eq!((a.moved, a.titles, a.texts.len()), (1, 1, 3));
    assert!(a.texts.iter().any(|t| t.text == "Pembuka" && t.motion == Motion::Rise && t.range == range(0, 3)));
    assert!(a.texts.contains(&kept) && a.texts.iter().any(|t| t.motion == Motion::Highlight));
    let before = seq.subtitles.clone();
    fx.ed.commit(tx(fx.seq, Origin::User, vec![Command::SetSubtitles { subtitles: a.texts }])).unwrap();
    let again = auto(fx.ed.sequence(fx.seq).unwrap(), true, true);
    assert_eq!((again.moved, again.titles), (0, 0));
    fx.ed.undo().unwrap();
    assert_eq!(fx.ed.sequence(fx.seq).unwrap().subtitles, before);
}

#[test]
fn pauses_come_out_together_and_music_plays_on() {
    let mut fx = fixture();
    place_main(&mut fx);
    let (music, before_len) = (new_id(), seq(&fx).duration());
    let clip = new_id();
    let song = *fx.ed.project.assets.keys().next().unwrap();
    fx.ed
        .commit(tx(
            fx.seq,
            Origin::User,
            vec![
                Command::AddTrack { track_id: music, name: "A3 Musik".into(), kind: StreamKind::Audio },
                Command::PlaceClips {
                    clips: vec![ClipSpec { clip_id: clip, track_id: music, asset_id: song, kind: StreamKind::Audio, source_in: s(0) }],
                    at: s(0),
                    duration: s(10),
                    mode: PlaceMode::Overwrite,
                },
                Command::SetClipFades { clip_id: clip, fade_in: s(0), fade_out: s(2) },
            ],
        ))
        .unwrap();
    let before = seq(&fx).clone();
    let ranges = vec![TimeRange::new(s(5), s(1)), TimeRange::new(s(2), s(1))];
    let cut = |ranges, steady| Command::CutRanges { ranges, steady };
    fx.ed.commit(tx(fx.seq, Origin::User, vec![cut(ranges.clone(), vec![music])])).unwrap();
    let after = seq(&fx);
    let m = &after.track(music).unwrap().clips;
    assert_eq!((m.len(), m[0].source_in, m[0].duration, m[0].fade_out), (1, s(0), s(8), s(2)));
    let spoken = after.tracks.iter().find(|t| t.id != music && !t.clips.is_empty()).unwrap();
    assert!(spoken.clips.len() >= 3, "the speech itself is cut");
    assert_eq!(after.duration(), before_len.max(s(10)) - s(2));
    fx.ed.undo().unwrap();
    assert!(same_content(seq(&fx), &before));
    // without it the music is cut like everything else
    fx.ed.commit(tx(fx.seq, Origin::User, vec![cut(ranges, vec![])])).unwrap();
    assert_eq!(seq(&fx).track(music).unwrap().clips.len(), 3);
    let overlapping = vec![TimeRange::new(s(1), s(2)), TimeRange::new(s(2), s(2))];
    assert!(fx.ed.commit(tx(fx.seq, Origin::User, vec![cut(overlapping, vec![])])).is_err());
}
