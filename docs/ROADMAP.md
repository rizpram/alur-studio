# Roadmap G2–G7 (after the G1 spike)

No calendar or cost estimate yet: the spike ran on a cloud VM, not on the
Mac mini M2 8 GB or the Legion. Estimates follow the first device runs.

## G1 close-out (remaining)

1. Run `cargo run --release -p alur-spike -- run` on the **Mac mini M2 8 GB** and
   the **Legion (Windows x64)**; record memory pressure/swap on the M2 and the
   Legion GPU/driver. Add VideoToolbox / D3D11VA hardware decode paths and
   compare with software MJPEG/ProRes proxies.
2. Shell spike: native viewer surface inside Tauri 2 vs Qt 6 on both OSes;
   decide and amend ADR-0001.
3. ~~Licence model~~ decided 2026-12-09: GPL with libx264 (ADR-0003).
4. Real footage corpus: at least one interview (2 cams + recorder, 20–30 min).

## G2 — UX six workspaces + NLE core
Desktop shell with Story/Edit/Multicam/Color/Mix/Deliver layouts, timeline that
draws only the visible range, viewer fed by the engine, command bar.
Core: roll/slip/slide, replace, nest/compound with cycle check, autosave timer
on top of the existing journal, version snapshots, proper multicam clip type
(today an angle switch unlinks the picture piece), relink by fingerprint.
Exit: a real project edited, force-killed and recovered on both OSes.

## G3 — Multicam, silence cut, story, transcript
3–4 camera sync incl. partial overlap and drift correction (drift is already
measured); VAD-based silence cut with protected ranges and soft-speech
protection; transcript (local model and/or Gemini) with source-linked
segments; script/rundown import (TXT/MD/CSV/DOCX/XLSX) and matching.

## G4 — Color, motion, repair, mixing/mastering
In-process compositor shared by preview and export (removes the CLI export
path), transforms/keyframes, primaries/curves/LUT/scopes, mixer with buses,
automation, EQ/dynamics/limiter, loudness + true peak measured from output,
stems. Golden-fixture parity tests preview vs export.

## G5 — AI complete
AI gateway: two connections, OS keychain storage, Gemini adapter with model
list read from the live catalogue (no hard-coded ids), mock provider for
timeout/429/schema errors, budget/usage display, recipes, B-roll and gap
report, camera match. Proposal validation already exists in the core.

## G6 — Review, QC, batch, interchange, archive
Review service (needs hosting + cost decision), batch queue with cancel, QC,
one interchange format proven against a target NLE, handover/archive.

## G7 — Packaging and release candidate
`setup.command` / `setup.ps1` / update with tagged releases and rollback,
`.dmg` and Windows installer, signing when certificates exist, SBOM + licence
report, 60-min soak and 2-h timeline tests.

## Biggest risks (from real results so far)

| Risk | Why it matters now | Next proof |
|---|---|---|
| No measurement on the M2 8 GB | Every number so far is from a 4-vCPU Linux VM | Run the spike on the M2 |
| Shell choice | Native video surface + web/QML panels not proven on either OS | Shell spike |
| H.264 patent licensing | GPL settles copyright; H.264/AAC patent pools are a separate question for a public release | Legal review before public distribution |
| `ffmpeg-next` maintenance mode | Upstream API changes may stall | Keep wrapper boundary; evaluate alternatives |
| Synthetic fixtures are too easy | Sync error was exactly 0 ms on synthetic audio | Real interview footage, noisy rooms, partial overlap |
| Export via CLI ≠ preview path | Parity not yet guaranteed by construction | In-process render in G4 |
