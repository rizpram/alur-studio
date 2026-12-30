//! Preview audio output. A device thread owns the cpal stream (streams are
//! not `Send` on every platform); a feeder thread keeps ~250 ms of mixed
//! timeline audio queued. The playback position the UI follows is the
//! number of samples the device has actually taken, so picture follows
//! sound and not the other way round.

use alur_core::render::RenderPlan;
use alur_media::audio::{AudioMix, Levels};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SizedSample};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Default)]
struct Shared {
    /// interleaved stereo
    queue: Mutex<VecDeque<f32>>,
    /// levels of each queued block with the sample it ends at
    levels: Mutex<VecDeque<(i64, Levels)>>,
    /// what is being played; replaced while an edit is heard
    plan: Mutex<Option<Arc<RenderPlan>>>,
    playing: AtomicBool,
    /// timeline sample the current run started at
    start: AtomicI64,
    /// samples the device has consumed since start
    played: AtomicU64,
    underruns: AtomicU64,
    /// bumps on every play/stop so a stale feeder stops writing
    generation: AtomicU64,
    /// device errors since the device last asked for sound
    errors: AtomicU64,
}

/// This many errors in a row, without sound in between, mean the device is
/// gone: headphones pulled out, the sound server restarted.
const DEAD: u64 = 20;

pub struct AudioOut {
    shared: Arc<Shared>,
    pub rate: u32,
    pub channels: u16,
    pub device: String,
    mix: Arc<Mutex<AudioMix>>,
}

fn write<T: SizedSample + FromSample<f32>>(out: &mut [T], channels: usize, sh: &Shared) {
    sh.errors.store(0, Ordering::Relaxed);
    let mut q = sh.queue.lock().unwrap();
    let playing = sh.playing.load(Ordering::Relaxed);
    let mut taken = 0u64;
    let mut missing = false;
    for frame in out.chunks_mut(channels) {
        let v = if playing {
            match (q.pop_front(), q.pop_front()) {
                (Some(l), Some(r)) => {
                    taken += 1;
                    [l, r]
                }
                _ => {
                    missing = true;
                    [0.0; 2]
                }
            }
        } else {
            [0.0; 2]
        };
        // the first two channels are left and right; a mono device gets both
        for (i, x) in frame.iter_mut().enumerate() {
            let v = match (channels, i) {
                (1, _) => (v[0] + v[1]) / 2.0,
                (_, 0 | 1) => v[i],
                _ => 0.0,
            };
            *x = T::from_sample(v.clamp(-1.0, 1.0));
        }
    }
    sh.played.fetch_add(taken, Ordering::Relaxed);
    if missing {
        sh.underruns.fetch_add(1, Ordering::Relaxed);
    }
}

/// Open the default output and start it. `keep_rate` is the rate the mix is
/// already made at, when a lost device is replaced.
fn connect(
    sh: &Arc<Shared>,
    keep_rate: Option<u32>,
) -> Result<(cpal::Stream, u32, u16, String), String> {
    let host = cpal::default_host();
    let dev = host
        .default_output_device()
        .ok_or("tidak ada perangkat output audio")?;
    let name = dev
        .description()
        .map(|d| d.to_string())
        .unwrap_or_else(|_| "default".into());
    let cfg = dev.default_output_config().map_err(|e| e.to_string())?;
    let (rate, ch) = (keep_rate.unwrap_or(cfg.sample_rate()), cfg.channels());
    let mut sc: cpal::StreamConfig = cfg.config();
    sc.sample_rate = rate;
    let chn = ch as usize;
    let s3 = sh.clone();
    let err = move |e: cpal::Error| {
        let gone = matches!(
            e.kind(),
            cpal::ErrorKind::DeviceNotAvailable | cpal::ErrorKind::StreamInvalidated
        );
        if s3
            .errors
            .fetch_add(if gone { DEAD } else { 1 }, Ordering::Relaxed)
            == 0
        {
            eprintln!("audio stream: {e}");
        }
    };
    let s2 = sh.clone();
    let stream = match cfg.sample_format() {
        cpal::SampleFormat::F32 => dev.build_output_stream(
            sc,
            move |d: &mut [f32], _: &cpal::OutputCallbackInfo| write(d, chn, &s2),
            err,
            None,
        ),
        cpal::SampleFormat::I16 => dev.build_output_stream(
            sc,
            move |d: &mut [i16], _: &cpal::OutputCallbackInfo| write(d, chn, &s2),
            err,
            None,
        ),
        cpal::SampleFormat::I32 => dev.build_output_stream(
            sc,
            move |d: &mut [i32], _: &cpal::OutputCallbackInfo| write(d, chn, &s2),
            err,
            None,
        ),
        cpal::SampleFormat::U16 => dev.build_output_stream(
            sc,
            move |d: &mut [u16], _: &cpal::OutputCallbackInfo| write(d, chn, &s2),
            err,
            None,
        ),
        f => return Err(format!("format sampel {f} belum didukung")),
    }
    .map_err(|e| e.to_string())?;
    stream.play().map_err(|e| e.to_string())?;
    Ok((stream, rate, ch, name))
}

impl AudioOut {
    /// Open the default output device. Errors are returned as text for the
    /// UI (no device on a CI runner, device busy, ...).
    pub fn open() -> Result<Self, String> {
        let shared = Arc::new(Shared::default());
        let (tx, rx) = std::sync::mpsc::channel::<Result<(u32, u16, String), String>>();
        let sh = shared.clone();
        std::thread::Builder::new()
            .name("alur-audio-device".into())
            .spawn(move || {
                let r = connect(&sh, None);
                match r {
                    Ok((stream, rate, ch, name)) => {
                        let _ = tx.send(Ok((rate, ch, name)));
                        // Holds the stream for the life of the app, and
                        // opens the then default device when this one is gone.
                        let mut held = Some(stream);
                        loop {
                            std::thread::sleep(Duration::from_millis(250));
                            if held.is_some() && sh.errors.load(Ordering::Relaxed) < DEAD {
                                continue;
                            }
                            held = None;
                            sh.errors.store(0, Ordering::Relaxed);
                            match connect(&sh, Some(rate)) {
                                Ok((stream, ..)) => held = Some(stream),
                                Err(e) => {
                                    eprintln!("audio device: {e}");
                                    std::thread::sleep(Duration::from_secs(1));
                                }
                            }
                        }
                    }
                    Err(e) => {
                        let _ = tx.send(Err(e));
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        let (rate, channels, device) = rx
            .recv_timeout(Duration::from_secs(5))
            .map_err(|_| "perangkat audio tidak merespons".to_string())??;
        Ok(AudioOut {
            shared,
            rate,
            channels,
            device,
            mix: Arc::new(Mutex::new(AudioMix::new(rate))),
        })
    }

    pub fn set_source(&self, asset: alur_core::model::Id, path: PathBuf) {
        self.mix.lock().unwrap().set_source(asset, path);
    }

    /// Start playing the plan from timeline sample `from`.
    pub fn play(&self, plan: RenderPlan, from: i64) {
        let sh = self.shared.clone();
        let gen = sh.generation.fetch_add(1, Ordering::SeqCst) + 1;
        sh.playing.store(false, Ordering::SeqCst);
        sh.queue.lock().unwrap().clear();
        sh.levels.lock().unwrap().clear();
        *sh.plan.lock().unwrap() = Some(Arc::new(plan));
        sh.start.store(from, Ordering::SeqCst);
        sh.played.store(0, Ordering::SeqCst);
        sh.underruns.store(0, Ordering::SeqCst);
        let mix = self.mix.clone();
        let rate = self.rate as i64;
        let block = (rate / 50) as usize; // 20 ms
        std::thread::spawn(move || {
            let mut next = from;
            // prime 100 ms before the device starts taking samples
            let mut primed = false;
            while sh.generation.load(Ordering::SeqCst) == gen {
                let queued = sh.queue.lock().unwrap().len() as i64 / 2;
                if queued >= rate / 4 {
                    std::thread::sleep(Duration::from_millis(5));
                    continue;
                }
                let Some(plan) = sh.plan.lock().unwrap().clone() else {
                    break;
                };
                let r = {
                    let mut m = mix.lock().unwrap();
                    m.render(&plan, next, block).map(|b| (b, m.levels.clone()))
                };
                let Ok((buf, levels)) = r else {
                    eprintln!("audio render failed: {:?}", r.err());
                    break;
                };
                if sh.generation.load(Ordering::SeqCst) != gen {
                    break;
                }
                sh.queue.lock().unwrap().extend(buf);
                next += block as i64;
                sh.levels.lock().unwrap().push_back((next, levels));
                if !primed && next - from >= rate / 10 {
                    primed = true;
                    sh.playing.store(true, Ordering::SeqCst);
                }
            }
        });
    }

    pub fn stop(&self) {
        self.shared.generation.fetch_add(1, Ordering::SeqCst);
        self.shared.playing.store(false, Ordering::SeqCst);
        self.shared.queue.lock().unwrap().clear();
    }

    /// Let an edit be heard without restarting playback.
    pub fn update(&self, plan: RenderPlan) {
        *self.shared.plan.lock().unwrap() = Some(Arc::new(plan));
    }

    /// Loudest level per track and master among the blocks played since the
    /// previous call.
    pub fn take_levels(&self) -> Levels {
        let now = self.position().0;
        let mut q = self.shared.levels.lock().unwrap();
        let mut out = Levels::default();
        let max = |a: [f32; 2], b: [f32; 2]| [a[0].max(b[0]), a[1].max(b[1])];
        while q.front().is_some_and(|(end, _)| *end <= now) {
            let (_, l) = q.pop_front().unwrap();
            out.master = max(out.master, l.master);
            for (i, p) in l.tracks {
                match out.tracks.iter_mut().find(|t| t.0 == i) {
                    Some(t) => t.1 = max(t.1, p),
                    None => out.tracks.push((i, p)),
                }
            }
        }
        out
    }

    /// (timeline sample now being heard, running, underrun callbacks)
    pub fn position(&self) -> (i64, bool, u64) {
        let sh = &self.shared;
        (
            sh.start.load(Ordering::SeqCst) + sh.played.load(Ordering::SeqCst) as i64,
            sh.playing.load(Ordering::SeqCst),
            sh.underruns.load(Ordering::SeqCst),
        )
    }
}
