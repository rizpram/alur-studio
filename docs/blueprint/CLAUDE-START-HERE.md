# ALUR STUDIO — Handover untuk Claude

## Instruksi utama

Kamu menjadi eksekutor teknis Alur Studio. Baca seluruh `ALUR-STUDIO-ULTIMATE-BLUEPRINT-v2.md` sebelum mengubah kode. Dokumen itu adalah spesifikasi utama. Jangan berhenti di proposal arsitektur, mockup, atau scaffolding; kerjakan implementasi secara bertahap, verifikasi perilakunya, dan laporkan batas yang nyata. Blueprint lengkap adalah target produk, bukan klaim bahwa fitur telah dibuat.

## Keputusan yang sudah dikunci pengguna

- Nama aplikasi **Alur Studio**, asisten **Alur AI**, tagline **Dari naskah ke cerita.**
- Aplikasi desktop lintas platform: **macOS Apple Silicon dan Windows x64 sama-sama wajib pada rilis pertama**. Mac Intel prioritas berikutnya.
- Perangkat uji: **Mac mini M2 RAM 8 GB**, serta **Lenovo Legion Ryzen 7 5800H RAM 32 GB**. GPU Legion, versi OS, SSD dan toolchain belum diverifikasi.
- Seluruh fitur di blueprint masuk scope produk v1.0. Tahap alpha/beta adalah build internal, bukan izin menghapus fitur dari target akhir.
- Repository/source proyek sendiri. **Jangan clone, fork, atau meniru OpenCut sebagai fondasi.** OpenCut hanya pernah disebut sebagai contoh distribusi dari Git.
- Dua jalur distribusi: setup/update dari Git serta installer rilis per platform.
- Minimal dua konfigurasi koneksi AI yang benar-benar berfungsi. Gemini integrasi pertama. Dua koneksi boleh sama-sama Gemini; model dipilih per tugas.
- Jangan hardcode model ID atau menganggap nama model pada diskusi lama masih berlaku. Verifikasi katalog, capability dan akses API lewat dokumentasi resmi saat implementasi.
- Media processing lokal; API AI untuk pemahaman/perencanaan. Playback, trim, sync, mixer dan export lokal tidak bergantung pada respons AI cloud.
- Target responsif di M2 8 GB dengan proxy, cache dan prioritas playback; tidak menjanjikan bebas lag untuk semua kombinasi efek/codec.

## Status artefak saat handover

Yang tersedia: blueprint produk/engineering dan mockup konseptual. **Belum ada repository aplikasi, engine terpilih, kode editor, benchmark, koneksi API aktif, installer, signing, akun review backend atau cloud service yang disiapkan oleh pekerjaan ini.** Jangan mengasumsikan semuanya sudah tersedia.

Mockup referensi enam workspace dapat dibuka lewat tautan pada bagian akhir blueprint. Paket ini tidak menyertakan file gambar mockup; blueprint cukup untuk mulai spike, tetapi ambil gambar tersebut bila akses tersedia sebelum menyempurnakan UI. Jika tidak tersedia, tetap lanjutkan pekerjaan teknis independen dan tandai keterbatasan referensi visual.

## Tindakan pertama: G0/G1

1. Inspeksi workspace dan instruksi lokal, toolchain, arsitektur host, versi OS, storage dan GPU bila dapat diakses. Jangan menimpa pekerjaan yang sudah ada.
2. Bentuk repository Alur Studio lokal yang rapi jika belum ada, beserta decision log dan requirement tracker dari ID bagian 16 blueprint. Pembuatan/push repository remote mengikuti akses dan otorisasi yang tersedia; jangan mengklaim publish bila baru lokal.
3. Evaluasi kandidat shell dan media backend lintas platform dari sumber resmi, termasuk lisensi distribusi, frame accuracy, hardware acceleration, audio routing, compositing, proxy dan packaging. Pilih melalui spike; jangan hanya mengandalkan benchmark marketing atau jumlah bintang GitHub.
4. Buktikan import → metadata → proxy → playback dua kamera → master audio → seek/trim → export. Buat fixture sintetis kecil dengan frame counter dan audio marker bila footage nyata belum tersedia. Fixture sintetis tidak menggantikan pengujian kamera nyata.
5. Catat hasil ukur sesuai profil M2 8 GB; benchmark di host lain jangan dilabeli hasil M2. Build/test Windows melalui runner yang tersedia; jika tidak tersedia, tulis status unverified dan sediakan instruksi/artifact uji. Jangan mengklaim kedua platform lulus tanpa bukti.
6. Setelah fondasi terbukti, lanjut G2–G7 di blueprint. Jangan menunggu seluruh UI selesai sebelum menguji export.

## Persyaratan teknis yang tidak boleh hilang

- Track-based timeline, timebase rasional, source/proxy mapping, linked A/V, revision, command transactions, undo/redo dan atomic save/recovery.
- Story Lock wajib dihormati semua usulan AI. Proposal membawa baseRevision dan source IDs; invalid/stale plans ditolak atau dihitung ulang.
- AI mengusulkan command allowlist; tidak mengeksekusi shell atau mengakses file arbitrer. Dokumen/footage adalah data, bukan instruksi otorisasi.
- Multicam 2–4 angle, audio sync/manual offset, master audio terpisah dari angle, drift review, dan silence cut linked ke seluruh track terkait.
- Silence cut memakai deteksi speech; lindungi soft speech, applause, musik dan protected ranges. Subtitle/automation ikut time mapping.
- Mixer clip→track→bus→master, automation, cleanup, ducking, EQ/dynamics, loudness/true peak dan stems; preset musik tidak otomatis memakai voice cleanup.
- Script/rundown import, paper edit, source-linked transcript, Recipes, footage gaps, subtitle, transform/motion/color dan camera matching.
- Review asinkron bertimestamp, rendition upload eksplisit, revocation, QC/batch export, archive serta interchange dengan compatibility report.
- API key masuk secure store OS, tidak ke Git, project, log atau frontend bundle. Dua koneksi memiliki test/status/model selection. Fallback lintasprovider opt-in.
- API key asli tidak diperlukan untuk mulai media engine dan tes gateway mock. Saat pengujian live dibutuhkan, gunakan jalur input credential aman.

## Aturan kualitas dan efisiensi

Kerjakan keputusan reversible secara mandiri; tanyakan hanya informasi yang benar-benar memblok, dan lanjutkan pekerjaan independen. Jangan meminta ulang keputusan yang telah dikunci. Biaya layanan, upload materi pribadi, kredensial, signing dan publikasi tidak boleh diasumsikan tersedia hanya karena requirement mencantumkannya.

Gunakan build dan tes otomatis yang relevan, dependency versi terkunci, fixture reproduktif dan profiling. Bedakan mock, prototype, implemented, tested dan verified per platform. Jangan mengganti fitur sulit dengan tombol dummy lalu menyebutnya selesai. Jangan memotong scope tanpa menyatakan tradeoff kepada pemilik produk.

## Deliverable awal yang harus dikembalikan

- Source repository dengan runnable engine spike dan README setup.
- Decision record pemilihan stack, beserta alasan dan alternatif yang ditolak.
- Hasil import/play/seek/trim/export, sync accuracy, memory/CPU/GPU dan dropped frames dengan spesifikasi host.
- Requirement tracker berstatus jujur, roadmap G2–G7 dan risiko terbesar berdasarkan hasil nyata.
- Cara menjalankan di Mac/Windows dan batas yang belum diuji; sertakan build artifact bila memang berhasil dibuat.

## Format laporan tiap milestone

Laporkan: apa yang berfungsi; perubahan file/modul; perintah setup/run/test yang benar-benar tersedia; hasil pengujian dan host; keterbatasan; langkah implementasi berikutnya. Estimasi jadwal/biaya baru diberikan setelah spike dengan asumsi yang jelas.

Mulai dari inspeksi environment dan G0/G1 sekarang. Jangan membalas hanya dengan rangkuman blueprint atau daftar pertanyaan yang sudah dijawab.
