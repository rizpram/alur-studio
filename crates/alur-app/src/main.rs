//! Alur Studio desktop shell. The UI is a thin view: every edit is
//! a core `Command` committed through `Editor`, frames come from the media
//! engine. With a GPU surface (macOS, Windows) frames are drawn natively by
//! `viewer`; otherwise they go to a canvas over the `alur://` protocol.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use alur_core::edit::{ClipSpec, Command, Edge, Origin, PlaceMode};
use alur_core::history::{Editor, Transaction};
use alur_core::model::*;
use alur_core::persist;
use alur_core::render;
use alur_core::time::{frames_to_time, time_to_frame, Rational, TimeRange};
use alur_media::preview::{Preview, PreviewSource};
use alur_media::{probe, proxy, visuals};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{Emitter, Manager, State};

mod audio;
mod auto_edit;
mod connections;
mod deliver;
mod media_files;
mod messages;
mod screens;
mod shape;
mod viewer;
use audio::AudioOut;
use viewer::NativeViewer;

/// Canvas fallback: frames cross into the webview, so keep them small
/// (see ADR-0002 handoff numbers).
const PREVIEW_SHORT: u32 = 360;
/// Native surface: decode at proxy resolution. Both count the short side;
/// the long one follows the shape of the sequence.
const NATIVE_SHORT: u32 = 720;

struct Session {
    editor: Editor,
    path: PathBuf,
    seq: Id,
    dirty: bool,
    last_save: Instant,
    last_save_error: Option<String>,
}

#[derive(Clone, Serialize)]
struct Job {
    asset_id: Id,
    name: String,
    state: &'static str, // queued | running | completed | failed
    progress: f64,
    error: Option<String>,
}

#[derive(Default)]
struct AppState {
    booted: AtomicBool,
    session: Mutex<Option<Session>>,
    preview: Mutex<Option<Preview>>,
    /// small program pictures for scopes and reframing
    small: Mutex<Option<Preview>>,
    /// small pictures of single cameras
    angles: Mutex<Option<Preview>>,
    loudness: Mutex<Option<screens::Measured>>,
    /// LUT files beside the project, with the reason when one is unreadable
    luts: Mutex<Vec<(String, Option<String>)>>,
    exports: Mutex<deliver::Queue>,
    transcribing: Mutex<Option<connections::Task>>,
    draft: Mutex<Option<Command>>,
    jobs: Mutex<Vec<Job>>,
    metrics: Mutex<Vec<Value>>,
    viewer: Mutex<Option<NativeViewer>>,
    viewer_error: Mutex<Option<String>>,
    audio: Mutex<Option<AudioOut>>,
    audio_error: Mutex<Option<String>>,
    /// preview from the original files instead of proxies
    original: AtomicBool,
    /// asks a running search or archive to stop
    stop_work: AtomicBool,
    /// one proxy at a time: several encoders at once starve playback and
    /// memory on the 8 GB reference Mac
    proxy_turn: Mutex<()>,
    /// timeline pictures by (asset, source frame), RGBA THUMB_W x THUMB_H
    thumbs: Mutex<HashMap<(Id, i64), Arc<Vec<u8>>>>,
    peaks: Mutex<HashMap<Id, Arc<Vec<u8>>>>,
    /// last viewer_rect call as received from the page (diagnostics)
    last_rect_call: Mutex<Option<Value>>,
}

impl AppState {
    fn native(&self) -> bool {
        self.viewer.lock().unwrap().is_some()
    }
}

type S<'a> = State<'a, Arc<AppState>>;

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

fn cache_dir(p: &Path) -> PathBuf {
    p.parent()
        .unwrap_or(Path::new("."))
        .join("cache")
        .join("proxy")
}

/// Audio comes from the original file (proxies carry no audio).
fn audio_source(st: &AppState, a: &Asset) {
    if a.stream(StreamKind::Audio).is_some() {
        if let Some(out) = st.audio.lock().unwrap().as_ref() {
            out.set_source(a.id, PathBuf::from(&a.path));
        }
    }
}

fn preview_source(st: &AppState, a: &Asset) -> Option<PreviewSource> {
    let v = a.stream(StreamKind::Video)?;
    let proxy = a.proxies.first().map(|p| PathBuf::from(&p.path));
    let own = PathBuf::from(&a.path);
    let path = match proxy {
        Some(p) if !st.original.load(Ordering::SeqCst) || !own.exists() => p,
        _ => own,
    };
    Some(PreviewSource {
        path,
        fps: v.frame_rate.unwrap_or(Rational::int(25)),
    })
}

/// (Re)connect preview picture and sound to the files of one asset.
fn use_sources(st: &AppState, a: &Asset) {
    audio_source(st, a);
    for slot in [&st.preview, &st.small, &st.angles] {
        if let Some(src) = preview_source(st, a) {
            if let Some(pv) = slot.lock().unwrap().as_mut() {
                pv.set_source(a.id, src);
            }
        }
    }
}

fn is_offline(a: &Asset) -> bool {
    a.offline || !Path::new(&a.path).exists()
}

/// Everything the timeline draws for one clip. A compound clip takes its
/// picture from the first video inside it.
fn clip_json(p: &Project, seq: &Sequence, c: &Clip) -> Value {
    let fps = seq.frame_rate;
    let nested = c.nested.and_then(|n| seq.nested.get(&n));
    let asset = p.assets.get(&c.asset_id);
    let inner: Vec<&Clip> = nested
        .map(|n| n.tracks.iter().flat_map(|t| t.clips.iter()).collect())
        .unwrap_or_default();
    let thumb = match nested {
        None => (c.kind == StreamKind::Video).then_some((c.asset_id, c.source_in)),
        Some(_) => inner
            .iter()
            .find(|x| x.kind == StreamKind::Video && x.nested.is_none())
            .map(|x| (x.asset_id, x.source_in)),
    };
    let offline = match nested {
        None => asset.is_some_and(is_offline),
        Some(_) => inner
            .iter()
            .any(|x| p.assets.get(&x.asset_id).is_some_and(is_offline)),
    };
    json!({
        "id": c.id,
        "asset_id": c.asset_id,
        "name": nested.map(|n| n.name.clone()).or_else(|| asset.map(|a| a.name.clone())).unwrap_or_default(),
        "start": time_to_frame(c.start, fps),
        "frames": time_to_frame(c.duration, fps),
        "source_in": time_to_frame(c.source_in, fps),
        "gain_db": c.gain_db,
        "fade_in": time_to_frame(c.fade_in, fps),
        "fade_out": time_to_frame(c.fade_out, fps),
        "grade": c.grade,
        "place": c.place,
        "framing": c.framing,
        "chroma": c.chroma,
        "speed": if c.speed_keys.is_empty() { c.speed.to_f64() } else { c.source_range().duration.to_f64() / c.duration.to_f64() },
        // points of a speed ramp: frames from the start of the clip, speed
        "ramp": c.speed_keys.iter().map(|k| (k.time.to_f64() * fps.to_f64(), k.speed.to_f64())).collect::<Vec<_>>(),
        "keys": c.keys.iter().map(|k| json!({ "at": time_to_frame(c.start + k.time, fps), "place": k.place })).collect::<Vec<_>>(),
        "keys_linear": c.keys_linear,
        "dissolve": time_to_frame(c.dissolve, fps),
        "multicam": c.multicam.and_then(|g| p.sync_groups.get(&g)).map(|g| json!({
            "group": g.id,
            "master_in": (c.source_in - g.offsets.get(&c.asset_id).copied().unwrap_or(Rational::ZERO)).to_f64(),
        })),
        "link": c.link,
        "linked": c.link.is_some(),
        "compound": nested.map(|_| inner.len()),
        "offline": offline,
        "thumb": thumb.map(|(a, t)| json!({ "asset": a, "frame": time_to_frame(t, fps) })),
    })
}

/// The state for the page. The answer to a command and the state sent by a
/// job behind it can arrive in either order; the page keeps the later one.
fn snapshot(st: &AppState) -> Value {
    static ORDER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let order = ORDER.fetch_add(1, Ordering::SeqCst);
    let mut v = read_state(st);
    v["order"] = json!(order);
    v
}

fn read_state(st: &AppState) -> Value {
    let g = st.session.lock().unwrap();
    let jobs = st.jobs.lock().unwrap().clone();
    let Some(s) = g.as_ref() else {
        return json!({ "open": false });
    };
    let seq = s.editor.sequence(s.seq).unwrap();
    let fps = seq.frame_rate;
    let mut sorted: Vec<&Asset> = s.editor.project.assets.values().collect();
    sorted.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then(a.id.cmp(&b.id))
    });
    let assets: Vec<Value> = sorted
        .into_iter()
        .map(|a| {
            let job = jobs.iter().find(|j| j.asset_id == a.id);
            json!({
                "id": a.id, "name": a.name,
                "duration_frames": a.duration(StreamKind::Video).or(a.duration(StreamKind::Audio)).map(|d| time_to_frame(d, fps)).unwrap_or(0),
                "size": a.stream(StreamKind::Video).map(|v| v.shown_size()),
                "has_video": a.stream(StreamKind::Video).is_some(),
                "alpha": a.see_through(),
                "has_audio": a.stream(StreamKind::Audio).is_some(),
                "video": a.stream(StreamKind::Video).map(|v| { let (w, h) = v.shown_size(); format!("{} {w}x{h}", v.codec) }),
                "offline": is_offline(a),
                "path": a.path,
                "bin": a.bin,
                "favorite": a.favorite,
                "transcript": a.transcript.len(),
                "file": media_files::file_name(&a.path),
                "proxy": if !a.proxies.is_empty() { json!({"state": "completed", "progress": 1.0}) } else { job.map(|j| json!({"state": j.state, "progress": j.progress, "error": j.error})).unwrap_or(json!({"state": "none"})) },
            })
        })
        .collect();
    let tracks: Vec<Value> = seq
        .tracks
        .iter()
        .map(|t| {
            json!({
                "id": t.id, "name": t.name, "kind": t.kind, "locked": t.locked, "muted": t.muted,
                "solo": t.solo,
                "gain_db": t.gain_db, "pan": t.pan, "fx": t.fx,
                "clips": t.clips.iter().map(|c| clip_json(&s.editor.project, seq, c)).collect::<Vec<_>>(),
            })
        })
        .collect();
    let snaps: Vec<Value> = s
        .editor
        .snapshots(s.seq)
        .into_iter()
        .map(|n| {
            json!({
                "id": n.id, "name": n.name, "note": n.note,
                "created_unix": n.created_unix, "revision": n.revision,
            })
        })
        .collect();
    let mut v = json!({
        "open": true,
        "project": s.editor.project.name,
        "path": s.path,
        "fps": [fps.num(), fps.den()],
        "revision": seq.revision,
        "duration_frames": time_to_frame(seq.duration(), fps),
        "can_undo": s.editor.can_undo(),
        "can_redo": s.editor.can_redo(),
        "saved": !s.dirty,
        "save_error": s.last_save_error,
        "assets": assets,
        "tracks": tracks,
        "snapshots": snaps,
        "preview_original": st.original.load(Ordering::SeqCst),
        "sequence": seq.name,
        "size": [seq.width, seq.height],
        "story": seq.story.iter().map(|b| json!({ "id": b.id, "title": b.title, "start": time_to_frame(b.time, fps) })).collect::<Vec<_>>(),
        "locks": seq.locks.iter().map(|l| json!({ "id": l.id, "label": l.label, "start": time_to_frame(l.range.start, fps), "end": time_to_frame(l.range.end(), fps) })).collect::<Vec<_>>(),
        "subtitles": seq.subtitles.iter().map(|t| json!({ "id": t.id, "text": t.text, "style": t.style, "motion": t.motion, "accent": t.accent, "start": time_to_frame(t.range.start, fps), "end": time_to_frame(t.range.end(), fps) })).collect::<Vec<_>>(),
    });
    screens::extend(st, s, seq, &mut v);
    shape::extend(s, seq, &mut v);
    v
}

/// The timeline as it should look and sound right now: the saved edit plus
/// a control that is still being dragged.
fn planned(st: &AppState, s: &Session) -> render::RenderPlan {
    let seq = s.editor.sequence(s.seq).unwrap();
    let draft = st.draft.lock().unwrap();
    if let Some(cmd) = draft.as_ref() {
        let mut copy = seq.clone();
        let ctx = alur_core::edit::Ctx {
            assets: &s.editor.project.assets,
            sync_groups: &s.editor.project.sync_groups,
        };
        if alur_core::edit::apply(&mut copy, &ctx, cmd, Origin::User).is_ok() {
            return render::plan_in(&copy, &s.editor.project.assets);
        }
    }
    render::plan_in(seq, &s.editor.project.assets)
}

fn play_plan(st: &AppState) {
    let playing = {
        let a = st.audio.lock().unwrap();
        a.as_ref().is_some_and(|a| a.position().1)
    };
    // never hold the audio lock while taking the session lock
    if let Some(plan) = playing.then(|| current_plan(st)).flatten() {
        if let Some(a) = st.audio.lock().unwrap().as_ref() {
            a.update(plan);
        }
    }
}

/// Show and play a setting while its control moves; committing or passing
/// null drops it. Only settings, never edits that move material.
#[tauri::command]
fn set_draft(st: S, command: Option<Command>) -> Result<(), String> {
    if let Some(c) = &command {
        if !matches!(
            c,
            Command::SetClipGrade { .. }
                | Command::SetTrackMix { .. }
                | Command::SetMaster { .. }
                | Command::SetClipGain { .. }
                | Command::SetClipPlace { .. }
                | Command::SetClipFraming { .. }
        ) {
            return Err("Perubahan ini tidak bisa dicoba dulu.".into());
        }
    }
    *st.draft.lock().unwrap() = command;
    play_plan(&st);
    Ok(())
}

fn current_plan(st: &AppState) -> Option<render::RenderPlan> {
    let g = st.session.lock().unwrap();
    let s = g.as_ref()?;
    Some(planned(st, s))
}

fn notify(app: &tauri::AppHandle) {
    let st: S = app.state();
    let _ = app.emit("state", snapshot(&st));
    play_plan(&st);
}

/// Commit, journal, and mark dirty. Errors come back as readable text.
fn commit(app: &tauri::AppHandle, label: &str, commands: Vec<Command>) -> Result<Value, String> {
    commit_to(app, None, label, commands)
}

/// `commit` on a sequence that need not be the open one.
fn commit_to(app: &tauri::AppHandle, sequence: Option<Id>, label: &str, commands: Vec<Command>) -> Result<Value, String> {
    let st: S = app.state();
    *st.draft.lock().unwrap() = None;
    {
        let mut g = st.session.lock().unwrap();
        let s = g.as_mut().ok_or("Tidak ada proyek yang terbuka")?;
        let tx = Transaction {
            sequence_id: sequence.unwrap_or(s.seq),
            label: label.into(),
            origin: Origin::User,
            commands,
        };
        s.editor.commit(tx).map_err(messages::tx)?;
        s.dirty = true;
        if let Err(e) = persist::append_journal(&s.path, &mut s.editor) {
            s.last_save_error = Some(format!("Jurnal gagal ditulis: {e}"));
        }
    }
    notify(app);
    Ok(snapshot(&st))
}

fn install_session(st: &AppState, mut editor: Editor, path: PathBuf) -> Result<(), String> {
    connections::stop(st);
    let moved = media_files::settle_paths(&mut editor.project, &path);
    let p = &editor.project;
    let seq = p
        .open_sequence
        .filter(|id| p.sequences.contains_key(id))
        .or_else(|| p.sequences.keys().next().copied())
        .ok_or("Proyek tidak punya sequence")?;
    *st.preview.lock().unwrap() = Some(if st.native() {
        Preview::following(NATIVE_SHORT)
    } else {
        Preview::following(PREVIEW_SHORT)
    });
    let mut small = Preview::following(screens::SMALL.1);
    small.text = false; // scopes measure the picture; exports lay text out per ratio
    *st.small.lock().unwrap() = Some(small);
    *st.angles.lock().unwrap() = Some(Preview::new(screens::SMALL.0, screens::SMALL.1));
    for slot in [&st.preview, &st.small] {
        if let Some(p) = slot.lock().unwrap().as_mut() {
            p.grader.lut_dir = screens::lut_dir(&path);
        }
    }
    screens::scan_luts(st, &path);
    *st.loudness.lock().unwrap() = None;
    for a in editor.project.assets.values() {
        use_sources(st, a);
    }
    st.thumbs.lock().unwrap().clear();
    st.peaks.lock().unwrap().clear();
    st.jobs.lock().unwrap().clear();
    *st.session.lock().unwrap() = Some(Session {
        editor,
        path,
        seq,
        dirty: moved,
        last_save: Instant::now(),
        last_save_error: None,
    });
    Ok(())
}

#[tauri::command]
fn create_project(
    app: tauri::AppHandle,
    st: S,
    folder: String,
    name: String,
    size: Option<(u32, u32)>,
) -> Result<Value, String> {
    let (width, height) = shape::checked(size.unwrap_or((1920, 1080)))?;
    let name = name.trim();
    if name.is_empty() {
        return Err("Nama proyek belum diisi".into());
    }
    let safe: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == ' ' || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let dir = PathBuf::from(folder).join(&safe);
    std::fs::create_dir_all(&dir).map_err(err)?;
    let path = dir.join(format!("{safe}.alur"));
    if path.exists() {
        return Err(format!(
            "Proyek {} sudah ada di folder ini. Pakai Buka proyek.",
            path.display()
        ));
    }
    let mut p = Project::new(name);
    let mut seq = Sequence::new("Sequence 1", Rational::int(25), width, height, 48_000);
    seq.fit = shape::usual_fit((width, height));
    // name, then the role the UI shows next to it
    for (name, kind) in [
        ("V1 Kamera", StreamKind::Video),
        ("V2 B-roll", StreamKind::Video),
        ("A1 Dialog", StreamKind::Audio),
        ("A2 Suasana", StreamKind::Audio),
        ("A3 Musik", StreamKind::Audio),
    ] {
        seq.tracks.push(Track::new(name, kind));
    }
    p.sequences.insert(seq.id, seq);
    let mut ed = Editor::new(p);
    persist::save(&path, &mut ed).map_err(err)?;
    install_session(&st, ed, path)?;
    notify(&app);
    Ok(snapshot(&st))
}

#[tauri::command]
fn open_project(app: tauri::AppHandle, st: S, path: String) -> Result<Value, String> {
    let path = PathBuf::from(path);
    let (ed, rep) = persist::open_with_recovery(&path).map_err(err)?;
    install_session(&st, ed, path)?;
    queue_missing_proxies(&app);
    notify(&app);
    let mut v = snapshot(&st);
    v["recovery"] = json!({ "replayed": rep.replayed, "skipped": rep.skipped_torn_lines, "failed": rep.failed, "used_backup": rep.used_backup });
    Ok(v)
}

#[tauri::command]
fn get_state(st: S) -> Value {
    snapshot(&st)
}

#[tauri::command]
fn import_media(app: tauri::AppHandle, st: S, paths: Vec<String>) -> Result<Value, String> {
    let mut errors = vec![];
    for p in paths {
        let pb = PathBuf::from(&p);
        let asset = match probe::probe(&pb) {
            Ok(a) => a,
            Err(e) => {
                errors.push(
                    json!({"path": p, "error": format!("Tidak bisa dibaca sebagai media: {e}")}),
                );
                continue;
            }
        };
        if asset.streams.is_empty() {
            errors
                .push(json!({"path": p, "error": "File ini tidak berisi stream video atau audio"}));
            continue;
        }
        let id = asset.id;
        {
            let mut g = st.session.lock().unwrap();
            let s = g.as_mut().ok_or("Tidak ada proyek yang terbuka")?;
            use_sources(&st, &asset);
            s.editor.project.assets.insert(id, asset);
            s.dirty = true;
        }
    }
    queue_missing_proxies(&app);
    save_now(&app);
    notify(&app);
    let mut v = snapshot(&st);
    v["import_errors"] = json!(errors);
    Ok(v)
}

fn set_job(app: &tauri::AppHandle, id: Id, f: impl FnOnce(&mut Job)) {
    let st: S = app.state();
    let mut jobs = st.jobs.lock().unwrap();
    if let Some(j) = jobs.iter_mut().find(|j| j.asset_id == id) {
        f(j);
    }
}

/// Start proxies for every reachable video that has none and is not
/// already being worked on.
fn queue_missing_proxies(app: &tauri::AppHandle) {
    let st: S = app.state();
    let todo: Vec<Asset> = {
        let g = st.session.lock().unwrap();
        let Some(s) = g.as_ref() else { return };
        let jobs = st.jobs.lock().unwrap();
        let assets = s.editor.project.assets.values();
        assets
            .filter(|a| a.stream(StreamKind::Video).is_some() && a.proxies.is_empty())
            // proxies have no transparency
            .filter(|a| !a.see_through())
            .filter(|a| !is_offline(a) && !jobs.iter().any(|j| j.asset_id == a.id))
            .cloned()
            .collect()
    };
    for a in todo {
        queue_proxy(app, &a);
    }
}

fn queue_proxy(app: &tauri::AppHandle, a: &Asset) {
    let st: S = app.state();
    let project = match st.session.lock().unwrap().as_ref() {
        Some(s) => s.path.clone(),
        None => return,
    };
    {
        let mut jobs = st.jobs.lock().unwrap();
        jobs.retain(|j| j.asset_id != a.id);
        jobs.push(Job {
            asset_id: a.id,
            name: a.name.clone(),
            state: "queued",
            progress: 0.0,
            error: None,
        });
    }
    let dur = a
        .duration(StreamKind::Video)
        .map(|d| d.to_f64())
        .unwrap_or(0.0);
    let out = media_files::proxy_dir(&project, a);
    spawn_proxy(app.clone(), a.id, PathBuf::from(&a.path), out, dur);
}

fn spawn_proxy(app: tauri::AppHandle, id: Id, src: PathBuf, out_dir: PathBuf, dur: f64) {
    std::thread::spawn(move || {
        let turn_state: S = app.state();
        let _turn = turn_state
            .proxy_turn
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let wanted = {
            let g = turn_state.session.lock().unwrap();
            g.as_ref()
                .is_some_and(|s| s.editor.project.assets.contains_key(&id))
        };
        if !wanted {
            return; // another project was opened while this one waited
        }
        set_job(&app, id, |j| j.state = "running");
        notify(&app);
        let mut last = Instant::now();
        let res = proxy::make_proxy_with_progress(
            &src,
            &out_dir,
            proxy::ProxyCodec::Mjpeg,
            720,
            dur,
            |p| {
                set_job(&app, id, |j| j.progress = p);
                if last.elapsed() > Duration::from_millis(250) {
                    last = Instant::now();
                    notify(&app);
                }
            },
        );
        let st: S = app.state();
        match res {
            Ok(r) if r.frames_proxy == r.frames_source => {
                let fp = {
                    let mut g = st.session.lock().unwrap();
                    g.as_mut().and_then(|s| {
                        let a = s.editor.project.assets.get_mut(&id)?;
                        a.proxies = vec![ProxyVariant {
                            path: r.path.to_string_lossy().replace('\\', "/"),
                            codec: "mjpeg".into(),
                            width: 0,
                            height: 720,
                            source_fingerprint: a.fingerprint.clone(),
                        }];
                        s.dirty = true;
                        Some(a.clone())
                    })
                };
                if let Some(a) = fp {
                    use_sources(&st, &a);
                }
                set_job(&app, id, |j| {
                    j.state = "completed";
                    j.progress = 1.0
                });
            }
            Ok(r) => {
                set_job(&app, id, |j| {
                    j.state = "failed";
                    j.error = Some(format!("Jumlah frame proxy ({}) berbeda dari sumber ({}). Preview memakai file asli.", r.frames_proxy, r.frames_source));
                })
            }
            Err(e) => set_job(&app, id, |j| {
                j.state = "failed";
                j.error = Some(format!(
                    "Proxy gagal dibuat: {e}. Preview memakai file asli."
                ));
            }),
        }
        save_now(&app);
        notify(&app);
    });
}

#[tauri::command]
fn retry_proxy(app: tauri::AppHandle, st: S, asset_id: Id) -> Result<(), String> {
    let a = {
        let g = st.session.lock().unwrap();
        let s = g.as_ref().ok_or("Tidak ada proyek yang terbuka")?;
        let assets = &s.editor.project.assets;
        assets.get(&asset_id).ok_or("Media tidak ditemukan")?.clone()
    };
    queue_proxy(&app, &a);
    notify(&app);
    Ok(())
}

/// Place a whole asset at `at_frame` on the given tracks. `overwrite`
/// replaces what is there on those tracks; otherwise everything after the
/// position moves to make room.
#[tauri::command]
fn insert_asset(
    app: tauri::AppHandle,
    st: S,
    asset_id: Id,
    at_frame: i64,
    video_track: Option<Id>,
    audio_track: Option<Id>,
    overwrite: Option<bool>,
) -> Result<Value, String> {
    let overwrite = overwrite.unwrap_or(false);
    let cmd = {
        let g = st.session.lock().unwrap();
        let s = g.as_ref().ok_or("Tidak ada proyek yang terbuka")?;
        let a = s
            .editor
            .project
            .assets
            .get(&asset_id)
            .ok_or("Media tidak ditemukan")?;
        let fps = s.editor.sequence(s.seq).unwrap().frame_rate;
        let mut clips = vec![];
        let mut dur = None;
        for (kind, track) in [
            (StreamKind::Video, video_track),
            (StreamKind::Audio, audio_track),
        ] {
            if let (Some(d), Some(track_id)) = (a.duration(kind), track) {
                clips.push(ClipSpec {
                    clip_id: new_id(),
                    track_id,
                    asset_id,
                    kind,
                    source_in: Rational::ZERO,
                });
                dur = Some(dur.map_or(d, |x: Rational| x.min(d)));
            }
        }
        let dur = dur.ok_or(
            "Tidak ada track tujuan untuk media ini. Klik nama track, misalnya V1, untuk memilihnya.",
        )?;
        let frames = time_to_frame(dur, fps);
        if frames <= 0 {
            return Err("Media lebih pendek dari satu frame".into());
        }
        Command::PlaceClips {
            clips,
            at: frames_to_time(at_frame.max(0), fps),
            duration: frames_to_time(frames, fps),
            mode: if overwrite {
                PlaceMode::Overwrite
            } else {
                PlaceMode::Insert
            },
        }
    };
    let label = if overwrite {
        "Timpa klip"
    } else {
        "Sisipkan klip"
    };
    commit(&app, label, vec![cmd])
}

#[tauri::command]
fn add_track(app: tauri::AppHandle, st: S, video: bool) -> Result<Value, String> {
    let (kind, prefix) = if video {
        (StreamKind::Video, "V")
    } else {
        (StreamKind::Audio, "A")
    };
    let n = {
        let g = st.session.lock().unwrap();
        let s = g.as_ref().ok_or("Tidak ada proyek yang terbuka")?;
        let seq = s.editor.sequence(s.seq).unwrap();
        seq.tracks.iter().filter(|t| t.kind == kind).count() + 1
    };
    commit(
        &app,
        "Tambah track",
        vec![Command::AddTrack {
            track_id: new_id(),
            name: format!("{prefix}{n}"),
            kind,
        }],
    )
}

#[tauri::command]
fn compound_clip(app: tauri::AppHandle, clip_id: Id, name: String) -> Result<Value, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Isi nama compound clip dulu.".into());
    }
    commit(
        &app,
        "Jadikan compound",
        vec![Command::CompoundClip {
            clip_id,
            compound_id: new_id(),
            name: name.into(),
        }],
    )
}

#[tauri::command]
fn expand_compound(app: tauri::AppHandle, clip_id: Id) -> Result<Value, String> {
    commit(
        &app,
        "Buka compound",
        vec![Command::ExpandCompound { clip_id }],
    )
}

/// Swap the media under a clip, keeping its place and length. The new media
/// is used from its start.
#[tauri::command]
fn replace_clip(app: tauri::AppHandle, clip_id: Id, asset_id: Id) -> Result<Value, String> {
    commit(
        &app,
        "Ganti media",
        vec![Command::Replace {
            clip_id,
            asset_id,
            source_in: Rational::ZERO,
        }],
    )
}

#[tauri::command]
fn set_clip_gain(app: tauri::AppHandle, clip_id: Id, gain_db: f32) -> Result<Value, String> {
    if !gain_db.is_finite() || !(-60.0..=24.0).contains(&gain_db) {
        return Err("Volume harus antara -60 dan 24 dB.".into());
    }
    commit(
        &app,
        "Ubah volume",
        vec![Command::SetClipGain { clip_id, gain_db }],
    )
}

#[tauri::command]
fn story_beat(
    app: tauri::AppHandle,
    st: S,
    beat_id: Option<Id>,
    at_frame: i64,
    title: String,
) -> Result<Value, String> {
    let (label, cmd) = match beat_id {
        Some(beat_id) => (
            "Ganti nama bagian cerita",
            Command::RenameStoryBeat { beat_id, title },
        ),
        None => (
            "Tambah bagian cerita",
            Command::AddStoryBeat {
                beat_id: new_id(),
                time: frames_to_time(at_frame.max(0), seq_fps(&st)?),
                title,
            },
        ),
    };
    commit(&app, label, vec![cmd])
}

#[tauri::command]
fn remove_story_beat(app: tauri::AppHandle, beat_id: Id) -> Result<Value, String> {
    commit(
        &app,
        "Hapus bagian cerita",
        vec![Command::RemoveStoryBeat { beat_id }],
    )
}

/// Protect a range from Alur AI, or remove the protection.
#[tauri::command]
fn story_lock(
    app: tauri::AppHandle,
    st: S,
    lock_id: Option<Id>,
    in_frame: i64,
    out_frame: i64,
    label: String,
) -> Result<Value, String> {
    if let Some(lock_id) = lock_id {
        return commit(
            &app,
            "Buka Story Lock",
            vec![Command::RemoveStoryLock { lock_id }],
        );
    }
    if out_frame <= in_frame {
        return Err("Rentang yang dikunci kosong.".into());
    }
    let fps = seq_fps(&st)?;
    commit(
        &app,
        "Kunci bagian",
        vec![Command::AddStoryLock {
            lock_id: new_id(),
            label,
            range: TimeRange::from_bounds(
                frames_to_time(in_frame, fps),
                frames_to_time(out_frame, fps),
            ),
        }],
    )
}

#[tauri::command]
fn blade(app: tauri::AppHandle, st: S, at_frame: i64) -> Result<Value, String> {
    let fps = seq_fps(&st)?;
    commit(
        &app,
        "Potong",
        vec![Command::Blade {
            at: frames_to_time(at_frame, fps),
            track_ids: None,
        }],
    )
}

#[tauri::command]
fn ripple_delete(
    app: tauri::AppHandle,
    st: S,
    in_frame: i64,
    out_frame: i64,
) -> Result<Value, String> {
    if out_frame <= in_frame {
        return Err("Titik Out harus setelah titik In".into());
    }
    let fps = seq_fps(&st)?;
    commit(
        &app,
        "Hapus rentang",
        vec![Command::RippleDelete {
            range: TimeRange::from_bounds(
                frames_to_time(in_frame, fps),
                frames_to_time(out_frame, fps),
            ),
        }],
    )
}

/// Trim by a number of frames: roll, slip, slide, or one edge of the clip
/// (`in`, `out`), with `_ripple` to move everything after it along.
#[tauri::command]
fn trim_clip(
    app: tauri::AppHandle,
    st: S,
    op: String,
    clip_id: Id,
    frames: i64,
) -> Result<Value, String> {
    let delta = frames_to_time(frames, seq_fps(&st)?);
    let (label, cmd) = match op.as_str() {
        "roll" => ("Geser titik potong", Command::Roll { clip_id, delta }),
        "slip" => ("Slip isi klip", Command::Slip { clip_id, delta }),
        "slide" => ("Geser klip", Command::Slide { clip_id, delta }),
        "in" | "out" | "in_ripple" | "out_ripple" => (
            "Trim klip",
            Command::Trim {
                clip_id,
                edge: if op.starts_with("in") {
                    Edge::In
                } else {
                    Edge::Out
                },
                delta,
                ripple: op.ends_with("_ripple"),
            },
        ),
        _ => return Err(format!("Operasi tidak dikenal: {op}")),
    };
    commit(&app, label, vec![cmd])
}

#[tauri::command]
fn delete_clip(app: tauri::AppHandle, clip_id: Id, ripple: bool) -> Result<Value, String> {
    commit(
        &app,
        "Hapus klip",
        vec![Command::DeleteClip { clip_id, ripple }],
    )
}

#[tauri::command]
fn set_track(
    app: tauri::AppHandle,
    track_id: Id,
    locked: Option<bool>,
    muted: Option<bool>,
    solo: Option<bool>,
) -> Result<Value, String> {
    commit(
        &app,
        "Status track",
        vec![Command::SetTrackState {
            track_id,
            locked,
            muted,
            solo,
        }],
    )
}

fn seq_fps(st: &AppState) -> Result<Rational, String> {
    let g = st.session.lock().unwrap();
    let s = g.as_ref().ok_or("Tidak ada proyek yang terbuka")?;
    Ok(s.editor.sequence(s.seq).unwrap().frame_rate)
}

#[tauri::command]
fn undo(app: tauri::AppHandle, st: S) -> Result<Value, String> {
    history_step(&app, &st, true)
}
#[tauri::command]
fn redo(app: tauri::AppHandle, st: S) -> Result<Value, String> {
    history_step(&app, &st, false)
}

fn history_step(app: &tauri::AppHandle, st: &AppState, undo: bool) -> Result<Value, String> {
    {
        let mut g = st.session.lock().unwrap();
        let s = g.as_mut().ok_or("Tidak ada proyek yang terbuka")?;
        if undo {
            s.editor.undo()
        } else {
            s.editor.redo()
        }
        .map_err(messages::tx)?;
        // show what changed, or what is left when it was taken away
        let left = |id: &Id| s.editor.project.sequences.contains_key(id);
        let next = s.editor.touched().filter(left).or(Some(s.seq).filter(left));
        s.seq = next.or_else(|| s.editor.project.sequences.keys().next().copied()).unwrap();
        s.editor.project.open_sequence = Some(s.seq);
        // undo/redo are not journal entries; persist the whole manifest now
        s.dirty = true;
    }
    save_now(app);
    notify(app);
    Ok(snapshot(st))
}

fn save_now(app: &tauri::AppHandle) {
    let st: S = app.state();
    let mut g = st.session.lock().unwrap();
    if let Some(s) = g.as_mut() {
        match persist::save(&s.path, &mut s.editor) {
            Ok(()) => {
                s.dirty = false;
                s.last_save = Instant::now();
                s.last_save_error = None;
            }
            Err(e) => s.last_save_error = Some(format!("Gagal menyimpan: {e}")),
        }
    }
}

#[tauri::command]
fn save(app: tauri::AppHandle, st: S) -> Value {
    save_now(&app);
    notify(&app);
    snapshot(&st)
}

#[tauri::command]
fn create_snapshot(
    app: tauri::AppHandle,
    st: S,
    name: String,
    note: Option<String>,
) -> Result<Value, String> {
    {
        let mut g = st.session.lock().unwrap();
        let s = g.as_mut().ok_or("Tidak ada proyek yang terbuka")?;
        let seq = s.seq;
        s.editor.create_snapshot(seq, &name, note)
            .map_err(messages::snapshot)?;
        s.dirty = true;
    }
    save_now(&app);
    notify(&app);
    Ok(snapshot(&st))
}

#[tauri::command]
fn restore_snapshot(app: tauri::AppHandle, st: S, snapshot_id: Id) -> Result<Value, String> {
    {
        let mut g = st.session.lock().unwrap();
        let s = g.as_mut().ok_or("Tidak ada proyek yang terbuka")?;
        s.editor.restore_snapshot(snapshot_id)
            .map_err(messages::snapshot)?;
        s.dirty = true;
    }
    // a restore is not a journal entry; persist the whole manifest now
    save_now(&app);
    notify(&app);
    Ok(snapshot(&st))
}

#[tauri::command]
fn delete_snapshot(app: tauri::AppHandle, st: S, snapshot_id: Id) -> Result<Value, String> {
    {
        let mut g = st.session.lock().unwrap();
        let s = g.as_mut().ok_or("Tidak ada proyek yang terbuka")?;
        s.editor.delete_snapshot(snapshot_id)
            .map_err(messages::snapshot)?;
        s.dirty = true;
    }
    save_now(&app);
    notify(&app);
    Ok(snapshot(&st))
}

#[tauri::command]
fn report_metrics(st: S, m: Value) {
    st.metrics.lock().unwrap().push(m);
}

#[tauri::command]
fn take_metrics(st: S) -> Vec<Value> {
    std::mem::take(&mut *st.metrics.lock().unwrap())
}

fn frame_response(st: &AppState, k: i64) -> tauri::http::Response<Vec<u8>> {
    let t = Instant::now();
    let plan = {
        let g = st.session.lock().unwrap();
        g.as_ref()
            .map(|s| planned(&st, s))
    };
    let resp = |status: u16, body: Vec<u8>, w: u32, h: u32, extra: &str| {
        tauri::http::Response::builder()
            .status(status)
            .header("Content-Type", "application/octet-stream")
            .header("Access-Control-Allow-Origin", "*")
            .header(
                "Access-Control-Expose-Headers",
                "X-Width, X-Height, X-Decode-Ms, X-Error",
            )
            .header("X-Width", w.to_string())
            .header("X-Height", h.to_string())
            .header(
                "X-Decode-Ms",
                format!("{:.2}", t.elapsed().as_secs_f64() * 1e3),
            )
            .header("X-Error", extra)
            .body(body)
            .unwrap()
    };
    let Some(plan) = plan else {
        return resp(409, vec![], 0, 0, "no project");
    };
    let mut pg = st.preview.lock().unwrap();
    let Some(pv) = pg.as_mut() else {
        return resp(409, vec![], 0, 0, "no preview");
    };
    match pv.frame(&plan, k) {
        Ok(f) => resp(200, f.rgba, f.width, f.height, ""),
        Err(e) => resp(500, vec![], 0, 0, &e.to_string().replace(['\n', '\r'], " ")),
    }
}

// ---------- timeline pictures ----------

fn raw(status: u16, body: Vec<u8>, error: &str) -> tauri::http::Response<Vec<u8>> {
    tauri::http::Response::builder()
        .status(status)
        .header("Content-Type", "application/octet-stream")
        .header("Access-Control-Allow-Origin", "*")
        .header("Access-Control-Expose-Headers", "X-Error")
        .header("X-Error", error.replace(['\n', '\r'], " "))
        .body(body)
        .unwrap()
}

fn asset_of(st: &AppState, id: Id) -> Option<(Asset, Rational, PathBuf)> {
    let g = st.session.lock().unwrap();
    let s = g.as_ref()?;
    let a = s.editor.project.assets.get(&id)?.clone();
    Some((
        a,
        s.editor.sequence(s.seq)?.frame_rate,
        cache_dir(&s.path).with_file_name("peaks"),
    ))
}

/// /thumb/<asset>/<source position in sequence frames>
fn thumb_response(st: &AppState, id: Id, frame: i64) -> tauri::http::Response<Vec<u8>> {
    let Some((a, fps, _)) = asset_of(st, id) else {
        return raw(404, vec![], "no asset");
    };
    let Some(src) = preview_source(st, &a) else {
        return raw(404, vec![], "no video");
    };
    let k = frames_to_time(frame, fps).mul(src.fps).floor();
    let hit = st.thumbs.lock().unwrap().get(&(id, k)).cloned();
    if let Some(t) = hit {
        return raw(200, t.to_vec(), "");
    }
    match visuals::thumbnail(&src.path, k) {
        Ok(px) => {
            let mut c = st.thumbs.lock().unwrap();
            // 58 kB each; drop everything rather than track recency
            if c.len() >= 1000 {
                c.clear();
            }
            c.insert((id, k), Arc::new(px.clone()));
            raw(200, px, "")
        }
        Err(e) => raw(500, vec![], &e.to_string()),
    }
}

/// /peaks/<asset>: one byte per 20 ms, kept on disk by content fingerprint
fn peaks_response(st: &AppState, id: Id) -> tauri::http::Response<Vec<u8>> {
    let hit = st.peaks.lock().unwrap().get(&id).cloned();
    if let Some(p) = hit {
        return raw(200, p.to_vec(), "");
    }
    let Some((a, _, dir)) = asset_of(st, id) else {
        return raw(404, vec![], "no asset");
    };
    let Some(d) = a.duration(StreamKind::Audio) else {
        return raw(404, vec![], "no audio");
    };
    let file = dir.join(format!("{}.u8", a.fingerprint));
    let data = std::fs::read(&file).ok().filter(|b| !b.is_empty());
    let data = match data {
        Some(b) => b,
        None => match visuals::peaks(Path::new(&a.path), d.to_f64()) {
            Ok(b) => {
                let tmp = file.with_extension(format!("{}.tmp", new_id()));
                let _ = std::fs::create_dir_all(&dir)
                    .and_then(|_| std::fs::write(&tmp, &b))
                    .and_then(|_| std::fs::rename(&tmp, &file));
                b
            }
            Err(e) => return raw(500, vec![], &e.to_string()),
        },
    };
    st.peaks
        .lock()
        .unwrap()
        .insert(id, Arc::new(data.clone()));
    raw(200, data, "")
}

// ---------- preview audio ----------

#[tauri::command]
fn audio_info(st: S) -> Value {
    match st.audio.lock().unwrap().as_ref() {
        Some(a) => {
            json!({ "ok": true, "device": a.device, "rate": a.rate, "channels": a.channels })
        }
        None => json!({ "ok": false, "error": *st.audio_error.lock().unwrap() }),
    }
}

#[tauri::command]
fn audio_play(st: S, from_frame: i64) -> Result<Value, String> {
    let plan = {
        let g = st.session.lock().unwrap();
        let s = g.as_ref().ok_or("Tidak ada proyek yang terbuka")?;
        planned(&st, s)
    };
    let g = st.audio.lock().unwrap();
    let a = g.as_ref().ok_or("Audio tidak tersedia")?;
    let from = frames_to_time(from_frame, plan.frame_rate)
        .mul(Rational::int(a.rate as i64))
        .floor();
    a.play(plan, from);
    Ok(json!({ "ok": true }))
}

#[tauri::command]
fn audio_stop(st: S) {
    if let Some(a) = st.audio.lock().unwrap().as_ref() {
        a.stop();
    }
}

/// Position in (fractional) timeline frames of the sample being played.
#[tauri::command]
fn audio_pos(st: S) -> Value {
    let fps = seq_fps(&st).unwrap_or(Rational::int(25));
    match st.audio.lock().unwrap().as_ref() {
        Some(a) => {
            let (smp, running, under) = a.position();
            json!({ "frame": smp as f64 / a.rate as f64 * fps.to_f64(), "running": running, "underruns": under, "levels": levels(a) })
        }
        None => json!({ "frame": null, "running": false }),
    }
}

fn levels(a: &AudioOut) -> Value {
    let l = a.take_levels();
    json!({ "master": l.master, "tracks": l.tracks })
}

fn init_audio(app: &tauri::AppHandle) {
    let st: S = app.state();
    if std::env::var("ALUR_AUDIO").as_deref() == Ok("off") {
        *st.audio_error.lock().unwrap() = Some("dimatikan lewat ALUR_AUDIO=off".into());
        return;
    }
    match AudioOut::open() {
        Ok(a) => *st.audio.lock().unwrap() = Some(a),
        Err(e) => *st.audio_error.lock().unwrap() = Some(e),
    }
}

// ---------- native viewer ----------

#[tauri::command]
fn viewer_info(st: S) -> Value {
    let g = st.viewer.lock().unwrap();
    match g.as_ref() {
        Some(v) => {
            json!({ "native": true, "adapter": v.adapter, "backend": v.backend, "format": v.surface_format, "present_mode": v.present_mode })
        }
        None => json!({ "native": false, "error": *st.viewer_error.lock().unwrap() }),
    }
}

/// Viewer panel rectangle in physical pixels, reported by the UI on layout,
/// with the page height. On macOS the surface starts at the top of the
/// window frame while the page starts below the title bar (CI screenshot:
/// picture shifted up by the title bar), so the panel is moved down by the
/// difference. Elsewhere the difference is 0.
#[tauri::command]
fn viewer_rect(st: S, x: f64, y: f64, w: f64, h: f64, page_h: Option<f64>) {
    *st.last_rect_call.lock().unwrap() =
        Some(json!({ "x": x, "y": y, "w": w, "h": h, "page_h": page_h }));
    let mut g = st.viewer.lock().unwrap();
    if let Some(v) = g.as_mut() {
        let dy = page_h
            .map(|ph| (v.surface_size().1 as f64 - ph).max(0.0))
            .unwrap_or(0.0);
        v.set_rect([
            x.max(0.0).round() as u32,
            (y + dy).max(0.0).round() as u32,
            w.max(0.0).round() as u32,
            h.max(0.0).round() as u32,
        ]);
        let _ = v.present();
    }
}

struct Shown {
    decode_ms: f64,
    upload_ms: f64,
    present_ms: f64,
    source_frame: Option<i64>,
}

/// Decode timeline frame `k` and draw it on the native surface.
fn show_native(st: &AppState, k: i64) -> Result<Shown, String> {
    let plan = {
        let g = st.session.lock().unwrap();
        let s = g.as_ref().ok_or("Tidak ada proyek yang terbuka")?;
        planned(&st, s)
    };
    let t0 = Instant::now();
    let f = {
        let mut pg = st.preview.lock().unwrap();
        let pv = pg.as_mut().ok_or("Preview belum siap")?;
        pv.frame(&plan, k).map_err(err)?
    };
    let t1 = Instant::now();
    let mut vg = st.viewer.lock().unwrap();
    let v = vg.as_mut().ok_or("Viewer native tidak aktif")?;
    v.upload(&f.rgba, f.width, f.height);
    let t2 = Instant::now();
    v.present().map_err(err)?;
    let t3 = Instant::now();
    Ok(Shown {
        decode_ms: (t1 - t0).as_secs_f64() * 1e3,
        upload_ms: (t2 - t1).as_secs_f64() * 1e3,
        present_ms: (t3 - t2).as_secs_f64() * 1e3,
        source_frame: f.source_frame,
    })
}

#[tauri::command(async)]
fn viewer_show(st: S, k: i64) -> Result<Value, String> {
    let r = show_native(&st, k)?;
    Ok(
        json!({ "decode_ms": r.decode_ms, "upload_ms": r.upload_ms, "present_ms": r.present_ms, "source_frame": r.source_frame }),
    )
}

/// macOS App Nap throttles timers of apps that are not in front; the CI
/// self-test saw the playback thread wake up to 85 ms late. An editor must
/// keep time while it plays even behind another window.
#[cfg(target_os = "macos")]
fn disable_app_nap() {
    use objc2_foundation::{NSActivityOptions, NSProcessInfo, NSString};
    let info = NSProcessInfo::processInfo();
    let act = info.beginActivityWithOptions_reason(
        NSActivityOptions::UserInitiatedAllowingIdleSystemSleep
            | NSActivityOptions::LatencyCritical,
        &NSString::from_str("Video playback and editing"),
    );
    // held for the life of the process
    std::mem::forget(act);
}

/// Size of the layer wgpu draws into. On macOS the Metal layer covers the
/// whole window frame (title bar included: the first CI screenshot showed
/// the picture shifted up and stretched by its height), elsewhere it is
/// the client area.
fn surface_size(win: &tauri::WebviewWindow) -> tauri::PhysicalSize<u32> {
    let fallback = tauri::PhysicalSize::new(1440, 900);
    if cfg!(target_os = "macos") {
        win.outer_size().unwrap_or(fallback)
    } else {
        win.inner_size().unwrap_or(fallback)
    }
}

fn init_viewer(app: &tauri::AppHandle) {
    #[cfg(target_os = "macos")]
    if std::env::var("ALUR_APP_NAP").as_deref() != Ok("allow") {
        disable_app_nap();
    }
    let st: S = app.state();
    if std::env::var("ALUR_VIEWER").as_deref() == Ok("canvas") {
        *st.viewer_error.lock().unwrap() = Some("dimatikan lewat ALUR_VIEWER=canvas".into());
        return;
    }
    // WebKitGTK paints its widget into the toplevel X window, so there is
    // no surface underneath to show through; Linux keeps the canvas path.
    if cfg!(target_os = "linux") && std::env::var("ALUR_VIEWER").as_deref() != Ok("native") {
        *st.viewer_error.lock().unwrap() = Some("Linux memakai viewer canvas".into());
        return;
    }
    let Some(win) = app.get_webview_window("main") else {
        *st.viewer_error.lock().unwrap() = Some("jendela utama tidak ditemukan".into());
        return;
    };
    #[cfg(windows)]
    allow_draw_under_children(&win);
    let size = surface_size(&win);
    match NativeViewer::new(win.clone(), size.width, size.height) {
        Ok(mut v) => {
            let _ = v.present();
            *st.viewer.lock().unwrap() = Some(v);
        }
        Err(e) => *st.viewer_error.lock().unwrap() = Some(format!("{e:#}")),
    }
}

/// The surface belongs to the window; WebView2 is a child HWND on top of
/// it. Without WS_CLIPCHILDREN cleared, the parent never paints under the
/// child, so the transparent region would show nothing (wry wgpu example
/// does the same through winit's `with_clip_children(false)`).
#[cfg(windows)]
fn allow_draw_under_children(win: &tauri::WebviewWindow) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetWindowLongPtrW, SetWindowLongPtrW, GWL_STYLE, WS_CLIPCHILDREN,
    };
    if let Ok(hwnd) = win.hwnd() {
        unsafe {
            let h = hwnd.0 as _;
            let style = GetWindowLongPtrW(h, GWL_STYLE);
            SetWindowLongPtrW(h, GWL_STYLE, style & !(WS_CLIPCHILDREN as isize));
        }
    }
}

// ---------- viewer self-test (CI evidence on macOS / Windows) ----------

fn pct(v: &mut Vec<f64>, p: f64) -> f64 {
    if v.is_empty() {
        return f64::NAN;
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v[((v.len() - 1) as f64 * p).round() as usize]
}

/// ALUR_VIEWER_SELFTEST=<report.json> ALUR_SELFTEST_MEDIA=<file>:
/// build a project with the file on V1, prove the GPU path keeps the frame
/// code intact, play 10 s against the wall clock, hold the picture for a
/// screenshot, write the report and quit.
fn viewer_selftest(app: tauri::AppHandle, out: PathBuf, media: PathBuf) {
    let st: S = app.state();
    let mut report = json!({ "started_utc_unix": std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0), "os": std::env::consts::OS, "arch": std::env::consts::ARCH });
    let result = (|| -> Result<(), String> {
        report["viewer"] = viewer_info(app.state());
        report["ffmpeg"] = json!([
            alur_media::tools::path("ffmpeg"),
            alur_media::tools::path("ffprobe")
        ]);
        let dir = out
            .parent()
            .unwrap_or(Path::new("."))
            .join(format!("selftest-{}", std::process::id()));
        std::fs::create_dir_all(&dir).map_err(err)?;
        create_project(
            app.clone(),
            app.state(),
            dir.to_string_lossy().into(),
            "Selftest".into(),
            None,
        )?;
        import_media(
            app.clone(),
            app.state(),
            vec![media.to_string_lossy().into()],
        )?;
        // wait for the 720p proxy so playback reads what users will read
        let t = Instant::now();
        loop {
            let state = st
                .jobs
                .lock()
                .unwrap()
                .first()
                .map(|j| (j.state, j.error.clone()));
            match state {
                Some(("completed", _)) => break,
                Some(("failed", e)) => {
                    return Err(format!("proxy gagal: {e:?}"));
                }
                _ if t.elapsed() > Duration::from_secs(300) => return Err("proxy timeout".into()),
                _ => std::thread::sleep(Duration::from_millis(200)),
            }
        }
        report["proxy_s"] = json!(t.elapsed().as_secs_f64());
        let asset = *st
            .session
            .lock()
            .unwrap()
            .as_ref()
            .unwrap()
            .editor
            .project
            .assets
            .keys()
            .next()
            .ok_or("no asset")?;
        let (v1, a1) = {
            let g = st.session.lock().unwrap();
            let s = g.as_ref().unwrap();
            let seq = s.editor.sequence(s.seq).unwrap();
            let first = |k| seq.tracks.iter().find(|t| t.kind == k).map(|t| t.id);
            (first(StreamKind::Video), first(StreamKind::Audio))
        };
        let snap = insert_asset(app.clone(), app.state(), asset, 0, v1, a1, None)?;
        let total = snap["duration_frames"].as_i64().unwrap_or(0);
        report["timeline_frames"] = json!(total);
        std::thread::sleep(Duration::from_secs(3)); // let the UI lay out and report the panel
        if !st.native() {
            return Err(format!(
                "viewer native tidak aktif: {:?}",
                st.viewer_error.lock().unwrap()
            ));
        }
        {
            let g = st.viewer.lock().unwrap();
            let v = g.as_ref().unwrap();
            report["panel_rect_px"] = json!(v.rect());
            report["surface_px"] = json!(v.surface_size());
            report["rect_call"] = json!(*st.last_rect_call.lock().unwrap());
            if let Some(w) = app.get_webview_window("main") {
                report["window"] = json!({
                    "inner": w.inner_size().ok().map(|s| [s.width, s.height]),
                    "outer": w.outer_size().ok().map(|s| [s.width, s.height]),
                    "scale": w.scale_factor().ok(),
                });
            }
        }

        // 1. correctness: the frame code read back after the GPU pass must
        // equal the source frame the decoder produced
        let (mut checked, mut exact) = (0, 0);
        let mut mismatches = vec![];
        for k in (0..total.min(250)).step_by(10) {
            // decode, upload and read back under one viewer lock, so a frame
            // the page asks for in between (autosave refresh) cannot replace
            // the texture; a Windows run read back frame 0 that way
            let plan = {
                let g = st.session.lock().unwrap();
                let s = g.as_ref().unwrap();
                planned(&st, s)
            };
            let f = st
                .preview
                .lock()
                .unwrap()
                .as_mut()
                .unwrap()
                .frame(&plan, k)
                .map_err(err)?;
            let shown_source = f.source_frame;
            let (rgba, w, h) = {
                let mut g = st.viewer.lock().unwrap();
                let v = g.as_mut().unwrap();
                v.upload(&f.rgba, f.width, f.height);
                v.readback().map_err(err)?
            };
            let gray: Vec<u8> = rgba
                .chunks(4)
                .map(|p| ((p[0] as u32 + p[1] as u32 + p[2] as u32) / 3) as u8)
                .collect();
            let vf = alur_media::decode::VideoFrame {
                index: k,
                width: w,
                height: h,
                stride: w as usize,
                data: gray,
            };
            let code = alur_media::verify::read_code(&vf).map(|(f, _)| f as i64);
            checked += 1;
            if code.is_some() && code == shown_source {
                exact += 1;
            } else {
                mismatches.push(json!({ "k": k, "decoded": shown_source, "read_back": code }));
            }
        }
        report["gpu_readback"] =
            json!({ "checked": checked, "exact": exact, "mismatches": mismatches });

        // 2. playback: 250 frames (10 s at 25 fps) paced by the wall clock;
        // a frame is late when decode+upload+present finishes after its slot
        let n = total.min(250);
        let (mut dec, mut up, mut pres, mut tot) = (vec![], vec![], vec![], vec![]);
        let mut late = vec![];
        let mut oversleep: f64 = 0.0;
        let t0 = Instant::now();
        for k in 0..n {
            let slot = t0 + Duration::from_millis(40 * k as u64);
            if let Some(d) = slot.checked_duration_since(Instant::now()) {
                std::thread::sleep(d);
                oversleep = oversleep
                    .max(Instant::now().saturating_duration_since(slot).as_secs_f64() * 1e3);
            }
            let a = Instant::now();
            let r = show_native(&st, k)?;
            let done = Instant::now();
            if done > slot + Duration::from_millis(40) {
                late.push(json!({ "k": k, "ms_after_slot": (done - slot).as_secs_f64() * 1e3, "own_ms": (done - a).as_secs_f64() * 1e3 }));
            }
            dec.push(r.decode_ms);
            up.push(r.upload_ms);
            pres.push(r.present_ms);
            tot.push((done - a).as_secs_f64() * 1e3);
        }
        let late_n = late.len();
        late.truncate(12);
        report["playback"] = json!({
            "frames": n, "late": late_n, "late_first": late, "frame_short": NATIVE_SHORT,
            "wall_s": t0.elapsed().as_secs_f64(),
            "sleep_overshoot_ms_max": oversleep,
            "decode_ms_p50": pct(&mut dec, 0.5), "decode_ms_p95": pct(&mut dec, 0.95),
            "upload_ms_p50": pct(&mut up, 0.5), "upload_ms_p95": pct(&mut up, 0.95),
            "present_ms_p50": pct(&mut pres, 0.5), "present_ms_p95": pct(&mut pres, 0.95), "present_ms_max": pct(&mut pres, 1.0),
            "total_ms_p50": pct(&mut tot, 0.5), "total_ms_p95": pct(&mut tot, 0.95), "total_ms_max": pct(&mut tot, 1.0),
        });
        // 3. audio: play 4 s from the start; the device clock must advance at
        // real time and the feeder must keep up (no underruns)
        report["audio"] = audio_info(app.state());
        if let Some(a) = st.audio.lock().unwrap().as_ref() {
            let plan = {
                let g = st.session.lock().unwrap();
                let s = g.as_ref().unwrap();
                planned(&st, s)
            };
            a.play(plan, 0);
            let t = Instant::now();
            while !a.position().1 && t.elapsed() < Duration::from_secs(2) {
                std::thread::sleep(Duration::from_millis(1));
            }
            let start_latency = t.elapsed().as_secs_f64() * 1e3;
            let (p0, t0) = (a.position().0, Instant::now());
            std::thread::sleep(Duration::from_secs(4));
            let (p1, _, under) = a.position();
            let wall = t0.elapsed().as_secs_f64();
            a.stop();
            report["audio_run"] = json!({
                "start_ms": start_latency,
                "device_s": (p1 - p0) as f64 / a.rate as f64,
                "wall_s": wall,
                "underrun_callbacks": under,
            });
        }
        // exports start the ffmpeg program, which an installed app carries
        report["exports"] = deliver::selftest(&app, &dir)?;
        // every screen opens without script errors in this OS's webview
        let page = app.get_webview_window("main").ok_or("no window")?;
        take_metrics(app.state());
        page.eval("selftestScreens()").map_err(err)?;
        let mut opened = vec![];
        let t = Instant::now();
        while opened.len() < 6 && t.elapsed() < Duration::from_secs(40) {
            std::thread::sleep(Duration::from_millis(300));
            opened.extend(
                take_metrics(app.state())
                    .into_iter()
                    .filter(|m| m["kind"] == "screen"),
            );
        }
        report["screens"] = json!(opened);
        let clean = |m: &Value| m["errors"].as_array().is_some_and(|e| e.is_empty());
        if opened.len() < 6 || !opened.iter().all(clean) {
            return Err("layar tidak terbuka tanpa error, lihat screens".into());
        }
        std::thread::sleep(Duration::from_millis(500));
        // 4. hold a known frame so CI can take a screenshot of the window
        if std::env::var("ALUR_SELFTEST_SCREEN").as_deref() == Ok("color") {
            page.eval("selftestColor()").map_err(err)?;
            std::thread::sleep(Duration::from_secs(2));
        } else {
            show_native(&st, 100.min(total - 1))?;
        }
        // CI waits for this file, then takes the screenshot
        let _ = std::fs::write(out.with_extension("hold"), b"hold");
        let hold: u64 = std::env::var("ALUR_SELFTEST_HOLD_S")
            .ok()
            .and_then(|x| x.parse().ok())
            .unwrap_or(12);
        std::thread::sleep(Duration::from_secs(hold));
        Ok(())
    })();
    match result {
        Ok(()) => report["ok"] = json!(true),
        Err(e) => {
            report["ok"] = json!(false);
            report["error"] = json!(e);
        }
    }
    let _ = std::fs::write(&out, serde_json::to_vec_pretty(&report).unwrap());
    app.exit(if report["ok"] == json!(true) { 0 } else { 1 });
}

fn show_window(app: &tauri::AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.set_focus();
    }
}

/// Everything slow about starting, run once the splash is on screen. Each
/// finished step is reported, so the splash bar shows what really happened.
#[tauri::command]
async fn boot(app: tauri::AppHandle) {
    let st: S = app.state();
    if st.booted.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return; // the page was reloaded
    }
    // The window is transparent, so it stays hidden until the splash exists.
    show_window(&app);
    let done = |step: &str| {
        let _ = app.emit("boot", step);
    };
    // the GPU surface belongs to the window, so it is made on its thread
    let (tx, rx) = std::sync::mpsc::channel();
    let handle = app.clone();
    if app
        .run_on_main_thread(move || {
            init_viewer(&handle);
            let _ = tx.send(());
        })
        .is_ok()
    {
        let _ = rx.recv();
    }
    done("viewer");
    init_audio(&app);
    done("audio");
    if let Ok(p) = std::env::var("ALUR_OPEN") {
        if let Ok((ed, _)) = persist::open_with_recovery(Path::new(&p)) {
            let _ = install_session(&st, ed, PathBuf::from(p));
            queue_missing_proxies(&app);
        }
    }
    done("project");
    if let (Ok(out), Ok(media)) = (std::env::var("ALUR_VIEWER_SELFTEST"), std::env::var("ALUR_SELFTEST_MEDIA")) {
        let h = app.clone();
        std::thread::spawn(move || viewer_selftest(h, PathBuf::from(out), PathBuf::from(media)));
    }
}

/// The second process that makes offline transcripts.
fn worker() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) != Some(alur_media::whisper::WORKER) {
        return;
    }
    // linked so that the editor also starts where this file is missing
    #[cfg(all(windows, feature = "vulkan"))]
    unsafe {
        let name: Vec<u16> = "vulkan-1.dll\0".encode_utf16().collect();
        if windows_sys::Win32::System::LibraryLoader::LoadLibraryW(name.as_ptr()).is_null() {
            println!("{}", json!({ "error": "driver" }));
            std::process::exit(0);
        }
    }
    std::process::exit(alur_media::whisper::worker(&args[1..]));
}

fn main() {
    worker();
    let state = Arc::new(AppState::default());
    let autosave_state = state.clone();
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(state)
        .register_asynchronous_uri_scheme_protocol("alur", |ctx, request, responder| {
            let app = ctx.app_handle().clone();
            let path = request.uri().path().to_string();
            std::thread::spawn(move || {
                let st: S = app.state();
                // /frame/<k>
                let k = path
                    .trim_start_matches('/')
                    .strip_prefix("frame/")
                    .and_then(|x| x.parse::<i64>().ok());
                let small = path
                    .trim_start_matches('/')
                    .strip_prefix("small/")
                    .and_then(|x| x.parse::<i64>().ok());
                if let Some(k) = small {
                    return responder.respond(screens::small_response(&st, k));
                }
                // /bench/<bytes>: diagnostics for the shell spike, measures
                // the cost of moving a frame-sized body into the webview
                let bench = path
                    .trim_start_matches('/')
                    .strip_prefix("bench/")
                    .and_then(|x| x.parse::<usize>().ok());
                let mut parts = path.trim_start_matches('/').split('/');
                let (what, id) = (
                    parts.next().unwrap_or(""),
                    parts.next().and_then(|x| x.parse::<Id>().ok()),
                );
                let arg = parts.next().and_then(|x| x.parse::<i64>().ok());
                let index = parts.next().and_then(|x| x.parse::<usize>().ok());
                match (what, id, arg) {
                    ("lut", Some(id), Some(f)) => {
                        return responder.respond(screens::lut_response(&st, id, f, index))
                    }
                    ("thumb", Some(id), Some(f)) => {
                        return responder.respond(thumb_response(&st, id, f))
                    }
                    ("src", Some(id), Some(ms)) => {
                        return responder.respond(screens::source_response(&st, id, ms))
                    }
                    ("peaks", Some(id), None) => {
                        return responder.respond(peaks_response(&st, id))
                    }
                    _ => {}
                }
                let r = match (k, bench) {
                    (_, Some(n)) => tauri::http::Response::builder()
                        .header("Content-Type", "application/octet-stream")
                        .header("Access-Control-Allow-Origin", "*")
                        .body(vec![0u8; n.min(64 << 20)])
                        .unwrap(),
                    (Some(k), _) => frame_response(&st, k),
                    (None, None) => tauri::http::Response::builder()
                        .status(404)
                        .body(vec![])
                        .unwrap(),
                };
                responder.respond(r);
            });
        })
        .on_window_event(|win, ev| {
            if let tauri::WindowEvent::Resized(size) = ev {
                let st: S = win.state();
                let mut g = st.viewer.lock().unwrap();
                if let Some(v) = g.as_mut() {
                    let _ = size;
                    if let Some(w) = win.app_handle().get_webview_window("main") {
                        let s = surface_size(&w);
                        v.resize(s.width, s.height);
                    }
                    let _ = v.present();
                }
            }
        })
        .setup(move |app| {
            // Autosave: the journal is written on every commit; the full
            // manifest is rewritten at most every 10 s when something changed.
            let handle = app.handle().clone();
            let shown = app.handle().clone();
            let st = autosave_state.clone();
            std::thread::spawn(move || {
                // a page that never starts must not leave an invisible app
                std::thread::sleep(Duration::from_secs(5));
                let st: S = shown.state();
                if !st.booted.load(std::sync::atomic::Ordering::SeqCst) {
                    show_window(&shown);
                }
            });
            std::thread::spawn(move || loop {
                std::thread::sleep(Duration::from_secs(2));
                let due = st
                    .session
                    .lock()
                    .unwrap()
                    .as_ref()
                    .map(|s| s.dirty && s.last_save.elapsed() > Duration::from_secs(10))
                    .unwrap_or(false);
                if due {
                    save_now(&handle);
                    notify(&handle);
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            boot,
            create_project,
            open_project,
            get_state,
            import_media,
            retry_proxy,
            insert_asset,
            add_track,
            media_files::relink_folder,
            media_files::relink_file,
            media_files::stop_work,
            media_files::archive_size,
            media_files::make_archive,
            media_files::set_preview_original,
            set_draft,
            screens::set_clip_fades,
            screens::set_grade,
            screens::set_chroma,
            screens::copy_attributes,
            screens::set_place,
            screens::set_keys,
            screens::set_speed,
            screens::set_speed_ramp,
            screens::freeze_frame,
            screens::set_dissolve,
            screens::import_lut,
            screens::set_compare,
            screens::set_track_mix,
            screens::set_master,
            screens::measure_loudness,
            screens::set_reframe,
            shape::set_shape,
            shape::copy_shape,
            shape::open_sequence,
            shape::remove_sequence,
            shape::set_framing,
            screens::sync_cameras,
            screens::set_offset,
            screens::place_multicam,
            screens::switch_angle,
            screens::remove_group,
            screens::import_rundown,
            screens::set_rundown,
            screens::import_transcript,
            screens::get_transcript,
            screens::add_quote,
            connections::connections,
            connections::save_connection,
            connections::remove_connection,
            connections::use_connection,
            connections::test_connection,
            connections::transcribe,
            connections::stop_transcribe,
            connections::remove_model,
            auto_edit::find_pauses,
            auto_edit::cut_pauses,
            auto_edit::auto_mix,
            screens::save_gaps,
            screens::import_subtitles,
            screens::auto_motion,
            screens::set_text,
            screens::add_marker,
            screens::remove_marker,
            screens::set_asset_meta,
            screens::ui_state,
            screens::save_ui_state,
            deliver::deliver_checks,
            deliver::queue_exports,
            deliver::cancel_export,
            deliver::clear_exports,
            deliver::show_folder,
            compound_clip,
            expand_compound,
            replace_clip,
            set_clip_gain,
            story_beat,
            remove_story_beat,
            story_lock,
            blade,
            ripple_delete,
            delete_clip,
            set_track,
            undo,
            redo,
            save,
            create_snapshot,
            restore_snapshot,
            delete_snapshot,
            report_metrics,
            take_metrics,
            viewer_info,
            viewer_rect,
            viewer_show,
            trim_clip,
            audio_info,
            audio_play,
            audio_stop,
            audio_pos
        ])
        .run(tauri::generate_context!())
        .expect("error while running Alur Studio");
}
