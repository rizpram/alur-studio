# ADR-0001 — Media engine and stack for G1

Status: **Accepted for the engine core (provisional until Mac ARM + Windows x64 runs).**
Shell/UI: **Open** (needs its own spike on real devices).
Date: 2026-12-08. Evidence: `docs/benchmarks/G1-linux-cloud-2026-12-08.md`.

## Context

Blueprint §10/§24 require: own repository, Mac Apple Silicon + Windows x64 from
the first release, frame-accurate export, sample-accurate audio, proxies,
two-camera playback on a Mac mini M2 8 GB, no home-made codecs, a
distributable licence, and no web-only playback foundation.

## Decision

1. **Project core in Rust** (`crates/alur-core`): rational time, data model,
   command/transaction/undo, AI proposal validation, atomic save + journal.
   No media dependency, builds anywhere Rust builds (Mac ARM, Win x64).
2. **Media engine in Rust on top of the FFmpeg libraries** (`crates/alur-media`),
   linked **dynamically**. Licence model decided 2026-12-09 in ADR-0003:
   FFmpeg built **with `--enable-gpl`** (libx264 included, never
   `--enable-nonfree`), Alur Studio distributed under GPL-3.0-or-later.
   Rust bindings: `ffmpeg-next` 9.1 (supports FFmpeg 3.4–8.0; crate is in
   maintenance mode — risk noted below).
3. **Default proxy codec: Motion JPEG 720p** (FFmpeg native encoder/decoder,
   LGPL, intra-frame). ProRes Proxy is the alternate (smaller, slightly
   slower seek). Re-check both on the M2 with VideoToolbox before locking.
4. **Export in the spike** drives the FFmpeg CLI with a filter graph generated
   from the same `RenderPlan` that preview uses. Target design: in-process
   render through the shared compositor so preview and export cannot diverge.
5. **MLT stays the fallback/reference engine.** It passed the same
   frame-accuracy test, so if our own compositor/effects layer becomes the
   critical-path risk in G4 we can adopt MLT under the same core.

## Options evaluated

| Option | Licence | Mac ARM / Win x64 | Result in this spike | Verdict |
|---|---|---|---|---|
| Rust + FFmpeg libs (own engine) | LGPL 2.1 if built without GPL parts | Both (FFmpeg + Rust) | 2154/2154 frames exact, audio markers ≤0.19 ms, seek exact 100% on all proxy codecs | **Chosen** |
| MLT 7.22 (`melt`) | LGPL 2.1 (framework); some modules GPL | Both (Shotcut ships it) | 2154/2154 frames exact on same plan; whole-frame in/out only (sub-frame sync offsets rounded) | Fallback |
| GStreamer Editing Services | LGPL | Both | Installed, **not spiked** this session | Not evaluated |
| Web-only (Electron/WebCodecs/HTML video) | — | Both | — | Rejected as playback foundation (blueprint §10) |
| Own codecs | — | — | — | Rejected (blueprint §10) |

## Shell / UI (open)

Candidates: Tauri 2 (current core release 2.13.0, <https://tauri.app/release/core/>)
for panels with a native GPU viewer surface (wgpu → Metal / D3D12), or Qt 6/QML.
The deciding test is not available on this Linux cloud host: embed a native
video surface next to web/QML panels on macOS and Windows, then measure
UI p95 latency and frame hand-off cost on the M2. Until then the engine is
built UI-agnostic and exposed through a command API.

## Licensing consequences (decided 2026-12-09, see ADR-0003)

The paragraph below is the state before the decision, kept for history.

* `libx264` is GPL. It is used **only** to make test fixtures and in the spike's
  H.264 export/proxy rows. A shipped LGPL build must encode H.264 through OS
  encoders (VideoToolbox on macOS, Media Foundation / vendor encoders on
  Windows) or a separately licensed encoder (e.g. OpenH264). If Alur Studio is
  released as GPL software, libx264 becomes an option. This is a business
  decision (blueprint §15: private/internal vs public product).
* H.264/AAC/HEVC carry patent-licensing considerations for commercial
  distribution (FFmpeg legal page). Not legal advice; needs review before
  public release.

## Risks recorded

* `ffmpeg-next` maintenance mode → wrap it behind our own `decode`/`probe`
  modules (already the case) so we can swap to `ffmpeg-sys` / `rsmpeg` without
  touching the core.
* Hardware decode (VideoToolbox, D3D11VA) not exercised: no GPU in the spike
  host. Must be measured on the M2 and Legion.
* Results are from a 4-vCPU Linux VM, **not** the reference devices.
