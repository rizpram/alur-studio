# Progress log

Short, factual log of finished work. Per-feature status lives in
`docs/REQUIREMENTS.md`; plan lives in `docs/ROADMAP.md`.

## Tugas 1 — NLE-03 nest/compound + cycle check (branch feat/nest-compound)

Selesai (core, belum di UI):

* Model: `Clip.nested: Option<Id>` and `Sequence.nested: BTreeMap<Id, NestedSequence>`
  (both `serde(default)`, old project files still load). For a compound clip
  `asset_id` repeats the nested id.
* `Command::CompoundClip { clip_id, compound_id, name }`: moves the clip and
  its linked partners into a new nested sequence (inner tracks keep the
  parent track ids so expanding restores the layout) and replaces them with
  one compound clip on the video member's track (picture on top). Refuses
  duplicate compound id, self-nesting, and locked tracks.
* `Command::ExpandCompound { clip_id }`: dissolves a compound clip back onto
  the timeline over what the clip currently shows (`source_in`/duration
  trimming applied), relinks picture and audio, refuses locked tracks,
  missing parent tracks and overlaps.
* `check_nesting` / `check_invariants`: rejects direct and indirect cycles,
  missing nested sequences, nested source bounds out of range, asset/nested
  id mismatch. Called after every `apply`.
* `render::plan` flattens compound clips recursively (video/audio, gain,
  muted/solo, source offsets) so preview and export see the inner media.
* `CompoundClip` and `ExpandCompound` are not allowed for AI proposals.
  Story Lock keeps protecting against AI only; user edits across one stay
  allowed.
* App snapshot shows the compound clip name.
* Tests: 4 new in `crates/alur-core/tests/timeline.rs` (compound↔expand
  round trip + render plan, locks/AI/ripple/blade, duplicates/cycles/missing,
  expand trimming + overlap refusal). `alur-core` 20 integration + 5 unit
  pass; `alur-media` 5 pass.

Belum:

* UI untuk compound/expand, copy attributes, edit isi nested di UI.
* Verifikasi di Mac/Windows nyata.

## Tugas 2 — REL-01 version snapshots (branch feat/version-snapshots)

Selesai (core + Tauri command, belum ada UI):

* Model: `Snapshot { id, sequence_id, name, note, created_unix, revision, sequence }`,
  `Project.snapshots: BTreeMap<Id, Snapshot>` (`serde(default)`, file lama tetap terbaca).
* `Editor::create_snapshot` (nama wajib, bukan edit timeline — revisi tidak naik),
  `Editor::snapshots(seq)` (terbaru dulu), `Editor::delete_snapshot`,
  `Editor::restore_snapshot` (jadi revisi baru, revisi tidak pernah mundur,
  bisa di-undo, redo dikosongkan, isi snapshot divalidasi `check_invariants` dulu).
* Tauri command baru: `create_snapshot`, `restore_snapshot`, `delete_snapshot`;
  snapshot state JSON punya `snapshots`; restore langsung simpan manifest penuh
  (restore bukan entri jurnal).
* 4 tes di `tests/snapshots.rs`: restore = revisi baru + tidak menggeser histori,
  undo/redo restore, simpan-muat + replay jurnal, input salah + isi rusak ditolak.

Belum:

* UI daftar/buat/pulihkan snapshot (arah visual belum diputuskan, jadi tidak menyentuh app.js/index.html).

## Integrasi (branch feat/integration-nest-snapshots)

* `feat/nest-compound` + `feat/version-snapshots` digabung di branch integrasi baru;
  konflik hanya di `docs/PROGRESS.md` (diselesaikan dengan memuat kedua bagian).
  `model.rs`, `main.rs`, `REQUIREMENTS.md` auto-merge dan dicek manual.
* CI commit 9c55545 hijau di semua job, termasuk macOS dan Windows (run 52521724580).
* 29 Desember 2026: DESIGN.md dari PR 1 digabung ke branch ini. Tes Linux lulus.

## Layar Edit (branch feat/edit-ui, dari branch integrasi)

Selesai:

* Tampilan layar Edit mengikuti DESIGN.md. Rincian dan bukti uji klik:
  `docs/G2-edit-workspace.md`.
* Tombol compound clip (buat, buka), versi (simpan, pulihkan, hapus), dan ganti media.
* Core: bagian cerita (`Sequence.story`, `AddStoryBeat`, `RenameStoryBeat`,
  `RemoveStoryBeat`) yang ikut bergeser saat ripple; AI tidak boleh mengubahnya.
  File proyek lama tetap terbaca. 3 tes di `tests/story.rs`.
* Aplikasi: thumbnail dan bentuk gelombang dari file asli, meter master, track
  tujuan, timpa, trim dengan mouse, volume klip, solo, Story Lock, tambah track.

Belum:

* Chroma key, mask gambar bebas, pelacakan, speed ramp, dan ubah
  kecepatan tanpa mengubah nada.
* Dicoba orang di Mac dan Windows.

## Tugas 3: MED-02 relink by fingerprint (branch feat/relink-fingerprint, dari feat/edit-ui)

Selesai:

* `alur-media::relink`: cari file di satu folder dan isinya. Hanya file dengan
  ukuran yang dicari yang dibaca; tautan folder yang berputar tidak diikuti.
  Nama sama tetapi isi berbeda dilaporkan, tidak dipakai. Bisa dihentikan.
* UI: "Cari file" di bar bawah, "Pilih file" di panel Media.
* Preview dari proxy atau file asli.
* Arsip proyek: salinan proyek dan media dengan path relatif; tiap salinan
  dicek ulang fingerprint-nya. Dibuka otomatis walau foldernya dipindah.
* Perbaikan yang ketahuan saat mengerjakan ini:
  * proxy dua file bernama sama (misalnya C0001.MP4 dari dua kartu) saling
    menimpa; sekarang tiap file punya folder proxy sendiri;
  * pemutaran macet kalau audio satu klip hilang; sekarang klip itu senyap;
  * proxy yang belum selesai saat aplikasi ditutup dilanjutkan ketika proyek
    dibuka lagi, dan proxy dibuat satu per satu supaya tidak memenuhi memori.
* Tes: `tests/relink.rs` (3), `tests/audio_mix.rs` (+1), 9 langkah uji klik.

Belum:

* Dicoba dengan footage asli, disk eksternal, dan pindah Mac ke Windows.
* Perkiraan ruang kosong di disk tujuan sebelum membuat arsip.

## Lima layar lain dan mesinnya (branch feat/workspaces, dari feat/relink-fingerprint)

Selesai, rincian dan bukti di `docs/G2-other-screens.md`:

* Mesin: koreksi warna dan LUT per klip, mixer stereo dengan efek per track,
  pengukur loudness, dan ekspor di dalam aplikasi. Preview dan ekspor memakai
  kode gambar dan suara yang sama.
* Layar Story, Multicam, Color, Mix, dan Deliver, mengikuti DESIGN.md.
* Sisa layar Edit: folder dan favorit media, fade, salin setelan antar klip,
  marker, putar berulang, impor subtitle.
* Gambar: posisi, skala, rotasi, opasitas, fade, dan lebur antar klip yang
  menempel. Klip compound di depan belum bisa dilebur.
* Teks: judul, nama, dan subtitle digambar di preview dan ekspor, ditata ulang
  untuk tiap rasio. Subtitle bisa dimasukkan ke gambar per versi (bawaan: ya
  untuk Reels dan Feed) atau diekspor sebagai SRT. Teks di dalam compound
  belum ikut digambar.
* Perbaikan yang ketahuan: warna rekaman HD dibaca dengan matriks SD, jadi
  sedikit meleset; sekarang mengikuti tanda warna file.
* CI: self-test di macOS dan Windows membuka keenam layar dan gagal kalau ada
  error skrip. Dua job macOS, bukan tiga, karena GitHub membatalkan job yang
  terlalu lama menunggu runner macOS.

Belum:

* Dicoba orang di Mac dan Windows, dan dengan rekaman asli.
* Yang butuh model AI (transkrip otomatis, saran kamera, chat): belum ada
  penyedia yang terhubung.

## Crop, mask, keyframe, dan kecepatan (branch feat/visual-tools, dari main)

* Crop empat sisi, mask persegi atau elips dengan tepi halus dan bisa dibalik.
* Keyframe untuk posisi, skala, rotasi, opasitas, crop, dan mask. Waktunya
  dihitung dari awal klip, dan tetap pas dengan gambar setelah klip dipotong
  atau di-trim.
* Campuran dengan gambar di bawahnya: Multiply, Screen, Overlay, dan Add.
* Kecepatan 10 sampai 1000 persen, putar mundur, dan gambar diam dua detik di
  playhead. Bagian sumber yang dipakai tetap, klip sesudahnya bergeser, suara
  yang terhubung ikut dan nadanya berubah. Gambar diam tanpa suara.
* Tes: 2 di core, 1 suara, 1 gambar diperluas, 11 langkah uji klik.

Belum:

* Kecepatan untuk compound clip, dan kelancaran putar mundur di Mac dan Windows.

## Potong dan mix otomatis (branch claude/project-thread-uo47d3, dari main)

* Potong otomatis (Story): ucapan dikenali di komputer pengguna dengan
  `earshot` (MIT/Apache-2.0, tanpa file model). Bagian tanpa ucapan masuk
  daftar dan digaris putus di timeline; tidak ada yang dipotong sebelum
  pengguna memilih. Potong atau hanya belah, satu langkah Urungkan. Musik
  latar bisa jalan terus.
* Tepuk tangan, musik, dan suara lain hanya disebut, tidak pernah terpilih.
  Ucapan di track lain, misalnya pertanyaan dari luar kamera, ikut dijaga.
* Mix otomatis (Mix): volume klip diratakan, dialog diberi potong nada rendah
  dan compressor, musik dan suasana turun di bawahnya, lalu master diukur
  ulang sampai kena target. Isi musik hanya diatur loudness-nya.
* Musik kini turun saat ada ucapan di semua track dialog, bukan hanya track
  audio pertama.
* Tes: 4 dengan ucapan Indonesia asli (FLEURS), 1 di core, 22 langkah uji klik.

Belum:

* Rekaman wawancara asli, Mac, dan Windows.
* Dua pembicara di satu klip yang belum dibelah hanya diratakan compressor.
* Musik keras tanpa ucapan di track bernama Dialog bisa dianggap ucapan. Musik
  itu tetap aman, tapi bagian sunyi di dalamnya ikut terpilih di daftar.
* Memotong kata pengisi dan pengulangan butuh waktu per kata dari transkrip.
