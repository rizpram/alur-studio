# Requirement tracker (blueprint §16)

Status scale, lowest to highest:

* **Planned** – only in the blueprint.
* **Designed** – data model / API decided in code or ADR, no behaviour yet.
* **Prototype** – works in the engine spike or core, not reachable from an app UI.
* **Implemented** – complete for the requirement, reachable by a user.
* **Tested (host)** – automated test or measured run passed on the named host.
* **Verified (platform)** – accepted on Mac ARM and/or Windows x64 reference devices.

Nothing is Implemented or Verified yet: the G2 Edit workspace is a draft without visual direction, run only on Linux (built, not run, on macOS/Windows CI).
"Linux-cloud" = 4-vCPU Ubuntu 24.04 VM without GPU, synthetic fixture only.

| ID | Requirement | Status | What exists | Evidence | Missing for acceptance |
|---|---|---|---|---|---|
| MED-01 | Import, bin, metadata, favorites, search | Prototype (draft UI: import, bin, metadata, offline, rejection reason) · Tested (Linux click-through) | `alur-media::probe`: streams, codec, fps, VFR flag, rotation, colour tags, channels, sample rate, fingerprint | spike `import` section | Bin, favourites, search, unsupported-file reasons in UI, persistence of organisation |
| MED-02 | Proxy, relink, archive | Prototype · Tested (Linux-cloud) | 5 proxy codecs, frame count preserved (2900/2900), atomic `.partial` rename; playback uses proxy, export uses original | spike `proxies_camA_720p` | Proxy/original toggle in UI, relink by fingerprint, archive |
| NLE-01 | Multitrack, blade, trim, ripple/roll/slip/slide | Prototype (core + draft UI: blade, lock) · Tested (unit, Linux click-through) | blade, trim in/out normal + ripple, track lock, undo to identical content | `tests/timeline.rs` | roll, slip, slide; UI |
| NLE-02 | Insert, overwrite, replace, ripple delete | Prototype (core + draft UI: insert, ripple delete In/Out, delete clip) · Tested (unit, Linux click-through) | insert (sync-ripples all unlocked tracks), overwrite, ripple delete, linked A/V | `tests/timeline.rs` | replace edit; UI |
| NLE-03 | Nest/compound, copy attributes | Planned | – | – | all |
| NAV-01 | Scrub, J/K/L, in/out, loop, marker, shortcuts | Prototype (draft UI: J/K/L, frame step, In/Out, click-to-seek) · Tested (Linux click-through) | frame-accurate seek (100 % exact over 120 random seeks per codec); markers (content/absolute) in core | spike seek rows | J/K/L, loop, shortcuts, layout – needs UI |
| VIS-01 | Transform, crop, opacity, blend, mask, chroma key | Planned | – | – | all |
| VIS-02 | Speed ramp, reverse, freeze | Planned | – | – | all |
| MOT-01 | Title, lower third, transition, easing | Planned | – | – | all |
| SUB-01 | Transcript edit, subtitle, SRT | Prototype (core) · Tested (unit) | subtitles follow ripple delete/insert (shift, shrink, drop) | `ripple_delete_keeps_sync_and_moves_subtitles` | SRT import/export, encoding, brand dictionary, UI |
| STO-01 | Script/rundown import & matching | Planned | – | – | all |
| STO-02 | Paper edit, take selection, target duration | Designed | `AiProposal.source_refs` carry asset + range; refs outside media are rejected | unit test | transcript, paper-edit UI, duration targeting |
| STO-03 | Story Lock, Recipes, gap report | Prototype (lock) · Tested (unit + spike) | AI commands touching a lock are rejected; locks move with ripple; AI cannot remove locks | `ai_proposals_respect_lock_revision_and_allowlist`, spike `ai_proposal_into_lock` | conflict UI, recipes, gap report |
| CAM-01 | Sync 2–4 cameras + master audio | Prototype · Tested (Linux-cloud, synthetic) | FFT cross-correlation, sub-sample refine, confidence, start/mid/end checks, drift ppm, 44.1/48 kHz | spike `sync` (error 0.000 ms on synthetic audio) | real footage, 3–4 cameras, partial overlap cases, manual-offset UI |
| CAM-02 | Angle switching, auto speaker suggestions, drift | Prototype · Tested (unit + spike) | `SelectAngle` maps source via sync offsets and keeps master audio | spike export (2154/2154 frames) | multicam clip type (switching currently unlinks the angle pieces), auto suggestions, drift correction |
| CUT-01 | Silence detection & linked removal | Designed | ripple delete across all tracks + subtitle/marker/lock mapping | unit tests | VAD, soft-speech/applause protection, preview, automation mapping |
| COL-01 | Primary, curves, wheels, LUT, scopes | Planned | colour tags read at ingest | – | all |
| COL-02 | AI camera match | Planned | – | – | all |
| AUD-01 | Channel mapping, gain/pan, fades, J/L cuts | Prototype (gain only) · Tested (Linux-cloud) | clip + track gain, two audio tracks mixed in export | spike export | pan, fades, channel mapping, click-free joins |
| AUD-02 | Mixer, bus, EQ/dynamics, automation | Planned | – | – | all |
| AUD-03 | Cleanup, de-reverb, mic repair, phase review | Planned | – | – | all |
| AUD-04 | Leveling, ducking, mastering, stems | Planned | – | – | all |
| AI-01 | Two active connections, model per task | Planned | – | – | gateway, secure key store, Gemini adapter, live tests |
| AI-02 | Chat → plan → validate → apply | Prototype (validate/apply) · Tested (unit + spike) | invalid range, locked content, stale revision, non-allowlisted command all rejected; apply = one undo step; undo makes old proposals stale | unit tests, spike | provider, chat UI, diff preview |
| AI-03 | Search, highlight, B-roll, visual logging | Planned | – | – | all |
| REV-01 | Review link & comments | Planned | – | – | all (needs hosting decision) |
| REV-02 | Comment → edit proposal | Planned | – | – | all |
| DEL-01 | Reframe, multi-format, codec/fps/bitrate | Planned | 1080p H.264/AAC export in spike only | – | all |
| DEL-02 | Queue, batch, cancel, QC | Prototype (atomic output) | export writes `.partial` and renames on success | spike | queue, cancel, QC |
| INT-01 | Timeline interchange | Planned | (an MLT XML writer exists in the spike for comparison only) | – | evaluate FCPXML/OTIO/EDL against a target NLE |
| AST-01 | Asset source/licence tracking | Planned | – | – | all |
| REL-01 | Save/recovery/version history | Prototype (draft UI: autosave, Ctrl+S, recovery after kill) · Tested (unit, Linux click-through) | atomic save (tmp+fsync+rename), `.bak`, write-ahead journal, torn-line recovery, newer-format refusal, backup before migration, deterministic ids for replay | `save_journal_crash_recover` | autosave timer, snapshots UI, real crash/kill test |
| DST-01 | Git setup & installers | Designed | CI builds + tests on macos-15 (ARM) and windows-latest (x64) pass; setup scripts not yet run on a real machine | CI run 48091648489 | everything on real machines |
