# Alur Studio

*Dari naskah ke cerita.* Desktop video editor (macOS Apple Silicon + Windows x64)
with an NLE core and Alur AI assistance. Product spec: `docs/blueprint/`.

**Current state: G2 Edit workspace draft + G1 engine spike.** The Tauri 2
shell has a draft Edit workspace (bin, viewer, timeline) with no visual
direction yet; underneath is a tested project core (timeline commands,
transactions/undo, compound clips, Story Lock, AI proposal validation,
atomic save/journal/recovery) and a media-engine spike that proves
import → metadata → proxy → two-camera sync → command-based edit → seek/playback
→ export → objective frame/audio verification. See
[`docs/REQUIREMENTS.md`](docs/REQUIREMENTS.md) for honest per-feature status
and [`docs/PROGRESS.md`](docs/PROGRESS.md) for what was done last.

## Layout

| Path | What |
|---|---|
| `crates/alur-core` | Rational time, data model, timeline commands, compound clips, transactions/undo, Story Lock, AI proposal validation, atomic save/journal/recovery. No media deps. |
| `crates/alur-media` | FFmpeg-library engine spike: probe, fingerprint, proxies, frame-accurate seek, audio sync, export, verification, benchmarks, synthetic fixtures. |
| `crates/alur-app` | Tauri 2 desktop shell: Edit workspace draft (bin, viewer, timeline) on top of core + media. |
| `crates/alur-spike` | CLI that runs the whole G1 pipeline and writes `g1_report.json`. |
| `docs/decisions` | Decision records (ADR-0001: engine/stack). |
| `docs/benchmarks` | Measured results with host specs. |
| `docs/ROADMAP.md` | G2–G7 plan and risks. |

## Requirements

* Rust 1.97 (pinned by `rust-toolchain.toml`; rustup installs it).
* FFmpeg ≥ 6 shared libraries + headers, `pkg-config`, `ffmpeg`/`ffprobe` CLI.
  * Ubuntu 24.04: `sudo apt install libavcodec-dev libavformat-dev libavutil-dev libavfilter-dev libswscale-dev libswresample-dev libavdevice-dev libclang-dev pkg-config ffmpeg cmake`
  * macOS (unverified): `brew install ffmpeg pkg-config cmake`
  * Windows (unverified): GPL shared FFmpeg build (e.g. BtbN `win64-gpl-shared`), set `FFMPEG_DIR`, add its `bin` to `PATH`; LLVM/libclang for bindgen, CMake for whisper.cpp. Add `--features alur-app/vulkan` for offline transcripts on the graphics card; that needs the Vulkan SDK with `VULKAN_SDK` set.
* Optional: `melt` (MLT) for the engine comparison.
* FFmpeg must be a GPL build with `libx264` (Ubuntu, Homebrew and BtbN `gpl` builds are). It is used for H.264 export, H.264 proxies and the test fixtures.

## Licence

Alur Studio is free software under the GNU General Public License, version 3 or later (`LICENSE`). It links FFmpeg built with `--enable-gpl` (including libx264), so any binary we distribute must come with its complete source code. See `docs/decisions/ADR-0003-licence.md`.

## Installers

The `package` workflow builds a Windows x64 installer (`.exe`) and a Mac Apple
Silicon `.dmg`, both with FFmpeg and all licence texts inside, then installs
each one on a runner and tests the installed copy (`packaging/*/test_installed.*`).
Download them from the run's artifacts while signed in to GitHub. They are not
signed with a certificate yet, so Windows SmartScreen and macOS Gatekeeper warn;
the steps for Mac are in `packaging/macos/Cara membuka.txt`.

An app looks for `ffmpeg` and `ffprobe` next to its own executable first and on
`PATH` second (`crates/alur-media/src/tools.rs`).

## Run the app (G2 draft, Edit workspace)

```sh
cargo run --release -p alur-app      # Linux needs libwebkit2gtk-4.1-dev; macOS/Windows use the system webview
```

Follows `DESIGN.md`; see `docs/G2-edit-workspace.md` for what works and what is missing.
Automated click-through (Linux): `tests/e2e/clickthrough.mjs` (needs tauri-driver, WebKitWebDriver, Xvfb).

## Run the engine spike

```sh
cargo test -p alur-core                     # core unit/integration tests (no FFmpeg needed)
cargo run --release -p alur-spike -- run --dir work --secs 120 --play-secs 60
# add --skip-mlt if melt is not installed
```

The spike generates ~600 MB of fixtures/proxies/exports under `work/` (git-ignored)
and prints a JSON report path. First run takes ~6 minutes on a 4-vCPU VM.

`scripts/setup.command` (macOS) and `scripts/setup.ps1` (Windows) check
prerequisites and build. **Neither has been run on a Mac or Windows machine yet.**

## Rules kept by the code

* Media originals are never modified; proxies/exports are written to a
  `.partial` file and renamed only on success.
* All timeline changes go through `Command` inside a `Transaction`
  (atomic, undoable, revisioned). AI proposals can only contain allowlisted
  commands, must match the current revision, and cannot touch Story Locks.
* No API keys, client media, caches or renders in Git (`.gitignore`).
