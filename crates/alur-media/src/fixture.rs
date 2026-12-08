//! Synthetic, reproducible test media.
//!
//! Every video frame carries a binary code row (frame index + camera id +
//! checksum) so exported frames can be checked objectively. The master
//! recorder carries short 5 kHz marker tones at known sample positions and
//! speech-like noise bursts with pauses (for sync and silence detection).
//!
//! This is a test corpus, not a substitute for real camera footage.

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub const CODE_BITS: usize = 32;
pub const MARKER_HZ: f32 = 5000.0;
pub const MASTER_RATE: u32 = 48_000;

/// Deterministic PRNG (xorshift64*), so fixtures are byte-reproducible.
pub struct Rng(u64);
impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(seed.max(1))
    }
    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545F4914F6CDD1D)
    }
    pub fn f32(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1u64 << 24) as f32
    }
    pub fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.f32()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SpeechRegion {
    pub start_s: f64,
    pub end_s: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CameraSpec {
    pub id: u32,
    pub name: String,
    /// camera_time = (master_time + offset_s) * (1 + drift_ppm/1e6)
    pub offset_s: f64,
    pub drift_ppm: f64,
    pub duration_s: f64,
    pub fps: u32,
    pub width: u32,
    pub height: u32,
    pub audio_rate: u32,
    pub luma: u8,
    pub tint: (u8, u8),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FixtureManifest {
    pub master_path: PathBuf,
    pub master_duration_s: f64,
    pub marker_samples: Vec<i64>,
    pub speech: Vec<SpeechRegion>,
    pub cameras: Vec<(CameraSpec, PathBuf)>,
    pub seed: u64,
}

/// Build the master recorder signal: speech-like bursts, pauses, markers.
pub fn master_signal(duration_s: f64, seed: u64) -> (Vec<f32>, Vec<i64>, Vec<SpeechRegion>) {
    let n = (duration_s * MASTER_RATE as f64) as usize;
    let mut x = vec![0f32; n];
    let mut rng = Rng::new(seed);
    let mut speech = vec![];
    let mut t = 0.8f64;
    while t < duration_s - 1.0 {
        let len = rng.range(1.2, 6.0) as f64;
        let end = (t + len).min(duration_s - 0.5);
        speech.push(SpeechRegion { start_s: t, end_s: end });
        // pauses: mostly short, sometimes long (>1.5 s) for silence cut tests
        let pause = if rng.f32() < 0.35 { rng.range(1.6, 3.2) } else { rng.range(0.15, 0.7) };
        t = end + pause as f64;
    }
    // speech: band-limited noise, syllable amplitude modulation
    let (mut lp1, mut lp2, mut hp_prev_in, mut hp_prev_out) = (0f32, 0f32, 0f32, 0f32);
    let sr = MASTER_RATE as f32;
    for r in &speech {
        let a = (r.start_s * sr as f64) as usize;
        let b = ((r.end_s * sr as f64) as usize).min(n);
        let syl = rng.range(3.0, 5.5);
        let level = rng.range(0.15, 0.45);
        for (i, s) in x[a..b].iter_mut().enumerate() {
            let w = rng.f32() * 2.0 - 1.0;
            lp1 += 0.18 * (w - lp1);
            lp2 += 0.18 * (lp1 - lp2);
            let hp = 0.995 * (hp_prev_out + lp2 - hp_prev_in);
            hp_prev_in = lp2;
            hp_prev_out = hp;
            let tt = i as f32 / sr;
            let env = (0.55 + 0.45 * (2.0 * std::f32::consts::PI * syl * tt).sin()).max(0.0);
            let fade = (tt / 0.02).min(1.0) * (((b - a - i) as f32 / sr) / 0.02).min(1.0);
            *s = hp * env * level * 6.0 * fade;
        }
    }
    // background room noise
    for s in x.iter_mut() {
        *s += (rng.f32() * 2.0 - 1.0) * 0.002;
    }
    // markers: 30 ms 5 kHz tone every 7 s starting at 3.5 s
    let mut markers = vec![];
    let mut m = 3.5f64;
    while m < duration_s - 1.0 {
        let a = (m * sr as f64).round() as i64;
        markers.push(a);
        let len = (0.03 * sr) as usize;
        for i in 0..len {
            let idx = a as usize + i;
            if idx < n {
                let env = (std::f32::consts::PI * i as f32 / len as f32).sin();
                x[idx] += 0.5 * env * (2.0 * std::f32::consts::PI * MARKER_HZ * i as f32 / sr).sin();
            }
        }
        m += 7.0;
    }
    for s in x.iter_mut() {
        *s = s.clamp(-0.99, 0.99);
    }
    (x, markers, speech)
}

pub fn write_wav(path: &Path, rate: u32, channels: u16, interleaved: &[f32]) -> Result<()> {
    let mut f = std::io::BufWriter::new(std::fs::File::create(path)?);
    let data_len = (interleaved.len() * 2) as u32;
    f.write_all(b"RIFF")?;
    f.write_all(&(36 + data_len).to_le_bytes())?;
    f.write_all(b"WAVEfmt ")?;
    f.write_all(&16u32.to_le_bytes())?;
    f.write_all(&1u16.to_le_bytes())?;
    f.write_all(&channels.to_le_bytes())?;
    f.write_all(&rate.to_le_bytes())?;
    f.write_all(&(rate * channels as u32 * 2).to_le_bytes())?;
    f.write_all(&(channels * 2).to_le_bytes())?;
    f.write_all(&16u16.to_le_bytes())?;
    f.write_all(b"data")?;
    f.write_all(&data_len.to_le_bytes())?;
    for s in interleaved {
        f.write_all(&((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes())?;
    }
    Ok(())
}

/// Encode frame index + camera id + checksum.
pub fn code_word(frame: u32, cam: u32) -> u32 {
    let payload = (frame & 0xFFFFF) | ((cam & 0xF) << 20);
    let chk = (payload ^ (payload >> 8) ^ (payload >> 16)) & 0xFF;
    payload | (chk << 24)
}

pub fn decode_word(w: u32) -> Option<(u32, u32)> {
    let payload = w & 0xFFFFFF;
    let chk = (payload ^ (payload >> 8) ^ (payload >> 16)) & 0xFF;
    (chk == w >> 24).then_some((payload & 0xFFFFF, (payload >> 20) & 0xF))
}

/// Geometry of the code row as fractions of the frame, so it can be read
/// from proxies and exports at any resolution.
pub fn code_block_rect(bit: usize, w: u32, h: u32) -> (u32, u32, u32, u32) {
    let bw = w as f32 / (CODE_BITS as f32 + 8.0);
    let x0 = (bw * (4.0 + bit as f32)) as u32;
    let y0 = (h as f32 * 0.82) as u32;
    (x0, y0, bw as u32, (h as f32 * 0.06) as u32)
}

fn draw_frame(spec: &CameraSpec, frame: u32, y: &mut [u8], u: &mut [u8], v: &mut [u8]) {
    let (w, h) = (spec.width as usize, spec.height as usize);
    y.fill(spec.luma);
    u.fill(spec.tint.0);
    v.fill(spec.tint.1);
    // moving bar to make motion visible and defeat trivial compression
    let bar_x = (frame as usize * 13) % w;
    for row in 0..(h * 3 / 4) {
        for col in bar_x..(bar_x + w / 40).min(w) {
            y[row * w + col] = 200;
        }
    }
    // textured noise strip so encoders do real work
    let mut rng = Rng::new(frame as u64 * 7919 + spec.id as u64);
    for row in (h / 10)..(h / 10 + h / 8) {
        for col in 0..w {
            y[row * w + col] = (rng.next_u64() & 0x7F) as u8 + 40;
        }
    }
    let word = code_word(frame, spec.id);
    for bit in 0..CODE_BITS {
        let on = (word >> bit) & 1 == 1;
        let (x0, y0, bw, bh) = code_block_rect(bit, spec.width, spec.height);
        let val = if on { 235 } else { 16 };
        for row in y0..y0 + bh {
            let r = row as usize * w;
            for col in x0..x0 + bw {
                y[r + col as usize] = val;
            }
        }
        // neutral chroma under the code
        for row in (y0 / 2)..((y0 + bh) / 2) {
            for col in (x0 / 2)..((x0 + bw) / 2) {
                u[row as usize * (w / 2) + col as usize] = 128;
                v[row as usize * (w / 2) + col as usize] = 128;
            }
        }
    }
}

/// Camera audio is the master as heard by the on-camera mic: delayed by the
/// offset, quieter, noisier, optionally drifting, at its own sample rate.
fn camera_audio(master: &[f32], spec: &CameraSpec, seed: u64) -> Vec<f32> {
    camera_audio_with_noise(master, spec, seed, 0.01)
}

/// Interleaved stereo camera audio with a chosen noise level.
pub fn camera_audio_with_noise(master: &[f32], spec: &CameraSpec, seed: u64, noise: f32) -> Vec<f32> {
    let n = (spec.duration_s * spec.audio_rate as f64) as usize;
    let mut rng = Rng::new(seed ^ 0xABCD);
    let mut out = Vec::with_capacity(n * 2);
    let k = 1.0 + spec.drift_ppm / 1e6;
    for i in 0..n {
        let cam_t = i as f64 / spec.audio_rate as f64;
        let master_t = cam_t / k - spec.offset_s;
        let pos = master_t * MASTER_RATE as f64;
        let s = if pos >= 0.0 && (pos as usize + 1) < master.len() {
            let i0 = pos.floor() as usize;
            let fr = (pos - i0 as f64) as f32;
            master[i0] * (1.0 - fr) + master[i0 + 1] * fr
        } else {
            0.0
        };
        let v = s * 0.55 + (rng.f32() * 2.0 - 1.0) * noise;
        out.push(v);
        out.push(v * 0.9);
    }
    out
}

fn ffmpeg_bin() -> String {
    std::env::var("ALUR_FFMPEG").unwrap_or_else(|_| "ffmpeg".into())
}

pub fn encode_camera(spec: &CameraSpec, master: &[f32], dir: &Path, seed: u64) -> Result<PathBuf> {
    let wav = dir.join(format!("{}_audio.wav", spec.name));
    write_wav(&wav, spec.audio_rate, 2, &camera_audio(master, spec, seed + spec.id as u64))?;
    let out = dir.join(format!("{}.mp4", spec.name));
    let mut child = Command::new(ffmpeg_bin())
        .args(["-y", "-hide_banner", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "yuv420p"])
        .args(["-s", &format!("{}x{}", spec.width, spec.height), "-r", &spec.fps.to_string(), "-i", "pipe:0"])
        .arg("-i")
        .arg(&wav)
        // Camera-like long-GOP H.264 with B-frames (libx264 is used only to
        // make test fixtures; it is GPL and not part of the shipped app).
        // ALUR_FIXTURE_VCODEC=mpeg4 gives long-GOP MPEG-4 Part 2 with
        // B-frames for LGPL FFmpeg builds that have no libx264.
        .args(match std::env::var("ALUR_FIXTURE_VCODEC").as_deref() {
            Ok("mpeg4") => vec!["-c:v", "mpeg4", "-q:v", "3", "-g", "50", "-bf", "2", "-pix_fmt", "yuv420p"],
            _ => vec!["-c:v", "libx264", "-preset", "veryfast", "-crf", "20", "-g", "50", "-bf", "2", "-pix_fmt", "yuv420p"],
        })
        .args(["-c:a", "aac", "-b:a", "192k", "-shortest", "-movflags", "+faststart"])
        .arg(&out)
        .stdin(Stdio::piped())
        .spawn()
        .context("spawn ffmpeg")?;
    let (w, h) = (spec.width as usize, spec.height as usize);
    let mut y = vec![0u8; w * h];
    let mut u = vec![0u8; w * h / 4];
    let mut v = vec![0u8; w * h / 4];
    let frames = (spec.duration_s * spec.fps as f64) as u32;
    {
        let mut stdin = std::io::BufWriter::with_capacity(1 << 22, child.stdin.take().unwrap());
        for fi in 0..frames {
            draw_frame(spec, fi, &mut y, &mut u, &mut v);
            stdin.write_all(&y)?;
            stdin.write_all(&u)?;
            stdin.write_all(&v)?;
        }
    }
    let st = child.wait()?;
    if !st.success() {
        bail!("ffmpeg failed encoding {}", spec.name);
    }
    std::fs::remove_file(wav).ok();
    Ok(out)
}

pub fn default_cameras(master_duration_s: f64, drift_ppm_b: f64) -> Vec<CameraSpec> {
    vec![
        CameraSpec { id: 1, name: "camA".into(), offset_s: 1.5, drift_ppm: 0.0, duration_s: master_duration_s - 4.0, fps: 25, width: 1920, height: 1080, audio_rate: 48_000, luma: 70, tint: (110, 150) },
        // camB starts 2.372 s after the master (offset not frame aligned),
        // records at 44.1 kHz and may drift.
        CameraSpec { id: 2, name: "camB".into(), offset_s: -2.372, drift_ppm: drift_ppm_b, duration_s: master_duration_s - 6.0, fps: 25, width: 1920, height: 1080, audio_rate: 44_100, luma: 120, tint: (150, 110) },
    ]
}

pub fn generate(dir: &Path, master_duration_s: f64, seed: u64, cameras: Vec<CameraSpec>) -> Result<FixtureManifest> {
    std::fs::create_dir_all(dir)?;
    let (master, markers, speech) = master_signal(master_duration_s, seed);
    let master_path = dir.join("recorder_master.wav");
    write_wav(&master_path, MASTER_RATE, 1, &master)?;
    let mut cams = vec![];
    for c in cameras {
        let p = encode_camera(&c, &master, dir, seed)?;
        cams.push((c, p));
    }
    let m = FixtureManifest { master_path, master_duration_s, marker_samples: markers, speech, cameras: cams, seed };
    std::fs::write(dir.join("fixture.json"), serde_json::to_vec_pretty(&m)?)?;
    Ok(m)
}
