//! Commands for the shape of the picture: sequences side by side in several
//! ratios, and how each clip fills its frame.

use crate::*;
use alur_core::look::{Fit, Framing};
use alur_core::safe;

const NO_PROJECT: &str = "Tidak ada proyek yang terbuka";

pub fn checked((w, h): (u32, u32)) -> Result<(u32, u32), String> {
    if [w, h].iter().all(|v| (16..=7680).contains(v) && v % 2 == 0) {
        Ok((w, h))
    } else {
        Err("Ukuran gambar harus genap, antara 16 dan 7680.".into())
    }
}

/// Wide recordings in a frame that is not wide should fill it.
pub fn usual_fit((w, h): (u32, u32)) -> Fit {
    if w > h { Fit::Whole } else { Fit::Fill }
}

/// 1080x1920 is 9:16.
fn ratio(mut w: u32, mut h: u32) -> String {
    let (a, b) = (w, h);
    while h > 0 {
        (w, h) = (h, w % h);
    }
    format!("{}:{}", a / w, b / w)
}

pub fn extend(s: &Session, seq: &Sequence, v: &mut Value) {
    let mut all: Vec<&Sequence> = s.editor.project.sequences.values().collect();
    all.sort_by_key(|q| (q.name.to_lowercase(), q.id));
    v["sequence_id"] = json!(seq.id);
    v["sequences"] = json!(all.iter().map(|q| json!({ "id": q.id, "name": q.name, "size": [q.width, q.height] })).collect::<Vec<_>>());
    v["fit"] = json!(seq.fit);
    v["small"] = json!(Preview::size_for(screens::SMALL.1, (seq.width, seq.height)));
    v["safe_areas"] = if safe::applies(seq.width, seq.height) { json!(safe::AREAS) } else { json!([]) };
}

#[tauri::command]
pub fn set_shape(app: tauri::AppHandle, width: u32, height: u32, fit: Fit) -> Result<Value, String> {
    let (width, height) = checked((width, height))?;
    commit(&app, "Ubah bentuk gambar", vec![Command::SetFrame { width, height, fit }])
}

/// Change which sequence is open, or which there are, and save the project.
fn switch(app: &tauri::AppHandle, st: &AppState, f: impl FnOnce(&mut Session) -> Result<Id, String>) -> Result<Value, String> {
    *st.draft.lock().unwrap() = None;
    if let Some(a) = st.audio.lock().unwrap().as_ref() {
        a.stop();
    }
    {
        let mut g = st.session.lock().unwrap();
        let s = g.as_mut().ok_or(NO_PROJECT)?;
        s.seq = f(s)?;
        s.editor.project.open_sequence = Some(s.seq);
        s.dirty = true;
    }
    save_now(app);
    notify(app);
    Ok(snapshot(st))
}

/// A copy of the open sequence in another shape; the original stays.
#[tauri::command]
pub fn copy_shape(app: tauri::AppHandle, st: S, width: u32, height: u32, fit: Fit) -> Result<Value, String> {
    let size = checked((width, height))?;
    switch(&app, &st, |s| {
        let seq = s.editor.sequence(s.seq).ok_or(NO_PROJECT)?;
        // "Sequence 1 9:16" copied again is "Sequence 1 1:1"
        let old = format!(" {}", ratio(seq.width, seq.height));
        let name = format!("{} {}", seq.name.strip_suffix(&old).unwrap_or(&seq.name), ratio(width, height));
        s.editor.copy_in_shape(s.seq, &name, size, fit).map_err(messages::tx)
    })
}

#[tauri::command]
pub fn open_sequence(app: tauri::AppHandle, st: S, id: Id) -> Result<Value, String> {
    switch(&app, &st, |s| s.editor.sequence(id).map(|q| q.id).ok_or("Sequence itu sudah tidak ada.".into()))
}

/// Remove the open sequence and open another one.
#[tauri::command]
pub fn remove_sequence(app: tauri::AppHandle, st: S) -> Result<Value, String> {
    switch(&app, &st, |s| {
        s.editor.remove_sequence(s.seq).map_err(messages::tx)?;
        s.editor.project.sequences.keys().next().copied().ok_or(NO_PROJECT.into())
    })
}

/// How one clip fills the frame; null does as the sequence says.
#[tauri::command]
pub fn set_framing(app: tauri::AppHandle, clip_id: Id, framing: Option<Framing>) -> Result<Value, String> {
    commit(&app, "Atur bingkai klip", vec![Command::SetClipFraming { clip_id, framing }])
}
