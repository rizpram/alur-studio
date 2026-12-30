//! Commands behind automatic cutting (Story) and mixing (Mix). Everything is
//! worked out on this computer and lands as one undo step.

use crate::*;
use alur_core::render::RenderPlan;
use alur_media::auto::{self, CutOptions, Hearing, Kind, Role};
use alur_media::export::{MediaRef, CANCELLED};
use alur_media::listen::{listen, Heard};

const NO_PROJECT: &str = "Tidak ada proyek yang terbuka";

fn sequence(st: &AppState) -> Result<Sequence, String> {
    let g = st.session.lock().unwrap();
    let s = g.as_ref().ok_or(NO_PROJECT)?;
    Ok(s.editor.sequence(s.seq).ok_or(NO_PROJECT)?.clone())
}

fn stopped(st: &AppState) -> bool {
    st.stop_work.load(Ordering::SeqCst)
}

/// Listen to every recording the timeline plays, or read what was heard
/// before: kept beside the waveforms by content fingerprint.
fn hear(app: &tauri::AppHandle, st: &AppState, plan: &RenderPlan) -> Result<Hearing, String> {
    let mut out = Hearing::new();
    for s in &plan.audio {
        if out.contains_key(&s.asset_id) {
            continue;
        }
        let Some((a, _, dir)) = asset_of(st, s.asset_id) else { continue };
        let Some(d) = a.duration(StreamKind::Audio) else { continue };
        let file = dir.with_file_name("heard").join(format!("{}.u8", a.fingerprint));
        if let Some(h) = std::fs::read(&file).ok().and_then(|b| Heard::from_bytes(&b)) {
            out.insert(a.id, h);
            continue;
        }
        let mut last = Instant::now();
        let h = listen(Path::new(&a.path), d.to_f64(), |p| {
            if last.elapsed() > Duration::from_millis(200) {
                last = Instant::now();
                let _ = app.emit("work", json!({ "kind": "listen", "name": a.name, "progress": p }));
            }
            !stopped(st)
        })
        .map_err(|e| {
            if e.to_string() == CANCELLED {
                "Pemeriksaan suara dihentikan.".into()
            } else {
                format!("Suara {} tidak bisa dibaca: {e:#}", a.name)
            }
        })?;
        let tmp = file.with_extension(format!("{}.tmp", new_id()));
        let _ = std::fs::create_dir_all(file.parent().unwrap())
            .and_then(|_| std::fs::write(&tmp, h.to_bytes()))
            .and_then(|_| std::fs::rename(&tmp, &file));
        out.insert(a.id, h);
    }
    Ok(out)
}

/// The sound of the timeline and where its files are.
fn sound(st: &AppState, seq: &Sequence) -> Result<(RenderPlan, HashMap<Id, MediaRef>), String> {
    let mut plan = render::plan(seq);
    // only files with sound have to be there
    plan.video.clear();
    if plan.audio.is_empty() {
        return Err("Belum ada suara di timeline. Taruh rekaman dulu.".into());
    }
    let media = screens::plan_media(st, &plan)
        .map_err(|g| format!("Suara belum bisa diperiksa karena file ini pindah: {}.", g.join(", ")))?;
    Ok((plan, media))
}

/// Stretches without speech, to review before anything is cut.
#[tauri::command(async)]
pub fn find_pauses(app: tauri::AppHandle, st: S, options: CutOptions) -> Result<Value, String> {
    if !(0.3..=60.0).contains(&options.min_s) || !(0.0..options.min_s).contains(&options.keep_s) {
        return Err("Sisa jeda harus lebih pendek dari jeda minimal.".into());
    }
    let seq = sequence(&st)?;
    let (plan, _) = sound(&st, &seq)?;
    st.stop_work.store(false, Ordering::SeqCst);
    let heard = hear(&app, &st, &plan);
    let _ = app.emit("work", Value::Null);
    let found = auto::find_slices(&seq, &heard?, options);
    let mut v = json!(found);
    v["revision"] = json!(seq.revision);
    Ok(v)
}

/// Cut several ranges out as one undo step, or with `split` only cut the
/// clips at their edges. `steady` tracks play on through the cuts.
#[tauri::command]
pub fn cut_pauses(app: tauri::AppHandle, st: S, ranges: Vec<(i64, i64)>, steady: Vec<Id>, split: bool) -> Result<Value, String> {
    let fps = seq_fps(&st)?;
    let ranges: Vec<TimeRange> = ranges
        .into_iter()
        .filter(|(a, b)| b > a)
        .map(|(a, b)| TimeRange::from_bounds(frames_to_time(a, fps), frames_to_time(b, fps)))
        .collect();
    if ranges.is_empty() {
        return Err("Pilih minimal satu bagian.".into());
    }
    if !split {
        return commit(&app, "Potong otomatis", vec![Command::CutRanges { ranges, steady }]);
    }
    let ids: Vec<Id> = sequence(&st)?.tracks.iter().filter(|t| !t.locked && !steady.contains(&t.id)).map(|t| t.id).collect();
    let blade = |at| Command::Blade { at, track_ids: Some(ids.clone()) };
    commit(&app, "Belah otomatis", ranges.iter().flat_map(|r| [blade(r.start), blade(r.end())]).collect())
}

#[tauri::command(async)]
pub fn auto_mix(app: tauri::AppHandle, st: S, kind: Kind, target: f64, roles: HashMap<Id, Role>) -> Result<Value, String> {
    if !(-40.0..=-5.0).contains(&target) {
        return Err("Target loudness di luar batas.".into());
    }
    let seq = sequence(&st)?;
    let (plan, media) = sound(&st, &seq)?;
    st.stop_work.store(false, Ordering::SeqCst);
    let done = hear(&app, &st, &plan).and_then(|heard| {
        let mut last = Instant::now();
        auto::mix(&seq, &heard, &media, kind, target, &roles, |p| {
            if last.elapsed() > Duration::from_millis(200) {
                last = Instant::now();
                let _ = app.emit("work", json!({ "kind": "automix", "progress": p }));
            }
            !stopped(&st)
        })
        .map_err(|e| {
            if e.to_string() == CANCELLED {
                "Mix otomatis dihentikan. Tidak ada yang diubah.".into()
            } else {
                format!("Mix otomatis gagal: {e:#}")
            }
        })
    });
    let _ = app.emit("work", Value::Null);
    let m = done?;
    let now = sequence(&st)?;
    if now.id != seq.id || now.revision != seq.revision {
        return Err("Timeline berubah saat mix dihitung, jadi hasilnya tidak dipakai. Jalankan lagi.".into());
    }
    commit(&app, "Mix otomatis", m.commands)?;
    let revision = sequence(&st)?.revision;
    *st.loudness.lock().unwrap() = Some(screens::Measured { sequence: seq.id, revision, from: 0, to: plan.total_frames, result: m.loudness });
    notify(&app);
    let mut v = snapshot(&st);
    v["auto_mix"] = json!(m.tracks);
    Ok(v)
}
