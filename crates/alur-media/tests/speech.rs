//! The Gemini adapter against a small stand-in server: no key, no network.

use alur_media::speech::{extract, Fail, Gemini, DEFAULT_MODEL};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

type Log = Arc<Mutex<Vec<(String, String, Vec<u8>)>>>; // request line, headers, body

/// Answers the upload itself; `gen` answers each generateContent call.
fn serve(gen: impl Fn(usize) -> (u16, Value) + Send + 'static) -> (String, Log) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    let log: Log = Default::default();
    let (b, g) = (base.clone(), log.clone());
    std::thread::spawn(move || {
        let mut asked = 0;
        for s in l.incoming() {
            let mut s = s.unwrap();
            let mut r = BufReader::new(s.try_clone().unwrap());
            let mut line = String::new();
            if r.read_line(&mut line).unwrap_or(0) == 0 {
                continue;
            }
            let (mut head, mut len) = (String::new(), 0);
            loop {
                let mut h = String::new();
                r.read_line(&mut h).unwrap();
                if h.trim().is_empty() {
                    break;
                }
                let h = h.to_lowercase();
                if let Some(n) = h.strip_prefix("content-length:") {
                    len = n.trim().parse().unwrap();
                }
                head += &h;
            }
            let mut body = vec![0; len];
            if r.read_exact(&mut body).is_err() {
                continue;
            }
            let (code, extra, out) = if line.contains("/upload/v1beta/files") {
                (200, format!("x-goog-upload-url: {b}/put/1\r\n"), json!({}))
            } else if line.contains("/put/1") {
                (200, String::new(), json!({ "file": { "name": "files/abc", "uri": format!("{b}/v1beta/files/abc"), "state": "ACTIVE" } }))
            } else if line.contains(":generateContent") {
                asked += 1;
                let (c, v) = gen(asked);
                (c, String::new(), v)
            } else if line.contains("/v1beta/models") {
                (200, String::new(), json!({ "models": [{ "name": "models/gemini-transcribe-1" }, { "name": "models/gemini-transcribe-live-1" }, { "name": "models/gemini-3.5-flash" }] }))
            } else {
                (200, String::new(), json!({}))
            };
            g.lock().unwrap().push((line.trim().into(), head, body));
            let out = out.to_string();
            let _ = write!(s, "HTTP/1.1 {code} X\r\n{extra}content-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{out}", out.len());
        }
    });
    (base, log)
}

fn answer() -> Value {
    json!({ "candidates": [{ "finishReason": "STOP", "content": { "parts": [
        { "audioTranscription": { "text": "Halo, kita meeting.", "words": [
            { "word": "Halo", "endOffset": "0.400s" }, { "word": "kita", "startOffset": "0.5s", "endOffset": "0.7s" }, { "word": "meeting", "startOffset": "0.700s", "endOffset": "1.250s" }] } },
        { "audioTranscription": { "text": "Oke", "words": [{ "word": "Oke", "startOffset": "3s", "endOffset": "3s" }] } },
    ] } }] })
}

fn file(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("alur-speech-{}-{name}", std::process::id()));
    std::fs::write(&p, vec![7u8; 300_000]).unwrap();
    p
}

fn client(base: &str) -> Gemini {
    let mut g = Gemini::new(base, "rahasia");
    g.retry = Duration::from_millis(50);
    g
}

#[test]
fn words_come_back_with_times_and_the_copy_is_deleted() {
    let (base, log) = serve(|n| if n == 1 { (503, json!({})) } else { (200, answer()) });
    let f = file("ok");
    let mut seen = vec![];
    let g = client(&base);
    let w = g.transcribe(DEFAULT_MODEL, &f, &["id-ID", "en-US"], &mut |p| seen.push(p), &AtomicBool::new(false)).unwrap();
    let got: Vec<_> = w.iter().map(|w| (w.text.as_str(), w.range.start.to_f64(), w.range.end().to_f64())).collect();
    assert_eq!(got, [("Halo,", 0.0, 0.4), ("kita", 0.5, 0.7), ("meeting.", 0.7, 1.25), ("Oke", 3.0, 3.0)]);
    assert_eq!(seen.last(), Some(&1.0));
    assert_eq!(g.models().unwrap(), ["gemini-transcribe-1"]);
    let log = log.lock().unwrap();
    assert!(log.iter().all(|(l, _, _)| !l.contains("rahasia")), "the key is never in an address");
    let put = log.iter().find(|(l, _, _)| l.contains("/put/1")).unwrap();
    assert_eq!(put.2.len(), 300_000);
    let ask = log.iter().rfind(|(l, _, _)| l.contains(":generateContent")).unwrap();
    assert!(ask.1.contains("x-goog-api-key: rahasia"));
    let b: Value = serde_json::from_slice(&ask.2).unwrap();
    assert_eq!(b["generationConfig"]["audioTranscriptionConfig"]["wordTimestamp"], true);
    assert!(b["contents"][0]["parts"][0]["fileData"]["fileUri"].as_str().unwrap().ends_with("files/abc"));
    assert!(log.iter().any(|(l, _, _)| l.starts_with("DELETE /v1beta/files/abc")));
    std::fs::remove_file(f).ok();
}

#[test]
fn refusals_are_told_apart_and_still_clean_up() {
    let bad_key = json!({ "error": { "message": "x", "details": [{ "reason": "API_KEY_INVALID" }] } });
    let cut = json!({ "candidates": [{ "finishReason": "MAX_TOKENS" }] });
    let silent = json!({ "candidates": [{ "finishReason": "STOP" }] });
    let f = file("no");
    for (code, body, want) in [
        (400, bad_key, Fail::Key),
        (403, json!({}), Fail::Denied),
        (404, json!({}), Fail::Model),
        (429, json!({}), Fail::Quota),
        (302, json!({}), Fail::Other("302 ".into())),
        (200, cut, Fail::Incomplete),
        (200, silent, Fail::NoSpeech),
    ] {
        let (base, log) = serve(move |_| (code, body.clone()));
        let r = client(&base).transcribe(DEFAULT_MODEL, &f, &[], &mut |_| {}, &AtomicBool::new(false));
        assert_eq!(r.unwrap_err(), want);
        assert!(log.lock().unwrap().iter().any(|(l, _, _)| l.starts_with("DELETE")));
    }
    let gone = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
    assert_eq!(client(&format!("http://{gone}")).models().unwrap_err(), Fail::Network);
    std::fs::remove_file(f).ok();
}

#[test]
fn stopping_does_not_wait_for_the_answer() {
    let (base, _) = serve(|_| {
        std::thread::sleep(Duration::from_secs(8));
        (200, answer())
    });
    let f = file("stop");
    let cancel = Arc::new(AtomicBool::new(false));
    let c = cancel.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(600));
        c.store(true, Ordering::SeqCst);
    });
    let g = client(&base);
    let (tx, rx) = std::sync::mpsc::channel();
    let (t, path) = (Instant::now(), f.clone());
    std::thread::spawn(move || tx.send(g.transcribe(DEFAULT_MODEL, &path, &[], &mut |_| {}, &cancel)));
    // the stand-in handles one request at a time, so its clean-up waits; a
    // real service answers the deletion right away
    let r = rx.recv_timeout(Duration::from_secs(15)).unwrap();
    assert_eq!(r.unwrap_err(), Fail::Cancelled);
    assert!(t.elapsed() < Duration::from_secs(12));
    std::fs::remove_file(f).ok();
}

#[test]
fn sound_that_starts_late_keeps_its_place() {
    let dir = std::env::temp_dir().join(format!("alur-extract-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (src, out) = (dir.join("a.mkv"), dir.join("a.flac"));
    let ok = std::process::Command::new("ffmpeg")
        .args(["-y", "-v", "error", "-f", "lavfi", "-i", "color=d=4:s=64x64:r=25", "-itsoffset", "1.5", "-f", "lavfi", "-i", "sine=d=2:r=48000", "-c:v", "mjpeg", "-c:a", "pcm_s16le"])
        .arg(&src)
        .status()
        .unwrap();
    assert!(ok.success());
    let mut last = 0.0;
    extract(&src, &out, 4.0, |p| { last = p; true }).unwrap();
    assert!(last > 0.5);
    let pcm = std::process::Command::new("ffmpeg").args(["-v", "error", "-i"]).arg(&out).args(["-f", "s16le", "-"]).output().unwrap().stdout;
    let first = pcm.chunks(2).position(|b| i16::from_le_bytes([b[0], b[1]]).abs() > 500).unwrap() as f64 / 16000.0;
    assert!((first - 1.5).abs() < 0.02, "{first}");
    assert!(extract(&src, &out, 4.0, |_| false).is_err());
    std::fs::remove_dir_all(dir).ok();
}
