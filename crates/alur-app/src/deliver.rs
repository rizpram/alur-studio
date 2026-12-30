//! Export queue and the checks before it. A queued job keeps the timeline
//! as it was when it was added; later edits do not change it.

use crate::*;
use alur_core::text;
use alur_media::export::{self, ExportSettings, MediaRef, Options};
use alur_media::loudness::Loudness;
use serde::Deserialize;

/// One version to make, as chosen on the Deliver screen.
#[derive(Clone, Deserialize)]
pub struct Spec {
    /// video | stems | srt
    kind: String,
    label: String,
    /// file name without extension
    name: String,
    folder: String,
    from: i64,
    to: i64,
    #[serde(default)]
    width: u32,
    #[serde(default)]
    height: u32,
    /// h264 | hevc | prores
    #[serde(default)]
    codec: String,
    #[serde(default)]
    mbps: f64,
    #[serde(default)]
    target_lufs: Option<f64>,
    /// draw the subtitles into the picture
    #[serde(default)]
    burn: bool,
}

struct Job {
    id: Id,
    spec: Spec,
    plan: Arc<render::RenderPlan>,
    seq: Arc<Sequence>,
    lut_dir: PathBuf,
    media: Arc<HashMap<Id, MediaRef>>,
    revision: u64,
    state: &'static str, // queued | running | done | failed | cancelled
    progress: f64,
    error: Option<String>,
    path: Option<PathBuf>,
    loudness: Option<Loudness>,
    took_s: f64,
    stop: Arc<AtomicBool>,
}

#[derive(Default)]
pub struct Queue {
    jobs: Vec<Job>,
    working: bool,
}

impl Queue {
    pub fn json(&self) -> Value {
        json!(self
            .jobs
            .iter()
            .map(|j| json!({
                "id": j.id, "label": j.spec.label, "name": j.spec.name, "state": j.state,
                "progress": j.progress, "error": j.error, "path": j.path, "loudness": j.loudness,
                "took_s": j.took_s, "revision": j.revision,
            }))
            .collect::<Vec<_>>())
    }
}

/// `x.mp4`, or `x (2).mp4` when that exists: exports never overwrite.
pub fn free_name(p: &Path) -> PathBuf {
    let (stem, ext) = (
        p.file_stem().unwrap_or_default().to_string_lossy().into_owned(),
        p.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default(),
    );
    let mut out = p.to_path_buf();
    let mut n = 2;
    while out.exists() {
        out = p.with_file_name(format!("{stem} ({n}){ext}"));
        n += 1;
    }
    out
}

fn safe_name(s: &str) -> String {
    let s: String = s
        .trim()
        .chars()
        .map(|c| if c.is_control() || "/\\:*?\"<>|".contains(c) { '_' } else { c })
        .take(120)
        .collect();
    s.trim_end_matches(['.', ' ']).into()
}

fn video_args(s: &Spec) -> Result<(Vec<String>, &'static str), String> {
    let rate = |m: f64| format!("{:.0}k", m * 1000.0);
    let list = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    if s.codec != "prores" && !(0.5..=400.0).contains(&s.mbps) {
        return Err("Bitrate harus antara 0,5 dan 400 Mbps.".into());
    }
    let (b, m, buf) = (rate(s.mbps), rate(s.mbps * 1.5), rate(s.mbps * 2.0));
    let speed = ["-b:v", &b, "-maxrate", &m, "-bufsize", &buf, "-pix_fmt", "yuv420p"];
    Ok(match s.codec.as_str() {
        "h264" => ([list(&["-c:v", "libx264", "-preset", "medium"]), list(&speed)].concat(), "mp4"),
        "hevc" => (
            [list(&["-c:v", "libx265", "-preset", "medium", "-tag:v", "hvc1", "-x265-params", "log-level=error"]), list(&speed)].concat(),
            "mp4",
        ),
        "prores" => (list(&["-c:v", "prores_ks", "-profile:v", "3", "-pix_fmt", "yuv422p10le", "-vendor", "apl0"]), "mov"),
        _ => return Err("Codec tidak dikenal.".into()),
    })
}

/// Bytes the finished files should need, for the disk check.
fn estimate(s: &Spec, seconds: f64, stems: usize) -> f64 {
    let mbps = match s.kind.as_str() {
        "stems" => 2.304 * stems as f64,
        "srt" => 0.0,
        // ProRes 422 HQ is 184 Mbps at 1080p25 and grows with the picture
        _ if s.codec == "prores" => 184.0 * (s.width * s.height) as f64 / 2_073_600.0 + 2.3,
        _ => s.mbps + 0.32,
    };
    mbps * 1e6 / 8.0 * seconds
}

fn free_space(folder: &str) -> Option<u64> {
    let mut p = Path::new(folder);
    while !p.exists() {
        p = p.parent()?;
    }
    fs4::available_space(p).ok()
}

/// Everything worth knowing before exporting frames [from, to) as `specs`.
/// Only `hold` stops an export.
#[tauri::command]
pub fn deliver_checks(st: S, from: i64, to: i64, specs: Vec<Spec>) -> Result<Value, String> {
    let g = st.session.lock().unwrap();
    let s = g.as_ref().ok_or("Tidak ada proyek yang terbuka")?;
    let seq = s.editor.sequence(s.seq).unwrap();
    let p = render::plan_in(seq, &s.editor.project.assets);
    let fps = p.frame_rate;
    let mut out: Vec<Value> = vec![];
    let mut add = |level: &str, text: String, go: Option<&str>, at: Option<i64>| {
        out.push(json!({ "level": level, "text": text, "go": go, "at": at }))
    };
    if to <= from || p.total_frames == 0 {
        add("hold", "Belum ada materi di rentang ini".into(), Some("edit"), None);
        return Ok(json!({ "checks": out, "free": null }));
    }
    let inside = |a: i64, n: i64| a < to && a + n > from;
    let video: Vec<_> = p.video.iter().filter(|v| inside(v.start_frame, v.frames)).collect();
    let audio: Vec<_> = p
        .audio
        .iter()
        .filter(|a| inside(time_to_frame(a.start, fps), time_to_frame(a.duration, fps)))
        .collect();
    let mut gone: Vec<Id> = vec![];
    for (id, at) in video
        .iter()
        .flat_map(|v| v.layers.iter().map(|l| (l.asset_id, v.start_frame)))
        .chain(audio.iter().map(|a| (a.asset_id, time_to_frame(a.start, fps))))
    {
        if let Some(a) = s.editor.project.assets.get(&id) {
            if is_offline(a) && !gone.contains(&id) {
                gone.push(id);
                add("hold", format!("{} tidak ditemukan", a.name), Some("relink"), Some(at));
            }
        }
    }
    let luts = st.luts.lock().unwrap();
    for v in &video {
        for l in v.layers.iter().flat_map(|l| &l.grades).filter(|g| g.enabled).filter_map(|g| g.lut.as_ref()) {
            match luts.iter().find(|(n, _)| n == l) {
                Some((_, None)) => {}
                Some((_, Some(_))) => add("hold", format!("LUT {l} tidak terbaca"), Some("color"), Some(v.start_frame)),
                None => add("hold", format!("LUT {l} tidak ada di folder proyek"), Some("color"), Some(v.start_frame)),
            }
        }
    }
    let secs = (to - from) as f64 / fps.to_f64();
    let folder = specs.first().map(|x| x.folder.clone()).filter(|f| !f.is_empty());
    let free = folder.as_deref().and_then(free_space);
    let stems = p.tracks.len();
    let need: f64 = specs.iter().map(|x| estimate(x, secs, stems)).sum::<f64>()
        // the mix is written uncompressed next to the file while encoding
        + secs * 384_000.0;
    if let Some(f) = free {
        let gb = |b: f64| format!("{:.1} GB", b / 1e9).replace('.', ",");
        if (f as f64) < need {
            add("hold", format!("Ruang disk kurang: perlu sekitar {}, tersisa {}", gb(need), gb(f as f64)), None, None);
        }
    }
    let black: Vec<_> = video.iter().filter(|v| v.layers.is_empty()).collect();
    match black.first() {
        Some(b) => add("review", format!("Layar hitam di {} tempat", black.len()), Some("edit"), Some(b.start_frame)),
        None => add("ok", "Tidak ada celah gambar".into(), None, None),
    }
    if audio.is_empty() {
        add("review", "Tidak ada suara di rentang ini".into(), Some("edit"), None);
    } else {
        let m = st.loudness.lock().unwrap().clone();
        match m.filter(|m| m.sequence == seq.id && m.revision == seq.revision && m.from <= from && m.to >= to) {
            None => add("review", "Loudness belum diukur untuk susunan ini".into(), Some("measure"), None),
            Some(m) => {
                if m.result.clipped > 0 {
                    add("review", "Suara pecah: ada sampel yang menyentuh batas penuh".into(), Some("mix"), None);
                } else {
                    add("ok", "Suara tidak pecah".into(), None, None);
                }
                let target = specs.iter().find_map(|x| x.target_lufs);
                if let (None, Some(i)) = (target, m.result.integrated) {
                    add("ok", format!("Loudness {i:.1} LUFS, diekspor apa adanya").replace('.', ","), None, None);
                }
            }
        }
    }
    let graded = video.iter().filter(|v| v.layers.last().is_some_and(|l| !l.grades.is_empty())).count();
    let plain: Vec<_> = video.iter().filter(|v| v.layers.last().is_some_and(|l| l.grades.is_empty())).collect();
    if graded > 0 && !plain.is_empty() {
        add("review", format!("{} klip belum dikoreksi warna", plain.len()), Some("color"), Some(plain[0].start_frame));
    }
    if specs.iter().any(|x| x.kind == "srt") {
        let n = seq.subtitles.iter().filter(|t| t.style == TextStyle::Caption && time_to_frame(t.range.start, fps) < to && time_to_frame(t.range.end(), fps) > from).count();
        if n == 0 {
            add("hold", "Belum ada subtitle di rentang ini".into(), Some("edit"), None);
        } else {
            add("ok", format!("{n} baris subtitle"), None, None);
        }
    }
    let rank = |v: &Value| match v["level"].as_str() {
        Some("hold") => 0,
        Some("review") => 1,
        _ => 2,
    };
    out.sort_by_key(rank);
    Ok(json!({ "checks": out, "free": free }))
}

#[tauri::command]
pub fn queue_exports(app: tauri::AppHandle, st: S, specs: Vec<Spec>) -> Result<Value, String> {
    let (seq, plan, lut_dir) = {
        let g = st.session.lock().unwrap();
        let s = g.as_ref().ok_or("Tidak ada proyek yang terbuka")?;
        let seq = s.editor.sequence(s.seq).unwrap().clone();
        let plan = render::plan_in(&seq, &s.editor.project.assets);
        (Arc::new(seq), Arc::new(plan), screens::lut_dir(&s.path))
    };
    let media = screens::plan_media(&st, &plan)
        .map_err(|g| format!("Belum bisa diekspor karena file ini pindah: {}.", g.join(", ")))?;
    let media = Arc::new(media);
    let mut jobs = vec![];
    for mut spec in specs {
        spec.name = safe_name(&spec.name);
        if spec.name.is_empty() {
            return Err(format!("Isi nama file untuk {}.", spec.label));
        }
        if !Path::new(&spec.folder).is_dir() {
            return Err("Pilih folder tujuan dulu.".into());
        }
        spec.from = spec.from.max(0);
        spec.to = spec.to.min(plan.total_frames);
        if spec.to <= spec.from {
            return Err("Rentang ekspor kosong.".into());
        }
        if spec.kind == "video" {
            video_args(&spec)?;
            let ok = |v: u32| (16..=7680).contains(&v) && v % 2 == 0;
            if !ok(spec.width) || !ok(spec.height) {
                return Err("Ukuran gambar harus genap, antara 16 dan 7680.".into());
            }
        }
        jobs.push(Job {
            id: new_id(),
            revision: seq.revision,
            plan: plan.clone(),
            seq: seq.clone(),
            lut_dir: lut_dir.clone(),
            media: media.clone(),
            spec,
            state: "queued",
            progress: 0.0,
            error: None,
            path: None,
            loudness: None,
            took_s: 0.0,
            stop: Default::default(),
        });
    }
    if jobs.is_empty() {
        return Err("Centang minimal satu versi.".into());
    }
    let start = {
        let mut q = st.exports.lock().unwrap();
        q.jobs.extend(jobs);
        !std::mem::replace(&mut q.working, true)
    };
    if start {
        let app = app.clone();
        std::thread::spawn(move || work(app));
    }
    notify(&app);
    Ok(snapshot(&st))
}

/// Part of the native self-test: export two seconds in every codec through
/// the queue and count the pictures in each file.
pub fn selftest(app: &tauri::AppHandle, folder: &Path) -> Result<Value, String> {
    const FRAMES: i64 = 50;
    let specs = ["h264", "hevc", "prores"].map(|codec| {
        json!({
            "kind": "video", "label": codec, "name": format!("selftest-{codec}"), "folder": folder,
            "from": 0, "to": FRAMES, "width": 1280, "height": 720, "codec": codec, "mbps": 8.0,
        })
    });
    let specs: Vec<Spec> = serde_json::from_value(json!(specs)).map_err(err)?;
    queue_exports(app.clone(), app.state(), specs)?;
    let st: S = app.state();
    let t = Instant::now();
    while st.exports.lock().unwrap().working {
        if t.elapsed() > Duration::from_secs(300) {
            return Err("ekspor tidak selesai".into());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let q = st.exports.lock().unwrap();
    let files: Vec<Value> = q
        .jobs
        .iter()
        .map(|j| {
            let frames = j.path.as_ref().and_then(|p| proxy::count_video_packets(p).ok());
            json!({ "codec": j.spec.codec, "state": j.state, "error": j.error, "frames": frames, "took_s": j.took_s })
        })
        .collect();
    if files.len() != 3 || files.iter().any(|f| f["frames"] != json!(FRAMES)) {
        return Err(format!("ekspor gagal: {}", json!(files)));
    }
    Ok(json!(files))
}

fn work(app: tauri::AppHandle) {
    let st: S = app.state();
    loop {
        let next = {
            let mut q = st.exports.lock().unwrap();
            let n = q.jobs.iter_mut().find(|j| j.state == "queued").map(|j| {
                j.state = "running";
                (j.id, j.spec.clone(), j.plan.clone(), j.seq.clone(), j.media.clone(), j.lut_dir.clone(), j.stop.clone())
            });
            if n.is_none() {
                q.working = false;
            }
            n
        };
        let Some((id, spec, plan, seq, media, lut_dir, stop)) = next else {
            return;
        };
        notify(&app);
        let set = |f: &mut dyn FnMut(&mut Job)| {
            let mut q = st.exports.lock().unwrap();
            if let Some(j) = q.jobs.iter_mut().find(|j| j.id == id) {
                f(j);
            }
        };
        let mut last = Instant::now();
        let mut progress = |p: f64| {
            if last.elapsed() > Duration::from_millis(250) {
                last = Instant::now();
                set(&mut |j| j.progress = p);
                let _ = app.emit("exports", st.exports.lock().unwrap().json());
            }
            !stop.load(Ordering::SeqCst)
        };
        let t = Instant::now();
        // a broken decoder must not end the queue
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            run(&spec, &plan, &seq, &media, &lut_dir, &mut progress)
        }))
        .unwrap_or_else(|_| Err("ekspor berhenti tiba-tiba".into()));
        set(&mut |j| {
            j.took_s = t.elapsed().as_secs_f64();
            match &r {
                Ok((path, l)) => {
                    j.state = "done";
                    j.progress = 1.0;
                    j.path = Some(path.clone());
                    j.loudness = *l;
                }
                Err(e) if e == export::CANCELLED => j.state = "cancelled",
                Err(e) => {
                    j.state = "failed";
                    j.error = Some(e.clone());
                }
            }
        });
        notify(&app);
    }
}

fn run(
    spec: &Spec,
    plan: &render::RenderPlan,
    seq: &Sequence,
    media: &HashMap<Id, MediaRef>,
    lut_dir: &Path,
    progress: &mut dyn FnMut(f64) -> bool,
) -> Result<(PathBuf, Option<Loudness>), String> {
    let folder = Path::new(&spec.folder);
    let range = (spec.from, spec.to);
    let named = |ext: &str| free_name(&folder.join(format!("{}.{ext}", spec.name)));
    match spec.kind.as_str() {
        "srt" => {
            let at = |f| frames_to_time(f, plan.frame_rate);
            let cues = seq.subtitles.iter().filter(|s| s.style == TextStyle::Caption).map(|s| (s.range, s.text.as_str()));
            let text = text::write_srt(cues, at(spec.from), at(spec.to));
            let out = named("srt");
            std::fs::write(&out, text).map_err(|e| e.to_string())?;
            Ok((out, None))
        }
        "stems" => {
            let used: Vec<_> = plan
                .tracks
                .iter()
                .filter(|t| plan.audio.iter().any(|a| a.track_index == t.index))
                .collect();
            if used.is_empty() {
                return Err("Tidak ada suara di timeline.".into());
            }
            let mut last = None;
            for (i, t) in used.iter().enumerate() {
                let out = free_name(&folder.join(format!(
                    "{} {}.wav",
                    spec.name,
                    safe_name(&seq.tracks[t.index].name)
                )));
                export::export_stem(plan, media, t.index, range, &out, |p| {
                    progress((i as f64 + p) / used.len() as f64)
                })
                .map_err(|e| format!("{e:#}"))?;
                last = Some(out);
            }
            Ok((last.unwrap(), None))
        }
        _ => {
            let (video_args, ext) = video_args(spec)?;
            let sound: &[&str] = if spec.codec == "prores" {
                &["-c:a", "pcm_s24le"]
            } else {
                &["-c:a", "aac", "-b:a", "320k"]
            };
            let settings = ExportSettings {
                width: spec.width,
                height: spec.height,
                sample_rate: 48_000,
                video_args,
                audio_args: sound.iter().map(|x| x.to_string()).collect(),
            };
            // the framing is stored per ratio, at any size
            let ratio = spec.width as f64 / spec.height as f64;
            let pos = seq
                .reframes
                .iter()
                .find(|r| (r.width as f64 / r.height as f64 - ratio).abs() < 0.01)
                .map_or((0.5, 0.5), |r| (r.x, r.y));
            let out = named(ext);
            let mut plan = plan.clone();
            if !spec.burn {
                plan.texts.retain(|t| t.style != TextStyle::Caption);
            }
            let r = export::export_with(
                &plan,
                media,
                &settings,
                &out,
                Options {
                    range: Some(range),
                    aspect: seq.width as f64 / seq.height as f64,
                    pos,
                    lut_dir: lut_dir.into(),
                    target_lufs: spec.target_lufs,
                    progress,
                },
            )
            .map_err(|e| format!("{e:#}"))?;
            Ok((r.path, r.loudness))
        }
    }
}

#[tauri::command]
pub fn cancel_export(app: tauri::AppHandle, st: S, id: Id) -> Value {
    {
        let mut q = st.exports.lock().unwrap();
        if let Some(j) = q.jobs.iter_mut().find(|j| j.id == id) {
            if j.state == "queued" {
                j.state = "cancelled";
            }
            j.stop.store(true, Ordering::SeqCst);
        }
    }
    notify(&app);
    snapshot(&st)
}

/// Drop everything that is not waiting or running from the list.
#[tauri::command]
pub fn clear_exports(app: tauri::AppHandle, st: S) -> Value {
    st.exports
        .lock()
        .unwrap()
        .jobs
        .retain(|j| j.state == "queued" || j.state == "running");
    notify(&app);
    snapshot(&st)
}

/// Open the folder of a finished export in the file manager.
#[tauri::command]
pub fn show_folder(st: S, id: Id) -> Result<(), String> {
    let path = {
        let q = st.exports.lock().unwrap();
        let j = q.jobs.iter().find(|j| j.id == id);
        j.and_then(|j| j.path.clone()).ok_or("File ini belum jadi.")?
    };
    let dir = path.parent().unwrap_or(Path::new("."));
    let tool = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(windows) {
        "explorer"
    } else {
        "xdg-open"
    };
    std::process::Command::new(tool)
        .arg(dir)
        .spawn()
        .map(|_| ())
        .map_err(|_| format!("Folder tidak bisa dibuka. Filenya ada di {}.", dir.display()))
}
