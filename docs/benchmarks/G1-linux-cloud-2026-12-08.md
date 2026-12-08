# G1 engine spike — results on Linux cloud VM (2026-12-08)

> **Host is not a reference device.** Intel Xeon @ 2.10 GHz, 4 vCPU, 15 GiB RAM,
> no GPU, Ubuntu 24.04.5, FFmpeg 6.1.1 (distro build), Rust 1.97.0.
> Nothing here is an M2 8 GB or Legion result. Raw JSON in `raw/`.

## Fixture (synthetic, reproducible, seed 20261208)

* Master recorder: 120 s, 48 kHz mono WAV, speech-like bursts with short and
  long (>1.5 s) pauses, 5 kHz marker tones every 7 s from 3.5 s.
* camA: 1920×1080 25 fps H.264 long-GOP with B-frames + AAC 48 kHz stereo,
  starts 1.5 s before master, 116 s.
* camB: same video format, AAC **44.1 kHz**, starts 2.372 s after master
  (offset not on a frame boundary), 114 s.
* Every frame carries a 32-bit code (frame index, camera id, checksum).
* Synthetic media is far easier than real camera audio. Real interview footage
  is still required.

## Pipeline proven end-to-end

import (probe 3 files: 44–55 ms) → proxies → audio sync → edit through core
commands (linked place, angle switches, Story Lock, an AI proposal, ripple
deletes of 51 and 20 frames, end trim) → save → export from **originals** →
decode export and verify every frame + audio marker.

| Check | Result |
|---|---|
| Export frames | **2154 / 2154 exact** (0 off-by-one, 0 wrong, 0 unreadable), 15 video segments, 2 cameras |
| Audio marker position in export | 12/12 found, max error **0.19 ms** (9 samples, AAC) |
| A/V at markers | every marker inside the correct picture frame (0.5–0.7 frame phase, target 0 ≤ x < 1) |
| Export speed (1080p H.264 libx264 veryfast, from originals) | 37.3 s for 86.16 s → 2.3× realtime |
| MLT 7.22 rendering the same plan | also 2154/2154 exact; 46.3 s |
| AI proposal into a Story Lock | rejected: "story lock 'pesan wajib' protects this range" |
| Ripple trim that would desync continuous master audio | refused by invariant check (no partial change) |

## Sync

| Case | True offset | Error | Drift est. | Flagged for review |
|---|---|---|---|---|
| camA (48 kHz) in fixture | +1.5 s | 0.000 ms | 0 ppm | no |
| camB (44.1 kHz) in fixture | −2.372 s | 0.000 ms | 0 ppm | no |
| 600 s, baseline | +3.217 s | 0.000 ms | 0 | no |
| 600 s, noise 0.15 | +3.217 s | 0.000 ms | 0 | no (conf 0.64) |
| 600 s, noise 0.5 | +3.217 s | 0.000 ms | 0 | **yes** (conf 0.24) |
| 40 s camera inside 600 s master | −300 s | 0.000 ms | 0 | no |
| 600 s, drift +50 ppm | +3.217 s | single offset off by 3.6 ms | **49.7 ppm** | **yes** |
| 600 s, drift −200 ppm | −1.003 s | single offset off by 115 ms | **−197.2 ppm** | **yes** |

Reading: offsets are exact on clean synthetic audio, drift is measured
correctly and flagged, but **no drift correction exists yet** (G3), and the
confidence score is crude (it reads 0 on drifting material even when the
offset is close). Sync of the 2-camera fixture took ~1.0 s including decoding.

## Proxies (camA → 720p, 2900 frames, 120 random frame-accurate seeks each)

| Codec | Licence of encoder used | Encode (s) | MB/min | Frames kept | Seek p50 / p95 / max (ms) | Exact frame |
|---|---|---|---|---|---|---|
| H.264 long-GOP (GOP 25) | libx264 **GPL** | 19.9 | 37.8 | 2900/2900 | 10.5 / 16.4 / 21.6 | 120/120 |
| H.264 all-intra | libx264 **GPL** | 20.2 | 48.9 | 2900/2900 | 8.3 / 12.7 / 20.6 | 120/120 |
| **MJPEG q5** | FFmpeg native (LGPL) | 16.6 | 79.5 | 2900/2900 | **2.0 / 2.5 / 5.3** | 120/120 |
| ProRes 422 Proxy | prores_ks (LGPL) | 58.4 | 57.9 | 2900/2900 | 4.2 / 6.2 / 8.0 | 120/120 |
| DNxHR LB | dnxhd (LGPL) | 16.0 | 134.4 | 2900/2900 | 5.3 / 7.3 / 11.5 | 120/120 |
| original 1080p H.264 (GOP 50, B-frames) | – | – | – | – | 127.6 / 203.5 / 222.6 | 60/60 |

Seek target p95 ≤ 250 ms with proxy: met by every proxy here (and even by the
original), on this host.

## Playback (wall-clock driven, no display/audio device on this host)

Frames decoded + converted to RGBA must be ready by each 40 ms tick; audio is
decoded in real time into a 200 ms buffer drained every 10 ms.

| Case | Duration | Dropped | Underruns | Decode p50/p95 (ms) | Start (ms) | CPU (% of 1 core) | Peak RSS |
|---|---|---|---|---|---|---|---|
| **2× MJPEG 720p proxies + recorder audio** | **600 s** | **0 / 15000** | **0** | 3.4 / 4.9 | 15.7 | 17.7 % | 75.7 MB |
| 2× MJPEG 720p proxies + audio | 20 s | 0 / 500 | 0 | 3.3 / 4.4 | 11.9 | 18.8 % | 73.0 MB |
| 2× original 1080p H.264 + audio | 20 s | 0 / 500 | 0 | 3.7 / 5.5 | 215.4 | 76.7 % | 145.4 MB |
| 4× MJPEG proxies → 640×360 (2 cams opened twice) | 20 s | 0 / 500 | 0 | 3.3 / 4.5 | 8.3 | 36.0 % | 66.8 MB |
| 1× H.264 long-GOP 720p proxy | 20 s | 0 / 500 | 0 | 1.5 / 2.4 | 31.3 | 12.9 % | 70.6 MB |

The 600 s run used proxies looped 7× by stream copy (frame codes repeat).
Peak RSS is engine-only; there is no UI, GPU upload or compositor yet, so
real app memory will be higher. The 2–3 GB M2 budget cannot be judged from this.

## Not measured (and why)

* M2 8 GB and Legion: no access from this session.
* GPU/hardware decode, GPU memory, unified-memory pressure, swap: no GPU here.
* Real audio output device latency/underruns: no device; simulated clock only.
* UI p95 latency: no UI yet.
* Windows build: no Windows runner available here.
