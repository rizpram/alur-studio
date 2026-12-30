//! Commands behind the Story, Multicam, Color and Mix screens.

use crate::*;
use alur_core::look::{place_at, ChromaKey, Grade, Master, Place, TrackFx};
use alur_core::{motion, text};
use alur_media::export::{self, MediaRef};
use alur_media::loudness::Loudness;
use alur_media::lut::Cube;
use alur_media::sync;

/// Pictures that cross into the page: big enough to judge a camera, small
/// enough to send several per frame.
pub const SMALL: (u32, u32) = (480, 270);

const NO_PROJECT: &str = "Tidak ada proyek yang terbuka";

#[derive(Clone, Serialize)]
pub struct Measured {
    pub revision: u64,
    /// in timeline frames
    pub from: i64,
    pub to: i64,
    pub result: Loudness,
}

/// The parts of the state these screens draw.
pub fn extend(st: &AppState, s: &Session, seq: &Sequence, v: &mut Value) {
    let fps = seq.frame_rate;
    let at = |t| time_to_frame(t, fps);
    v["master"] = json!(seq.master);
    v["reframes"] = json!(seq.reframes);
    v["loudness"] = json!(*st.loudness.lock().unwrap());
    v["luts"] = json!(st
        .luts
        .lock()
        .unwrap()
        .iter()
        .map(|(n, e)| json!({ "name": n, "error": e }))
        .collect::<Vec<_>>());
    v["rundown"] = json!(seq.rundown);
    v["markers"] = json!(seq
        .markers
        .iter()
        .map(|m| json!({ "id": m.id, "at": at(m.time), "label": m.label }))
        .collect::<Vec<_>>());
    let half_frame = 0.5 / fps.to_f64();
    v["sync_groups"] = json!(s
        .editor
        .project
        .sync_groups
        .values()
        .map(|g| {
            let members: Vec<Value> = g
                .offsets
                .iter()
                .filter(|(a, _)| **a != g.master_audio)
                .map(|(a, o)| {
                    let checks = g.checks.get(a);
                    let drift = checks.is_some_and(|c| c.iter().any(|x| x.abs() as f64 > half_frame));
                    json!({
                        "asset": a, "offset": o.to_f64(), "confidence": g.confidence.get(a),
                        "checks": checks.map(|c| c.iter().map(|x| x * fps.to_f64() as f32).collect::<Vec<_>>()),
                        "review": drift || g.confidence.get(a).is_some_and(|c| *c < 0.3),
                    })
                })
                .collect();
            json!({ "id": g.id, "name": g.name, "master": g.master_audio, "members": members })
        })
        .collect::<Vec<_>>());
    v["transcribing"] = json!(*st.transcribing.lock().unwrap());
    v["exports"] = st.exports.lock().unwrap().json();
}

// ---------- pictures ----------

fn picture(f: anyhow::Result<alur_media::preview::PreviewFrame>) -> tauri::http::Response<Vec<u8>> {
    match f {
        Ok(f) => raw(200, f.rgba, ""),
        Err(e) => raw(500, vec![], &format!("{e:#}")),
    }
}

/// /small/<timeline frame>: the corrected program picture, SMALL pixels.
pub fn small_response(st: &AppState, k: i64) -> tauri::http::Response<Vec<u8>> {
    let Some(plan) = current_plan(st) else {
        return raw(409, vec![], "no project");
    };
    match st.small.lock().unwrap().as_mut() {
        Some(p) => picture(p.frame(&plan, k)),
        None => raw(409, vec![], "no preview"),
    }
}

/// /src/<asset>/<milliseconds>: one camera at a source time, SMALL pixels.
pub fn source_response(st: &AppState, id: Id, ms: i64) -> tauri::http::Response<Vec<u8>> {
    match st.angles.lock().unwrap().as_mut() {
        Some(p) => picture(p.source_frame(id, Rational::new(ms.max(0), 1000))),
        None => raw(409, vec![], "no preview"),
    }
}

// ---------- colour ----------

pub fn lut_dir(project: &Path) -> PathBuf {
    project.parent().unwrap_or(Path::new(".")).join("luts")
}

/// Why a LUT cannot be used, in words for the user.
fn lut_problem(e: &anyhow::Error) -> String {
    let d = format!("{e:#}");
    if d.contains("1D") {
        "LUT 1D belum didukung. Simpan sebagai .cube 3D.".into()
    } else if d.contains("LUT_3D_SIZE") {
        "Isinya bukan LUT .cube 3D.".into()
    } else if d.contains("expected") {
        "Isinya tidak lengkap.".into()
    } else {
        format!("Tidak terbaca ({d}).")
    }
}

pub fn scan_luts(st: &AppState, project: &Path) {
    let mut found: Vec<(String, Option<String>)> = std::fs::read_dir(lut_dir(project))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| {
            e.path()
                .extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("cube"))
        })
        .map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            (name, Cube::load(&e.path()).err().map(|e| lut_problem(&e)))
        })
        .collect();
    found.sort();
    *st.luts.lock().unwrap() = found;
    for slot in [&st.preview, &st.small] {
        if let Some(p) = slot.lock().unwrap().as_mut() {
            p.grader.refresh();
        }
    }
}

fn project_path(st: &AppState) -> Result<PathBuf, String> {
    let g = st.session.lock().unwrap();
    Ok(g.as_ref().ok_or(NO_PROJECT)?.path.clone())
}

/// Copy a LUT beside the project so it travels with it.
#[tauri::command]
pub fn import_lut(app: tauri::AppHandle, st: S, path: String) -> Result<Value, String> {
    let project = project_path(&st)?;
    let src = PathBuf::from(&path);
    let name = media_files::file_name(&path.replace('\\', "/"));
    let new = std::fs::read(&src).map_err(|e| format!("{name} tidak bisa dibaca: {e}"))?;
    Cube::load(&src).map_err(|e| format!("{name} tidak bisa dipakai. {}", lut_problem(&e)))?;
    let to = lut_dir(&project).join(&name);
    if to.exists() && std::fs::read(&to).ok() != Some(new) {
        return Err(format!(
            "LUT lain bernama {name} sudah ada di proyek. Ganti nama filenya dulu."
        ));
    }
    std::fs::create_dir_all(lut_dir(&project)).map_err(err)?;
    if !to.exists() {
        std::fs::copy(&src, &to).map_err(|e| format!("{name} gagal disalin: {e}"))?;
    }
    scan_luts(&st, &project);
    notify(&app);
    Ok(snapshot(&st))
}

#[tauri::command]
pub fn set_chroma(app: tauri::AppHandle, clip_id: Id, key: Option<ChromaKey>) -> Result<Value, String> {
    let label = if key.is_some() { "Chroma key" } else { "Hapus chroma key" };
    commit(&app, label, vec![Command::SetChromaKey { clip_id, key }])
}

#[tauri::command]
pub fn set_grade(app: tauri::AppHandle, clip_id: Id, grade: Option<Grade>) -> Result<Value, String> {
    let label = if grade.is_some() {
        "Koreksi warna"
    } else {
        "Hapus koreksi warna"
    };
    commit(&app, label, vec![Command::SetClipGrade { clip_id, grade }])
}

/// Show the left part of the program picture without correction.
#[tauri::command]
pub fn set_compare(st: S, at: Option<f32>) {
    if let Some(p) = st.preview.lock().unwrap().as_mut() {
        p.compare = at;
    }
}

#[tauri::command]
pub fn copy_attributes(
    app: tauri::AppHandle,
    st: S,
    from: Id,
    to: Vec<Id>,
    place: bool,
) -> Result<Value, String> {
    if to.is_empty() {
        return Err("Tidak ada klip tujuan untuk setelan ini.".into());
    }
    let mut commands = vec![Command::CopyAttributes {
        from,
        to: to.clone(),
    }];
    if place {
        let g = st.session.lock().unwrap();
        let s = g.as_ref().ok_or(NO_PROJECT)?;
        let seq = s.editor.sequence(s.seq).ok_or(NO_PROJECT)?;
        let src = seq.clip(from).ok_or("Klip asal sudah tidak ada")?;
        if src.kind == StreamKind::Video {
            let (spot, key) = (src.place, src.chroma);
            for id in &to {
                if seq.clip(*id).is_some_and(|c| c.nested.is_none()) {
                    commands.push(Command::SetChromaKey { clip_id: *id, key });
                }
                commands.push(Command::SetClipPlace { clip_id: *id, place: spot, at: None });
                if !src.keys.is_empty() {
                    commands.push(Command::SetPlaceKeys { clip_id: *id, keys: src.keys.clone(), linear: src.keys_linear });
                }
            }
        }
    }
    commit(&app, "Salin setelan klip", commands)
}

#[tauri::command]
pub fn set_place(app: tauri::AppHandle, st: S, clip_id: Id, place: Option<Place>, at: Option<i64>) -> Result<Value, String> {
    let fps = seq_fps(&st)?;
    let at = at.map(|f| frames_to_time(f, fps));
    commit(&app, "Ubah posisi gambar", vec![Command::SetClipPlace { clip_id, place, at }])
}

/// Take one key away, or change how the picture moves between keys. The last
/// key leaves its place behind for the whole clip.
#[tauri::command]
pub fn set_keys(app: tauri::AppHandle, st: S, clip_id: Id, remove: Option<i64>, linear: bool) -> Result<Value, String> {
    let fps = seq_fps(&st)?;
    let mut keys = {
        let g = st.session.lock().unwrap();
        let s = g.as_ref().ok_or(NO_PROJECT)?;
        let c = s.editor.sequence(s.seq).and_then(|q| q.clip(clip_id)).ok_or("Klip itu sudah tidak ada")?;
        c.keys.iter().map(|k| (time_to_frame(c.start + k.time, fps), *k)).collect::<Vec<_>>()
    };
    let last = keys.last().map(|(_, k)| k.place);
    keys.retain(|(f, _)| Some(*f) != remove);
    let command = if keys.is_empty() {
        Command::SetClipPlace { clip_id, place: last, at: None }
    } else {
        Command::SetPlaceKeys { clip_id, keys: keys.into_iter().map(|(_, k)| k).collect(), linear }
    };
    commit(&app, if remove.is_some() { "Hapus keyframe" } else { "Ubah gerak" }, vec![command])
}

/// Speed in percent; what comes after the clip moves with its new end.
#[tauri::command]
pub fn set_speed(app: tauri::AppHandle, clip_id: Id, percent: f64, reverse: bool) -> Result<Value, String> {
    if !(10.0..=1000.0).contains(&percent) {
        return Err("Kecepatan harus antara 10 dan 1000 persen.".into());
    }
    let n = (percent * 10.0).round() as i64;
    let speed = Rational::new(if reverse { -n } else { n }, 1000);
    commit(&app, "Ubah kecepatan", vec![Command::SetClipSpeed { clip_id, speed, ripple: true }])
}

/// Let the speed change evenly from the first to the last frame of a clip.
#[tauri::command]
pub fn set_speed_ramp(app: tauri::AppHandle, clip_id: Id, from: f64, to: f64) -> Result<Value, String> {
    if [from, to].iter().any(|p| !(10.0..=1000.0).contains(p)) {
        return Err("Kecepatan harus antara 10 dan 1000 persen.".into());
    }
    let speed = |p: f64| Rational::new((p * 10.0).round() as i64, 1000);
    commit(&app, "Ubah kecepatan bertahap", vec![Command::SetClipSpeedRamp { clip_id, from: speed(from), to: speed(to), ripple: true }])
}

/// Insert the picture under the playhead as a still of `frames` frames;
/// everything after it moves back and stays in sync.
#[tauri::command]
pub fn freeze_frame(app: tauri::AppHandle, st: S, clip_id: Id, at: i64, frames: i64) -> Result<Value, String> {
    let fps = seq_fps(&st)?;
    let t = frames_to_time(at, fps);
    let commands = {
        let g = st.session.lock().unwrap();
        let s = g.as_ref().ok_or(NO_PROJECT)?;
        let seq = s.editor.sequence(s.seq).ok_or(NO_PROJECT)?;
        let c = seq.clip(clip_id).ok_or("Klip itu sudah tidak ada")?;
        if c.kind != StreamKind::Video || c.nested.is_some() || !c.range().contains(t) {
            return Err("Taruh playhead di dalam klip gambar yang bukan compound.".into());
        }
        let (ti, _) = seq.find_clip(clip_id).unwrap();
        let mut source = c.to_source(t);
        if c.speed.is_negative() {
            source = source + frames_to_time(1, fps).mul(c.speed);
        }
        let id = new_id();
        let still = ClipSpec {
            clip_id: id,
            track_id: seq.tracks[ti].id,
            asset_id: c.asset_id,
            kind: StreamKind::Video,
            source_in: Rational::ZERO,
        };
        let place = if c.keys.is_empty() { c.place } else { Some(place_at(&c.keys, c.keys_linear, t - c.start)) };
        vec![
            Command::PlaceClips { clips: vec![still], at: t, duration: frames_to_time(frames, fps), mode: PlaceMode::Insert },
            Command::SetClipSpeed { clip_id: id, speed: Rational::ZERO, ripple: false },
            Command::ShiftSource { clip_id: id, delta: source },
            Command::SetClipGrade { clip_id: id, grade: c.grade.clone() },
            Command::SetClipPlace { clip_id: id, place, at: None },
            Command::SetChromaKey { clip_id: id, key: c.chroma },
        ]
    };
    commit(&app, "Tahan gambar", commands)
}

/// Blend from the previous clip over `frames`; 0 is a plain cut.
#[tauri::command]
pub fn set_dissolve(app: tauri::AppHandle, st: S, clip_id: Id, frames: i64) -> Result<Value, String> {
    let duration = frames_to_time(frames, seq_fps(&st)?);
    commit(&app, "Ubah peralihan", vec![Command::SetDissolve { clip_id, duration }])
}

// ---------- sound ----------

#[tauri::command]
pub fn set_clip_fades(
    app: tauri::AppHandle,
    st: S,
    clip_id: Id,
    fade_in: i64,
    fade_out: i64,
) -> Result<Value, String> {
    let fps = seq_fps(&st)?;
    commit(
        &app,
        "Ubah fade",
        vec![Command::SetClipFades {
            clip_id,
            fade_in: frames_to_time(fade_in, fps),
            fade_out: frames_to_time(fade_out, fps),
        }],
    )
}

#[tauri::command]
pub fn set_track_mix(
    app: tauri::AppHandle,
    track_id: Id,
    gain_db: Option<f32>,
    pan: Option<f32>,
    fx: Option<TrackFx>,
) -> Result<Value, String> {
    commit(
        &app,
        "Ubah mixer",
        vec![Command::SetTrackMix {
            track_id,
            gain_db,
            pan,
            fx,
        }],
    )
}

#[tauri::command]
pub fn set_master(app: tauri::AppHandle, master: Master) -> Result<Value, String> {
    commit(&app, "Ubah master", vec![Command::SetMaster { master }])
}

/// Originals of the assets a plan plays, or the names of those that moved.
pub fn plan_media(
    st: &AppState,
    plan: &render::RenderPlan,
) -> Result<HashMap<Id, MediaRef>, Vec<String>> {
    let g = st.session.lock().unwrap();
    let Some(s) = g.as_ref() else {
        return Err(vec![]);
    };
    let mut out = HashMap::new();
    let mut gone = vec![];
    let ids = plan
        .video
        .iter()
        .flat_map(|v| v.layers.iter().map(|l| l.asset_id))
        .chain(plan.audio.iter().map(|a| a.asset_id));
    for id in ids {
        let Some(a) = s.editor.project.assets.get(&id) else {
            continue;
        };
        if out.contains_key(&id) {
            continue;
        }
        if is_offline(a) && !gone.contains(&a.name) {
            gone.push(a.name.clone());
        }
        let fps = a
            .stream(StreamKind::Video)
            .and_then(|v| v.frame_rate)
            .unwrap_or(Rational::int(25));
        out.insert(
            id,
            MediaRef {
                path: PathBuf::from(&a.path),
                fps,
            },
        );
    }
    if gone.is_empty() {
        Ok(out)
    } else {
        Err(gone)
    }
}

/// Measure the finished mix. The result belongs to the revision it was
/// measured on; later edits make it old, not wrong.
#[tauri::command(async)]
pub fn measure_loudness(
    app: tauri::AppHandle,
    st: S,
    from: i64,
    to: i64,
) -> Result<Value, String> {
    let (plan, revision) = {
        let g = st.session.lock().unwrap();
        let s = g.as_ref().ok_or(NO_PROJECT)?;
        let seq = s.editor.sequence(s.seq).unwrap();
        (render::plan(seq), seq.revision)
    };
    let range = (from.max(0), to.min(plan.total_frames));
    if range.1 <= range.0 || plan.audio.is_empty() {
        return Err("Belum ada suara di timeline untuk diukur.".into());
    }
    let media = plan_media(&st, &plan).map_err(|g| {
        format!("Belum bisa diukur karena file ini pindah: {}.", g.join(", "))
    })?;
    st.stop_work.store(false, Ordering::SeqCst);
    let mut last = Instant::now();
    let r = export::measure(&plan, &media, range, |p| {
        if last.elapsed() > Duration::from_millis(200) {
            last = Instant::now();
            let _ = app.emit("work", json!({ "kind": "loudness", "progress": p }));
        }
        !st.stop_work.load(Ordering::SeqCst)
    });
    let _ = app.emit("work", Value::Null);
    let result = r.map_err(|e| {
        if e.to_string() == export::CANCELLED {
            "Pengukuran dihentikan.".into()
        } else {
            format!("Suara tidak bisa diukur: {e:#}")
        }
    })?;
    *st.loudness.lock().unwrap() = Some(Measured {
        revision,
        from: range.0,
        to: range.1,
        result,
    });
    notify(&app);
    Ok(snapshot(&st))
}

#[tauri::command]
pub fn set_reframe(
    app: tauri::AppHandle,
    width: u32,
    height: u32,
    x: f32,
    y: f32,
) -> Result<Value, String> {
    let reframe = Reframe {
        width,
        height,
        x,
        y,
    };
    commit(&app, "Geser bingkai", vec![Command::SetReframe { reframe }])
}

// ---------- multicam ----------

/// Analysis rate: fine enough for a fraction of a frame, and an hour of
/// sound stays under 350 MB.
const SYNC_RATE: u32 = 24_000;

/// Line cameras up with the master recording by their sound.
#[tauri::command(async)]
pub fn sync_cameras(
    app: tauri::AppHandle,
    st: S,
    master: Id,
    cameras: Vec<Id>,
    group: Option<Id>,
) -> Result<Value, String> {
    let find = |id: Id| -> Result<Asset, String> {
        let g = st.session.lock().unwrap();
        let s = g.as_ref().ok_or(NO_PROJECT)?;
        let a = s.editor.project.assets.get(&id);
        let a = a.ok_or("Media tidak ditemukan")?.clone();
        if is_offline(&a) {
            return Err(format!("{} pindah. Cari filenya dulu.", a.name));
        }
        if a.stream(StreamKind::Audio).is_none() {
            return Err(format!(
                "{} tidak punya suara, jadi tidak bisa disinkronkan lewat suara.",
                a.name
            ));
        }
        Ok(a)
    };
    if cameras.is_empty() || cameras.len() > 4 || cameras.contains(&master) {
        return Err("Pilih satu acuan suara dan 1 sampai 4 kamera lain.".into());
    }
    let m = find(master)?;
    let cams = cameras
        .iter()
        .map(|c| {
            let a = find(*c)?;
            match a.stream(StreamKind::Video) {
                Some(_) => Ok(a),
                None => Err(format!("{} tidak punya gambar.", a.name)),
            }
        })
        .collect::<Result<Vec<_>, String>>()?;
    let sound = |a: &Asset| {
        let _ = app.emit("work", json!({ "kind": "sync", "name": a.name }));
        alur_media::decode::decode_audio_mono(Path::new(&a.path), SYNC_RATE)
            .map_err(|e| format!("Suara {} tidak bisa dibaca: {e:#}", a.name))
    };
    st.stop_work.store(false, Ordering::SeqCst);
    let done = (|| -> Result<Vec<(Id, sync::SyncResult)>, String> {
        let ms = sound(&m)?;
        let mut out = vec![];
        for c in &cams {
            let cs = sound(c)?;
            if st.stop_work.load(Ordering::SeqCst) {
                return Err("Sinkronisasi dihentikan.".into());
            }
            if ms.len().min(cs.len()) < SYNC_RATE as usize {
                return Err(format!("{} terlalu pendek untuk disinkronkan.", c.name));
            }
            let reach = ms.len().max(cs.len()) as f64 / SYNC_RATE as f64;
            out.push((c.id, sync::find_offset(&ms, &cs, SYNC_RATE, reach)));
        }
        Ok(out)
    })();
    let _ = app.emit("work", Value::Null);
    let done = done?;
    {
        let mut g = st.session.lock().unwrap();
        let s = g.as_mut().ok_or(NO_PROJECT)?;
        let groups = &mut s.editor.project.sync_groups;
        let id = group.filter(|g| groups.contains_key(g)).unwrap_or_else(new_id);
        let g = groups.entry(id).or_insert_with(|| SyncGroup {
            id,
            name: m.name.clone(),
            master_audio: master,
            offsets: Default::default(),
            confidence: Default::default(),
            checks: Default::default(),
        });
        g.offsets.insert(master, Rational::ZERO);
        for (a, r) in done {
            // microseconds: exact enough and short in the project file
            g.offsets
                .insert(a, Rational::new((r.offset_s * 1e6).round() as i64, 1_000_000));
            g.confidence.insert(a, r.confidence);
            g.checks.insert(
                a,
                r.checks
                    .iter()
                    .map(|c| (c.offset_s - r.offset_s) as f32)
                    .collect(),
            );
        }
        s.dirty = true;
    }
    save_now(&app);
    notify(&app);
    Ok(snapshot(&st))
}

/// Correct an offset by hand; pieces already on the timeline move with it.
#[tauri::command]
pub fn set_offset(
    app: tauri::AppHandle,
    st: S,
    group: Id,
    asset_id: Id,
    frames: f64,
) -> Result<Value, String> {
    if !frames.is_finite() || frames.abs() > 1e8 {
        return Err("Isi selisih dalam frame.".into());
    }
    let fps = seq_fps(&st)?;
    let new = Rational::new((frames * 1000.0).round() as i64, 1000).div(fps);
    let moves = {
        let g = st.session.lock().unwrap();
        let s = g.as_ref().ok_or(NO_PROJECT)?;
        let groups = &s.editor.project.sync_groups;
        let old = *groups
            .get(&group)
            .and_then(|g| g.offsets.get(&asset_id))
            .ok_or("Kamera itu tidak ada di grup sinkron ini.")?;
        let seq = s.editor.sequence(s.seq).unwrap();
        let clips = seq.tracks.iter().flat_map(|t| t.clips.iter());
        clips
            .filter(|c| c.multicam == Some(group) && c.asset_id == asset_id)
            .map(|c| Command::ShiftSource {
                clip_id: c.id,
                delta: new - old,
            })
            .collect::<Vec<_>>()
    };
    if !moves.is_empty() {
        commit(&app, "Geser sinkronisasi", moves)?;
    }
    {
        let mut g = st.session.lock().unwrap();
        let s = g.as_mut().ok_or(NO_PROJECT)?;
        if let Some(g) = s.editor.project.sync_groups.get_mut(&group) {
            g.offsets.insert(asset_id, new);
            // the measured figures were about the old offset
            g.confidence.remove(&asset_id);
            g.checks.remove(&asset_id);
        }
        s.dirty = true;
    }
    save_now(&app);
    notify(&app);
    Ok(snapshot(&st))
}

#[tauri::command]
pub fn remove_group(app: tauri::AppHandle, st: S, group: Id) -> Result<Value, String> {
    {
        let mut g = st.session.lock().unwrap();
        let s = g.as_mut().ok_or(NO_PROJECT)?;
        let seq = s.editor.sequence(s.seq).unwrap();
        let mut clips = seq.tracks.iter().flat_map(|t| t.clips.iter());
        if clips.any(|c| c.multicam == Some(group)) {
            return Err("Grup ini masih dipakai di timeline. Hapus klip multicam-nya dulu.".into());
        }
        s.editor.project.sync_groups.remove(&group);
        s.dirty = true;
    }
    save_now(&app);
    notify(&app);
    Ok(snapshot(&st))
}

/// Put the stretch every camera covers on the timeline, with master sound.
#[tauri::command]
pub fn place_multicam(
    app: tauri::AppHandle,
    st: S,
    group: Id,
    at_frame: i64,
    video_track: Option<Id>,
    audio_track: Option<Id>,
) -> Result<Value, String> {
    let (Some(video_track), Some(audio_track)) = (video_track, audio_track) else {
        return Err("Pilih dulu track tujuan video dan audio di layar Edit.".into());
    };
    let cmds = {
        let g = st.session.lock().unwrap();
        let s = g.as_ref().ok_or(NO_PROJECT)?;
        let fps = s.editor.sequence(s.seq).unwrap().frame_rate;
        let p = &s.editor.project;
        let g = p.sync_groups.get(&group).ok_or("Grup sinkron tidak ditemukan.")?;
        let (mut from, mut to) = (Rational::ZERO, None::<Rational>);
        let mut first = None;
        for (id, off) in &g.offsets {
            let a = p.assets.get(id).ok_or("Media tidak ditemukan")?;
            let kind = if *id == g.master_audio {
                StreamKind::Audio
            } else {
                first = first.or(Some((a.name.to_lowercase(), *id))).min(Some((a.name.to_lowercase(), *id)));
                StreamKind::Video
            };
            let d = a.duration(kind).ok_or("Media tidak lengkap")?;
            from = from.max(Rational::ZERO - *off);
            to = Some(to.map_or(d - *off, |t| t.min(d - *off)));
        }
        let (_, cam) = first.ok_or("Grup ini belum punya kamera.")?;
        // whole frames inside the shared stretch
        let from = frames_to_time(from.mul(fps).floor() + 1, fps);
        let n = (to.unwrap_or(from) - from).mul(fps).floor();
        if n < 1 {
            return Err("Rekaman kamera dan acuan suara tidak pernah berjalan bersamaan.".into());
        }
        let clip = new_id();
        let spec = |clip_id, track_id, asset_id, kind, source_in| ClipSpec {
            clip_id,
            track_id,
            asset_id,
            kind,
            source_in,
        };
        vec![
            Command::PlaceClips {
                clips: vec![
                    spec(clip, video_track, cam, StreamKind::Video, from + g.offsets[&cam]),
                    spec(new_id(), audio_track, g.master_audio, StreamKind::Audio, from + g.offsets[&g.master_audio]),
                ],
                at: frames_to_time(at_frame.max(0), fps),
                duration: frames_to_time(n, fps),
                mode: PlaceMode::Insert,
            },
            Command::SetMulticam {
                clip_id: clip,
                sync_group: Some(group),
            },
        ]
    };
    commit(&app, "Taruh multicam", cmds)
}

/// Use another camera from `at_frame` to the end of the piece under it.
#[tauri::command]
pub fn switch_angle(
    app: tauri::AppHandle,
    st: S,
    clip_id: Id,
    asset_id: Id,
    at_frame: i64,
) -> Result<Value, String> {
    let cmd = {
        let g = st.session.lock().unwrap();
        let s = g.as_ref().ok_or(NO_PROJECT)?;
        let seq = s.editor.sequence(s.seq).unwrap();
        let (ti, ci) = seq.find_clip(clip_id).ok_or("Klip itu sudah tidak ada.")?;
        let c = &seq.tracks[ti].clips[ci];
        let sync_group = c.multicam.ok_or("Klip ini bukan multicam.")?;
        let at = frames_to_time(at_frame, seq.frame_rate).max(c.start);
        if at >= c.end() {
            return Err("Playhead di luar klip multicam.".into());
        }
        Command::SelectAngle {
            track_id: seq.tracks[ti].id,
            range: TimeRange::from_bounds(at, c.end()),
            sync_group,
            angle_asset: asset_id,
        }
    };
    commit(&app, "Ganti kamera", vec![cmd])
}

// ---------- story ----------

fn read_text(path: &str) -> Result<String, String> {
    let name = media_files::file_name(&path.replace('\\', "/"));
    let b = std::fs::read(path).map_err(|e| format!("{name} tidak bisa dibaca: {e}"))?;
    if b.starts_with(b"PK") {
        return Err(format!(
            "{name} adalah dokumen Word. Simpan dulu sebagai .txt, .md, atau .csv."
        ));
    }
    if b.len() > 8 << 20 {
        return Err(format!("{name} terlalu besar untuk sebuah naskah."));
    }
    // Excel on Windows still writes some CSV files in Latin-1
    Ok(String::from_utf8(b).unwrap_or_else(|e| e.into_bytes().iter().map(|c| *c as char).collect()))
}

#[tauri::command]
pub fn import_rundown(app: tauri::AppHandle, path: String) -> Result<Value, String> {
    let csv = path.to_lowercase().ends_with(".csv");
    let items = text::parse_rundown(&read_text(&path)?, csv).map_err(|_| {
        "Tidak ada bagian yang ditemukan. Pakai judul Markdown, daftar bernomor, atau CSV dengan kolom Bagian.".to_string()
    })?;
    commit(&app, "Impor naskah", vec![Command::SetRundown { items }])
}

#[tauri::command]
pub fn set_rundown(app: tauri::AppHandle, items: Vec<Value>) -> Result<Value, String> {
    let items = items
        .into_iter()
        .map(|mut v| {
            if v["id"].is_null() {
                v["id"] = json!(new_id());
            }
            serde_json::from_value(v).map_err(err)
        })
        .collect::<Result<Vec<RundownItem>, String>>()?;
    commit(&app, "Ubah rundown", vec![Command::SetRundown { items }])
}

/// Attach what is said in a recording, from a subtitle file of it.
#[tauri::command]
pub fn import_transcript(
    app: tauri::AppHandle,
    st: S,
    asset_id: Id,
    path: String,
) -> Result<Value, String> {
    let mut lines = text::parse_cues(&read_text(&path)?)
        .map_err(|_| "File ini tidak berisi teks berwaktu. Pakai .srt atau .vtt.".to_string())?;
    {
        let mut g = st.session.lock().unwrap();
        let s = g.as_mut().ok_or(NO_PROJECT)?;
        let a = s.editor.project.assets.get_mut(&asset_id);
        let a = a.ok_or("Media tidak ditemukan")?;
        let d = a
            .duration(StreamKind::Audio)
            .or(a.duration(StreamKind::Video))
            .unwrap_or(Rational::ZERO);
        lines.retain(|l| l.range.start < d);
        if lines.is_empty() {
            return Err(format!("Semua waktu di file ini lewat dari akhir {}.", a.name));
        }
        for l in lines.iter_mut() {
            l.range = TimeRange::from_bounds(l.range.start, l.range.end().min(d));
        }
        a.transcript = lines;
        s.dirty = true;
    }
    save_now(&app);
    notify(&app);
    Ok(snapshot(&st))
}

/// Every transcript, in seconds of its source: start, end, text, words.
#[tauri::command]
pub fn get_transcript(st: S) -> Result<Value, String> {
    let g = st.session.lock().unwrap();
    let s = g.as_ref().ok_or(NO_PROJECT)?;
    let all = s.editor.project.assets.values();
    Ok(json!(all
        .filter(|a| !a.transcript.is_empty())
        .map(|a| (
            a.id.to_string(),
            json!(a
                .transcript
                .iter()
                .map(|l| {
                    let words: Vec<_> = l.words.iter().map(|w| (w.range.start.to_f64(), w.range.end().to_f64(), &w.text)).collect();
                    json!([l.range.start.to_f64(), l.range.end().to_f64(), l.text, words])
                })
                .collect::<Vec<_>>())
        ))
        .collect::<serde_json::Map<_, _>>()))
}

/// Append a stretch of a recording to a rundown part, starting its story
/// section when it has none yet.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub fn add_quote(
    app: tauri::AppHandle,
    st: S,
    asset_id: Id,
    from_s: f64,
    to_s: f64,
    section: Id,
    video_track: Option<Id>,
    audio_track: Option<Id>,
) -> Result<Value, String> {
    let cmds = {
        let g = st.session.lock().unwrap();
        let s = g.as_ref().ok_or(NO_PROJECT)?;
        let seq = s.editor.sequence(s.seq).unwrap();
        let fps = seq.frame_rate;
        let a = s.editor.project.assets.get(&asset_id);
        let a = a.ok_or("Media tidak ditemukan")?;
        let start = frames_to_time((from_s * fps.to_f64()).floor().max(0.0) as i64, fps);
        let mut clips = vec![];
        let mut room = None::<Rational>;
        for (kind, track) in [
            (StreamKind::Video, video_track),
            (StreamKind::Audio, audio_track),
        ] {
            if let (Some(d), Some(track_id)) = (a.duration(kind), track) {
                room = Some(room.map_or(d, |r| r.min(d)));
                clips.push(ClipSpec {
                    clip_id: new_id(),
                    track_id,
                    asset_id,
                    kind,
                    source_in: start,
                });
            }
        }
        let room = room.ok_or("Pilih track tujuan di layar Edit dulu.")? - start;
        let frames = ((to_s * fps.to_f64()).ceil() as i64 - time_to_frame(start, fps))
            .min(room.mul(fps).floor());
        if frames < 1 {
            return Err("Kutipan ini lebih pendek dari satu frame.".into());
        }
        let duration = frames_to_time(frames, fps);
        let beat = seq.story.iter().position(|b| b.id == section);
        let place = |at| Command::PlaceClips {
            clips: clips.clone(),
            at,
            duration,
            mode: PlaceMode::Insert,
        };
        let next = |i: usize| seq.story.get(i);
        // material inserted at a section start joins that section, so the
        // section after ours is moved along by hand
        let push_back = |b: &StoryBeat| {
            [
                Command::RemoveStoryBeat { beat_id: b.id },
                Command::AddStoryBeat {
                    beat_id: b.id,
                    time: b.time + duration,
                    title: b.title.clone(),
                },
            ]
        };
        let mut cmds = vec![];
        match beat {
            Some(i) => {
                let after = next(i + 1);
                cmds.push(place(after.map_or(seq.duration(), |b| b.time)));
                cmds.extend(after.into_iter().flat_map(push_back));
            }
            None => {
                let i = seq.rundown.iter().position(|r| r.id == section);
                let i = i.ok_or("Bagian rundown itu sudah tidak ada.")?;
                let later: Vec<Id> = seq.rundown[i + 1..].iter().map(|r| r.id).collect();
                let after = seq.story.iter().find(|b| later.contains(&b.id));
                let at = after.map_or(seq.duration(), |b| b.time);
                cmds.push(place(at));
                cmds.extend(after.into_iter().flat_map(push_back));
                cmds.push(Command::AddStoryBeat {
                    beat_id: section,
                    time: at,
                    title: seq.rundown[i].title.clone(),
                });
            }
        }
        cmds
    };
    commit(&app, "Tambah kutipan", cmds)
}

/// Quiet stretches of the first audio track, in timeline frames, leaving a
/// quarter second of air on both sides and anything under a Story Lock.
#[tauri::command(async)]
pub fn find_pauses(st: S, min_s: f64) -> Result<Value, String> {
    let (clips, fps, locks) = {
        let g = st.session.lock().unwrap();
        let s = g.as_ref().ok_or(NO_PROJECT)?;
        let seq = s.editor.sequence(s.seq).unwrap();
        let t = seq.tracks.iter().find(|t| t.kind == StreamKind::Audio);
        let clips = t.map(|t| t.clips.clone()).unwrap_or_default();
        (clips, seq.frame_rate, seq.locks.clone())
    };
    let per_s = visuals::PEAKS_PER_SEC as f64;
    let mut out = vec![];
    for c in clips.iter().filter(|c| c.nested.is_none() && c.speed > Rational::ZERO) {
        let r = peaks_response(&st, c.asset_id);
        if r.status() != 200 {
            continue;
        }
        let p = r.body();
        let from = (c.source_in.to_f64() * per_s) as usize;
        let to = (c.source_range().end().to_f64() * per_s) as usize;
        let p = &p[from.min(p.len())..to.min(p.len())];
        if p.is_empty() {
            continue;
        }
        // quiet = near this clip's own room tone, and never above -30 dBFS
        let mut sorted = p.to_vec();
        sorted.sort_unstable();
        let floor = sorted[sorted.len() / 10] as f64;
        let limit = (floor * 2.0 + 1.0).min(8.0);
        let mut run = None;
        let ramp = c.ramp();
        for i in 0..=p.len() {
            let quiet = i < p.len() && p[i] as f64 <= limit;
            match (quiet, run) {
                (true, None) => run = Some(i),
                (false, Some(a)) => {
                    run = None;
                    let (a, b) = (ramp.time_at(a as f64 / per_s) + 0.25, ramp.time_at(i as f64 / per_s) - 0.25);
                    if b - a + 0.5 < min_s || b <= a {
                        continue;
                    }
                    let f = |s: f64| time_to_frame(c.start, fps) + (s * fps.to_f64()).round() as i64;
                    let (x, y) = (f(a), f(b).min(time_to_frame(c.end(), fps)));
                    let r = TimeRange::from_bounds(frames_to_time(x, fps), frames_to_time(y.max(x + 1), fps));
                    if y > x && !locks.iter().any(|l| l.range.overlaps(&r)) {
                        out.push(json!({ "start": x, "end": y }));
                    }
                }
                _ => {}
            }
        }
    }
    Ok(json!(out))
}

/// Ripple out several ranges as one undo step.
#[tauri::command]
pub fn cut_pauses(app: tauri::AppHandle, st: S, ranges: Vec<(i64, i64)>) -> Result<Value, String> {
    let fps = seq_fps(&st)?;
    let mut ranges: Vec<_> = ranges.into_iter().filter(|(a, b)| b > a).collect();
    if ranges.is_empty() {
        return Err("Pilih minimal satu jeda.".into());
    }
    // from the back, so earlier positions stay valid
    ranges.sort_by_key(|r| std::cmp::Reverse(r.0));
    let cmds = ranges
        .into_iter()
        .map(|(a, b)| Command::RippleDelete {
            range: TimeRange::from_bounds(frames_to_time(a, fps), frames_to_time(b, fps)),
        })
        .collect();
    commit(&app, "Potong jeda", cmds)
}

/// Write the rundown parts without footage to a text file.
#[tauri::command]
pub fn save_gaps(st: S, folder: String) -> Result<String, String> {
    let g = st.session.lock().unwrap();
    let s = g.as_ref().ok_or(NO_PROJECT)?;
    let seq = s.editor.sequence(s.seq).unwrap();
    let mut out = format!("Rekaman yang belum ada, {}\n\n", s.editor.project.name);
    let mut n = 0;
    for (i, r) in seq.rundown.iter().enumerate() {
        if seq.story.iter().any(|b| b.id == r.id) {
            continue;
        }
        n += 1;
        out += &format!("{}. {}", i + 1, r.title);
        if let Some(t) = r.target_s {
            out += &format!(" ({t} detik)");
        }
        out += "\n";
        for l in r.note.lines() {
            out += &format!("   {l}\n");
        }
    }
    if n == 0 {
        return Err("Semua bagian rundown sudah punya rekaman.".into());
    }
    let to = deliver::free_name(&Path::new(&folder).join("Rekaman kurang.txt"));
    std::fs::write(&to, out).map_err(|e| format!("Daftar gagal disimpan: {e}"))?;
    Ok(to.to_string_lossy().replace('\\', "/"))
}

fn texts(st: &S) -> Result<Vec<Subtitle>, String> {
    let g = st.session.lock().unwrap();
    let s = g.as_ref().ok_or("Tidak ada proyek yang terbuka")?;
    Ok(s.editor.sequence(s.seq).unwrap().subtitles.clone())
}

/// Charts and counters need numbers they can draw.
fn check_numbers(text: &str, style: TextStyle) -> Result<(), String> {
    match style {
        TextStyle::Chart => match motion::chart(text) {
            Ok(_) => Ok(()),
            Err(0) => Err(format!("Grafik butuh 1 sampai {} baris seperti \"Jakarta: 45\".", motion::MAX_ROWS)),
            Err(n) => Err(format!("Baris {n} belum punya angka. Tulis seperti \"Jakarta: 45\", tanpa angka minus.")),
        },
        TextStyle::Counter if motion::Number::read(text.lines().next().unwrap_or("")).is_none() => {
            Err("Baris pertama harus berisi angka, misalnya \"1.250\" atau \"Rp 40 juta\", tanpa angka minus.".into())
        }
        _ => Ok(()),
    }
}

/// Give the still texts of the timeline motion, and the story sections
/// titles. One step in the history.
#[tauri::command]
pub fn auto_motion(app: tauri::AppHandle, st: S, moving: bool, titles: bool) -> Result<Value, String> {
    let made = {
        let g = st.session.lock().unwrap();
        let s = g.as_ref().ok_or(NO_PROJECT)?;
        motion::auto(s.editor.sequence(s.seq).unwrap(), moving, titles)
    };
    if made.moved + made.titles == 0 {
        return Err(match (moving, titles) {
            (false, false) => "Centang dulu yang mau dibuat.".into(),
            (true, false) => "Tidak ada teks diam di timeline.".into(),
            (false, true) => "Tidak ada bagian cerita yang butuh judul. Bagiannya harus punya nama, minimal satu detik, dan belum berjudul di awalnya.".to_string(),
            _ => "Tidak ada teks diam atau bagian cerita tanpa judul.".into(),
        });
    }
    let mut v = commit(&app, "Animasi otomatis", vec![Command::SetSubtitles { subtitles: made.texts }])?;
    v["auto_motion"] = json!({ "moved": made.moved, "titles": made.titles });
    Ok(v)
}

/// Add a text, change one, or take it away with an empty `text`.
#[tauri::command]
pub fn set_text(
    app: tauri::AppHandle,
    st: S,
    id: Option<Id>,
    text: String,
    style: TextStyle,
    motion: Motion,
    accent: [u8; 3],
    start: i64,
    end: i64,
) -> Result<Value, String> {
    let text = text.trim().to_string();
    if text.chars().count() > 500 {
        return Err("Teks terlalu panjang. Batasnya 500 huruf.".into());
    }
    if start < 0 || end <= start {
        return Err("Akhir teks harus setelah awalnya.".into());
    }
    if !text.is_empty() {
        check_numbers(&text, style)?;
    }
    // another style may not know the motion that was chosen
    let motion = match motion {
        m if style.motions().contains(&m) => m,
        _ => style.usual_motion(),
    };
    let fps = seq_fps(&st)?;
    let range = TimeRange::from_bounds(frames_to_time(start, fps), frames_to_time(end, fps));
    let mut subtitles = texts(&st)?;
    let label = match (id, text.is_empty()) {
        (None, true) => return Err("Tulis teksnya dulu.".into()),
        (None, false) => {
            subtitles.push(Subtitle { id: new_id(), range, text, style, motion, accent });
            "Tambah teks"
        }
        (Some(id), true) => {
            subtitles.retain(|t| t.id != id);
            "Hapus teks"
        }
        (Some(id), false) => {
            let t = subtitles.iter_mut().find(|t| t.id == id).ok_or("Teks itu sudah tidak ada")?;
            *t = Subtitle { id, range, text, style, motion, accent };
            "Ubah teks"
        }
    };
    commit(&app, label, vec![Command::SetSubtitles { subtitles }])
}

#[tauri::command]
pub fn import_subtitles(app: tauri::AppHandle, st: S, path: String) -> Result<Value, String> {
    // titles and names stay
    let mut subtitles = texts(&st)?;
    subtitles.retain(|t| t.style != TextStyle::Caption);
    let read = text::parse_cues(&read_text(&path)?)
        .map_err(|_| "File ini tidak berisi subtitle. Pakai .srt atau .vtt.".to_string())?
        .into_iter()
        .map(|l| Subtitle::still(l.range, l.text, TextStyle::Caption));
    subtitles.extend(read);
    commit(&app, "Impor subtitle", vec![Command::SetSubtitles { subtitles }])
}

// ---------- markers, media organisation, layout ----------

#[tauri::command]
pub fn add_marker(app: tauri::AppHandle, st: S, at_frame: i64, label: String) -> Result<Value, String> {
    let time = frames_to_time(at_frame.max(0), seq_fps(&st)?);
    commit(
        &app,
        "Tambah marker",
        vec![Command::AddMarker {
            marker_id: new_id(),
            time,
            label: label.trim().into(),
            anchor: MarkerAnchor::Content,
        }],
    )
}

#[tauri::command]
pub fn remove_marker(app: tauri::AppHandle, marker_id: Id) -> Result<Value, String> {
    commit(&app, "Hapus marker", vec![Command::RemoveMarker { marker_id }])
}

#[tauri::command]
pub fn set_asset_meta(
    app: tauri::AppHandle,
    st: S,
    asset_id: Id,
    bin: Option<String>,
    favorite: Option<bool>,
) -> Result<Value, String> {
    {
        let mut g = st.session.lock().unwrap();
        let s = g.as_mut().ok_or(NO_PROJECT)?;
        let a = s.editor.project.assets.get_mut(&asset_id);
        let a = a.ok_or("Media tidak ditemukan")?;
        if let Some(b) = bin {
            a.bin = b.trim().chars().take(60).collect();
        }
        if let Some(f) = favorite {
            a.favorite = f;
        }
        s.dirty = true;
    }
    save_now(&app);
    notify(&app);
    Ok(snapshot(&st))
}

fn ui_file(st: &AppState) -> Result<PathBuf, String> {
    let p = project_path(st)?;
    Ok(p.parent().unwrap_or(Path::new(".")).join("cache/ui.json"))
}

/// How the screens were left: open screen, zoom, export choices. Not part
/// of the project; losing it costs nothing but a click.
#[tauri::command]
pub fn ui_state(st: S) -> Result<Value, String> {
    let b = std::fs::read(ui_file(&st)?).unwrap_or_default();
    Ok(serde_json::from_slice(&b).unwrap_or(Value::Null))
}

#[tauri::command]
pub fn save_ui_state(st: S, state: Value) -> Result<(), String> {
    let f = ui_file(&st)?;
    std::fs::create_dir_all(f.parent().unwrap()).map_err(err)?;
    let tmp = f.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec(&state).map_err(err)?).map_err(err)?;
    std::fs::rename(&tmp, &f).map_err(err)
}
