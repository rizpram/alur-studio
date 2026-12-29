//! Where a project's files are: settling paths on open, relinking moved
//! originals by fingerprint, and packing a project to carry elsewhere.

use crate::*;
use alur_media::relink::{self, Wanted};
use std::collections::HashSet;

pub fn file_name(path: &str) -> String {
    path.rsplit('/').next().unwrap_or(path).to_string()
}

fn slashes(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

/// Proxies of one file live in their own folder: cameras reuse names like
/// C0001.MP4 on every card.
pub fn proxy_dir(project: &Path, a: &Asset) -> PathBuf {
    cache_dir(project).join(&a.fingerprint)
}

/// Make stored paths usable on this computer. A project that was moved or
/// unpacked together with its media is picked up from beside the project
/// file; anything still missing stays as it was, for the user to relink.
/// Returns true when a path changed.
pub fn settle_paths(p: &mut Project, project: &Path) -> bool {
    let dir = project.parent().unwrap_or(Path::new("."));
    let mut changed = false;
    for a in p.assets.values_mut() {
        if !Path::new(&a.path).is_absolute() || !Path::new(&a.path).exists() {
            let name = file_name(&a.path);
            let here = [dir.join(&a.path), dir.join("media").join(&name), dir.join(&name)]
                .into_iter()
                .find(|c| {
                    std::fs::metadata(c).is_ok_and(|m| m.is_file() && m.len() == a.size_bytes)
                        && probe::fingerprint(c).is_ok_and(|(fp, _)| fp == a.fingerprint)
                });
            if let Some(c) = here {
                a.path = slashes(&c);
                changed = true;
            }
        }
        let own = proxy_dir(project, a);
        let before = a.proxies.clone();
        a.proxies.retain_mut(|x| {
            if x.source_fingerprint != a.fingerprint {
                return false;
            }
            if Path::new(&x.path).exists() {
                return true;
            }
            let moved = own.join(file_name(&x.path));
            x.path = slashes(&moved);
            moved.exists()
        });
        changed |= a.proxies != before;
    }
    changed
}

/// Point an asset at a file whose content was just checked.
fn adopt(st: &AppState, s: &mut Session, id: Id, path: &Path) {
    let Some(a) = s.editor.project.assets.get_mut(&id) else {
        return;
    };
    a.path = slashes(path);
    a.offline = false;
    let a = a.clone();
    use_sources(st, &a);
    s.dirty = true;
}

/// Look for every moved original under `folder`.
#[tauri::command(async)]
pub fn relink_folder(app: tauri::AppHandle, st: S, folder: String) -> Result<Value, String> {
    let (project, gone): (PathBuf, Vec<Asset>) = {
        let g = st.session.lock().unwrap();
        let s = g.as_ref().ok_or("Tidak ada proyek yang terbuka")?;
        let gone = s.editor.project.assets.values();
        (
            s.path.clone(),
            gone.filter(|a| is_offline(a)).cloned().collect(),
        )
    };
    if gone.is_empty() {
        return Err("Tidak ada file yang pindah.".into());
    }
    let wanted: Vec<Wanted> = gone
        .iter()
        .map(|a| Wanted {
            fingerprint: a.fingerprint.clone(),
            size_bytes: a.size_bytes,
            file_name: file_name(&a.path),
        })
        .collect();
    st.stop_work.store(false, Ordering::SeqCst);
    let mut last = Instant::now();
    let r = relink::locate(Path::new(&folder), &wanted, |n| {
        if last.elapsed() > Duration::from_millis(200) {
            last = Instant::now();
            let _ = app.emit("work", json!({ "kind": "relink", "files": n }));
        }
        !st.stop_work.load(Ordering::SeqCst)
    });
    let _ = app.emit("work", Value::Null);
    let r = r.map_err(|_| format!("Folder {folder} tidak bisa dibuka."))?;
    let mut missing = vec![];
    let mut found = 0;
    {
        let mut g = st.session.lock().unwrap();
        let s = g.as_mut().ok_or("Tidak ada proyek yang terbuka")?;
        if s.path != project {
            return Err("Proyek sudah diganti saat pencarian berjalan.".into());
        }
        for a in &gone {
            match r.found.get(&a.fingerprint) {
                Some(p) => {
                    adopt(&st, s, a.id, p);
                    found += 1;
                }
                None => missing.push(file_name(&a.path)),
            }
        }
    }
    save_now(&app);
    queue_missing_proxies(&app);
    notify(&app);
    let mut v = snapshot(&st);
    v["relink"] = json!({
        "found": found, "missing": missing, "other_content": r.same_name_other_content,
        "files_seen": r.files_seen, "unreadable": r.folders_unreadable, "cancelled": r.cancelled,
    });
    Ok(v)
}

/// Relink one asset to a file the user picked.
#[tauri::command(async)]
pub fn relink_file(
    app: tauri::AppHandle,
    st: S,
    asset_id: Id,
    path: String,
) -> Result<Value, String> {
    let name = file_name(&path.replace('\\', "/"));
    let (fp, _) = probe::fingerprint(Path::new(&path))
        .map_err(|e| format!("{name} tidak bisa dibaca: {e}"))?;
    {
        let mut g = st.session.lock().unwrap();
        let s = g.as_mut().ok_or("Tidak ada proyek yang terbuka")?;
        let a = s
            .editor
            .project
            .assets
            .get(&asset_id)
            .ok_or("Media tidak ditemukan")?;
        if a.fingerprint != fp {
            return Err(format!(
                "Isi {name} berbeda dari {} yang diimpor. Kalau memang ingin memakainya, impor sebagai media baru lalu pakai Ganti.",
                a.name
            ));
        }
        adopt(&st, s, asset_id, Path::new(&path));
    }
    save_now(&app);
    queue_missing_proxies(&app);
    notify(&app);
    Ok(snapshot(&st))
}

#[tauri::command]
pub fn stop_work(st: S) {
    st.stop_work.store(true, Ordering::SeqCst);
}

/// Media any timeline, compound clip, saved version or sync group refers to.
fn used_assets(p: &Project) -> HashSet<Id> {
    let mut out: HashSet<Id> = p
        .sync_groups
        .values()
        .flat_map(|g| g.offsets.keys().copied().chain([g.master_audio]))
        .collect();
    for seq in p
        .sequences
        .values()
        .chain(p.snapshots.values().map(|s| &s.sequence))
    {
        let nested = seq.nested.values().flat_map(|n| n.tracks.iter());
        for t in seq.tracks.iter().chain(nested) {
            out.extend(t.clips.iter().map(|c| c.asset_id));
        }
    }
    out.retain(|id| p.assets.contains_key(id));
    out
}

/// File count and size for both choices of `make_archive`.
#[tauri::command]
pub fn archive_size(st: S) -> Result<Value, String> {
    let g = st.session.lock().unwrap();
    let p = &g
        .as_ref()
        .ok_or("Tidak ada proyek yang terbuka")?
        .editor
        .project;
    let used = used_assets(p);
    let sum = |ids: &mut dyn Iterator<Item = &Asset>| {
        let v: Vec<u64> = ids.map(|a| a.size_bytes).collect();
        json!({ "files": v.len(), "bytes": v.iter().sum::<u64>() })
    };
    Ok(json!({
        "used": sum(&mut p.assets.values().filter(|a| used.contains(&a.id))),
        "all": sum(&mut p.assets.values()),
    }))
}

/// Copy the project and its originals into a new folder that opens on any
/// computer. Paths inside are relative; proxies are rebuilt on opening.
#[tauri::command(async)]
pub fn make_archive(
    app: tauri::AppHandle,
    st: S,
    folder: String,
    used_only: bool,
) -> Result<Value, String> {
    let (mut p, project) = {
        let g = st.session.lock().unwrap();
        let s = g.as_ref().ok_or("Tidak ada proyek yang terbuka")?;
        (s.editor.project.clone(), s.path.clone())
    };
    if used_only {
        let used = used_assets(&p);
        p.assets.retain(|id, _| used.contains(id));
    }
    let gone: Vec<String> = p
        .assets
        .values()
        .filter(|a| is_offline(a))
        .map(|a| file_name(&a.path))
        .collect();
    if !gone.is_empty() {
        return Err(format!(
            "Arsip belum bisa dibuat karena file ini pindah: {}. Cari filenya dulu.",
            gone.join(", ")
        ));
    }
    let stem = project
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or("Proyek".into());
    let out = Path::new(&folder).join(format!("{stem} arsip"));
    let tmp = Path::new(&folder).join(format!("{stem} arsip belum selesai"));
    for x in [&out, &tmp] {
        if x.exists() {
            return Err(format!(
                "{} sudah ada. Pilih folder lain atau pindahkan dulu.",
                x.display()
            ));
        }
    }
    let media = tmp.join("media");
    std::fs::create_dir_all(&media)
        .map_err(|e| format!("Folder arsip tidak bisa dibuat di {folder}: {e}"))?;
    st.stop_work.store(false, Ordering::SeqCst);
    let total: u64 = p.assets.values().map(|a| a.size_bytes).sum();
    let files = p.assets.len();
    let done = (|| -> Result<(), String> {
        let mut taken = vec![];
        let mut bytes = 0u64;
        for a in p.assets.values_mut() {
            if st.stop_work.load(Ordering::SeqCst) {
                return Err("Pembuatan arsip dihentikan.".into());
            }
            let _ = app.emit(
                "work",
                json!({ "kind": "archive", "name": file_name(&a.path), "done": bytes, "total": total }),
            );
            let name = relink::copy_verified(Path::new(&a.path), &media, &a.fingerprint, &mut taken)
                .map_err(|e| format!("Arsip gagal: {e:#}"))?;
            bytes += a.size_bytes;
            a.path = format!("media/{name}");
            a.proxies.clear();
        }
        persist::save(&tmp.join(format!("{stem}.alur")), &mut Editor::new(p))
            .map_err(|e| format!("Arsip gagal: {e}"))?;
        std::fs::rename(&tmp, &out).map_err(|e| format!("Arsip gagal: {e}"))
    })();
    let _ = app.emit("work", Value::Null);
    if let Err(e) = done {
        // created by this call, so nothing of the user's is in it
        let _ = std::fs::remove_dir_all(&tmp);
        return Err(e);
    }
    Ok(json!({ "path": slashes(&out), "files": files, "bytes": total }))
}

/// Play from proxies (default) or from the original files.
#[tauri::command]
pub fn set_preview_original(app: tauri::AppHandle, st: S, original: bool) -> Value {
    st.original.store(original, Ordering::SeqCst);
    if let Some(s) = st.session.lock().unwrap().as_ref() {
        for a in s.editor.project.assets.values() {
            use_sources(&st, a);
        }
    }
    notify(&app);
    snapshot(&st)
}
