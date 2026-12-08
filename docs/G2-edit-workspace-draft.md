# G2 draft: Edit workspace

**Status: draft without direction** (antislop R-37). No DESIGN.md exists yet, so the
look is a neutral placeholder with honest default dials. It is not a deliverable design.

Design Read: *Edit workspace of a desktop NLE for brand / interview content
producers, no visual direction yet, dial ENERGY 1 / RHYTHM 1 / MOTION 1.*

## What works (Linux, release build, automated click-through 28/28)

* Start screen: create project (name + folder) or open `.alur`; validation message on empty name.
* Media bin: import multiple files; non-media files rejected with the reason;
  MJPEG 720p proxy per video with measured progress (from ffmpeg `-progress`),
  "Coba buat proxy lagi" on failure, offline message when the original moved.
* Viewer: frame-accurate preview from proxies (the click-through reads the frame
  code drawn in the canvas and checks it), play/pause, frame step, J/K/L,
  Shift+arrow = 1 s, Home/End.
* Timeline: V1/A1, insert at playhead (linked A/V, ripples), blade (B),
  In/Out (I/O) and ripple delete (Shift+Delete), select + delete clip,
  lock/mute per track, zoom/fit/scroll, only the visible range is drawn.
* Undo/redo (buttons, Ctrl+Z / Ctrl+Shift+Z), Ctrl+S, autosave (journal on
  every edit, full save at most every 10 s), recovery after the app is killed.
* Added later the same day (click-through now 33 steps):
  * Keyboard clip selection: ArrowUp / ArrowDown select the video / audio clip
    under the playhead; a hint line lists the trim keys while a clip is selected.
  * Trim modes on the selected clip: `,` `.` slide, Alt+`,` Alt+`.` slip,
    `[` `]` roll the cut at its end; Shift = 10 frames. All undoable.
  * Preview audio from the default output device (mono mix of the audio
    tracks); forward playback follows the device clock. The transport bar
    names the device or says why audio is unavailable.
  * Native viewer on macOS / Windows (see ADR-0002): 1280×720 frames drawn
    by the GPU under the page. Linux keeps the 640×360 canvas.

## Not in this draft (deliberately absent, not faked)

* Other five workspaces, inspector, trim handles by mouse, multicam UI,
  subtitle UI, AI panel, stereo monitoring, audio meters.
* Nobody has used the UI on a Mac or Windows machine; CI runners only run
  the viewer self-test and take a screenshot.
* Error texts from the edit core are still English (e.g. "no clip directly
  after this one to roll against").

## Click-through evidence (R-35), 2026-12-08 release build, Linux VM + Xvfb, 33/33

Run with a PulseAudio null sink as the audio device, so playback follows the audio clock. On this 640×360 canvas path that drops more frames (10 of 126) than the wall-clock run earlier (1 of 128): device position arrives in callback steps and audio decoding shares the 4 vCPUs. The native path does not go through this canvas.

    PASS  Start screen shown with no project
    PASS  Create with empty name -> validation  -> Isi nama proyek dulu.
    PASS  Create project -> Edit workspace opens, file written  -> /tmp/e2e/Uji Klik/Uji Klik.alur
    PASS  Empty bin explains next step  -> Belum ada media di proyek ini. Impor rekaman kamera, recorder, atau B-roll untuk mulai menyusun.
    PASS  Empty viewer note
    PASS  Import: 2 videos listed, non-media rejected with reason  -> /tmp/e2e/media/catatan.txt: Tidak bisa dibaca sebagai media: cannot open /tmp/e2e/media/catatan.txt (unsupported or dama
    PASS  Proxy job state visible (queued/running with measured %)
    PASS  Both proxies complete
    PASS  Insert camA -> V1+A1 linked clips  -> duration 2900 frames
    PASS  Viewer shows source frame 0 of camA  -> {"frame":0,"cam":1}
    PASS  Right arrow x10 -> timecode 00:00:00:10, viewer frame 10  -> 00:00:00:10 {"frame":10,"cam":1}
    PASS  Step-back button -> frame 9  -> {"frame":9,"cam":1}
    PASS  Play/pause button plays then stops  -> {"fetch_ms_p95":43,"audio_underruns":0,"width":640,"height":360,"dropped":10,"fetch_ms_p50":24.000000000007276,"native":false,"wanted":126,"kind":"playback","engine_ms_p95":7.25,"shown":116,"engine_ms_p50":3.85,"audio_clock":true}
    PASS  B key blades V1 and A1 at 00:00:10:00
    PASS  In/Out shown  -> In 00:00:12:00 · Out 00:00:16:00
    PASS  Ripple delete In..Out removes 100 frames on all tracks  -> 2900 -> 2800
    PASS  After ripple, frame 300 shows source frame 400  -> {"frame":400,"cam":1}
    PASS  Undo restores duration
    PASS  Ctrl+Shift+Z redoes
    PASS  Click on clip selects it, Hapus klip enabled  -> {"x":166,"y":718}
    PASS  Hapus klip removes the linked pair without closing the gap
    PASS  Lock A1 toggles aria-pressed
    PASS  Ripple with locked A1 refused with reason, nothing changed  -> command #0 (ripple_delete) failed: ripple would desync locked track 'A1'
    PASS  Insert camB at playhead, viewer shows camB frame 0  -> {"frame":0,"cam":2}
    PASS  ArrowUp selects the video clip under the playhead, hint shown  -> camB
    PASS  Alt+. slips camB by one frame: viewer shows camB frame 11 at the same position  -> {"frame":11,"cam":2}
    PASS  . slides camB one frame later, sequence length unchanged  -> start 500 -> 501
    PASS  ] rolls the cut at the end of camB one frame later  -> frames 100 -> 101
    PASS  Three undos restore camB piece exactly
    PASS  Tab moves focus; focused control has a visible outline  -> {"width":"2px","id":"import-btn","outline":"solid"} next=Sisipkan di playhead
    PASS  Ctrl+S -> Tersimpan
    PASS  Reopen after kill: journal replayed, last blade kept  -> Proyek dipulihkan: 1 perubahan dari jurnal diterapkan. clips=[7,7]
    PASS  Moved camB shows offline message, its insert button disabled

Screenshots: `docs/screens/`.

## Delivery Gate (antislop) for this draft

Block 1, Hard Gate
* R-02 PASS: no em dash in UI files (grep count 0 in ui/*).
* R-03 N/A for phones: desktop app with a 1024×640 minimum window; viewer overflow bug found in the click-through screenshots and fixed (canvas overlapped the toolbar).
* R-17 / R-18 / R-36 / R-38 PASS: no statistics, testimonials or claims; every number shown (timecode, durations, proxy %) is measured.
* R-23 PASS: app icon is a plain grey square placeholder, no logo was designed.
* R-24 PASS: only the Edit workspace label is shown; the other five are not listed until they exist.
* R-25 PASS: text pairs 5.6:1 to 15.5:1, disabled button text 4.95:1 (computed).
* R-26 PASS: every button has a handler; each was exercised in the click-through except "Coba buat proxy lagi" (no failing proxy in the run; verified by code inspection: calls `retry_proxy`).
* R-27 PASS: empty (bin, viewer, timeline), loading (proxy progress, "Memuat frame"), error (toast, proxy failure, offline media, frame error note).
* R-32 PASS: all controls are buttons/inputs; visible 2px focus outline checked in the run; Space/Enter keep native meaning on focused buttons. Clip selection is mouse-only so far: logged as a gap below.
* R-33 PASS: no patch scripts. R-34 N/A: one theme.
* R-35 PASS: built and clicked through (list above).
* R-37 PASS: labelled "draft without direction" on the start screen and in the window title; dials 1/1/1.

Block 2, Purpose-Gate: no gradients, glow, glass, badges, icons, illustrations,
background patterns or decorative motion. Shadows: none. PASS.

Block 3, Liveliness: dials declared (1/1/1); focal point = viewer; one accent
(amber) only on playhead, In/Out and focus. Identity motif: none yet, which is
expected for a draft without direction and is the main reason it is not a deliverable.

Block 4: CTAs are specific ("Sisipkan di playhead", "Hapus In sampai Out");
palette = 2 clip hues + 1 accent on neutrals; reasons written in `ui/style.css`. PASS.

Known gaps to close before this is more than a draft: keyboard-only clip
selection (Tab into the timeline selects nothing yet), screen-reader
description of timeline contents, audio playback, native viewer surface, DESIGN.md.
