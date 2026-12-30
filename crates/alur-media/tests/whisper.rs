//! Getting the model file from a stand-in server, and with
//! `ALUR_WHISPER_DIR` set, the real file and real speech.

use alur_media::whisper::{transcribe_here, Fail, Model, TURBO};
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

const BYTES: u64 = 600_000;
const SMALL: Model = Model {
    file: "kecil.bin",
    url: "",
    bytes: BYTES,
    sha256: SHA,
};
const SHA: &str = "d913e86e3da5898bbfeb55b00a3ec748478ee9e0508781f089180e43617f2aa4";

fn content() -> Vec<u8> {
    (0..BYTES).map(|i| (i * 7 % 251) as u8).collect()
}

/// Serves `body`; the first `breaks` answers stop after 100 kB. Returns the
/// address and the ranges asked for.
fn server(body: Vec<u8>, breaks: usize, ranges: bool) -> (String, Arc<Mutex<Vec<u64>>>) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/m", l.local_addr().unwrap());
    let asked = Arc::new(Mutex::new(vec![]));
    let log = asked.clone();
    std::thread::spawn(move || {
        for (n, c) in l.incoming().enumerate() {
            let mut c = c.unwrap();
            let mut from = 0;
            for line in BufReader::new(c.try_clone().unwrap()).lines() {
                let line = line.unwrap().to_lowercase();
                if let Some(v) = line.strip_prefix("range: bytes=") {
                    from = v.trim_end_matches('-').parse().unwrap();
                }
                if line.is_empty() {
                    break;
                }
            }
            log.lock().unwrap().push(from as u64);
            let (code, from) = if from > 0 && ranges { ("206 Partial Content", from) } else { ("200 OK", 0) };
            let part = &body[from.min(body.len())..];
            let _ = write!(c, "HTTP/1.1 {code}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", part.len());
            let _ = c.write_all(if n < breaks { &part[..part.len().min(100_000)] } else { part });
        }
    });
    (url, asked)
}

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("alur-whisper-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

#[test]
fn a_broken_download_goes_on_where_it_stopped() {
    for ranges in [true, false] {
        let (url, asked) = server(content(), 2, ranges);
        let d = dir(if ranges { "lanjut" } else { "ulang" });
        let mut seen = vec![];
        let f = SMALL.download(&url, &d, &mut |p| seen.push(p), &AtomicBool::new(false)).unwrap();
        assert_eq!(std::fs::read(&f).unwrap(), content());
        assert_eq!(SMALL.at(&d), Some(f));
        assert_eq!(SMALL.begun(&d), 0);
        let asked = asked.lock().unwrap();
        assert_eq!(asked[0], 0);
        assert!(asked.len() == 3 && asked[1] > 0, "{asked:?}");
        assert!(seen.windows(2).all(|p| p[0] <= p[1]) && *seen.last().unwrap() == 1.0);
        SMALL.remove(&d).unwrap();
        assert_eq!(SMALL.at(&d), None);
    }
}

#[test]
fn stopping_keeps_what_was_fetched_and_wrong_contents_are_refused() {
    let (url, _) = server(content(), 0, true);
    let (d, stop) = (dir("henti"), AtomicBool::new(false));
    let r = SMALL.download(&url, &d, &mut |p| stop.store(p > 0.0, Ordering::SeqCst), &stop);
    assert_eq!(r, Err(Fail::Cancelled));
    let had = SMALL.begun(&d);
    assert!(had > 0 && had < BYTES, "{had}");
    let mut first = None;
    SMALL.download(&url, &d, &mut |p| { first.get_or_insert(p); }, &AtomicBool::new(false)).unwrap();
    assert_eq!(first, Some(had as f64 / BYTES as f64));

    let mut wrong = content();
    wrong[500_000] ^= 1;
    let d = dir("rusak");
    let r = SMALL.download(&server(wrong, 0, true).0, &d, &mut |_| {}, &AtomicBool::new(false));
    assert_eq!(r, Err(Fail::Damaged));
    assert!(SMALL.at(&d).is_none() && SMALL.begun(&d) == 0);
    // a page instead of the file
    let r = SMALL.download(&server(b"<html>".to_vec(), 0, true).0, &d, &mut |_| {}, &AtomicBool::new(false));
    assert_eq!(r, Err(Fail::Damaged));
    assert_eq!(SMALL.begun(&d), 0);
    // nobody there
    let r = SMALL.download("http://127.0.0.1:9/m", &d, &mut |_| {}, &AtomicBool::new(true));
    assert_eq!(r, Err(Fail::Cancelled));
}

#[test]
fn an_address_without_encryption_is_refused() {
    let r = SMALL.download("http://example.com/m", &dir("polos"), &mut |_| {}, &AtomicBool::new(false));
    assert_eq!(r, Err(Fail::Network));
}

/// Needs the real model, 574 MB: `ALUR_WHISPER_DIR` names a folder to keep it
/// in, and it is fetched from its real address when it is not there yet.
#[test]
fn indonesian_speech_becomes_words_with_times() {
    let Some(dir) = std::env::var_os("ALUR_WHISPER_DIR").map(PathBuf::from) else {
        return eprintln!("ALUR_WHISPER_DIR is not set, skipped");
    };
    let model = TURBO.at(&dir).unwrap_or_else(|| TURBO.download(TURBO.url, &dir, &mut |_| {}, &AtomicBool::new(false)).unwrap());
    // 2 s of silence, a sentence, 6 s of silence, another sentence
    let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data");
    let d = self::dir("ucapan");
    std::fs::create_dir_all(&d).unwrap();
    let sound = d.join("dua.flac");
    let ok = std::process::Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-i"])
        .arg(data.join("ucapan-a.ogg"))
        .arg("-i")
        .arg(data.join("ucapan-b.ogg"))
        .args(["-filter_complex", "[0]aresample=16000,adelay=2000,apad=pad_dur=6[a];[1]aresample=16000,apad=pad_dur=20[b];[a][b]concat=n=2:v=0:a=1", "-ac", "1"])
        .arg(&sound)
        .status()
        .unwrap();
    assert!(ok.success());
    let t = std::time::Instant::now();
    let words = transcribe_here(&model, &sound, std::env::var_os("ALUR_WHISPER_CPU").is_none(), &mut |_| {}).unwrap();
    println!("{:.1} s", t.elapsed().as_secs_f64());
    for w in &words {
        println!("{:7.2} {:7.2}  {}", w.range.start.to_f64(), w.range.end().to_f64(), w.text);
    }
    let text = words.iter().map(|w| w.text.to_lowercase()).collect::<Vec<_>>().join(" ");
    for part in ["tumpah di atas tanggul", "kaki", "hutan besar di tanah", "harga kayu sangat mahal"] {
        assert!(text.contains(part), "{text}");
    }
    assert!(words.windows(2).all(|p| p[0].range.end() <= p[1].range.start));
    // the sentences lie at 2 to 7.7 s and 13.7 to 19.7 s; nothing is made up
    // for the silence around them
    let inside = |w: &alur_core::model::Word| {
        let (a, b) = (w.range.start.to_f64(), w.range.end().to_f64());
        (a >= 2.0 && b <= 7.8) || (a >= 13.6 && b <= 19.7)
    };
    assert!(words.iter().all(inside));
}
