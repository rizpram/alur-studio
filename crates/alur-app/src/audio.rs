//! Preview audio output. A device thread owns the cpal stream (streams are
//! not `Send` on every platform); a feeder thread keeps ~250 ms of mixed
//! timeline audio queued. The playback position the UI follows is the
//! number of samples the device has actually taken, so picture follows
//! sound and not the other way round.

use alur_core::render::RenderPlan;
use alur_media::audio::AudioMix;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SizedSample};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Default)]
struct Shared {
    queue: Mutex<VecDeque<f32>>,
    playing: AtomicBool,
    /// timeline sample the current run started at
    start: AtomicI64,
    /// samples the device has consumed since start
    played: AtomicU64,
    underruns: AtomicU64,
    /// loudest sample (f32 bits) sent to the device since it was last read
    peak: AtomicU32,
    /// bumps on every play/stop so a stale feeder stops writing
    generation: AtomicU64,
}

pub struct AudioOut {
    shared: Arc<Shared>,
    pub rate: u32,
    pub channels: u16,
    pub device: String,
    mix: Arc<Mutex<AudioMix>>,
}

fn write<T: SizedSample + FromSample<f32>>(out: &mut [T], channels: usize, sh: &Shared) {
    let mut q = sh.queue.lock().unwrap();
    let playing = sh.playing.load(Ordering::Relaxed);
    let mut taken = 0u64;
    let mut missing = false;
    let mut peak = 0f32;
    for frame in out.chunks_mut(channels) {
        let v = if playing {
            match q.pop_front() {
                Some(v) => {
                    taken += 1;
                    v
                }
                None => {
                    missing = true;
                    0.0
                }
            }
        } else {
            0.0
        };
        peak = peak.max(v.abs());
        let s = T::from_sample(v.clamp(-1.0, 1.0));
        for x in frame.iter_mut() {
            *x = s;
        }
    }
    sh.played.fetch_add(taken, Ordering::Relaxed);
    // bit patterns of non-negative floats sort like the floats themselves
    sh.peak.fetch_max(peak.to_bits(), Ordering::Relaxed);
    if missing {
        sh.underruns.fetch_add(1, Ordering::Relaxed);
    }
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
                let r = (|| -> Result<(cpal::Stream, u32, u16, String), String> {
                    let host = cpal::default_host();
                    let dev = host
                        .default_output_device()
                        .ok_or("tidak ada perangkat output audio")?;
                    let name = dev
                        .description()
                        .map(|d| d.to_string())
                        .unwrap_or_else(|_| "default".into());
                    let cfg = dev.default_output_config().map_err(|e| e.to_string())?;
                    let (rate, ch) = (cfg.sample_rate(), cfg.channels());
                    let sc: cpal::StreamConfig = cfg.config();
                    let chn = ch as usize;
                    let err = |e: cpal::Error| eprintln!("audio stream: {e}");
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
                })();
                match r {
                    Ok((stream, rate, ch, name)) => {
                        let _ = tx.send(Ok((rate, ch, name)));
                        // keep the stream alive for the life of the app
                        let _keep = stream;
                        loop {
                            std::thread::park();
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
                let queued = sh.queue.lock().unwrap().len() as i64;
                if queued >= rate / 4 {
                    std::thread::sleep(Duration::from_millis(5));
                    continue;
                }
                let r = mix.lock().unwrap().render(&plan, next, block);
                let Ok(buf) = r else {
                    eprintln!("audio render failed: {:?}", r.err());
                    break;
                };
                if sh.generation.load(Ordering::SeqCst) != gen {
                    break;
                }
                sh.queue.lock().unwrap().extend(buf);
                next += block as i64;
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

    /// Loudest sample played since the previous call, before clipping.
    pub fn take_peak(&self) -> f32 {
        f32::from_bits(self.shared.peak.swap(0, Ordering::Relaxed))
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
