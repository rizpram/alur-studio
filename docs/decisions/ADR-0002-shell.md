# ADR-0002: Desktop shell for G2

Status: **Accepted for panels (Tauri 2). Viewer transport: open, must move off the webview before playback can be claimed.**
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
