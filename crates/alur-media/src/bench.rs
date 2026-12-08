//! Playback and seek measurements.
//!
//! There is no display or audio device in CI/cloud hosts, so playback is
//! driven by a wall clock: each tick every stream must have its frame
//! decoded and converted to RGBA (the hand-off cost to a viewer) before the
//! deadline, else the tick counts as dropped. Audio is decoded in real time
//! into a bounded buffer drained at the device rate; an empty buffer when
//! samples are due is an underrun.

use crate::decode::{init, VideoReader};
use anyhow::{anyhow, Result};
use ffmpeg_next as ff;
use ff::format::Pixel;
use serde::Serialize;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{sync_channel, Receiver, TryRecvError};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub fn pct(v: &mut [f64], p: f64) -> f64 {
    if v.is_empty() {
        return f64::NAN;
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let i = ((v.len() as f64 - 1.0) * p).round() as usize;
    v[i]
}

#[cfg(target_os = "linux")]
pub fn proc_stats() -> (f64, f64) {
    // (cpu seconds user+sys, peak RSS MB)
    let stat = std::fs::read_to_string("/proc/self/stat").unwrap_or_default();
    let f: Vec<&str> = stat.rsplit(')').next().unwrap_or("").split_whitespace().collect();
    let tick = 100.0;
    let cpu = (f.get(11).and_then(|x| x.parse::<f64>().ok()).unwrap_or(0.0) + f.get(12).and_then(|x| x.parse::<f64>().ok()).unwrap_or(0.0)) / tick;
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let hwm = status.lines().find(|l| l.starts_with("VmHWM")).and_then(|l| l.split_whitespace().nth(1)).and_then(|x| x.parse::<f64>().ok()).unwrap_or(0.0) / 1024.0;
    (cpu, hwm)
}
#[cfg(not(target_os = "linux"))]
pub fn proc_stats() -> (f64, f64) {
    (f64::NAN, f64::NAN) // TODO: task_info (macOS) / GetProcessMemoryInfo (Windows)
}

#[derive(Debug, Serialize, Clone)]
pub struct PlaybackStats {
    pub streams: usize,
    pub width: u32,
    pub height: u32,
    pub seconds: f64,
    pub ticks: u64,
    pub dropped_ticks: u64,
    pub dropped_pct: f64,
    pub start_latency_ms: f64,
    pub decode_ms_p50: f64,
    pub decode_ms_p95: f64,
    pub audio_underruns: u64,
    pub cpu_pct_of_one_core: f64,
    pub peak_rss_mb: f64,
}

struct Decoded {
    index: i64,
    decode_ms: f64,
}

fn spawn_video(path: PathBuf, start: i64, w: u32, h: u32, stop: Arc<AtomicBool>, threads: usize) -> Receiver<Result<Decoded, String>> {
    let (tx, rx) = sync_channel(6);
    std::thread::spawn(move || {
        let run = || -> Result<()> {
            let mut r = VideoReader::open(&path, w, h, Pixel::RGBA, threads)?;
            let t = Instant::now();
            let f = r.seek_frame(start)?;
            if tx.send(Ok(Decoded { index: f.index, decode_ms: t.elapsed().as_secs_f64() * 1e3 })).is_err() {
                return Ok(());
            }
            while !stop.load(Ordering::Relaxed) {
                let t = Instant::now();
                match r.next_frame()? {
                    Some(f) => {
                        if tx.send(Ok(Decoded { index: f.index, decode_ms: t.elapsed().as_secs_f64() * 1e3 })).is_err() {
                            break;
                        }
                    }
                    None => break,
                }
            }
            Ok(())
        };
        if let Err(e) = run() {
            let _ = tx.send(Err(e.to_string()));
        }
    });
    rx
}

/// Real-time audio decode into a bounded buffer, drained every 10 ms.
fn spawn_audio(path: PathBuf, start_s: f64, seconds: f64, stop: Arc<AtomicBool>) -> std::thread::JoinHandle<Result<u64, String>> {
    std::thread::spawn(move || {
        init();
        let mut ictx = ff::format::input(&path).map_err(|e| e.to_string())?;
        let st = ictx.streams().best(ff::media::Type::Audio).ok_or("no audio")?;
        let idx = st.index();
        let mut dec = ff::codec::context::Context::from_parameters(st.parameters()).map_err(|e| e.to_string())?.decoder().audio().map_err(|e| e.to_string())?;
        let ts = (start_s * ff::ffi::AV_TIME_BASE as f64) as i64;
        ictx.seek(ts, ..ts).map_err(|e| e.to_string())?;
        let rate = 48_000usize;
        let chunk = rate / 100;
        let mut buffered = 0usize; // samples available
        let max_buffer = rate / 5; // 200 ms
        let mut underruns = 0u64;
        let t0 = Instant::now();
        let mut consumed_ticks = 0u64;
        let mut frame = ff::frame::Audio::empty();
        let mut packets = ictx.packets();
        loop {
            if stop.load(Ordering::Relaxed) || t0.elapsed().as_secs_f64() > seconds {
                break;
            }
            // device side: drain whatever is due
            let due = (t0.elapsed().as_secs_f64() * 100.0) as u64;
            while consumed_ticks < due {
                if buffered >= chunk {
                    buffered -= chunk;
                } else {
                    underruns += 1;
                    buffered = 0;
                }
                consumed_ticks += 1;
            }
            if buffered >= max_buffer {
                std::thread::sleep(Duration::from_millis(2));
                continue;
            }
            match packets.next() {
                Some((s, p)) if s.index() == idx => {
                    dec.send_packet(&p).map_err(|e| e.to_string())?;
                    while dec.receive_frame(&mut frame).is_ok() {
                        buffered += frame.samples() * rate / frame.rate() as usize;
                    }
                }
                Some(_) => {}
                None => break,
            }
        }
        Ok(underruns)
    })
}

pub fn playback(paths: &[PathBuf], start_frames: &[i64], seconds: f64, fps: f64, w: u32, h: u32, audio: Option<(PathBuf, f64)>, threads: usize) -> Result<PlaybackStats> {
    init();
    let stop = Arc::new(AtomicBool::new(false));
    let (cpu0, _) = proc_stats();
    let wall0 = Instant::now();
    let rxs: Vec<_> = paths.iter().zip(start_frames).map(|(p, &s)| spawn_video(p.clone(), s, w, h, stop.clone(), threads)).collect();
    let mut decode_ms = vec![];
    // wait for the first frame of every stream
    let mut next_expected: Vec<i64> = vec![];
    for (rx, &s) in rxs.iter().zip(start_frames) {
        let d = rx.recv().map_err(|_| anyhow!("decoder ended"))?.map_err(|e| anyhow!(e))?;
        if d.index != s {
            return Err(anyhow!("seek landed on {} not {}", d.index, s));
        }
        next_expected.push(s + 1);
    }
    let start_latency_ms = wall0.elapsed().as_secs_f64() * 1e3;
    let audio_h = audio.map(|(p, s)| spawn_audio(p, s, seconds, stop.clone()));
    let ticks = (seconds * fps) as u64;
    let t0 = Instant::now();
    let mut dropped = 0u64;
    for k in 1..ticks {
        let deadline = t0 + Duration::from_secs_f64(k as f64 / fps);
        let mut tick_ok = true;
        for (i, rx) in rxs.iter().enumerate() {
            let want = start_frames[i] + k as i64;
            let mut have = false;
            loop {
                // late frames are skipped; wait for the wanted one until the deadline
                let now = Instant::now();
                let r = if now < deadline { rx.recv_timeout(deadline - now).map_err(|_| TryRecvError::Empty) } else { rx.try_recv() };
                match r {
                    Ok(Ok(d)) => {
                        decode_ms.push(d.decode_ms);
                        if d.index >= want {
                            have = d.index == want;
                            next_expected[i] = d.index + 1;
                            break;
                        }
                    }
                    Ok(Err(e)) => return Err(anyhow!(e)),
                    Err(_) => break,
                }
            }
            if !have {
                tick_ok = false;
            }
        }
        if !tick_ok {
            dropped += 1;
        }
        let now = Instant::now();
        if now < deadline {
            std::thread::sleep(deadline - now);
        }
    }
    stop.store(true, Ordering::Relaxed);
    let underruns = match audio_h {
        Some(h) => h.join().map_err(|_| anyhow!("audio thread panicked"))?.map_err(|e| anyhow!(e))?,
        None => 0,
    };
    let (cpu1, hwm) = proc_stats();
    let wall = wall0.elapsed().as_secs_f64();
    Ok(PlaybackStats {
        streams: paths.len(),
        width: w,
        height: h,
        seconds,
        ticks,
        dropped_ticks: dropped,
        dropped_pct: dropped as f64 * 100.0 / ticks as f64,
        start_latency_ms,
        decode_ms_p50: pct(&mut decode_ms.clone(), 0.5),
        decode_ms_p95: pct(&mut decode_ms, 0.95),
        audio_underruns: underruns,
        cpu_pct_of_one_core: (cpu1 - cpu0) / wall * 100.0,
        peak_rss_mb: hwm,
    })
}

#[derive(Debug, Serialize, Clone)]
pub struct SeekStats {
    pub seeks: usize,
    pub ms_p50: f64,
    pub ms_p95: f64,
    pub ms_max: f64,
    pub exact: usize,
    pub wrong_frame: usize,
}

/// Random frame-accurate seeks; each landed frame's code is checked.
pub fn seek(path: &PathBuf, total_frames: i64, n: usize, seed: u64, w: u32, h: u32) -> Result<SeekStats> {
    let mut r = VideoReader::open(path, w, h, Pixel::GRAY8, 0)?;
    let mut rng = crate::fixture::Rng::new(seed);
    let mut ms = vec![];
    let (mut exact, mut wrong) = (0, 0);
    for _ in 0..n {
        let target = (rng.next_u64() % (total_frames as u64 - 2)) as i64;
        let t = Instant::now();
        let f = r.seek_frame(target)?;
        ms.push(t.elapsed().as_secs_f64() * 1e3);
        match crate::verify::read_code(&f) {
            Some((fi, _)) if fi as i64 == target => exact += 1,
            _ => wrong += 1,
        }
    }
    Ok(SeekStats { seeks: n, ms_p50: pct(&mut ms.clone(), 0.5), ms_p95: pct(&mut ms.clone(), 0.95), ms_max: pct(&mut ms, 1.0), exact, wrong_frame: wrong })
}
