# ADR-0003: Licence model

Status: **Accepted.** Date: 2026-12-09. Decided by the product owner
(option 2 of two: "GPL FFmpeg with libx264" vs "LGPL FFmpeg + OS H.264 encoders").

## Decision

* Alur Studio's own code is licensed **GPL-3.0-or-later** (`LICENSE`, and
  `license` in every crate's `Cargo.toml`).
* FFmpeg is used as a **GPL build** (`--enable-gpl`, with `libx264`). It is
  never built with `--enable-nonfree`, because that makes the result
  undistributable.
* `libx264` is the H.264 encoder of record for export and H.264 proxies.
  OS hardware encoders (VideoToolbox, Media Foundation / vendor SDKs) may be
  added later for speed, not for licensing reasons.

## Why version 3

libx264 and GPL FFmpeg are "GPLv2 or later". The Rust dependency tree
(Tauri, wgpu, cpal and others) is largely MIT/Apache-2.0; Apache-2.0 is
compatible with GPLv3 but not with GPLv2-only. GPL-3.0-or-later is the
version that every component can be combined under. This is the
engineering reading of the licences, not legal advice.

## Consequences

* Every distributed binary (installer, `.dmg`, CI artifact given to someone
  outside the team) must be accompanied by, or offer, the complete
  corresponding source, including build scripts. The repository being
  private today is fine while nothing is distributed; the first external
  release needs the source published or shipped with it.
* Third-party code with GPL-incompatible licences cannot be added. A
  licence check (`cargo deny` with an allow list) belongs in CI before G7;
  the SBOM + licence report in G7 must list FFmpeg's configure flags.
* Release builds must record the FFmpeg version and configure line.
* Copyright licensing is settled; **patent licensing for H.264, AAC (and
  HEVC if added) is a separate question** for a public, commercial release
  and needs a legal review (see <https://www.ffmpeg.org/legal.html>).

## What changed in the repository

* `LICENSE` (GPLv3 text), workspace `license = "GPL-3.0-or-later"`.
* CI on Windows uses BtbN `ffmpeg-n8.1-latest-win64-gpl-shared-8.1`; the
  `ALUR_FIXTURE_VCODEC=mpeg4` workaround for LGPL builds is removed, and the
  full G1 spike now runs on Windows as it does on macOS.
* Comments in `export.rs`, `proxy.rs`, `fixture.rs`, README, setup script and
  ADR-0001 updated.
