# Story, Multicam, Color, Mix and Deliver

Built from `DESIGN.md` and the pictures in `docs/design/`. Dial: ENERGY 1 /
RHYTHM 1 / MOTION 1. Names and numbers in those pictures are examples; the app
shows only values it has measured.

## What works

* **Story**: rundown typed or imported from TXT, MD or CSV, with a target per
  part; the timeline read back as quotes per part; word search in imported
  transcripts and "Tambahkan" puts the spoken part in its section; list of
  parts without footage saved as a text file; stretches without speech found on
  this computer, listed for review and cut on all tracks as one undo step.
* **Multicam**: up to four cameras matched to a master recording by sound, with
  the drift at start, middle and end; manual offset; one clip on the timeline
  whose camera is switched by click or 1 to 4, also during playback. The
  master sound stays.
* **Color** (per clip): exposure, contrast, saturation, temperature, tint,
  three wheels, a five-point curve, `.cube` LUT files copied into the project,
  before and after split, RGB parade and vectorscope of the corrected picture,
  copy to the same camera or to every clip.
* **Mix**: fader, pan, mute, solo and stereo meter per track and master; low
  cut, three-band EQ, compressor, ducking under the dialog track, limiter;
  loudness (LUFS, range, true peak) measured on the finished mix; one button
  that levels speakers, puts music under them and reaches the target.
* **Deliver**: several versions at once (H.264, H.265, ProRes, WAV per track,
  SRT), frame per aspect ratio, loudness target, checks before export with a
  link to the place to fix it, queue with progress and cancel. Export and
  preview use the same picture and sound code.
* The project opens on the screen, zoom and position it was left at.

## Not there, and absent on screen

* Automatic transcription and anything that calls an AI model: no provider is
  connected (AI-01). Transcripts come in as SRT or VTT.
* DOCX and XLSX scripts; suggested camera per speaker; drift correction (drift
  is measured and flagged only).
* Hue curves, qualifiers, power windows, HDR.
* Buses, automation lines, de-esser, noise removal.
* Hardware encoders; subtitles burned into the picture.

## Not proven

* Nobody has used these screens on a Mac or a Windows PC. The CI self-test
  opens each of them there and reports script errors.
* Only synthetic footage has been through them.
* Scopes are drawn from a 480x270 copy of the frame, so single hot pixels can
  be missed.

## Click-through evidence, Linux VM + Xvfb + null audio sink

    PASS  story without media explains the next step  -> Belum ada rundown. Impor naskah .txt, .md, atau .csv, atau tambahkan bagian satu per satu.
    PASS  multicam without media explains the next step  -> Butuh satu rekaman suara utama dan minimal satu kamera yang juga merekam suara. Impor dulu di layar Edit.
    PASS  color without media explains the next step  -> Pilih klip gambar di strip Alur cerita untuk mengoreksi warnanya.
    PASS  mix without media explains the next step  -> Belum diukur. Pengukuran membaca seluruh suara timeline, atau rentang In sampai Out.
    PASS  deliver without media explains the next step  -> Pilih folder tujuan dulu.
    PASS  Bin: favourite and folder saved, filter shows only favourites  -> Hari 1
    PASS  Ctrl+1 opens Story
    PASS  Script import: three parts, targets in seconds  -> Target dan isi dalam detik. 3 bagian, 3 belum punya rekaman.
    PASS  Transcript search finds the spoken word
    PASS  Quotes land in their sections, back to back  -> [[0,75],175]
    PASS  Arrangement reads as text, the empty part is named
    PASS  Missing footage list saved  -> Rekaman kurang.txt
    PASS  Part target edited
    PASS  1-story: nothing sticks out at 1440x900 and 1024x640  -> [[],[]]
    PASS  Sync form lists both cameras  -> Kamera, paling banyak 4camAcamB
    PASS  Both cameras matched by sound, none needs review  -> [[-2.372,[4.008204879113464e-9,-8.036443688297368e-8,2.549458884004707e-7]],[1.5,[-1.5574869394185953e-8,-9.694269920146326e-8,-4.154365740305366e-7]]]
    PASS  Multicam clip and master sound placed  -> 2802 frames
    PASS  Number key switches the camera from the playhead on  -> camA -> camB
    PASS  Switching works while playing  -> 3 parts
    PASS  Both camera pictures are live
    PASS  The current camera is marked  -> 1 camA, dipakai
    PASS  2-multicam: nothing sticks out at 1440x900 and 1024x640  -> [[],[]]
    PASS  Long pauses found, chosen ones cut on all tracks  -> 7 found, 2802 -> 2548 frames
    PASS  One undo brings every pause back
    PASS  Exposure +1 brightens the program picture  -> 107,61,34 -> 141,81,44
    PASS  Wheel moves by keyboard towards red  -> [0.20000000298023224,-0.10000000149011612,-0.10000000149011612]
    PASS  Compare shows before and after
    PASS  LUT applied to the clip  -> 144,78,40 -> 111,177,215
    PASS  Grade copied to every clip  -> Koreksi disalin ke 2 klip.
    PASS  RGB parade is drawn from the picture  -> 14510 points
    PASS  3-color: nothing sticks out at 1440x900 and 1024x640  -> [[],[]]
    PASS  Reset clears the grade
    PASS  Fader by keyboard: -3 dB on the first track  -> -3,0 dB
    PASS  Compressor added, named on the strip  -> Compressor
    PASS  Effects can be bypassed
    PASS  Stereo meters move with the sound  -> [-57.05073162437572,-57.05073162437572]
    PASS  Loudness measured on the mix  -> Rata-rata-20,3 LUFSRentang4,6 LUPuncak-6,5 dBTP | Kurang 6,3 LU dari target. Diukur dari 00:00:00:00 sampai 00:00:20:00.
    PASS  4-mix: nothing sticks out at 1440x900 and 1024x640  -> [[],[]]
    PASS  Subtitle file imported  -> 1 baris subtitle masuk ke track T1.
    PASS  Shift+M sets a marker, Page Down jumps to it
    PASS  Fade in of one second
    PASS  Copied settings pasted on another clip
    PASS  Scale 50% shrinks the picture on the frame  -> 89,122,160 -> 22,30,40
    PASS  Crop 50% from the left takes away half the picture  -> 89,122,160 -> 46,62,81
    PASS  Multiply over nothing is black  -> 0,0,0
    PASS  Ellipse mask and its inverse share the picture between them  -> 26,36,47 + 63,86,113 = 89,122,160
    PASS  Second value at another time makes a second keyframe  -> [[250,1],[290,0.5]]
    PASS  Half way the picture is at 75%  -> 75%, 51,69,90
    PASS  Keyframe found with the arrow and removed
    PASS  Fills the frame again
    PASS  Two-second dissolve: half way both cameras show  -> 109,63,35 | 96,90,97 | 89,122,160
    PASS  First clip explains why it cannot dissolve  -> Lebur butuh klip lain yang menempel di depannya pada track yang sama.
    PASS  Half speed doubles the clip and its sound, the rest moves along  -> 86 -> 172
    PASS  Backwards keeps length and source part
    PASS  Still of two seconds goes in at the playhead  -> [310,50]
    PASS  Still explains how to change its length
    PASS  One undo takes the still out
    PASS  T adds a title, typed text shows on the picture  -> {"end":135,"start":60,"style":"title","id":"db94cca6-ebdd-49a7-9b1b-5b725ff20e98","text":"Nelayan Pagi"}
    PASS  Style and end follow the controls  -> {"end":90,"start":60,"style":"lower_third","id":"db94cca6-ebdd-49a7-9b1b-5b725ff20e98","text":"Nelayan Pagi"}
    PASS  Delete removes the text, the subtitle stays
    PASS  Undo brings it back
    PASS  Loop stays inside In and Out  -> frame 64
    PASS  Queue waits for a folder and says so  -> Pilih folder tujuan dulu.
    PASS  9:16 frame moved by keyboard, kept in the project  -> [{"height":16,"x":0.6000000238418579,"width":9,"y":0.5}]
    PASS  Checks list what was looked at  -> TinjauLoudness belum diukur untuk susunan iniUkur sekarangLolosTidak ada celah gambarLolos1 baris subtitle
    PASS  5-deliver: nothing sticks out at 1440x900 and 1024x640  -> [[],[]]
    PASS  Queue button is ready  -> Masukkan 4 versi ke antrean 
    PASS  All four versions finished  -> [["Pelabuhan 16x9","done",null],["Pelabuhan 9x16","done",null],["Pelabuhan suara","done",null],["Pelabuhan subtitle","done",null]]
    PASS  Files are the right size and length  -> h264,1920,1080,100 aac,189 | h264,1080,1920,100 aac,189
    PASS  Subtitle is in the 9:16 picture and not in the 16:9 one  -> 9:16 21 -> 52, 16:9 61 -> 61
    PASS  Subtitle file holds the text
    PASS  Finished exports cleared from the queue, files stay
    PASS  Cancel stops an export and leaves no file  -> Pelabuhan 16x9.mp4, Pelabuhan 9x16.mp4, Pelabuhan suara A1 Dialog.wav, Pelabuhan subtitle.srt, Rekaman kurang.txt
    PASS  Custom fader shows its focus ring  -> solid2px
    PASS  No script errors  -> []
    PASS  Reopen: same screen, rundown, sync group and mix are back

Screenshots: `docs/screens/layar/`.
