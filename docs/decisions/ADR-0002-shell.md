# ADR-0002: Desktop shell for G2

Status: **Accepted for panels (Tauri 2). Viewer: native wgpu surface under a transparent webview works on macOS and Windows CI runners (layering, pixel exactness); real-time numbers still need the M2 and the Legion.**
Date: 2026-12-08. Evidence: `docs/G2-edit-workspace-draft.md`, `tests/e2e/handoff.mjs`.

## Decision

* Panels, timeline and dialogs run in **Tauri 2** (Rust backend shares `alur-core`
  and `alur-media` directly, no FFI layer, builds on macOS ARM and Windows x64 in CI).
* The viewer in this draft receives raw RGBA frames over the `alur://` custom
  protocol and draws them into a canvas. That is acceptable for a draft only.

## Measured hand-off cost (Linux VM, WebKitGTK 2.x under Xvfb, no GPU)

Fetching a frame-sized body from Rust and drawing it with `putImageData`, 60 runs each:

| Preview size | Bytes | p50 | p95 |
|---|---|---|---|
| 640×360 | 0.92 MB | 8 ms | 10 ms |
| 960×540 | 2.07 MB | 22 ms | 32 ms |
| 1280×720 | 3.69 MB | 32 ms | 40 ms |
| 1920×1080 | 8.29 MB | 55 ms | 64 ms |

Decode in the engine is not the bottleneck (p50 3–5 ms per frame from MJPEG proxy).
At 25 fps the budget is 40 ms, so through the webview only ≤ 640×360 is
safe on this host; 960×540 dropped ~8–10 % of frames in the click-through.

## Consequence

* Draft viewer runs at 640×360 (scaled up on screen). Measured during the
  click-through: 1 of 128 frames dropped over 5 s, fetch p50 21 ms / p95 38 ms.
* Next step for the viewer: render into a native surface owned by Rust
  (wgpu on Metal / D3D12, child view under the webview region) so frames never
  cross into JavaScript. This must be proven on the M2 and on Windows. If the
  native-surface overlay is not workable in Tauri on either OS, Qt 6 is the
  fallback shell and this ADR is reopened.
* WebKitGTK numbers above say nothing about WKWebView (macOS) or WebView2
  (Windows). The `handoff.mjs` benchmark must be run there too (tauri-driver
  supports Windows; macOS needs a manual run).

## Update 2026-12-08 (evening): native viewer surface

Built as in wry's official `wgpu` example: the window owns a wgpu surface,
the webview is transparent, and the page leaves only the viewer panel
transparent. JavaScript reports the panel rectangle and the wanted frame
number; frames go decoder → `queue.write_texture` → surface and never enter
JavaScript. Linux keeps the canvas path, because WebKitGTK paints into the
same X window and the surface covers the whole page there (screenshot
checked under Xvfb).

Self-test (`ALUR_VIEWER_SELFTEST`, run by CI on every push): builds a
project from a frame-coded fixture, renders 25 frames through the same
shader into an offscreen texture and reads the frame code back, plays 250
frames at 1280×720 paced to 25 fps, then holds a frame for a screenshot.

| Host (none is a reference device) | Adapter | GPU readback | Work per frame p50 / p95 | Frames late | Why late |
|---|---|---|---|---|---|
| Linux VM, Xvfb | llvmpipe (Vulkan, CPU) | 25/25 exact | 9.3 / 13.5 ms | 0 / 250 | – |
| GitHub macos-15 ARM VM | Apple Paravirtual device (Metal) | 25/25 exact | 3.9 / 10.0 ms | 91–108 / 250 over four runs | thread wake-ups up to 85 ms late; same with vsync off and with App Nap held off, so a VM timer effect, not render cost |
| GitHub windows-latest x64 VM | Microsoft Basic Render Driver (DX12 WARP, CPU, no GPU) | 25/25 exact | 217 / 237 ms | 248 / 250 | present on the software rasteriser costs ~190–210 ms with or without vsync |

Screenshots from the runners (`docs/screens/g2-native-viewer-*.png`) show
the picture under the UI on both OSes. The first macOS shot showed the
picture shifted up by the title bar: the surface starts at the top of the
window frame (681 px) while the page starts below it (653 px). The panel is
now moved down by the difference; the second macOS shot (`61c71f6`) shows
the picture filling the panel exactly. Windows needed no offset.

One Windows run read back 24/25: the check uploaded a frame, released the
viewer, and the page's own refresh (after autosave) uploaded frame 0 before
the read-back. Upload and read-back now happen under one lock (`self-test
race fix`); the GPU path itself was not at fault (decoded 210, read back 0,
which is the page's frame).

What this does and does not show:

* Layering, transparency and pixel exactness of the GPU path: shown on both OSes.
* Real-time playback: **not shown** on either OS. The macOS numbers are
  limited by VM timers, the Windows numbers by a CPU rasteriser. The same
  self-test must run on the Mac mini M2 and the Legion.
* Audio: preview audio plays from the default output device; forward
  playback follows the samples the device has played. macOS runner: 4.07 s
  of device time in 4.07 s wall, 0 underruns. Windows runner: no output
  device. A/V offset by ear or by loopback measurement: not done.
* The Qt 6 fallback is not needed so far; this ADR stays open until the
  reference devices confirm real-time playback.
