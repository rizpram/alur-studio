//! AI connections: names and choices in a small file of the app, secrets in
//! the credential store of the system (Keychain, Credential Manager). They
//! belong to the person, not to a project, and never reach the page or a log.
//! Transcripts are also made here: through a connection, or offline with
//! Whisper, whose model file is fetched the first time.

use crate::*;
use alur_media::speech::{Fail, Gemini, DEFAULT_MODEL, GEMINI};
use alur_media::whisper::{self, TURBO};
use serde::Deserialize;

#[derive(Clone, Serialize, Deserialize)]
pub struct Connection {
    pub id: Id,
    pub name: String,
    /// "gemini", or "other": a key that is only kept for later
    pub provider: String,
    /// what the stored secret is; only "key" exists so far, a sign-in token
    /// would be another kind
    #[serde(default = "key")]
    pub auth: String,
    /// transcription model picked from the list of this account
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub models: Vec<String>,
}
fn key() -> String {
    "key".into()
}

#[derive(Default, Serialize, Deserialize)]
pub struct Book {
    #[serde(default)]
    pub list: Vec<Connection>,
    /// connection each task uses
    #[serde(default)]
    pub transcribe: Option<Id>,
    /// the last transcript was made on this computer
    #[serde(default)]
    pub offline: Option<bool>,
}

#[cfg(any(windows, target_os = "macos"))]
mod secrets {
    use super::Id;
    pub const KEPT: bool = true;
    fn entry(id: Id) -> Result<keyring::Entry, keyring::Error> {
        keyring::Entry::new("studio.alur.app", &format!("koneksi-{id}"))
    }
    pub fn put(id: Id, secret: &str) -> Result<(), String> {
        entry(id).and_then(|e| e.set_password(secret)).map_err(|e| e.to_string())
    }
    pub fn get(id: Id) -> Option<String> {
        entry(id).and_then(|e| e.get_password()).ok()
    }
    pub fn remove(id: Id) -> Result<(), String> {
        match entry(id).and_then(|e| e.delete_credential()) {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(e.to_string()),
        }
    }
}

/// Linux is only a development host: secrets last as long as the app runs
/// and are never written anywhere.
#[cfg(not(any(windows, target_os = "macos")))]
mod secrets {
    use super::Id;
    use std::collections::HashMap;
    use std::sync::Mutex;
    pub const KEPT: bool = false;
    static HELD: Mutex<Option<HashMap<Id, String>>> = Mutex::new(None);
    pub fn put(id: Id, secret: &str) -> Result<(), String> {
        HELD.lock().unwrap().get_or_insert_default().insert(id, secret.into());
        Ok(())
    }
    pub fn get(id: Id) -> Option<String> {
        HELD.lock().unwrap().as_ref()?.get(&id).cloned()
    }
    pub fn remove(id: Id) -> Result<(), String> {
        HELD.lock().unwrap().get_or_insert_default().remove(&id);
        Ok(())
    }
}

/// One change to the file at a time.
static TURN: Mutex<()> = Mutex::new(());

fn file(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    Ok(app.path().app_config_dir().map_err(err)?.join("connections.json"))
}

pub fn book(app: &tauri::AppHandle) -> Result<Book, String> {
    match std::fs::read(file(app)?) {
        Ok(b) => serde_json::from_slice(&b).map_err(|_| "Daftar koneksi AI rusak dan tidak bisa dibaca.".into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Book::default()),
        Err(e) => Err(format!("Daftar koneksi AI tidak bisa dibaca: {e}")),
    }
}

fn write(app: &tauri::AppHandle, b: &Book) -> Result<(), String> {
    let f = file(app)?;
    std::fs::create_dir_all(f.parent().unwrap()).map_err(err)?;
    let tmp = f.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(b).map_err(err)?).map_err(err)?;
    std::fs::rename(&tmp, &f).map_err(err)
}

/// Where the model lives: large, and useless on another computer, so not in
/// the settings folder that Windows may carry along.
fn models(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    Ok(app.path().app_local_data_dir().map_err(err)?.join("models"))
}

/// The address of the model file; tests may point it at this computer only.
fn model_url() -> String {
    std::env::var("ALUR_WHISPER_URL").ok().filter(|u| u.starts_with("http://127.0.0.1:")).unwrap_or_else(|| TURBO.url.into())
}

fn listing(app: &tauri::AppHandle, b: &Book) -> Value {
    let dir = models(app).ok();
    json!({
        "offline": {
            "last": b.offline,
            "ready": dir.as_ref().is_some_and(|d| TURBO.at(d).is_some()),
            "begun": dir.as_ref().map_or(0, |d| TURBO.begun(d)),
            "bytes": TURBO.bytes,
        },
        "kept": secrets::KEPT,
        "transcribe": b.transcribe,
        "list": b.list.iter().map(|c| json!({
            "id": c.id, "name": c.name, "provider": c.provider,
            "model": c.model, "models": c.models,
            "has_key": secrets::get(c.id).is_some(),
        })).collect::<Vec<_>>(),
    })
}

/// The service address. Only the automated tests may point it elsewhere, and
/// only at this computer.
fn base() -> String {
    std::env::var("ALUR_GEMINI_URL").ok().filter(|u| u.starts_with("http://127.0.0.1:")).unwrap_or_else(|| GEMINI.into())
}

/// The connection a transcription goes through, ready to use.
pub fn for_transcripts(app: &tauri::AppHandle) -> Result<(Gemini, String), String> {
    let b = book(app)?;
    let c = b.list.iter().find(|c| Some(c.id) == b.transcribe && c.provider == "gemini");
    let c = c.ok_or("Belum ada koneksi untuk transkrip. Tambahkan kunci Gemini di Koneksi AI.")?;
    let key = secrets::get(c.id).ok_or(format!("Kunci untuk \"{}\" tidak ada di komputer ini. Isi lagi di Koneksi AI.", c.name))?;
    Ok((Gemini::new(&base(), &key), c.model.clone().unwrap_or(DEFAULT_MODEL.into())))
}

#[tauri::command(async)]
pub fn connections(app: tauri::AppHandle) -> Result<Value, String> {
    Ok(listing(&app, &book(&app)?))
}

#[tauri::command(async)]
pub fn save_connection(app: tauri::AppHandle, id: Option<Id>, name: String, provider: String, key: String) -> Result<Value, String> {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let (name, key) = (name.trim().to_string(), key.trim().to_string());
    if name.is_empty() || name.chars().count() > 60 {
        return Err("Isi nama koneksi, paling panjang 60 huruf.".into());
    }
    if !["gemini", "other"].contains(&provider.as_str()) {
        return Err("Layanan itu belum dikenal.".into());
    }
    // a key is one word of plain characters; anything else is a wrong paste
    if key.len() > 1000 || key.chars().any(|c| !c.is_ascii_graphic()) {
        return Err("Kunci itu berisi spasi atau huruf yang tidak lazim. Salin ulang kuncinya saja.".into());
    }
    let mut b = book(&app)?;
    let id = match id {
        Some(id) => {
            let c = b.list.iter_mut().find(|c| c.id == id).ok_or("Koneksi itu sudah dihapus.")?;
            c.name = name;
            if !key.is_empty() {
                // another key may belong to another account
                c.models.clear();
                c.model = None;
            }
            id
        }
        None => {
            if key.is_empty() {
                return Err("Isi kunci API dulu.".into());
            }
            let id = new_id();
            b.list.push(Connection { id, name, provider, auth: "key".into(), model: None, models: vec![] });
            id
        }
    };
    if !key.is_empty() {
        secrets::put(id, &key).map_err(|e| format!("Kunci tidak bisa disimpan di penyimpanan aman komputer ini: {e}"))?;
    }
    if b.transcribe.is_none() && b.list.iter().any(|c| c.id == id && c.provider == "gemini") {
        b.transcribe = Some(id);
    }
    write(&app, &b)?;
    Ok(listing(&app, &b))
}

#[tauri::command(async)]
pub fn remove_connection(app: tauri::AppHandle, id: Id) -> Result<Value, String> {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let mut b = book(&app)?;
    secrets::remove(id).map_err(|e| format!("Kunci tidak bisa dihapus dari penyimpanan aman: {e}"))?;
    b.list.retain(|c| c.id != id);
    if b.transcribe == Some(id) {
        b.transcribe = b.list.iter().find(|c| c.provider == "gemini").map(|c| c.id);
    }
    write(&app, &b)?;
    Ok(listing(&app, &b))
}

/// Which connection, and optionally which model, transcripts go through.
#[tauri::command(async)]
pub fn use_connection(app: tauri::AppHandle, id: Id, model: Option<String>) -> Result<Value, String> {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let mut b = book(&app)?;
    let c = b.list.iter_mut().find(|c| c.id == id && c.provider == "gemini").ok_or("Koneksi itu tidak bisa membuat transkrip.")?;
    if let Some(m) = model {
        if !c.models.contains(&m) {
            return Err("Model itu tidak ada di daftar akun ini.".into());
        }
        c.model = Some(m);
    }
    b.transcribe = Some(id);
    write(&app, &b)?;
    Ok(listing(&app, &b))
}

/// Reads the model list with the stored key: proves the key works and costs
/// nothing.
#[tauri::command(async)]
pub fn test_connection(app: tauri::AppHandle, id: Id) -> Result<Value, String> {
    let c = book(&app)?.list.into_iter().find(|c| c.id == id).ok_or("Koneksi itu sudah dihapus.")?;
    if c.provider != "gemini" {
        return Err("Belum ada fitur yang memakai layanan ini, jadi kuncinya belum bisa diuji.".into());
    }
    let key = secrets::get(id).ok_or("Kuncinya tidak ada di komputer ini. Isi lagi.")?;
    let models = Gemini::new(&base(), &key).models().map_err(|e| messages::speech(&e))?;
    if models.is_empty() {
        return Err("Kuncinya diterima, tetapi akun ini tidak punya model transkrip.".into());
    }
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let mut b = book(&app)?;
    if let Some(c) = b.list.iter_mut().find(|c| c.id == id) {
        if !c.model.as_ref().is_some_and(|m| models.contains(m)) {
            c.model = models.iter().find(|m| *m == DEFAULT_MODEL).or(models.first()).cloned();
        }
        c.models = models;
    }
    write(&app, &b)?;
    Ok(listing(&app, &b))
}

// ---------- transcription ----------

#[derive(Clone, Serialize)]
pub struct Task {
    pub asset_id: Id,
    pub name: String,
    /// download | sound | upload | wait | listen | done | failed | cancelled
    pub state: &'static str,
    pub progress: f64,
    pub message: Option<String>,
    #[serde(skip)]
    pub cancel: Arc<AtomicBool>,
}

impl Task {
    pub fn running(&self) -> bool {
        ["download", "sound", "upload", "wait", "listen"].contains(&self.state)
    }
}

/// Stop what is running, for instance because another project opens.
pub fn stop(st: &AppState) {
    if let Some(t) = st.transcribing.lock().unwrap().take() {
        t.cancel.store(true, Ordering::SeqCst);
    }
}

/// Removes the sound copy however the job ends.
struct Temp(PathBuf);
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Takes the model off this computer, a half fetched one too.
#[tauri::command(async)]
pub fn remove_model(app: tauri::AppHandle, st: S) -> Result<Value, String> {
    if st.transcribing.lock().unwrap().as_ref().is_some_and(Task::running) {
        return Err("Masih ada transkrip yang dibuat. Tunggu selesai atau hentikan dulu.".into());
    }
    TURBO.remove(&models(&app)?).map_err(|e| format!("Model tidak bisa dihapus: {e}"))?;
    Ok(listing(&app, &book(&app)?))
}

/// What turns sound into words.
enum Engine {
    Gemini(Gemini, String),
    Whisper(PathBuf),
}

fn offline(app: &tauri::AppHandle) -> Result<Engine, String> {
    let dir = models(app)?;
    if TURBO.at(&dir).is_none() {
        std::fs::create_dir_all(&dir).map_err(|e| format!("Folder model tidak bisa dibuat: {e}"))?;
        let need = TURBO.bytes - TURBO.begun(&dir) + 200_000_000;
        if fs4::available_space(&dir).is_ok_and(|free| free < need) {
            return Err(format!("Ruang disk kurang. Kosongkan {} MB dulu untuk model offline.", need / 1_000_000));
        }
    }
    Ok(Engine::Whisper(dir))
}

/// Start turning the sound of a recording into words. The page has shown
/// what is sent or downloaded, where, and an estimate of the cost before
/// calling this.
#[tauri::command(async)]
pub fn transcribe(app: tauri::AppHandle, st: S, asset_id: Id, offline: bool) -> Result<Value, String> {
    let engine = if offline {
        self::offline(&app)?
    } else {
        let (client, model) = for_transcripts(&app)?;
        Engine::Gemini(client, model)
    };
    let (asset, project) = {
        let g = st.session.lock().unwrap();
        let s = g.as_ref().ok_or("Tidak ada proyek yang terbuka")?;
        let a = s.editor.project.assets.get(&asset_id).ok_or("Media tidak ditemukan")?;
        (a.clone(), s.path.clone())
    };
    let end = asset.duration(StreamKind::Audio).ok_or("Rekaman ini tidak punya suara.")?;
    if is_offline(&asset) {
        return Err("File rekaman ini pindah. Cari filenya dulu.".into());
    }
    let first = match &engine {
        Engine::Whisper(dir) if TURBO.at(dir).is_none() => "download",
        _ => "sound",
    };
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let mut t = st.transcribing.lock().unwrap();
        if t.as_ref().is_some_and(Task::running) {
            return Err("Masih ada transkrip yang dibuat. Tunggu selesai atau hentikan dulu.".into());
        }
        *t = Some(Task { asset_id, name: asset.name.clone(), state: first, progress: 0.0, message: None, cancel: cancel.clone() });
    }
    {
        // remembered for next time; a file that cannot be written is no
        // reason to stop
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        if let Ok(mut b) = book(&app) {
            if b.offline != Some(offline) {
                b.offline = Some(offline);
                let _ = write(&app, &b);
            }
        }
    }
    let handle = app.clone();
    std::thread::spawn(move || {
        let app = handle;
        let st: S = app.state();
        // a job that was replaced or stopped no longer speaks for the page
        let show = |f: &dyn Fn(&mut Task)| {
            let mine = {
                let mut t = st.transcribing.lock().unwrap();
                match t.as_mut().filter(|t| Arc::ptr_eq(&t.cancel, &cancel)) {
                    Some(t) => {
                        f(t);
                        true
                    }
                    None => false,
                }
            };
            if mine {
                let _ = app.emit("state", snapshot(&st));
            }
        };
        let mut last = Instant::now();
        let mut step = |state: &'static str, p: f64| {
            if p == 0.0 || p >= 1.0 || last.elapsed() > Duration::from_millis(250) {
                last = Instant::now();
                show(&|t| (t.state, t.progress) = (state, p));
            }
        };
        // said with the result, so a slow computer can be told from a
        // graphics card that is not used
        let mut how = String::new();
        let sound = Temp(std::env::temp_dir().join(format!("alur-{}.flac", new_id())));
        let words = (|| {
            let stopped = |text: String| (cancel.load(Ordering::SeqCst), text);
            let whisper = |e: whisper::Fail| (e == whisper::Fail::Cancelled, messages::whisper(&e));
            let model = match &engine {
                Engine::Whisper(dir) if TURBO.at(dir).is_none() => Some(TURBO.download(&model_url(), dir, &mut |p| step("download", p), &cancel).map_err(whisper)?),
                Engine::Whisper(dir) => TURBO.at(dir),
                Engine::Gemini(..) => None,
            };
            step("sound", 0.0);
            alur_media::speech::extract(Path::new(&asset.path), &sound.0, end.to_f64(), |p| {
                step("sound", p);
                !cancel.load(Ordering::SeqCst)
            })
            .map_err(|e| stopped(messages::speech(&Fail::Other(format!("suara tidak bisa dibaca, {e}")))))?;
            match (&engine, model) {
                (Engine::Gemini(client, model), _) => {
                    step("upload", 0.0);
                    let mut up = |p: f64| step(if p >= 1.0 { "wait" } else { "upload" }, p);
                    client.transcribe(model, &sound.0, &["id-ID", "en-US"], &mut up, &cancel).map_err(|e| (e == Fail::Cancelled, messages::speech(&e)))
                }
                (_, Some(model)) => {
                    step("listen", 0.0);
                    let exe = std::env::current_exe().map_err(|e| stopped(e.to_string()))?;
                    let start = Instant::now();
                    let heard = whisper::transcribe(&exe, &model, &sound.0, &mut |p| step("listen", p), &cancel).map_err(whisper)?;
                    how = messages::heard_on(start.elapsed(), heard.card.as_deref());
                    Ok(heard.words)
                }
                _ => Err(whisper(whisper::Fail::Model)),
            }
        })();
        let done = words.and_then(|w| {
            let lines = alur_core::text::lines_from_words(w, end);
            let mut g = st.session.lock().unwrap();
            let s = g.as_mut().filter(|s| s.path == project && !cancel.load(Ordering::SeqCst));
            let a = s.and_then(|s| {
                s.dirty = true;
                s.editor.project.assets.get_mut(&asset_id)
            });
            let a = a.ok_or((true, String::new()))?;
            let n = lines.len();
            a.transcript = lines;
            Ok(n)
        });
        if done.is_ok() {
            save_now(&app);
        }
        show(&|t| match &done {
            Ok(n) => (t.state, t.progress, t.message) = ("done", 1.0, Some(format!("{n} kalimat{how}"))),
            Err((true, _)) => t.state = "cancelled",
            Err((false, m)) => (t.state, t.message) = ("failed", Some(m.clone())),
        });
    });
    notify(&app);
    Ok(snapshot(&st))
}

#[tauri::command]
pub fn stop_transcribe(st: S) {
    if let Some(t) = st.transcribing.lock().unwrap().as_ref() {
        t.cancel.store(true, Ordering::SeqCst);
    }
}
