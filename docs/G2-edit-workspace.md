# G2: Edit screen

Built from `DESIGN.md` (chosen by the product owner on 2026-12-29).
Dial: ENERGY 1 / RHYTHM 1 / MOTION 1.

## What works (Linux, release build, automated click-through)

* **Media**: import, search by name, thumbnails, proxy progress per file,
  moved files marked with a dashed frame and the words "File pindah".
  Sisipkan (ripple insert) and Timpa (overwrite) go to the target tracks;
  click a track name to choose it, or to leave picture or sound out.
* **Viewer**: frame-accurate program view, play, frame step, J/K/L.
* **Klip tab**: position, length, source in, volume, replace with the selected
  media, compound clip (make and open), Story Lock on or off, delete.
* **Versi tab**: save a named version, restore it (undoable), delete it after
  a confirmation.
* **Timeline**: V1 Kamera, V2 B-roll, A1 Dialog, A2 Suasana, A3 Musik in new
  projects, extra tracks on request; hide, mute, solo and lock per track;
  thumbnails and waveforms from the real files; story band with numbered
  sections that follow ripple edits; tools Pilih, Slip, Roll, Slide with the
  mouse; Q and W trim to the playhead; Shift closes the gap.
* **Master meter**: left and right peak of the mix, -60 to 0 dBFS.
* **Also**: folders, favourites and a filter in Media; fades and copied settings
  per clip; markers (Shift+M, Page Up, Page Down); loop of In to Out (Shift+L);
  subtitle import from SRT or VTT.
* **Moved files**: "Cari file" searches a folder and links files by content
  fingerprint, also when they were renamed. A file with the same name but
  other content is named and not used. "Pilih file" does the same for one file.
* **Proxy or original** for the preview, next to the timecode.
* **Arsip proyek** (Klip tab, nothing selected): copies the project and its
  originals into one folder and checks every copy; it opens on another
  computer without relinking.
* Undo/redo, autosave, recovery after a kill, error texts in Indonesian.

## Different from the picture in DESIGN.md, on purpose

Controls for things the engine cannot do yet are absent instead of faked:
Naskah, Transkrip and Efek tabs, Sumber viewer, position/scale/rotation/opacity
and speed fields, Alur AI tab, Magnet, Ekspor, automation lines on clips.
The other five screens are in `docs/G2-other-screens.md`.

## Not proven

* Nobody has used this screen on a Mac or a Windows PC. CI builds it there and
  runs the viewer self-test.
* Only synthetic footage has been through it.
* Long timelines: only the visible range is drawn, but no 2-hour project was timed.

## Click-through evidence, 2026-12-29, Linux VM + Xvfb + null audio sink

    PASS  Start screen shown with no project
    PASS  Create with empty name -> validation  -> Isi nama proyek dulu.
    PASS  Create project -> Edit workspace opens, file written  -> /tmp/w/e2e/Uji Klik/Uji Klik.alur
    PASS  Empty bin explains next step  -> Belum ada media di proyek ini. Impor rekaman kamera, recorder, atau B-roll untuk mulai menyusun.
    PASS  Empty viewer note
    PASS  Import: 2 videos and 1 audio file listed, non-media rejected with reason  -> /tmp/w/e2e/media/catatan.txt: Tidak bisa dibaca sebagai media: cannot open /tmp/w/e2e/media/catatan.txt (unsupported or 
    PASS  Proxy progress visible in the bin and the status bar
    PASS  Both proxies complete
    PASS  Search narrows the bin to camB
    PASS  Search without a match says so
    PASS  Insert camA -> V1+A1 linked clips  -> duration 2900 frames
    PASS  Viewer shows source frame 0 of camA  -> {"frame":0,"cam":1}
    PASS  Right arrow x10 -> timecode 00:00:00:10, viewer frame 10  -> 00:00:00:10 {"frame":10,"cam":1}
    PASS  Step-back button -> frame 9  -> {"frame":9,"cam":1}
    PASS  Play/pause button plays then stops  -> {"fetch_ms_p95":38,"audio_underruns":0,"width":640,"height":360,"dropped":3,"fetch_ms_p50":18,"meter_peak_db":-9.54846872262576,"native":false,"wanted":120,"kind":"playback","engine_ms_
    PASS  B key blades V1 and A1 at 00:00:10:00
    PASS  In/Out shown  -> In 00:00:12:00 Out 00:00:16:00
    PASS  Ripple delete In..Out removes 100 frames on all tracks  -> 2900 -> 2800
    PASS  After ripple, frame 300 shows source frame 400  -> {"frame":400,"cam":1}
    PASS  Undo restores duration
    PASS  Ctrl+Shift+Z redoes
    PASS  Click on clip selects it, inspector shows its name
    PASS  Hapus klip removes the linked pair without closing the gap
    PASS  Dragging a clip edge trims it and leaves a gap  -> frames 250 -> 202
    PASS  Shift while dragging closes the gap  -> next clip starts at 202
    PASS  N picks the Roll tool
    PASS  Roll tool moves the cut, both clips still touch  -> cut 250 -> 220
    PASS  Lock A1 toggles aria-pressed
    PASS  Ripple with locked A1 refused with reason, nothing changed  -> Track A1 Dialog terkunci, jadi merapatkan timeline akan membuatnya tidak sinkron. Buka kuncinya dulu.
    PASS  Insert camB at playhead, viewer shows camB frame 0  -> {"frame":0,"cam":2}
    PASS  ArrowUp selects the video clip under the playhead, inspector follows  -> camB
    PASS  Alt+. slips camB by one frame: viewer shows camB frame 11 at the same position  -> {"frame":11,"cam":2}
    PASS  . slides camB one frame later, sequence length unchanged  -> start 500 -> 501
    PASS  ] rolls the cut at the end of camB one frame later  -> frames 100 -> 101
    PASS  Three undos restore camB piece exactly
    PASS  Jadikan compound: picture and sound become one named clip  -> Pembuka camB, 2 klip
    PASS  Viewer still shows camB frame 10 through the compound  -> {"frame":10,"cam":2}
    PASS  Replace is disabled on a compound, with the reason  -> Buka compound dulu untuk mengganti isinya.
    PASS  Buka compound restores picture and sound
    PASS  Versi tab explains the empty list
    PASS  Version without a name -> validation  -> Isi nama versi dulu.
    PASS  Simpan versi lists the version
    PASS  Ganti dengan camA swaps the picture, keeps place, length and sound  -> {"frame":10,"cam":1} audio=camB
    PASS  Pulihkan brings the version back  -> Timeline kembali ke versi "Susunan awal". Tekan Urungkan untuk membatalkan.
    PASS  Undo after restore returns to the replaced clip
    PASS  Hapus versi asks first
    PASS  Batal keeps the version
    PASS  Hapus selamanya removes it
    PASS  Target note names V2 only  -> Tujuan: V2. Klik nama track untuk menggantinya.
    PASS  Timpa puts camB on V2 over V1, nothing else moves  -> {"frame":0,"cam":2}
    PASS  Hiding V2 shows V1 again  -> {"frame":100,"cam":1}
    PASS  W trims the end of the selected clip to the playhead  -> frames 100
    PASS  Audio-only file goes to the chosen audio track
    PASS  Volume field sets the clip gain  -> recorder_master
    PASS  Solo toggles on A3
    PASS  M adds named story sections at the playhead  -> [[0,"Pembuka"],[250,"Isi"]]
    PASS  Clicking a section jumps there and renames it  -> 00:00:10:00
    PASS  Kunci dari Alur AI shows the lock in the inspector  -> Terkunci dari Alur AI, 8,0 detik
    PASS  Timeline has thumbnails and waveforms, none failed  -> {"failed":0,"waves":3,"thumbs":11}
    PASS  No panel overflows at the default size  -> []
    PASS  No panel overflows at 1024x640  -> [[],[1024,640]]
    PASS  Tab moves focus; focused control has a visible outline  -> {"width":"2px","id":"import-btn","outline":"solid"} next=camA01:56Siap
    PASS  Ctrl+S -> Tersimpan
    PASS  Reopen after kill: journal replayed, last blade kept  -> Proyek dipulihkan: 1 perubahan dari jurnal diterapkan. clips=[7,1,7,0,2]
    PASS  Moved camB: marked in bin and status bar, reason shown, no insert button  -> {"row":"01:54File pindah","why":"camB.mp4 tidak ada di lokasi semula. Cari foldernya lewat bar bawah, atau pilih filenya di sini.","bar":"1 file pi
    PASS  Playback runs over a moved file  -> 00:00:23:07
    PASS  Picking a different file is refused with a way forward  -> Isi camA.mp4 berbeda dari camB yang diimpor. Kalau memang ingin memakainya, impor sebagai media baru lalu pakai Ganti.
    PASS  Archive refused while a file is missing  -> Arsip belum bisa dibuat karena file ini pindah: camB.mp4. Cari filenya dulu.
    PASS  Same name with other content is reported, not linked  -> Tidak ada file yang cocok di folder itu. Namanya ada tetapi isinya berbeda, jadi tidak dipakai: camB.mp4.
    PASS  Cari file relinks the renamed file by content  -> 1 file ditemukan dan terhubung lagi.
    PASS  Preview from the original shows the same frame  -> {"frame":0,"cam":2}
    PASS  Arsip holds the project and its media  -> 3 file, 600 MB; camA.mp4, nama baru.mp4, recorder_master.wav
    PASS  Moved archive opens with every file found and the same timeline  -> komputer lain/media/camA.mp4 | komputer lain/media/nama baru.mp4 | komputer lain/media/recorder_master.wav
    PASS  Proxies are rebuilt for the opened archive

Screenshots: `docs/screens/edit/`.

## antislop gate

* Copy: no em dash in the UI files; every control has a handler and was used in
  the run except "Coba buat proxy lagi" (no proxy failed), the +Video/+Audio
  buttons and mouse slip/slide.
* States: empty (bin, no search match, viewer, timeline, story band, versions),
  loading (proxy, frame), error (toast, proxy, moved file, form validation).
* Contrast: pairs in `DESIGN.md`; disabled button text 4.8:1 on `--panel-2`.
* One accent, used for the playhead, selection, In/Out, active tool, story
  numbers and focus. No shadow, blur, gradient or decorative motion.
