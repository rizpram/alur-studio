//! G1 engine spike: import -> metadata -> proxy -> sync -> two-camera edit
//! -> playback/seek measurements -> export -> objective verification.
//!
//! Usage:
//!   alur-spike run [--dir work] [--secs 120] [--play-secs 60] [--skip-mlt]
//!   alur-spike bench-playback <json args>    (internal, one case per process)

use alur_core::edit::*;
use alur_core::history::{Editor, Transaction};
use alur_core::model::*;
use alur_core::proposal::{apply_proposal, validate, AiProposal, ProposedOp, SourceRef};
use alur_core::render::{self, RenderPlan};
use alur_core::time::*;
use alur_media::{bench, export, fixture, probe, proxy, sync, verify};
use anyhow::{anyhow, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::process::Command as Proc;
use std::time::Instant;

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1).cloned())
}

#[derive(Serialize, Deserialize)]
struct PlayCase {
    label: String,
    paths: Vec<PathBuf>,
    start_frames: Vec<i64>,
    seconds: f64,
    width: u32,
    height: u32,
    audio: Option<(PathBuf, f64)>,
    threads: usize,
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(|s| s.as_str()) {
        Some("bench-playback") => {
            let case: PlayCase = serde_json::from_str(&args[2])?;
            let st = bench::playback(&case.paths, &case.start_frames, case.seconds, 25.0, case.width, case.height, case.audio, case.threads)?;
            println!("{}", serde_json::to_string(&st)?);
            Ok(())
        }
        Some("run") => run(&args),
        Some("sync-cases") => sync_cases(),
        // fixture only, for jobs that need media but not the whole spike
        Some("fixture") => {
            let dir = PathBuf::from(arg(&args, "--dir").unwrap_or("work/fixture".into()));
            let secs: f64 = arg(&args, "--secs").map(|s| s.parse().unwrap()).unwrap_or(30.0);
            let m = fixture::generate(&dir, secs, 20261208, fixture::default_cameras(secs, 0.0))?;
            println!("{}", serde_json::to_string_pretty(&m)?);
            Ok(())
        }
        _ => {
            eprintln!("usage: alur-spike run [--dir work] [--secs 120] [--play-secs 60] [--skip-mlt]");
            Ok(())
        }
    }
}

fn host_info() -> serde_json::Value {
    let sh = |c: &str| Proc::new("sh").arg("-c").arg(c).output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
    json!({
        "os": sh("uname -srm"),
        "distro": sh(". /etc/os-release 2>/dev/null && echo $PRETTY_NAME"),
        "cpu": sh("lscpu 2>/dev/null | grep 'Model name' | sed 's/.*: *//'"),
        "logical_cpus": std::thread::available_parallelism().map(|n| n.get()).unwrap_or(0),
        "ram": sh("free -h 2>/dev/null | awk '/Mem:/{print $2}'"),
        "gpu": sh("ls /dev/dri 2>/dev/null || echo none"),
        "ffmpeg": sh("ffmpeg -version | head -1"),
        "label": "cloud CI-style VM - NOT the Mac mini M2 8 GB or Lenovo Legion reference devices",
    })
}

fn run(args: &[String]) -> Result<()> {
    let dir = PathBuf::from(arg(args, "--dir").unwrap_or("work".into()));
    let secs: f64 = arg(args, "--secs").map(|s| s.parse().unwrap()).unwrap_or(120.0);
    let play_secs: f64 = arg(args, "--play-secs").map(|s| s.parse().unwrap()).unwrap_or(60.0);
    let skip_mlt = args.iter().any(|a| a == "--skip-mlt");
    std::fs::create_dir_all(&dir)?;
    let mut report = serde_json::Map::new();
    report.insert("host".into(), host_info());

    // ---------- fixture ----------
    let fx_dir = dir.join("fixture");
    let manifest: fixture::FixtureManifest = if fx_dir.join("fixture.json").exists() {
        serde_json::from_slice(&std::fs::read(fx_dir.join("fixture.json"))?)?
    } else {
        eprintln!("[fixture] generating {secs}s synthetic media");
        let t = Instant::now();
        let m = fixture::generate(&fx_dir, secs, 20261208, fixture::default_cameras(secs, 0.0))?;
        eprintln!("[fixture] done in {:.1}s", t.elapsed().as_secs_f64());
        m
    };
    report.insert("fixture".into(), json!({
        "master_duration_s": manifest.master_duration_s,
        "markers": manifest.marker_samples.len(),
        "speech_regions": manifest.speech.len(),
        "cameras": manifest.cameras.iter().map(|(c, _)| json!({"name": c.name, "true_offset_s": c.offset_s, "drift_ppm": c.drift_ppm, "fps": c.fps, "res": format!("{}x{}", c.width, c.height), "audio_rate": c.audio_rate, "codec": "H.264 long-GOP (B-frames) + AAC"})).collect::<Vec<_>>(),
    }));

    // ---------- import / metadata ----------
    let mut project = Project::new("G1 spike");
    let t = Instant::now();
    let mut master = probe::probe(&manifest.master_path)?;
    master.name = "recorder_master".into();
    let mut cams = vec![];
    for (spec, p) in &manifest.cameras {
        let a = probe::probe(p)?;
        cams.push((spec.clone(), a));
    }
    let probe_ms = t.elapsed().as_secs_f64() * 1e3;
    report.insert("import".into(), json!({
        "probe_ms_total": probe_ms,
        "assets": std::iter::once(&master).chain(cams.iter().map(|c| &c.1)).map(|a| json!({"name": a.name, "container": a.container, "fingerprint": a.fingerprint, "streams": a.streams})).collect::<Vec<_>>(),
    }));
    eprintln!("[import] probed {} assets in {probe_ms:.0} ms", 1 + cams.len());

    // ---------- proxies ----------
    let px_dir = dir.join("proxy");
    let mut proxy_rows = vec![];
    let cam_a_path = &manifest.cameras[0].1;
    for codec in proxy::ProxyCodec::all() {
        let r = proxy::make_proxy(cam_a_path, &px_dir, codec, 720, cams[0].0.duration_s)?;
        let total = r.frames_proxy as i64;
        let sk = bench::seek(&r.path, total, 120, 7, 640, 360)?;
        eprintln!("[proxy] {:?}: {:.1} MB/min, frames {}/{}, seek p95 {:.1} ms, exact {}/{}", codec, r.mb_per_min, r.frames_proxy, r.frames_source, sk.ms_p95, sk.exact, sk.seeks);
        proxy_rows.push(json!({"proxy": r, "seek_720p_to_gray640": sk}));
    }
    let sk_orig = bench::seek(cam_a_path, (cams[0].0.duration_s * 25.0) as i64, 60, 7, 640, 360)?;
    report.insert("proxies_camA_720p".into(), json!(proxy_rows));
    report.insert("seek_original_1080p_h264".into(), json!(sk_orig));

    // chosen proxy codec for the rest of the spike (see ADR-0001)
    let chosen = proxy::ProxyCodec::Mjpeg;
    let mut proxy_paths: HashMap<String, PathBuf> = HashMap::new();
    for (spec, _) in &manifest.cameras {
        let src = manifest.cameras.iter().find(|c| c.0.name == spec.name).unwrap().1.clone();
        let r = proxy::make_proxy(&src, &px_dir, chosen, 720, spec.duration_s)?;
        proxy_paths.insert(spec.name.clone(), r.path);
    }

    // ---------- audio sync ----------
    let t = Instant::now();
    let master_pcm = alur_media::decode::decode_audio_mono(&manifest.master_path, 48_000)?;
    let mut sync_rows = vec![];
    let group_id = new_id();
    let mut offsets = BTreeMap::new();
    let mut conf = BTreeMap::new();
    offsets.insert(master.id, Rational::ZERO);
    for (spec, a) in &cams {
        let cam_pcm = alur_media::decode::decode_audio_mono(&manifest.cameras.iter().find(|c| c.0.name == spec.name).unwrap().1, 48_000)?;
        let r = sync::find_offset(&master_pcm, &cam_pcm, 48_000, 30.0);
        let err_ms = (r.offset_s - spec.offset_s) * 1e3;
        eprintln!("[sync] {}: offset {:.5}s (true {:.5}s, err {:.3} ms) conf {:.2} drift {:.1} ppm review={}", spec.name, r.offset_s, spec.offset_s, err_ms, r.confidence, r.drift_ppm, r.needs_review);
        offsets.insert(a.id, Rational::from_f64(r.offset_s, 48_000));
        conf.insert(a.id, r.confidence);
        sync_rows.push(json!({"camera": spec.name, "estimated_offset_s": r.offset_s, "true_offset_s": spec.offset_s, "error_ms": err_ms, "error_frames_25fps": err_ms / 40.0, "result": r}));
    }
    let sync_ms = t.elapsed().as_secs_f64() * 1e3;
    report.insert("sync".into(), json!({"wall_ms": sync_ms, "cameras": sync_rows}));

    for a in std::iter::once(master.clone()).chain(cams.iter().map(|c| c.1.clone())) {
        project.assets.insert(a.id, a);
    }
    project.sync_groups.insert(group_id, SyncGroup { id: group_id, name: "interview".into(), master_audio: master.id, offsets: offsets.clone(), confidence: conf, checks: Default::default() });

    // ---------- edit via commands ----------
    let seq = Sequence::new("two-cam edit", Rational::int(25), 1920, 1080, 48_000);
    let seq_id = seq.id;
    project.sequences.insert(seq.id, seq);
    let mut ed = Editor::new(project);
    let (v1, a1, a2) = (new_id(), new_id(), new_id());
    let (cam_a, cam_b) = (cams[0].1.id, cams[1].1.id);
    let off_a = offsets[&cam_a];
    let user = |label: &str, commands: Vec<Command>| Transaction { sequence_id: seq_id, label: label.into(), origin: Origin::User, commands };
    let m0 = Rational::int(5); // master time where the edit starts
    let edit_len = Rational::int(90);
    ed.commit(user("tracks", vec![
        Command::AddTrack { track_id: v1, name: "V1".into(), kind: StreamKind::Video },
        Command::AddTrack { track_id: a1, name: "A1 recorder".into(), kind: StreamKind::Audio },
        Command::AddTrack { track_id: a2, name: "A2 camA mic".into(), kind: StreamKind::Audio },
    ])).map_err(|e| anyhow!("{e}"))?;
    let (vc, ac, a2c) = (new_id(), new_id(), new_id());
    ed.commit(user("place", vec![Command::PlaceClips {
        clips: vec![
            ClipSpec { clip_id: vc, track_id: v1, asset_id: cam_a, kind: StreamKind::Video, source_in: m0 + off_a },
            ClipSpec { clip_id: ac, track_id: a1, asset_id: master.id, kind: StreamKind::Audio, source_in: m0 },
            ClipSpec { clip_id: a2c, track_id: a2, asset_id: cam_a, kind: StreamKind::Audio, source_in: m0 + off_a },
        ],
        at: Rational::ZERO,
        duration: edit_len,
        mode: PlaceMode::Overwrite,
    }])).map_err(|e| anyhow!("{e}"))?;
    ed.commit(user("mic gain", vec![Command::SetClipGain { clip_id: a2c, gain_db: -12.0 }])).map_err(|e| anyhow!("{e}"))?;
    // angle switches every 7 s
    let mut cmds = vec![];
    let mut s = 7;
    while s + 7 <= 90 {
        cmds.push(Command::SelectAngle { track_id: v1, range: TimeRange::new(Rational::int(s), Rational::int(7)), sync_group: group_id, angle_asset: cam_b });
        s += 14;
    }
    ed.commit(user("angles", cmds)).map_err(|e| anyhow!("{e}"))?;
    // a story lock and an AI proposal that must respect it
    ed.commit(user("lock", vec![Command::AddStoryLock { lock_id: new_id(), label: "pesan wajib".into(), range: TimeRange::new(Rational::int(30), Rational::int(10)) }])).map_err(|e| anyhow!("{e}"))?;
    let seq_now = ed.sequence(seq_id).unwrap().clone();
    let mk_prop = |cmds: Vec<Command>| AiProposal {
        id: new_id(),
        project_id: ed.project.id,
        sequence_id: seq_id,
        base_revision: seq_now.revision,
        source_refs: vec![SourceRef { asset_id: master.id, kind: StreamKind::Audio, range: TimeRange::new(m0, Rational::int(10)), note: None }],
        operations: cmds.into_iter().map(|c| ProposedOp { op_id: new_id(), enabled: true, command: c, rationale: None }).collect(),
        warnings: vec![],
    };
    let bad = mk_prop(vec![Command::RippleDelete { range: TimeRange::new(Rational::int(35), Rational::int(1)) }]);
    let bad_rep = validate(&ed, &bad);
    // frame-aligned odd lengths to exercise boundaries: 51 frames and 20 frames
    let good = mk_prop(vec![
        Command::RippleDelete { range: TimeRange::new(frames_to_time(1250, Rational::int(25)), frames_to_time(51, Rational::int(25))) },
        Command::RippleDelete { range: TimeRange::new(frames_to_time(1755, Rational::int(25)), frames_to_time(20, Rational::int(25))) },
    ]);
    let good_rev = apply_proposal(&mut ed, &good).map_err(|e| anyhow!("{e}"))?;
    // a ripple trim on a single angle piece must be refused (it would push
    // other tracks into the continuous master audio) ...
    let refused_trim = ed.commit(user("trim piece", vec![Command::Trim { clip_id: vc, edge: Edge::Out, delta: Rational::int(-1), ripple: true }])).err().map(|e| e.to_string());
    // ... while removing the last second across all tracks is fine
    let dur = ed.sequence(seq_id).unwrap().duration();
    ed.commit(user("trim end", vec![Command::RippleDelete { range: TimeRange::new(dur - Rational::int(1), Rational::int(1)) }])).map_err(|e| anyhow!("{e}"))?;
    let seq_final = ed.sequence(seq_id).unwrap().clone();
    let plan = render::plan(&seq_final);
    eprintln!("[edit] revision {}, duration {}s, {} video segments, {} audio segments", seq_final.revision, seq_final.duration().to_f64(), plan.video.len(), plan.audio.len());
    report.insert("edit".into(), json!({
        "revision": seq_final.revision,
        "duration_s": seq_final.duration().to_f64(),
        "video_segments": plan.video.len(),
        "audio_segments": plan.audio.len(),
        "ai_proposal_into_lock": {"state": bad_rep.state, "errors": bad_rep.errors},
        "ai_proposal_valid_applied_revision": good_rev,
        "ripple_trim_into_continuous_audio_refused": refused_trim,
        "lock_after_edits": seq_final.locks.iter().map(|l| (l.range.start.to_f64(), l.range.end().to_f64())).collect::<Vec<_>>(),
    }));
    let proj_path = dir.join("g1.alur");
    alur_core::persist::save(&proj_path, &mut ed).map_err(|e| anyhow!("{e}"))?;

    // ---------- export from originals ----------
    let mut media: HashMap<Id, export::MediaRef> = HashMap::new();
    media.insert(master.id, export::MediaRef { path: manifest.master_path.clone(), fps: Rational::int(25) });
    for (spec, a) in &cams {
        media.insert(a.id, export::MediaRef { path: manifest.cameras.iter().find(|c| c.0.name == spec.name).unwrap().1.clone(), fps: Rational::int(spec.fps as i64) });
    }
    let out = dir.join("export_g1.mp4");
    let er = export::export(&plan, &media, &export::ExportSettings::h264_1080p(), &out)?;
    eprintln!("[export] {:.1}s wall, {:.2}x realtime", er.wall_s, er.realtime_factor);
    let ver = verify_export(&out, &plan, &manifest, &cams, &master, &offsets, a1, &seq_final)?;
    eprintln!("[verify] {}", serde_json::to_string(&ver)?);
    report.insert("export".into(), json!({"result": er, "verification": ver}));

    // ---------- MLT comparison ----------
    if !skip_mlt {
        match mlt_compare(&dir, &plan, &media, &manifest, &cams, &master, &offsets, a1, &seq_final) {
            Ok(v) => {
                report.insert("mlt_comparison".into(), v);
            }
            Err(e) => {
                report.insert("mlt_comparison".into(), json!({"error": e.to_string()}));
            }
        }
    }

    // ---------- playback ----------
    let exe = std::env::current_exe()?;
    let start_a = ((m0 + off_a).to_f64() * 25.0).floor() as i64;
    let start_b = ((m0 + offsets[&cam_b]).to_f64() * 25.0).ceil() as i64;
    let pa = |n: &str| proxy_paths[n].clone();
    let lgop = |n: &str| px_dir.join(format!("{n}.h264_lgop.720p.mp4"));
    let mut cases = vec![
        PlayCase { label: "2x proxy MJPEG 720p + recorder audio".into(), paths: vec![pa("camA"), pa("camB")], start_frames: vec![start_a, start_b], seconds: play_secs, width: 1280, height: 720, audio: Some((manifest.master_path.clone(), 5.0)), threads: 2 },
        PlayCase { label: "2x original H.264 1080p + recorder audio".into(), paths: vec![manifest.cameras[0].1.clone(), manifest.cameras[1].1.clone()], start_frames: vec![start_a, start_b], seconds: play_secs, width: 1280, height: 720, audio: Some((manifest.master_path.clone(), 5.0)), threads: 2 },
        PlayCase { label: "4x proxy MJPEG 720p -> 640x360 (multicam grid; 2 cams opened twice)".into(), paths: vec![pa("camA"), pa("camB"), pa("camA"), pa("camB")], start_frames: vec![start_a, start_b, start_a + 500, start_b + 500], seconds: play_secs, width: 640, height: 360, audio: Some((manifest.master_path.clone(), 5.0)), threads: 1 },
    ];
    if lgop("camA").exists() {
        cases.push(PlayCase { label: "1x proxy H.264 long-GOP 720p".into(), paths: vec![lgop("camA")], start_frames: vec![start_a], seconds: play_secs.min(30.0), width: 1280, height: 720, audio: None, threads: 2 });
    }
    let mut play_rows = vec![];
    for c in &cases {
        let o = Proc::new(&exe).arg("bench-playback").arg(serde_json::to_string(c)?).output()?;
        let txt = String::from_utf8_lossy(&o.stdout);
        let v: serde_json::Value = serde_json::from_str(txt.trim()).unwrap_or_else(|_| json!({"error": String::from_utf8_lossy(&o.stderr)}));
        eprintln!("[playback] {}: {}", c.label, v);
        play_rows.push(json!({"case": c.label, "stats": v}));
    }
    report.insert("playback".into(), json!(play_rows));

    let rp = dir.join("g1_report.json");
    std::fs::write(&rp, serde_json::to_vec_pretty(&serde_json::Value::Object(report))?)?;
    eprintln!("[done] report: {}", rp.display());
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn verify_export(
    out: &Path,
    plan: &RenderPlan,
    manifest: &fixture::FixtureManifest,
    cams: &[(fixture::CameraSpec, Asset)],
    master: &Asset,
    offsets: &BTreeMap<Id, Rational>,
    master_track: Id,
    seq: &Sequence,
) -> Result<serde_json::Value> {
    let fps = 25.0;
    let codes = verify::read_all_codes(out).context("read codes")?;
    let cam_id: HashMap<Id, u32> = cams.iter().map(|(s, a)| (a.id, s.id)).collect();
    let mut expected: Vec<Option<(u32, u32)>> = vec![None; plan.total_frames as usize];
    for seg in &plan.video {
        for i in 0..seg.frames {
            let k = (seg.start_frame + i) as usize;
            if let Some(l) = seg.layers.last() {
                let a = l.asset_id;
                let st = l.source_in + frames_to_time(i, Rational::int(25));
                expected[k] = Some(((st.to_f64() * fps + 1e-9).floor() as u32, cam_id[&a]));
            }
        }
    }
    let (mut exact, mut off_by_one, mut wrong, mut unreadable) = (0, 0, 0, 0);
    let mut first_errors = vec![];
    for (k, e) in expected.iter().enumerate() {
        let got = codes.get(k).cloned().flatten();
        match (e, got) {
            (Some(e), Some(g)) if *e == g => exact += 1,
            (Some(e), Some(g)) if e.1 == g.1 && (e.0 as i64 - g.0 as i64).abs() == 1 => {
                off_by_one += 1;
                if first_errors.len() < 5 {
                    first_errors.push(json!({"frame": k, "expected": e, "got": g}));
                }
            }
            (None, None) => exact += 1,
            (_, None) => unreadable += 1,
            _ => {
                wrong += 1;
                if first_errors.len() < 5 {
                    first_errors.push(json!({"frame": k, "expected": e, "got": got}));
                }
            }
        }
    }
    // audio markers
    let pcm = alur_media::decode::decode_audio_mono(out, 48_000)?;
    let detected = verify::find_markers(&pcm, 48_000);
    let master_pcm = alur_media::decode::decode_audio_mono(&manifest.master_path, 48_000)?;
    let master_detected = verify::find_markers(&master_pcm, 48_000);
    let bias: f64 = master_detected.iter().zip(&manifest.marker_samples).map(|(d, n)| (*d - *n) as f64).sum::<f64>() / manifest.marker_samples.len().max(1) as f64;
    let track = seq.track(master_track).unwrap();
    let mut audio_err = vec![];
    let mut av_err_frames = vec![];
    let mut missing = 0;
    for &m in &manifest.marker_samples {
        let mt = samples_to_time(m, 48_000);
        let Some(c) = track.clips.iter().find(|c| c.source_range().contains(mt)) else { continue };
        let seq_t = c.start + (mt - c.source_in);
        if seq_t >= seq.duration() {
            continue;
        }
        let exp = time_to_samples(seq_t, 48_000) as f64 + bias;
        match detected.iter().min_by_key(|d| ((**d as f64) - exp).abs() as i64) {
            Some(d) if ((*d as f64) - exp).abs() < 4800.0 => audio_err.push(*d as f64 - exp),
            _ => {
                missing += 1;
                continue;
            }
        }
        // A/V: which picture is on screen when the marker sounds
        let k = time_to_frame(seq_t, Rational::int(25)) as usize;
        if let Some(Some((f, cid))) = codes.get(k) {
            let (spec, a) = cams.iter().find(|(s, _)| s.id == *cid).unwrap();
            let _ = offsets.get(&a.id);
            // master time at the start of output frame k, and the master
            // interval covered by the camera frame actually shown there
            let phase = seq_t.to_f64() - k as f64 / fps;
            let want = mt.to_f64() - phase;
            let pic_start = *f as f64 / fps - spec.offset_s; // true offset
            av_err_frames.push((want - pic_start) * fps);
        }
    }
    let _ = master;
    let max_abs = |v: &[f64]| v.iter().fold(0f64, |m, x| m.max(x.abs()));
    Ok(json!({
        "frames_expected": plan.total_frames,
        "frames_in_file": codes.len(),
        "video_exact": exact,
        "video_off_by_one": off_by_one,
        "video_wrong": wrong,
        "video_unreadable": unreadable,
        "first_errors": first_errors,
        "audio_markers_checked": audio_err.len(),
        "audio_markers_missing": missing,
        "audio_marker_error_samples_max_abs": max_abs(&audio_err),
        "audio_marker_error_ms_max_abs": max_abs(&audio_err) / 48.0,
        "detector_bias_samples": bias,
        "av_marker_position_in_frame": {"min": av_err_frames.iter().cloned().fold(f64::MAX, f64::min), "max": av_err_frames.iter().cloned().fold(f64::MIN, f64::max), "note": "position (in frames) of the output frame's start inside the camera frame shown; 0 <= x < 1 is perfect, anything else is A/V error"},
    }))
}

#[allow(clippy::too_many_arguments)]
fn mlt_compare(
    dir: &Path,
    plan: &RenderPlan,
    media: &HashMap<Id, export::MediaRef>,
    manifest: &fixture::FixtureManifest,
    cams: &[(fixture::CameraSpec, Asset)],
    master: &Asset,
    offsets: &BTreeMap<Id, Rational>,
    master_track: Id,
    seq: &Sequence,
) -> Result<serde_json::Value> {
    // Same plan expressed as MLT XML: one video playlist, master audio playlist.
    let mut x = String::from("<?xml version=\"1.0\"?>\n<mlt>\n<profile width=\"1920\" height=\"1080\" frame_rate_num=\"25\" frame_rate_den=\"1\" progressive=\"1\" sample_aspect_num=\"1\" sample_aspect_den=\"1\" display_aspect_num=\"16\" display_aspect_den=\"9\" colorspace=\"709\"/>\n");
    let mut pl_v = String::from("<playlist id=\"v\">\n");
    for (i, s) in plan.video.iter().enumerate() {
        let l = s.layers.last().ok_or_else(|| anyhow!("gap not supported in comparison"))?;
        let a = l.asset_id;
        let inf = (l.source_in.to_f64() * 25.0 + 1e-9).floor() as i64;
        x += &format!("<producer id=\"p{i}\"><property name=\"resource\">{}</property><property name=\"audio_index\">-1</property></producer>\n", media[&a].path.canonicalize()?.display());
        pl_v += &format!("<entry producer=\"p{i}\" in=\"{inf}\" out=\"{}\"/>\n", inf + s.frames - 1);
    }
    pl_v += "</playlist>\n";
    let mut pl_a = String::from("<playlist id=\"a\">\n");
    for (i, s) in plan.audio.iter().filter(|s| s.track_index == seq.tracks.iter().position(|t| t.id == master_track).unwrap()).enumerate() {
        let inf = (s.source_in.to_f64() * 25.0).round() as i64;
        let n = time_to_frame(s.duration, Rational::int(25));
        x += &format!("<producer id=\"m{i}\"><property name=\"resource\">{}</property><property name=\"video_index\">-1</property></producer>\n", media[&s.asset_id].path.canonicalize()?.display());
        pl_a += &format!("<entry producer=\"m{i}\" in=\"{inf}\" out=\"{}\"/>\n", inf + n - 1);
    }
    pl_a += "</playlist>\n";
    x += &pl_v;
    x += &pl_a;
    x += "<tractor id=\"t\"><multitrack><track producer=\"v\"/><track producer=\"a\" hide=\"video\"/></multitrack><transition mlt_service=\"mix\" a_track=\"0\" b_track=\"1\" always_active=\"1\" sum=\"1\"/></tractor>\n</mlt>\n";
    let xml = dir.join("g1_compare.mlt");
    std::fs::write(&xml, &x)?;
    let out = dir.join("export_mlt.mp4");
    let t = Instant::now();
    let st = Proc::new("melt").arg(&xml).args(["-quiet", "-consumer"]).arg(format!("avformat:{}", out.display()))
        .args(["vcodec=libx264", "preset=veryfast", "crf=18", "acodec=aac", "ab=192k", "frequency=48000", "real_time=-2"])
        .status()?;
    if !st.success() {
        return Err(anyhow!("melt failed"));
    }
    let wall = t.elapsed().as_secs_f64();
    let v = verify_export(&out, plan, manifest, cams, master, offsets, master_track, seq)?;
    eprintln!("[mlt] {wall:.1}s; {}", serde_json::to_string(&v)?);
    Ok(json!({"melt": "7.22.0 (Ubuntu package)", "wall_s": wall, "verification": v, "note": "MLT entry in/out are whole frames, so sub-frame camera offsets are rounded"}))
}

/// Audio-only sync robustness cases (no video encode needed).
fn sync_cases() -> Result<()> {
    let secs = 600.0;
    let (master, _, _) = fixture::master_signal(secs, 99);
    let mut rows = vec![];
    let cases: Vec<(&str, f64, f64, f64, f32)> = vec![
        // name, offset, drift ppm, camera duration, noise
        ("baseline", 3.217, 0.0, 590.0, 0.01),
        ("drift +50 ppm", 3.217, 50.0, 590.0, 0.01),
        ("drift -200 ppm", -1.003, -200.0, 590.0, 0.01),
        ("noisy room (noise 0.15)", 3.217, 0.0, 590.0, 0.15),
        ("very noisy (noise 0.5)", 3.217, 0.0, 590.0, 0.5),
        ("short partial overlap (40 s)", -300.0, 0.0, 40.0, 0.01),
    ];
    for (name, off, drift, dur, noise) in cases {
        let spec = fixture::CameraSpec { id: 9, name: name.into(), offset_s: off, drift_ppm: drift, duration_s: dur, fps: 25, width: 0, height: 0, audio_rate: 48_000, luma: 0, tint: (0, 0) };
        let st = fixture::camera_audio_with_noise(&master, &spec, 5, noise);
        let mono: Vec<f32> = st.chunks(2).map(|c| c[0]).collect();
        let t = Instant::now();
        let r = sync::find_offset(&master, &mono, 48_000, 320.0);
        // the offset at master time 0 with drift is off*(1+d); report error at the window centre
        let err_ms = (r.offset_s - off) * 1e3;
        eprintln!("[sync-case] {name}: est {:.5} true {off:.5} err {err_ms:.3} ms conf {:.2} psr {:.2} drift_est {:.1} ppm review {}", r.offset_s, r.confidence, r.peak_to_sidelobe, r.drift_ppm, r.needs_review);
        rows.push(json!({"case": name, "true_offset_s": off, "true_drift_ppm": drift, "noise": noise, "wall_ms": t.elapsed().as_secs_f64()*1e3, "error_ms": err_ms, "result": r}));
    }
    println!("{}", serde_json::to_string_pretty(&rows)?);
    Ok(())
}
