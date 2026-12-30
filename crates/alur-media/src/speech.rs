//! Speech to text through the Gemini API: pull the sound out of a recording,
//! send it with the owner's own key, and read back words with their times.
//! Request and answer shapes follow the v1beta discovery document
//! (`AudioTranscriptionConfig`, `AudioTranscription`, `WordInfo`).
//! The key travels in a header to the configured host only, never in a URL
//! or an error message, and redirects are not followed.

use alur_core::model::Word;
use alur_core::time::{Rational, TimeRange};
use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use std::io::{BufRead, Read};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};
use ureq::http::Response;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
use ureq::{Agent, Body, SendBody};

pub const GEMINI: &str = "https://generativelanguage.googleapis.com";
/// Used until the list read from the account offers something else.
pub const DEFAULT_MODEL: &str = "gemini-transcribe-1";

#[derive(Clone, Debug, PartialEq)]
pub enum Fail {
    Cancelled,
    /// the key is wrong, expired or revoked
    Key,
    /// the key works but may not use this service
    Denied,
    /// out of quota or credit
    Quota,
    Busy,
    /// no connection, or it broke off
    Network,
    /// this model is not offered to this account
    Model,
    /// the service refused the content
    Blocked,
    NoSpeech,
    /// the answer stopped before the end of the recording
    Incomplete,
    Other(String),
}

/// The sound of a recording as mono 16 kHz FLAC, on the recording's own
/// clock. `progress` gets 0..1 and returns false to stop.
pub fn extract(src: &Path, out: &Path, duration_s: f64, mut progress: impl FnMut(f64) -> bool) -> Result<()> {
    let mut child = Command::new("ffmpeg")
        .args(["-y", "-hide_banner", "-loglevel", "error", "-nostats", "-progress", "pipe:1", "-i"])
        .arg(src)
        // first_pts=0 keeps sound that starts late at its place
        .args(["-map", "0:a:0", "-vn", "-map_metadata", "-1", "-af", "aresample=16000:async=1:first_pts=0", "-ac", "1", "-c:a", "flac"])
        .arg(out)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .context("ffmpeg could not be started")?;
    let mut stopped = false;
    for line in std::io::BufReader::new(child.stdout.take().unwrap()).lines() {
        let us = line?.strip_prefix("out_time_us=").and_then(|v| v.trim().parse::<f64>().ok());
        if us.is_some_and(|us| !progress((us / 1e6 / duration_s.max(0.001)).clamp(0.0, 1.0))) {
            stopped = true;
            let _ = child.kill();
            break;
        }
    }
    let r = child.wait_with_output()?;
    if stopped {
        bail!("stopped");
    }
    if !r.status.success() {
        bail!("{}", String::from_utf8_lossy(&r.stderr).trim());
    }
    Ok(())
}

pub struct Gemini {
    base: String,
    key: String,
    agent: Agent,
    /// first pause before asking a busy service again; it doubles
    pub retry: Duration,
}

/// Counts what has been sent, and breaks the upload off when asked to.
struct Counted<'a> {
    file: std::fs::File,
    sent: u64,
    size: u64,
    progress: &'a mut dyn FnMut(f64),
    cancel: &'a AtomicBool,
}
impl Read for Counted<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.cancel.load(Ordering::SeqCst) {
            return Err(std::io::Error::other("cancelled"));
        }
        let n = self.file.read(buf)?;
        self.sent += n as u64;
        (self.progress)(self.sent as f64 / self.size.max(1) as f64);
        Ok(n)
    }
}

type Answer = std::result::Result<Response<Body>, ureq::Error>;

/// The JSON of a good answer, or what the refusal means.
fn read(r: Answer) -> std::result::Result<(Value, Option<String>), Fail> {
    let mut r = r.map_err(|_| Fail::Network)?;
    let status = r.status().as_u16();
    let upload = r.headers().get("x-goog-upload-url").and_then(|v| v.to_str().ok()).map(String::from);
    let body = r.body_mut().with_config().limit(256 << 20).read_to_string().map_err(|_| Fail::Network)?;
    let v: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
    if (200..300).contains(&status) {
        return Ok((v, upload));
    }
    let e = &v["error"];
    let reason = e["details"].as_array().and_then(|d| d.iter().find_map(|d| d["reason"].as_str())).unwrap_or("");
    Err(match (status, reason) {
        (_, "API_KEY_INVALID" | "API_KEY_EXPIRED") | (401, _) => Fail::Key,
        (403, _) => Fail::Denied,
        (404, _) => Fail::Model,
        (429, _) => Fail::Quota,
        (500..=599, _) => Fail::Busy,
        _ => Fail::Other(format!("{status} {}", e["message"].as_str().unwrap_or("").chars().take(200).collect::<String>())),
    })
}

fn wait(d: Duration, cancel: &AtomicBool) -> std::result::Result<(), Fail> {
    let t = Instant::now();
    loop {
        if cancel.load(Ordering::SeqCst) {
            return Err(Fail::Cancelled);
        }
        if t.elapsed() >= d {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(100).min(d));
    }
}

impl Gemini {
    pub fn new(base: &str, key: &str) -> Self {
        let tls = TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build();
        let agent = Agent::config_builder()
            .tls_config(tls)
            .http_status_as_error(false)
            .max_redirects(0)
            .timeout_connect(Some(Duration::from_secs(20)))
            .timeout_recv_response(Some(Duration::from_secs(900)))
            .build()
            .new_agent();
        Gemini { base: base.trim_end_matches('/').into(), key: key.into(), agent, retry: Duration::from_secs(5) }
    }

    fn url(&self, path: &str) -> String {
        format!("{}/{path}", self.base)
    }

    /// Asks which transcription models this key may use, newest first as the
    /// service lists them. Costs nothing.
    pub fn models(&self) -> std::result::Result<Vec<String>, Fail> {
        let r = self.agent.get(self.url("v1beta/models?pageSize=1000")).header("x-goog-api-key", &self.key).call();
        let (v, _) = read(r)?;
        let all = v["models"].as_array().cloned().unwrap_or_default();
        let name = |m: &Value| m["name"].as_str().map(|n| n.trim_start_matches("models/").to_string());
        // live models take a microphone, not a file
        Ok(all.iter().filter_map(name).filter(|n| n.contains("transcribe") && !n.contains("live")).collect())
    }

    /// Words of a FLAC file. `progress` follows the upload, 0..1; after that
    /// the service gives no measure of how far it is. The uploaded copy is
    /// deleted whatever happens.
    pub fn transcribe(&self, model: &str, audio: &Path, languages: &[&str], progress: &mut dyn FnMut(f64), cancel: &AtomicBool) -> std::result::Result<Vec<Word>, Fail> {
        let size = std::fs::metadata(audio).map_err(|e| Fail::Other(e.to_string()))?.len();
        let start = self
            .agent
            .post(self.url("upload/v1beta/files"))
            .header("x-goog-api-key", &self.key)
            .header("X-Goog-Upload-Protocol", "resumable")
            .header("X-Goog-Upload-Command", "start")
            .header("X-Goog-Upload-Header-Content-Length", size.to_string())
            .header("X-Goog-Upload-Header-Content-Type", "audio/flac")
            // the recording's name stays here
            .send_json(json!({ "file": { "display_name": "audio" } }));
        let to = read(start)?.1.ok_or_else(|| Fail::Other("no upload address".into()))?;
        if !to.starts_with(&format!("{}/", self.base)) {
            return Err(Fail::Other("upload address on another host".into()));
        }
        let file = std::fs::File::open(audio).map_err(|e| Fail::Other(e.to_string()))?;
        let mut body = Counted { file, sent: 0, size, progress, cancel };
        let sent = self
            .agent
            .post(&to)
            .header("Content-Length", size.to_string())
            .header("X-Goog-Upload-Offset", "0")
            .header("X-Goog-Upload-Command", "upload, finalize")
            .send(SendBody::from_reader(&mut body));
        if cancel.load(Ordering::SeqCst) && sent.is_err() {
            return Err(Fail::Cancelled);
        }
        let f = read(sent)?.0["file"].clone();
        let name = f["name"].as_str().filter(|n| n.starts_with("files/")).ok_or_else(|| Fail::Other("upload not confirmed".into()))?.to_string();
        let words = self.ask(model, &name, f, languages, cancel);
        let _ = self.agent.delete(self.url(&format!("v1beta/{name}"))).header("x-goog-api-key", &self.key).call();
        words
    }

    fn ask(&self, model: &str, name: &str, mut f: Value, languages: &[&str], cancel: &AtomicBool) -> std::result::Result<Vec<Word>, Fail> {
        while f["state"] == "PROCESSING" {
            wait(self.retry / 5, cancel)?;
            f = read(self.agent.get(self.url(&format!("v1beta/{name}"))).header("x-goog-api-key", &self.key).call())?.0;
        }
        if f["state"] == "FAILED" {
            return Err(Fail::Other("the service could not read the sound".into()));
        }
        let body = json!({
            "contents": [{ "role": "user", "parts": [{ "fileData": { "fileUri": f["uri"], "mimeType": "audio/flac" } }] }],
            "generationConfig": { "audioTranscriptionConfig": { "mode": "VERBATIM", "wordTimestamp": true, "languageCodes": languages } },
        });
        let mut pause = self.retry;
        for attempt in 0.. {
            wait(Duration::ZERO, cancel)?;
            // the call blocks until the whole recording is done, so it runs
            // beside this thread and stopping does not wait for it
            let (tx, rx) = mpsc::channel();
            let req = self.agent.post(self.url(&format!("v1beta/models/{model}:generateContent"))).header("x-goog-api-key", &self.key);
            let b = body.clone();
            std::thread::spawn(move || tx.send(read(req.send_json(b))));
            let r = loop {
                match rx.recv_timeout(Duration::from_millis(150)) {
                    Ok(r) => break r,
                    Err(mpsc::RecvTimeoutError::Timeout) => wait(Duration::ZERO, cancel)?,
                    Err(_) => return Err(Fail::Network),
                }
            };
            match r {
                Err(Fail::Quota | Fail::Busy) if attempt < 3 => {
                    wait(pause, cancel)?;
                    pause *= 2;
                }
                Err(e) => return Err(e),
                Ok((v, _)) => return words_of(&v),
            }
        }
        unreachable!()
    }
}

/// `"12.480s"`; the service leaves a zero out.
fn offset(v: &Value) -> Option<Rational> {
    match v.as_str() {
        None => Some(Rational::ZERO),
        Some(s) => s.trim_end_matches('s').parse::<f64>().ok().filter(|s| (0.0..1e6).contains(s)).map(|s| Rational::from_f64(s, 1000)),
    }
}

fn bare(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

fn words_of(v: &Value) -> std::result::Result<Vec<Word>, Fail> {
    if v["promptFeedback"]["blockReason"].is_string() {
        return Err(Fail::Blocked);
    }
    let c = &v["candidates"][0];
    match c["finishReason"].as_str() {
        None | Some("STOP") => {}
        Some("MAX_TOKENS") => return Err(Fail::Incomplete),
        Some("SAFETY" | "PROHIBITED_CONTENT" | "BLOCKLIST" | "SPII" | "RECITATION") => return Err(Fail::Blocked),
        Some(o) => return Err(Fail::Other(o.chars().take(60).collect())),
    }
    let mut out = vec![];
    for p in c["content"]["parts"].as_array().into_iter().flatten() {
        let t = &p["audioTranscription"];
        let Some(words) = t["words"].as_array() else {
            if t["text"].as_str().or(p["text"].as_str()).is_some_and(|s| !s.trim().is_empty()) {
                return Err(Fail::Other("the answer has no word times".into()));
            }
            continue;
        };
        // the running text has the punctuation; use its spelling when it is
        // word for word the same
        let text: Vec<&str> = t["text"].as_str().or(p["text"].as_str()).unwrap_or("").split_whitespace().collect();
        let same = text.len() == words.len() && text.iter().zip(words).all(|(a, w)| bare(a) == bare(w["word"].as_str().unwrap_or("")));
        for (i, w) in words.iter().enumerate() {
            let (Some(a), Some(b)) = (offset(&w["startOffset"]), offset(&w["endOffset"])) else {
                return Err(Fail::Other("a word time could not be read".into()));
            };
            let word = if same { text[i] } else { w["word"].as_str().unwrap_or("").trim() };
            out.push(Word { range: TimeRange::from_bounds(a, b.max(a)), text: word.into() });
        }
    }
    if out.is_empty() {
        return Err(Fail::NoSpeech);
    }
    Ok(out)
}
