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
* Yang butuh model AI (saran kamera, chat): belum ada. Transkrip otomatis:
  lihat bagian terakhir.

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

## Chroma key per klip

Selesai:

* Model: `Clip.chroma: Option<ChromaKey>` (warna RGB, kemiripan, tepi halus;
  `serde(default)`, proyek lama tetap terbaca). `Command::SetChromaKey` hanya
  untuk klip gambar biasa, tidak mengubah suara yang terhubung, menolak
  compound, dan ikut tersalin lewat `CopyAttributes`.
* Render: `Layer.chroma`; klip yang di-key tidak lagi dianggap menutup track
  bawah. `alur_media::preview` menghitung matte yang sama untuk preview dan
  ekspor (jarak kroma dihitung dari warna kunci, dengan tepi halus).
* UI Edit: kontrol di inspector — aktif/nonaktif, warna yang dibuang,
  kemiripan dan tepi halus. Compound clip belum bisa di-key.
* Tes: core `chroma_key_is_per_picture_clip_and_reaches_the_render_plan`;
  media `chroma_key_removes_the_key_colour_the_same_way_in_preview_and_export`;
  tiga langkah uji klik di `tests/e2e/screens.mjs`.

Perbaikan setelah ditinjau (30 Desember 2026):

* Matte dihitung dari warna asli sebelum koreksi warna, jadi saturasi 0 tidak
  memunculkan lagi layar hijaunya.
* Menyalin koreksi di Color tidak ikut membawa atau menghapus key.
  Tempel setelan di Edit tetap menyalin key.
* Gambar yang ditahan membawa key klipnya. Di multicam, key tidak menyebar ke
  potongan sebelahnya.
* Setelan awal menjadi hijau studio `#3ca046`, kemiripan 15, tepi halus 8.
* Uji klik memeriksa piksel: latar menjadi gambar track bawah, orangnya tetap.

Belum:

* Spill suppression, key pada compound clip, footage layar hijau nyata,
  dicoba orang di Mac dan Windows.

## Kecepatan bertahap (speed ramp)

Selesai:

* Satu klip bisa berubah dari satu kecepatan ke kecepatan lain secara merata,
  10 sampai 1000 persen, maju saja. Suara pasangannya memakai kurva yang sama,
  jadi tetap sinkron. Nada suara ikut berubah.
* Bagian sumber yang dipakai tetap sama. Panjang klip mengikuti rata-rata
  kecepatannya dan klip sesudahnya ikut bergeser.
* Memotong dan memangkas klip tidak menggeser gambar atau suara di dalamnya.
  Untuk ramp yang lebih rumit, potong klip lalu atur tiap potongannya.
* Kontrol di inspector layar Edit: "Berubah bertahap di dalam klip", kecepatan
  awal dan akhir. Gelombang suara, kutipan di Story, dan pencarian jeda
  mengikuti kurvanya.
* Diperbaiki sekalian: klip yang dipotong dua kali di waktu yang sama setelah
  kecepatannya diubah bisa menghasilkan dua klip dengan id yang sama.

Belum:

* Mempertahankan nada suara, kurva melengkung, ramp mundur, ramp pada compound
  clip, dan dicoba orang di Mac dan Windows.

## Transkrip otomatis dan Koneksi AI

* Menu Koneksi AI di layar awal dan bar atas: beberapa kunci API dengan nama,
  uji kunci, pilih koneksi dan model untuk transkrip. Kunci disimpan di
  Keychain atau Windows Credential Manager. Kunci layanan lain bisa disimpan,
  dengan keterangan bahwa belum ada fitur yang memakainya.
* Story: Buat transkrip mengirim suara rekaman ke Gemini setelah disetujui, dan
  menyimpan waktu tiap kata. Bisa dihentikan. Kutipan menampilkan hanya kata
  yang benar-benar ada di klipnya, dan sebagian kalimat bisa ditambahkan.
* Diuji dengan layanan tiruan: tests/speech.rs dan tests/e2e/transcribe.mjs.
* Transkrip offline dengan Whisper turbo (ADR-0006): dipilih di kotak yang sama,
  suaranya tidak dikirim. Model 574 MB diunduh saat pertama dipakai, bisa
  dihentikan dan dilanjutkan, dan bisa dihapus dari Koneksi AI. Memakai kartu
  grafis lewat Metal di Mac dan Vulkan di Windows, dan prosesor kalau gagal.

Belum: dicoba dengan kunci dan wawancara asli, penyimpanan kunci di Mac dan
Windows asli, memperbaiki teks transkrip dengan tangan, dan kecepatan transkrip
offline di Mac dan Legion.

## Animasi teks, grafik, dan video transparan

* Teks bisa muncul pelan, naik per baris, geser dari kiri, diketik, muncul
  kata demi kata, atau menyorot kata yang sedang diucapkan.
* Grafik batang dan angka berjalan dibuat dari angka yang diketik.
* "Buat animasi" di panel Klip (saat tidak ada klip terpilih) menggerakkan
  semua teks yang masih diam dan memberi judul pada bagian Alur cerita. Teks
  yang sudah diatur sendiri tidak diubah. Sekali Urungkan mengembalikan semua.
* Video transparan ProRes 4444 dan WebM, misalnya hasil Remotion atau
  HyperFrames, tampil di atas gambar lain. Video ini tidak dibuatkan proxy.
* Remotion tidak dimasukkan ke aplikasi karena lisensinya; lihat ADR-0005.
* Tes: 3 di core untuk angka dan grafik, 1 untuk animasi otomatis, 4 gambar
  teks, 1 preview terhadap ekspor, dan 7 langkah uji klik.

Belum:

* Waktu tiap kata pada subtitle masih dikira-kira dari panjang katanya.
* Animasi dari perintah teks, font lain, dan template buatan sendiri.
* Dicoba di Mac dan Windows, dan dengan rekaman asli.

## Potong dan mix otomatis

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

## 30 Desember 2026: tampilan target dari pemilik produk

* Keenam layar, halaman mulai, logo, ikon, dan layar pembuka mengikuti dua
  gambar yang dikirim pemilik produk. Aturannya ditulis ulang di DESIGN.md.
* Layar video dan perangkat audio kini dibuka setelah layar pembuka tampil,
  jadi bar pemuatannya menunjukkan langkah yang benar-benar selesai.
* Baru: folder media dengan jumlah isi, kartu gambar, galeri judul, gambar
  berurutan di klip video, warna track suara menurut isinya, penggeser
  perbesaran, pratinjau LUT dari klip yang sedang dikoreksi, grafik EQ, daftar
  kamera, dan potong jeda di Multicam.
* Perangkat audio yang terputus saat aplikasi terbuka disambung lagi sendiri.
  Sebelumnya video tidak bisa diputar lagi sampai aplikasi dibuka ulang.
* Yang ada di target tetapi belum punya mesin tidak diberi tombol; daftarnya di
  DESIGN.md.

## Edit video vertikal

* Sequence bisa 16:9, 9:16, 4:5, atau 1:1: dipilih saat membuat proyek, diubah
  belakangan, atau dibuat sebagai versi baru dari sequence yang ada. Versi
  baru adalah salinan; aslinya tidak berubah dan perubahan di sana setelahnya
  tidak ikut. Semua bisa diurungkan.
* Preview, scope, kompositor, dan proxy mengikuti rasio sequence.
* Rekaman yang bentuknya lain bisa memenuhi bingkai (dengan penggeser bagian
  yang tampil), utuh dengan latar kabur, atau utuh dengan latar hitam. Diatur
  untuk satu sequence dan bisa diganti per klip. Posisi, skala, dan keyframe
  dihitung di atasnya.
* Rekaman HP dengan catatan rotasi tampil tegak. Sebelumnya proxy tegak tetapi
  ekspor dari file asli miring.
* Garis area aman untuk Reels, TikTok, dan Shorts. Angka dan sumbernya ada di
  `alur-core/src/safe.rs`. Teks di gambar 9:16 ditata di dalam area yang aman
  di ketiganya, dan subtitle dibuat lebih besar.
* Deliver mulai dari versi yang rasionya sama dengan sequence; ada preset 4:5.
* Proyek lama terbuka dengan gambar yang sama seperti sebelumnya.
* Tes: 5 di core, 6 di media, 26 langkah uji klik (`tests/e2e/vertical.mjs`),
  termasuk membandingkan preview dengan file ekspor.

Belum:

* Rekaman asli dari HP, Mac, dan Windows belum dicoba dengan tangan. Rekaman
  uji dibuat ffmpeg dengan catatan rotasi yang sama.
* Bingkai yang mengikuti wajah secara otomatis.
* Angka area aman berasal dari panduan iklan. Untuk posting biasa bisa lebih
  longgar, dan caption TikTok yang panjang menutup lebih banyak.
