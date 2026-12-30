//! Speech to text on this computer: Whisper large-v3-turbo through
//! whisper.cpp. The sound never leaves the machine.
//!
//! The model runs in a second process of the app (`worker`). A graphics
//! driver that crashes takes only that process with it, stopping is
//! immediate, and the gigabyte of memory is free again when it ends.

use crate::audio::AudioReader;
use alur_core::model::Word;
use alur_core::time::{Rational, TimeRange};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::io::{BufRead, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::Duration;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
use whisper_rs::{DtwMode, DtwModelPreset, DtwParameters, FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters, WhisperState};

type Res<T> = std::result::Result<T, Fail>;

#[derive(Clone, Debug, PartialEq)]
pub enum Fail {
    Cancelled,
    /// no connection, or it broke off
    Network,
    /// the download does not have the expected contents
    Damaged,
    /// the model could not be loaded
    Model,
    /// the processor is too old
    Processor,
    /// Windows has no graphics driver to ask
    Driver,
    NoSpeech,
    /// the engine stopped by itself, on the processor too
    Crashed,
    Other(String),
}

// ---------- the model file ----------

pub struct Model {
    pub file: &'static str,
    pub url: &'static str,
    pub bytes: u64,
    pub sha256: &'static str,
}

pub const TURBO: Model = Model {
    file: "ggml-large-v3-turbo-q5_0.bin",
    url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-large-v3-turbo-q5_0.bin",
    bytes: 574_041_195,
    sha256: "394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2",
};

impl Model {
    /// The finished file, when it is there. It gets this name only after
    /// its contents were checked.
    pub fn at(&self, dir: &Path) -> Option<PathBuf> {
        let p = dir.join(self.file);
        std::fs::metadata(&p).is_ok_and(|m| m.is_file() && m.len() == self.bytes).then_some(p)
    }

    fn part(&self, dir: &Path) -> PathBuf {
        dir.join(format!("{}.part", self.file))
    }

    /// Bytes of an unfinished download.
    pub fn begun(&self, dir: &Path) -> u64 {
        std::fs::metadata(self.part(dir)).map_or(0, |m| m.len().min(self.bytes))
    }

    pub fn remove(&self, dir: &Path) -> std::io::Result<()> {
        for p in [dir.join(self.file), self.part(dir)] {
            match std::fs::remove_file(p) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
                _ => {}
            }
        }
        Ok(())
    }

    /// Fetch the file, going on where an earlier download stopped.
    pub fn download(&self, url: &str, dir: &Path, progress: &mut dyn FnMut(f64), cancel: &AtomicBool) -> Res<PathBuf> {
        let io = |e: std::io::Error| Fail::Other(e.to_string());
        std::fs::create_dir_all(dir).map_err(io)?;
        let part = self.part(dir);
        let mut file = std::fs::OpenOptions::new().create(true).truncate(false).read(true).write(true).open(&part).map_err(io)?;
        if file.metadata().map_err(io)?.len() > self.bytes {
            file.set_len(0).map_err(io)?;
        }
        let (mut hash, mut have, mut buf) = (Sha256::new(), 0u64, vec![0; 1 << 20]);
        loop {
            let n = file.read(&mut buf).map_err(io)?;
            if n == 0 {
                break;
            }
            stopped(cancel)?;
            hash.update(&buf[..n]);
            have += n as u64;
        }
        progress(have as f64 / self.bytes as f64);
        let mut tries = 0;
        while have < self.bytes {
            let before = have;
            let r = fetch(url, have, cancel, &mut |start, b| {
                if start != have || have + b.len() as u64 > self.bytes {
                    return Err(Fail::Damaged);
                }
                file.write_all(b).map_err(io)?;
                hash.update(b);
                have += b.len() as u64;
                progress(have as f64 / self.bytes as f64);
                Ok(())
            });
            // the server had less than the whole file
            let r = if r.is_ok() && have == before { Err(Fail::Damaged) } else { r };
            match r {
                Ok(()) | Err(Fail::Network) if have > before => tries = 0,
                Ok(()) => {}
                Err(Fail::Network) if tries < 3 => {
                    tries += 1;
                    for _ in 0..20 * tries {
                        stopped(cancel)?;
                        std::thread::sleep(Duration::from_millis(100));
                    }
                }
                Err(e) => {
                    if e == Fail::Damaged {
                        drop(file);
                        let _ = std::fs::remove_file(&part);
                    }
                    return Err(e);
                }
            }
        }
        file.sync_all().map_err(io)?;
        drop(file);
        let sum: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
        if sum != self.sha256 {
            let _ = std::fs::remove_file(&part);
            return Err(Fail::Damaged);
        }
        let to = dir.join(self.file);
        std::fs::rename(&part, &to).map_err(io)?;
        Ok(to)
    }
}

fn stopped(cancel: &AtomicBool) -> Res<()> {
    if cancel.load(Ordering::SeqCst) {
        return Err(Fail::Cancelled);
    }
    Ok(())
}

/// Read `url` from byte `from` on. `take` gets the place of each piece. The
/// network is read on another thread, so stopping never waits for it.
fn fetch(url: &str, from: u64, cancel: &AtomicBool, take: &mut dyn FnMut(u64, &[u8]) -> Res<()>) -> Res<()> {
    let tls = TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build();
    let agent = ureq::Agent::config_builder()
        .tls_config(tls)
        .https_only(!url.starts_with("http://127.0.0.1:"))
        .http_status_as_error(false)
        .max_redirects(5)
        .timeout_connect(Some(Duration::from_secs(20)))
        .timeout_recv_response(Some(Duration::from_secs(60)))
        .build()
        .new_agent();
    let mut req = agent.get(url);
    if from > 0 {
        req = req.header("Range", format!("bytes={from}-"));
    }
    let (tx, rx) = mpsc::sync_channel::<Res<(u64, Vec<u8>)>>(8);
    std::thread::spawn(move || {
        let mut r = match req.call() {
            Ok(r) => r,
            Err(_) => return drop(tx.send(Err(Fail::Network))),
        };
        // a server that ignores the range sends everything again
        let mut at = match r.status().as_u16() {
            206 => from,
            200 => 0,
            500..=599 | 429 => return drop(tx.send(Err(Fail::Network))),
            s => return drop(tx.send(Err(Fail::Other(format!("model tidak bisa diunduh, HTTP {s}"))))),
        };
        let mut body = r.body_mut().as_reader();
        loop {
            let mut b = vec![0; 256 << 10];
            match body.read(&mut b) {
                Ok(0) => return,
                Ok(n) => {
                    b.truncate(n);
                    // skip what is already on disk
                    let skip = from.saturating_sub(at).min(n as u64);
                    at += n as u64;
                    if skip < n as u64 && tx.send(Ok((at - n as u64 + skip, b.split_off(skip as usize)))).is_err() {
                        return;
                    }
                }
                Err(_) => return drop(tx.send(Err(Fail::Network))),
            }
        }
    });
    let mut quiet = 0;
    loop {
        stopped(cancel)?;
        match rx.recv_timeout(Duration::from_millis(200)) {
            Ok(m) => {
                let (at, b) = m?;
                take(at, &b)?;
                quiet = 0;
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(()),
            Err(_) => {
                quiet += 1;
                if quiet > 5 * 90 {
                    return Err(Fail::Network);
                }
            }
        }
    }
}

// ---------- running the engine ----------

/// Words of a recording's sound. `exe` is a program that calls `worker` when
/// its first argument is `WORKER`.
pub fn transcribe(exe: &Path, model: &Path, audio: &Path, progress: &mut dyn FnMut(f64), cancel: &AtomicBool) -> Res<Vec<Word>> {
    match one_run(exe, model, audio, true, progress, cancel) {
        // a graphics driver that gives up; the processor can still do it
        Err(Fail::Crashed | Fail::Model) => {
            progress(0.0);
            one_run(exe, model, audio, false, progress, cancel)
        }
        r => r,
    }
}

pub const WORKER: &str = "--transcribe-offline";

fn one_run(exe: &Path, model: &Path, audio: &Path, gpu: bool, progress: &mut dyn FnMut(f64), cancel: &AtomicBool) -> Res<Vec<Word>> {
    let mut cmd = Command::new(exe);
    cmd.arg(WORKER).arg(model).arg(audio).arg(if gpu { "gpu" } else { "cpu" });
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // no console window, and below the editor's own priority
        cmd.creation_flags(0x0800_0000 | 0x0000_4000);
    }
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| Fail::Other(e.to_string()))?;
    let out = child.stdout.take().unwrap();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for line in std::io::BufReader::new(out).lines().map_while(|l| l.ok()) {
            if tx.send(line).is_err() {
                return;
            }
        }
    });
    let mut answer: Res<Vec<Word>> = Err(Fail::Crashed);
    loop {
        if cancel.load(Ordering::SeqCst) {
            answer = Err(Fail::Cancelled);
            break;
        }
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(line) => {
                let v: Value = serde_json::from_str(&line).unwrap_or(Value::Null);
                if let Some(p) = v["progress"].as_f64() {
                    progress(p);
                } else if let Some(w) = v["words"].as_array() {
                    answer = Ok(w.iter().filter_map(word_of).collect());
                } else if let Some(e) = v["error"].as_str() {
                    answer = Err(match e {
                        "model" => Fail::Model,
                        "processor" => Fail::Processor,
                        "driver" => Fail::Driver,
                        e => Fail::Other(e.into()),
                    });
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(_) => {}
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    match answer {
        Ok(w) if w.is_empty() => Err(Fail::NoSpeech),
        a => a,
    }
}

fn word_of(v: &Value) -> Option<Word> {
    let ms = |i: usize| v[i].as_i64().map(|t| Rational::new(t, 1000));
    Some(Word { range: TimeRange::from_bounds(ms(0)?, ms(1)?), text: v[2].as_str()?.into() })
}

/// The second process. Answers in lines of JSON on standard output, and ends
/// at the next line when nobody reads them any more. It does not watch its
/// input for that: on Windows a thread waiting there blocks every library
/// that looks at the standard handles while it loads, graphics drivers too.
pub fn worker(args: &[String]) -> i32 {
    let say = |v: Value| {
        let mut o = std::io::stdout().lock();
        if writeln!(o, "{v}").and_then(|()| o.flush()).is_err() {
            std::process::exit(3);
        }
    };
    let [model, audio, on] = args else { return 2 };
    match words(Path::new(model), Path::new(audio), on == "gpu", &mut |p| say(json!({ "progress": p }))) {
        Ok(w) => say(json!({ "words": w.iter().map(|w| json!([w.from, w.to, w.text])).collect::<Vec<_>>() })),
        Err(Fail::Model) => say(json!({ "error": "model" })),
        Err(Fail::Processor) => say(json!({ "error": "processor" })),
        Err(Fail::Other(e)) => say(json!({ "error": e })),
        Err(e) => say(json!({ "error": format!("{e:?}") })),
    }
    0
}

// ---------- inside the worker ----------

const RATE: usize = 16_000;
/// The voice detector takes 16 ms.
const BLOCK: usize = 256;
/// Whisper hears 30 s at a time.
const WINDOW: usize = 28 * RATE / BLOCK;

/// Milliseconds on the recording's clock.
#[derive(Clone, Debug, PartialEq)]
struct Heard {
    from: i64,
    to: i64,
    text: String,
}

/// The same without a second process, for tests and measurements.
pub fn transcribe_here(model: &Path, audio: &Path, gpu: bool, progress: &mut dyn FnMut(f64)) -> Res<Vec<Word>> {
    let time = |ms| Rational::new(ms, 1000);
    Ok(words(model, audio, gpu, progress)?.into_iter().map(|w| Word { range: TimeRange::from_bounds(time(w.from), time(w.to)), text: w.text }).collect())
}

fn words(model: &Path, audio: &Path, gpu: bool, progress: &mut dyn FnMut(f64)) -> Res<Vec<Heard>> {
    #[cfg(target_arch = "x86_64")]
    if !(is_x86_feature_detected!("avx2") && is_x86_feature_detected!("fma") && is_x86_feature_detected!("f16c") && is_x86_feature_detected!("bmi2")) {
        return Err(Fail::Processor);
    }
    let bad = |e: anyhow::Error| Fail::Other(e.to_string());
    let voices = voices(audio).map_err(bad)?;
    let windows = windows(&voices);
    if windows.is_empty() {
        return Ok(vec![]);
    }
    whisper_rs::install_logging_hooks();
    let gpu = gpu.then(gpu_index).flatten();
    let mut p = WhisperContextParameters::default();
    p.use_gpu(gpu.is_some()).gpu_device(gpu.unwrap_or(0));
    if std::fs::metadata(model).is_ok_and(|m| m.len() == TURBO.bytes) {
        // times from the model's own attention, closer than its time marks
        p.dtw_parameters(DtwParameters { mode: DtwMode::ModelPreset { model_preset: DtwModelPreset::LargeV3Turbo }, ..Default::default() });
    }
    let ctx = WhisperContext::new_with_params(model, p).map_err(|_| Fail::Model)?;
    let mut state = ctx.create_state().map_err(|_| Fail::Model)?;
    let mut r = AudioReader::open_as(audio, RATE as u32, 1).map_err(bad)?;
    let mut sound = |w: &(usize, usize)| r.read((w.0 * BLOCK) as i64, (w.1 - w.0) * BLOCK).map_err(bad);
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(1, 8);
    let engine = |e: whisper_rs::WhisperError| Fail::Other(e.to_string());

    // one language for the recording, heard at up to three places
    let some: Vec<_> = (0..windows.len().min(3)).map(|i| windows[i * windows.len() / windows.len().min(3)]).collect();
    let (mut indonesian, mut english) = (0.0, 0.0);
    for w in &some {
        progress(0.0);
        state.pcm_to_mel(&sound(w)?, threads).map_err(engine)?;
        let (_, odds) = state.lang_detect(0, threads).map_err(engine)?;
        let of = |l: &str| whisper_rs::get_lang_id(l).and_then(|i| odds.get(i as usize)).copied().unwrap_or(0.0);
        // Malay, Javanese and Sundanese are what Indonesian is mistaken for
        indonesian += ["id", "ms", "jw", "su"].iter().map(|l| of(l)).sum::<f32>();
        english += of("en");
    }
    let language = if english > indonesian { "en" } else { "id" };

    let total: usize = windows.iter().map(|w| w.1 - w.0).sum();
    let (mut out, mut done) = (vec![], 0);
    progress(0.0);
    for w in &windows {
        let mut f = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
        f.set_language(Some(language));
        f.set_n_threads(threads as i32);
        f.set_no_context(true);
        f.set_token_timestamps(true);
        f.set_suppress_nst(true);
        f.set_print_special(false);
        f.set_print_progress(false);
        f.set_print_realtime(false);
        f.set_print_timestamps(false);
        state.full(f, &sound(w)?).map_err(engine)?;
        let from = (w.0 * BLOCK * 1000 / RATE) as i64;
        let to = (w.1 * BLOCK * 1000 / RATE) as i64;
        out.extend(place(&join(&pieces(&state, ctx.token_eot())), from, to, &voices));
        done += w.1 - w.0;
        progress(done as f64 / total as f64);
    }
    Ok(out)
}

/// A real graphics card before the one inside the processor.
fn gpu_index() -> Option<i32> {
    use whisper_rs::whisper_rs_sys as sys;
    // the devices whisper.cpp counts, in its order
    let kinds: Vec<_> = unsafe { (0..sys::ggml_backend_dev_count()).map(|i| sys::ggml_backend_dev_type(sys::ggml_backend_dev_get(i))).collect() };
    let gpus: Vec<_> = kinds
        .into_iter()
        .filter(|k| [sys::ggml_backend_dev_type_GGML_BACKEND_DEVICE_TYPE_GPU, sys::ggml_backend_dev_type_GGML_BACKEND_DEVICE_TYPE_IGPU].contains(k))
        .collect();
    let card = gpus.iter().position(|k| *k == sys::ggml_backend_dev_type_GGML_BACKEND_DEVICE_TYPE_GPU);
    card.or((!gpus.is_empty()).then_some(0)).map(|i| i as i32)
}

/// How likely someone speaks, every 16 ms.
fn voices(audio: &Path) -> anyhow::Result<Vec<f32>> {
    let d = crate::probe::probe(audio)?.duration(alur_core::model::StreamKind::Audio).map_or(0.0, |d| d.to_f64());
    let mut r = AudioReader::open_as(audio, RATE as u32, 1)?;
    let mut detector = earshot::Detector::default();
    let total = (d * RATE as f64 / BLOCK as f64).ceil() as usize;
    let mut out = Vec::with_capacity(total);
    while out.len() < total {
        let s = r.read((out.len() * BLOCK) as i64, BLOCK * 64)?;
        out.extend(s.chunks_exact(BLOCK).map(|b| detector.predict(b).as_f32()));
    }
    out.truncate(total);
    Ok(out)
}

const SPEECH: f32 = 0.3;
/// The model's attention reaches a word this much after it begins, in ms:
/// 0.26 s in made speech with known times, 0.1 to 0.25 s in recordings.
const LATE: i64 = 200;

/// Stretches with speech of at most `WINDOW` blocks, cut where it is
/// quietest. Whisper invents text for silence, so it does not get any.
fn windows(voices: &[f32]) -> Vec<(usize, usize)> {
    let secs = |s: f32| (s * RATE as f32 / BLOCK as f32) as usize;
    let mut spans: Vec<(usize, usize)> = vec![];
    for (i, v) in voices.iter().enumerate() {
        if *v < SPEECH {
            continue;
        }
        match spans.last_mut() {
            Some(s) if i - s.1 < secs(0.3) => s.1 = i + 1,
            _ => spans.push((i, i + 1)),
        }
    }
    // a click or a chair is shorter than any word
    spans.retain(|s| s.1 - s.0 >= secs(0.1));
    let mut parts = vec![];
    for (a, b) in spans {
        let (mut a, b) = (a.saturating_sub(secs(0.25)), (b + secs(0.25)).min(voices.len()));
        while b - a > WINDOW {
            let cut = (a + WINDOW / 2..a + WINDOW).min_by(|x, y| voices[*x].total_cmp(&voices[*y])).unwrap();
            parts.push((a, cut));
            a = cut;
        }
        parts.push((a, b));
    }
    let mut out: Vec<(usize, usize)> = vec![];
    for (a, b) in parts {
        match out.last_mut() {
            Some(w) if b - w.0 <= WINDOW && a <= w.1 + secs(4.0) => w.1 = b.max(w.1),
            _ => out.push((a.max(out.last().map_or(0, |w| w.1)), b)),
        }
    }
    out
}

/// One token: its bytes and when it starts and ends, in ms from the start
/// of the window.
struct Piece {
    bytes: Vec<u8>,
    from: i64,
    to: i64,
}

fn pieces(state: &WhisperState, end: i32) -> Vec<Piece> {
    let mut out = vec![];
    for s in state.as_iter() {
        let tokens: Vec<_> = (0..s.n_tokens()).filter_map(|i| s.get_token(i)).filter(|t| t.token_id() < end).collect();
        let sure = tokens.iter().map(|t| t.token_probability()).sum::<f32>() / tokens.len().max(1) as f32;
        let text = s.to_str_lossy().unwrap_or_default();
        let text = text.trim();
        // "[Musik]" and the like describe sound, they are not speech
        let note = (text.starts_with('[') && text.ends_with(']')) || (text.starts_with('(') && text.ends_with(')'));
        if note || (s.no_speech_probability() > 0.6 && sure < 0.4) {
            continue;
        }
        for t in tokens {
            let d = t.token_data();
            let from = if d.t_dtw >= 0 { d.t_dtw * 10 - LATE } else { d.t0 * 10 };
            out.push(Piece { bytes: t.to_bytes().unwrap_or_default().to_vec(), from, to: d.t1 * 10 });
        }
    }
    out
}

/// Tokens to words: a word begins at a token with a space in front.
fn join(p: &[Piece]) -> Vec<Heard> {
    let mut raw: Vec<(i64, i64, Vec<u8>)> = vec![];
    for p in p {
        match raw.last_mut() {
            Some(w) if !p.bytes.starts_with(b" ") => {
                w.1 = p.to;
                w.2.extend(&p.bytes);
            }
            _ => raw.push((p.from, p.to, p.bytes.clone())),
        }
    }
    let mut out: Vec<Heard> = vec![];
    for (from, to, b) in raw {
        let text = String::from_utf8_lossy(&b).trim().to_string();
        match out.last_mut() {
            // a closing mark belongs to the word before it; a lone dash goes
            Some(w) if !text.chars().any(|c| c.is_alphanumeric() || "-–—".contains(c)) => {
                w.text += &text;
                w.to = to;
            }
            _ if text.chars().any(char::is_alphanumeric) => out.push(Heard { from, to, text }),
            _ => {}
        }
    }
    out
}

/// Put words on the recording's clock, in order and without overlap. A word
/// lasts until the next one or until the voice stops, whichever is first.
fn place(words: &[Heard], from: i64, to: i64, voices: &[f32]) -> Vec<Heard> {
    let block = |ms: i64| (ms.max(0) as usize * RATE / 1000 / BLOCK).min(voices.len());
    let time = |block: usize| (block * BLOCK * 1000 / RATE) as i64;
    // where the voice sets in within 0.3 s of a word, the word begins there
    let near = 300 * RATE / 1000 / BLOCK;
    let onset = |ms: i64| {
        let b = block(ms);
        let voiced = |i: usize| voices.get(i).is_some_and(|v| *v >= SPEECH);
        let at = if voiced(b) { (b.saturating_sub(near)..b).rev().find(|i| !voiced(*i)).map(|i| i + 1) } else { (b..b + near).find(|i| voiced(*i)) };
        at.map_or(ms, time)
    };
    let mut starts: Vec<i64> = vec![];
    for w in words {
        let least = starts.last().map_or(from, |s| s + 40);
        starts.push(onset(from + w.from).max(least).min(to));
    }
    let mut out: Vec<Heard> = vec![];
    for (i, w) in words.iter().enumerate() {
        let a = starts[i];
        let next = starts.get(i + 1).copied().unwrap_or(to);
        // 0.2 s without voice ends a word; it lasts at least 0.1 s
        let still = voices[block(a)..block(next)].iter().enumerate();
        let (mut last, mut quiet) = (block(a), 0);
        for (k, v) in still {
            if *v >= SPEECH {
                (last, quiet) = (block(a) + k + 1, 0);
            } else {
                quiet += 1;
                if quiet > 12 && last > block(a) {
                    break;
                }
            }
        }
        // still speaking when the next word begins
        let end = if quiet == 0 && last > block(a) { next } else { time(last) };
        let b = end.clamp((a + 100).min(next), next);
        out.push(Heard { from: a, to: b, text: w.text.clone() });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn piece(t: &[u8], from: i64) -> Piece {
        Piece { bytes: t.to_vec(), from, to: from + 100 }
    }

    #[test]
    fn tokens_become_words_even_when_a_letter_is_split() {
        let e = "é".as_bytes();
        let w = join(&[piece(b" caf", 0), piece(&e[..1], 100), piece(&e[1..], 150), piece(b",", 200), piece(b" yang", 300), piece(b" -", 500), piece(b" enak", 600)]);
        let t: Vec<_> = w.iter().map(|w| (w.text.as_str(), w.from)).collect();
        assert_eq!(t, [("café,", 0), ("yang", 300), ("enak", 600)]);
    }

    #[test]
    fn windows_skip_silence_and_stay_short_enough() {
        let sec = RATE / BLOCK;
        let mut v = vec![0.0; 200 * sec];
        v[10 * sec..15 * sec].fill(0.9);
        v[16 * sec..20 * sec].fill(0.9);
        v[60 * sec + 3] = 0.9;
        v[100 * sec..170 * sec].fill(0.9);
        v[118 * sec] = 0.1;
        let w = windows(&v);
        assert_eq!(w.len(), 4, "{w:?}");
        assert!(w[0].0 < 10 * sec && w[0].0 > 9 * sec && w[0].1 > 20 * sec && w[0].1 < 21 * sec);
        assert_eq!(w[1].1, 118 * sec);
        assert!(w.iter().all(|w| w.1 - w.0 <= WINDOW));
        assert!(w.windows(2).all(|p| p[0].1 <= p[1].0));
    }

    #[test]
    fn words_end_when_the_voice_does() {
        let mut v = vec![0.0; 1000];
        v[62..125].fill(0.9); // 1 s to 2 s
        v[250..312].fill(0.9); // 4 s to 5 s
        let w = |t: &str, from| Heard { from, to: 0, text: t.into() };
        let p = place(&[w("satu", 0), w("dua", 500), w("tiga", 3000), w("lagi", 2900)], 1000, 6000, &v);
        assert_eq!((p[0].from, p[0].to), (1000, 1500));
        assert!((p[1].to - 2000).abs() < 40, "{p:?}");
        assert!(p.windows(2).all(|p| p[0].to <= p[1].from), "{p:?}");
    }
}
