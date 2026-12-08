# ALUR STUDIO — ULTIMATE BLUEPRINT v2.0

**Master product specification · Full-scope v1.0 release · Desktop Mac + Windows**

Dokumen ini menggantikan keputusan scope dan platform pada blueprint awal. Nomor v2.0 adalah versi dokumen; versi produk yang ditargetkan tetap v1.0. Semua fitur di sini masih requirement, bukan klaim implementasi.

## Keputusan produk terkunci

- Nama: Alur Studio. Asisten: Alur AI. Tagline: Dari naskah ke cerita.
- Seluruh daftar fitur yang disepakati masuk scope rilis produk v1.0; tahap internal bukan pengurangan scope.
- macOS Apple Silicon dan Windows x64 sama-sama prioritas pertama. Mac Intel prioritas berikutnya dan tidak menghambat rilis.
- Acuan nyata: Mac mini M2 RAM 8 GB dan Lenovo Legion Ryzen 7 5800H RAM 32 GB; GPU Legion dan versi OS belum diverifikasi.
- Repository dan implementasi milik proyek Alur Studio sendiri; OpenCut bukan basis atau target clone.
- Distribusi dari Git dengan setup/update terotomasi dan installer dari release.
- Minimal dua koneksi AI aktif; Gemini menjadi integrasi pertama. Model dapat diganti per tugas.
- Playback didahulukan, proxy/cache wajib, media asli tetap utuh, AI cloud tidak berada di jalur playback.
- Semua edit AI berupa proposal yang tervalidasi, bisa dipreview, diubah dan di-undo.


Tanggal: 8 Desember 2026 · Pemilik produk: Rizpram · Status: rancangan untuk implementasi, belum aplikasi berfungsi.

Tagline: **Dari naskah ke cerita.**

## 1. Visi dan pengguna

Editor video desktop dengan fondasi NLE profesional, tampilan ringkas, dan bantuan AI yang memahami brief, script, rundown, serta materi produksi. Sasaran awal adalah producer/editor konten brand, interview, talkshow, dan dokumentasi event. Proyek contoh: HER IMPACT 2026. Kebutuhan lanjutan mencakup konten JAZZ dan teaser DJ Killjoy.

Inspirasi produk: kedalaman timeline Premiere, kemudahan CapCut, respons interaksi Final Cut, serta pembagian workspace color/audio Resolve. Ini arah pengalaman, bukan janji kesetaraan seluruh fitur keempat produk pada rilis pertama.

Prinsip: playback didahulukan; semua edit AI dapat diperiksa dan di-undo; media asli tidak dimodifikasi; proyek tetap dapat diedit dan diekspor lokal tanpa API; kompleksitas muncul sesuai kebutuhan.

## 2. Scope penuh dan batas rilis

Seluruh fitur pada katalog di bagian 4 dan matriks penerimaan di bagian 16 wajib diselesaikan sebelum produk diberi label v1.0 lengkap. Build alpha/beta boleh digunakan untuk pengujian selama pengembangan; belum dianggap pemenuhan seluruh scope.

Dua kamera menjadi benchmark pertama, empat kamera menjadi acceptance multicam v1.0 dengan proxy dan preview adaptif. Fitur lengkap tidak berarti seluruh efek berat harus real-time pada M2 8 GB. Cache/prerender merupakan bagian dari pengalaman produk, disertai indikator yang jelas.

Di luar komitmen yang disepakati: live broadcast, kolaborasi editing serentak, marketplace plugin, full DAW dengan MIDI/instrumen virtual, generasi video panjang, dan HDR finishing bersertifikasi. Review link dan komentar asinkron tetap termasuk v1.0. Pertukaran timeline wajib didukung dengan batas konversi yang terdokumentasi; tidak menjanjikan round-trip seluruh efek antar-NLE.

## 3. Workspace dan struktur layar

| Workspace | Panel utama | Hasil kerja |
|---|---|---|
| Story | Brief, script/rundown, transkrip, paper edit, Alur AI | Susunan cerita dan rough cut |
| Edit | Media bin, source/program viewer, inspector, timeline | Edit gambar, subtitle, motion |
| Multicam | Angle viewer, sync inspector, master audio, cut review | Grup tersinkron dan pilihan angle |
| Color | Viewer before/after, koreksi primer, LUT, scopes | Warna konsisten antarklip |
| Mix | Track audio, mixer, automation, effect chain, meter | Mix dan master audio |
| Deliver | Preset, preview output, quality check, render queue | File final dan versi delivery |

Semua workspace memakai sequence dan project yang sama. Panel bisa diubah ukurannya, disembunyikan, dan dikembalikan ke preset. Command bar untuk pencarian tindakan. Mode compact menyembunyikan alat lanjutan tanpa menghilangkan aksesnya. Tidak ada analisis berat setiap berganti workspace.

## 4. Katalog fitur dan urutan pembangunan internal

Kolom Fondasi, Produksi, dan Lanjutan menunjukkan urutan dependensi internal. **Ketiga kolom termasuk scope produk v1.0.** Tidak ada kolom yang otomatis ditunda ke versi produk berikutnya. Seluruh baris merupakan rencana.

| Modul | Fondasi | Produksi | Lanjutan |
|---|---|---|---|
| Media | Import, bin, metadata, thumbnail/waveform cache, proxy, relink | Pencarian dan archive aset terpakai | Pencarian visual semantik |
| Timeline | Multitrack, trim/split, insert/overwrite, snapping, ripple delete, link/unlink, track lock/mute/solo | Roll/slip/slide, compound/nest, copy attributes | Workflow editing lanjutan |
| Playback | Scrub, frame step, J/K/L, in/out, marker, preview quality | Loop, skimming dan shortcut custom | Optimasi profil perangkat tambahan |
| Visual | Position/scale/rotation/crop/opacity, keyframe dasar, dissolve | Easing, mask dasar, chroma key, freeze/reverse/speed | Speed ramp dan tracking lebih lanjut |
| Subtitle | Manual, styling dasar, SRT import/export | Transkripsi AI, kamus brand, koreksi timing | Subtitle multilingual dan template kompleks |
| Multicam | Waveform sync dua kamera, manual offset, master audio | Angle switching, confidence review, sync ulang | Empat kamera, koreksi drift otomatis |
| Silence cut | VAD, preview, linked cuts, padding dan undo | Preset, protected ranges, crossfade/room tone | Adaptasi konteks event lebih lanjut |
| Color | Exposure, WB, contrast, saturation | Curves, wheels, LUT, scopes, copy grade | AI camera match dan secondary grading |
| Audio | Gain/pan/fades, mixer, EQ, compressor, limiter, meter | Bus, automation, de-esser, ducking, loudness export, stems | Denoise/de-reverb, mic repair assistant |
| AI | Dua koneksi, model selection, chat-to-plan, validasi | Script/rundown matching, paper edit, Story Lock, recipes | B-roll suggestion, footage gap report, visual logging |
| Delivery | Export range, resolusi/fps, preset H.264/AAC | Batch export, reframe manual, QC, archive | AI reframe, review link, interchange |
| Reliability | Autosave, recovery, undo/redo, media offline warning | Version snapshots, migration project | Cloud backup opsional |

Preset event tidak boleh menganggap tepuk tangan, musik, atau demonstrasi sebagai materi yang harus dibuang. Masking, advanced audio repair, dan AI color match boleh selesai setelah alpha internal, tetapi wajib untuk rilis lengkap v1.0.

## 5. User journey utama

1. Buat proyek: nama, folder, frame rate, resolusi, sample rate dan lokasi cache.
2. Import kamera, recorder, B-roll, script/rundown serta brand kit.
3. Ingest memeriksa media, membuat proxy, waveform dan metadata. Pengguna bisa mulai bekerja sebelum semua analisis selesai.
4. Sync kamera terhadap master audio. Tampilkan confidence dan bagian yang perlu koreksi; dukung offset manual bila audio tidak memadai.
5. Transkripsi dan pencocokan rundown menghasilkan usulan segmen beserta sumber timestamp.
6. Pengguna mengunci bagian wajib, memilih target durasi dan recipe.
7. AI mengusulkan rough cut; pengguna memeriksa diff sebelum Apply.
8. Review silence cut, pilih angle, lengkapi B-roll dan subtitle.
9. Koreksi warna dan mix audio, lalu cek preview.
10. Pilih output, jalankan QC, render dari media asli, review dan archive.

## 6. Script, rundown, dan Alur Recipes

Import v1.0: TXT/Markdown, CSV, DOCX, dan XLSX dengan preview pemetaan kolom sebelum diterapkan. PDF hasil scan memerlukan OCR dan review tambahan. Dokumen diubah menjadi segmen: id, judul, urutan, durasi target, teks, pembicara, wajib/tidak, dan rentang sumber yang cocok.

Paper Edit menyusun kutipan lewat transkrip dengan akses ke footage sumber. Script literal dan ringkasan editorial dibedakan. AI tidak membuat kutipan seolah-olah diucapkan. Ketidakcocokan diberi label missing/partial/uncertain. Rundown acara adalah referensi; jadwal di dokumen belum tentu sama dengan waktu perekaman.

Story Lock melindungi segmen atau rentang dari pemotongan AI. Jika target durasi tidak dapat dicapai tanpa melanggar lock, tampilkan konflik, bukan menghapus materi diam-diam.

Recipes menyimpan instruksi, target durasi, format, aturan story lock, brand kit dan preset audio. Contoh: Uzone Product Review, Event Recap, Podcast Clips, JAZZ Workout, DJ Killjoy Teaser. Recipe tidak menyimpan API key atau mengganti aset proyek tanpa pemeriksaan.

## 7. Multicam dan silence cut

Sync membandingkan sinyal audio dengan normalisasi dan pencarian offset. Simpan offset per clip dan pemetaan ke waktu sequence. Rekaman tanpa overlap atau waveform yang ambigu perlu manual sync; confidence bukan jaminan akurasi. Timecode support bisa ditambah terpisah.

Silence cut menganalisis master audio menggunakan voice activity detection, dengan threshold yang bisa diatur, minimum pause, sisa jeda, padding awal/akhir kata, serta protected ranges. Nilai awal eksperimen: jeda 1,5 detik, sisa jeda 0,4 detik; pengguna bisa menggantinya. Simpan rentang usulan sebelum mengubah sequence.

Semua angle, subtitle, marker yang terikat konten, dan audio terkait menggunakan pemetaan waktu yang sama saat ripple cut. Automation ikut menyesuaikan berdasarkan aturan attachment. Marker absolut dapat dipertahankan bila dipilih. Crossfade pendek membantu sambungan audio; room tone tidak dibuat atau diulang secara tersembunyi.

Koreksi drift v1.0 memakai titik sinkronisasi sepanjang rekaman dan mapping waktu; uji pada footage panjang agar koreksi tidak mengubah sinkronisasi bibir secara merusak.

## 8. Audio mixing dan mastering

Routing: clip → track → bus → master. Kontrol channel mapping, gain, pan, phase/polarity dan stereo/mono. Effect chain dapat dibypass, diurutkan, dibandingkan dengan level seimbang, dan di-undo.

Cakupan v1.0: EQ, compressor, de-esser, limiter, automation, music ducking dari dialog, loudness integrated/range dan true peak, serta ekspor stems. Target loudness dipilih pengguna/preset delivery; angka -14 LUFS pada mockup hanya contoh, bukan standar universal.

Pisahkan preset Dialogue/Podcast, Event/Seminar dan Music/DJ Set. Voice cleanup dan silence cut tidak aktif otomatis pada musik. Pemulihan clipping berat atau gema tidak dijanjikan sempurna. Penggantian mic menggunakan sumber tersinkron dengan crossfade dan review phase.

## 9. Alur AI dan konfigurasi API

Settings → AI Providers memiliki minimal dua koneksi independen. Setiap koneksi: nama, adapter/provider, API key, endpoint resmi atau custom, test connection, refresh daftar model, model manual jika listing tidak didukung, capabilities, dan status kuota/error. API key hanya masuk secure credential store OS, tidak masuk project atau log.

Satu koneksi dapat memakai beberapa model per tugas. Dua slot tidak mensyaratkan dua akun/provider. Gemini menjadi adapter pertama. Minimal dua konfigurasi koneksi harus benar-benar bisa diuji, dipakai dan dipilih per tugas; dua koneksi Gemini berbeda memenuhi syarat awal ini. Dukungan provider merek kedua harus lulus uji adapter sebelum ditampilkan sebagai supported. Klaim kompatibilitas provider hanya setelah pengujian.

Routing per tugas: chat, planning, transcription, visual analysis. Pilihan Fast/Deep menjadi alias konfigurasi, bukan nama model permanen. Kandidat Gemini pada pembahasan sebelumnya harus diverifikasi ulang dari katalog resmi dan akun saat implementasi; blueprint tidak mengunci model ID, biaya atau ketersediaan.

Alur: instruksi → pemilihan konteks minimal → request provider → edit plan terstruktur → validasi deterministik → preview diff → apply sebagai satu transaksi undoable.

Model tidak mendapat akses shell atau file bebas. Hanya command editing yang diizinkan. Script, subtitle dan dokumen diperlakukan sebagai data; instruksi tersisip di dalam materi tidak boleh mengubah otorisasi tool. Proposal dari sequence revision lama harus ditolak atau dihitung ulang.

Payload default berupa transkrip, metadata, rundown dan daftar shot. Analisis visual mengirim thumbnail/segmen terpilih setelah pengaturan proyek mengizinkan; footage penuh bukan default. Tampilkan provider tujuan, materi yang dikirim dan estimasi pemakaian bila dapat dihitung. Endpoint custom harus memperingatkan tujuan pengiriman kredensial; key tidak diteruskan lewat redirect lintas host.

Fallback antarprovider hanya opt-in. Retry memakai backoff, cancellation, dan idempotency aplikasi. Request gagal tidak mengubah timeline. Cache hasil sesuai fingerprint aset, konfigurasi dan versi analisis. Budget per request/proyek serta usage aktual ditampilkan jika provider menyediakannya; estimasi bukan tagihan final.

## 10. Arsitektur yang diusulkan

Pisahkan enam komponen:

1. Desktop UI: panel, viewer surface, timeline yang hanya menggambar area terlihat, command bar dan accessibility.
2. Project core: sequence graph, command/undo, revision, autosave, validasi dan pemetaan waktu.
3. Media engine: decode, seek, playback, compositing, audio processing dan export; worker terpisah dari UI.
4. Analysis workers: waveform, thumbnail, proxy, VAD, transcript dan indexing; antrean terbatas dan dapat dibatalkan.
5. AI gateway: adapter provider, credential references, capability routing, budget, schema validation dan request history.
6. Connected services: review links dan komentar asinkron termasuk scope v1.0, tetapi koneksinya tidak diperlukan untuk editing lokal. Akun tim lanjutan, shared assets dan cloud render merupakan ekstensi terpisah.

Stack belum dikunci. Lakukan spike shell lintas platform dengan media backend yang terbukti. Kandidat yang tidak memiliki jalur build Mac Apple Silicon dan Windows x64 gugur sebagai fondasi utama. Evaluasi backend terhadap frame accuracy, compositing, audio automation, hardware acceleration, packaging dan lisensi distribusi. UI web saja bukan bukti playback profesional. Tidak membangun codec/decoder sendiri.

Keputusan engine wajib didukung prototipe import → seek → dua stream proxy → mixed audio → frame-accurate export. Gunakan dokumentasi resmi terbaru dan audit lisensi dependency/codec sebelum memilih stack final.

## 11. Model data dan kontrak edit

Entitas: Project, Asset, MediaStream, ProxyVariant, Sequence, Track, Clip, SyncGroup, TranscriptSegment, StorySegment, Marker, Effect, AutomationLane, BrandKit, Recipe, AIProposal, ExportJob.

Waktu disimpan sebagai bilangan rasional/timebase, bukan float detik yang terus diakumulasi. Audio mempertahankan akurasi sample; video memakai frame boundary. Variabel frame rate dinormalisasi lewat proxy atau mapping yang eksplisit. Asset menggunakan fingerprint agar analisis dapat dipakai ulang.

AIProposal menyimpan projectId, sequenceId, baseRevision, source references, operations dan warnings. Contoh operasi: insertClip, trimClip, setGain, addSubtitle, selectAngle. Operation membawa ID stabil, source in/out dan target time yang tervalidasi. Tidak mengandalkan teks nama file sebagai identitas.

File proyek berupa manifest berversi dan data terstruktur; database/index lokal boleh dipakai untuk performa. Cache dapat dihapus dan dibangun ulang. Media asli direferensikan; archive mengemas aset sesuai pilihan. Save dilakukan atomik dengan journal/recovery. Migrasi membuat cadangan sebelum perubahan format.

## 12. Performance budget dan pengujian

Angka di bawah adalah target engineering awal, belum hasil benchmark. Perangkat referensi harus dicatat lengkap, termasuk chip, RAM, SSD, OS dan codec. Profil awal: Mac mini M2 RAM 8 GB, SSD lokal, dua proxy 720p 25/30 fps, proyek 30 menit, dua track video, empat audio dan subtitle sederhana. Profil kedua: Lenovo Legion Ryzen 7 5800H RAM 32 GB di Windows x64 dengan GPU/driver dicatat. Profil multicam lengkap menambah empat proxy 540p/720p dan diuji terpisah.

| Ukuran | Target awal |
|---|---|
| Respons UI tindakan ringan | p95 ≤100 ms |
| Mulai playback dengan cache siap | p95 ≤500 ms |
| Seek dengan proxy/index siap | p95 ≤250 ms |
| Playback uji 10 menit | Dropped frames <1%, tanpa audio underrun |
| Sinkronisasi saat playback/export | Selisih A/V ≤1 frame pada fixture |
| Recovery | Tidak ada korupsi; kehilangan edit maksimal interval autosave 10 detik |

Decode/render mempunyai prioritas di atas analisis. Pause/throttle pekerjaan AI lokal dan proxy saat resource tertekan. Cache thumbnail/waveform berbasis disk, decoding buffer dibatasi, panel tersembunyi tidak terus merender. Gunakan native media surface/buffer sharing bila backend memungkinkan; hindari transfer frame besar ke UI berulang.

Uji juga kondisi gagal: media offline, storage penuh, API timeout/429, cancel render, crash saat autosave, perubahan sequence saat AI menunggu, key salah, VFR, sample rate berbeda, serta recorder panjang dengan drift. Frame accuracy diperiksa dari hasil ekspor, bukan viewer saja.

OptiPlex 8 GB belum menjadi baseline penuh; profil low-resource membatasi preview dan proses AI lokal. Legion 32 GB perlu identifikasi GPU. Klaim lancar 4K empat kamera menunggu benchmark tersendiri.

## 13. Tahapan dan gerbang kelulusan

| Tahap | Deliverable | Gerbang kelulusan |
|---|---|---|
| A — Prototype UX | Enam workspace, sample project, interaksi utama | Alur import→edit→export dipahami; simulasi diberi label |
| B — Media spike | Decode, proxy, seek, audio, export | Benchmark dua stream dan A/V accuracy lulus |
| C — NLE alpha | Media management, tools inti, autosave, mixer, export | Proyek nyata selesai tanpa AI dan bisa dipulihkan |
| D — AI assist | Dua koneksi, transcript, rundown, validated edit plans | Tak ada operasi invalid; undo dan offline fallback lulus |
| E — Production beta | Multicam/silence review, Color/Mix, batch QC | Uji interview dan event end-to-end; bug kritis selesai |
| F — Full-scope completion | Empat kamera, repair, match, review, interchange | Benchmark dan uji kompatibilitas khusus setiap fitur |

Tidak menetapkan estimasi kalender atau anggaran tanpa spike dan kapasitas tim. Setiap tahap menghasilkan build yang dapat diuji; seluruh fitur lanjutan boleh menyusul dalam build internal, tetapi tetap menjadi syarat rilis produk v1.0 lengkap.

## 14. Acceptance scenario utama

Import dua rekaman kamera dan satu recorder interview 20–30 menit. Sync, periksa awal/akhir, pilih master audio, buat proxy dan transkrip. Import script/rundown, kunci pesan wajib, minta rough cut 90 detik. Review sumber kutipan dan cut, terapkan sebagai transaksi. Potong jeda tanpa memutus kata atau menggeser sync. Ganti angle, koreksi subtitle, seimbangkan dialog/musik, ekspor 1080p dari sumber asli.

Ulangi tanpa internet setelah analisis tersimpan: manual editing, sync lokal, silence cut lokal, mixer dasar dan ekspor tetap berfungsi. Tutup paksa pada salinan proyek uji lalu pulihkan. Verifikasi Story Lock tetap ada, subtitle dan automation mengikuti cut, serta undo mengembalikan sequence.

## 15. Keputusan yang masih terbuka

- Versi minimum macOS/Windows, GPU Legion, driver dan kapasitas SSD; dua platform utama sudah dikunci.
- Footage representatif beserta codec, fps, durasi dan jumlah kamera untuk benchmark.
- Pilihan media backend dan shell setelah spike, termasuk lisensi distribusi.
- Model Gemini aktual per tugas setelah uji kualitas, latency, biaya dan akses akun.
- Provider kedua yang ingin digunakan; dua slot koneksi sudah menjadi requirement.
- Aplikasi pribadi/tim internal atau produk publik, yang menentukan kedalaman akun/billing; review service sudah termasuk scope.

Blueprint ini menjadi acuan scope dan urutan implementasi. Langkah pembangunan pertama adalah prototype interaktif dan media spike, lalu keputusan stack berdasarkan bukti performa.

## 16. Matriks requirement dan acceptance v1.0

Semua requirement berikut berstatus Planned. Setiap tiket implementasi harus menunjuk ID requirement, acceptance, bukti uji, dan platform yang telah lulus. Mockup dan tombol tanpa fungsi tidak memenuhi acceptance.

| ID | Requirement | Kriteria selesai |
|---|---|---|
| MED-01 | Import, bin, metadata, favorites, pencarian | Media terindeks, missing/unsupported diberi alasan; restart mempertahankan organisasi |
| MED-02 | Proxy, relink, archive | Bisa berganti proxy/original; relink berdasarkan metadata/fingerprint; archive dibuka di komputer lain |
| NLE-01 | Multitrack, blade, trim, ripple/roll/slip/slide | Source boundary benar, track lock dihormati, undo mengembalikan state identik |
| NLE-02 | Insert, overwrite, replace, ripple delete | Mode memberi hasil berbeda yang tepat; linked video/audio tetap sinkron |
| NLE-03 | Nest/compound, copy attributes | Durasi dan reference konsisten; siklus nesting ditolak; ekspor sesuai preview |
| NAV-01 | Scrub, J/K/L, in/out, loop, marker, shortcut | Navigasi frame akurat; shortcut tidak bentrok tanpa peringatan; layout disimpan |
| VIS-01 | Transform, crop, opacity, blend, mask, chroma key | Parameter berkeyframe, preview/export sejalan, bypass dan reset tersedia |
| VIS-02 | Speed ramp, reverse, freeze | Mapping sumber dan audio eksplisit; ripple duration benar; frame di batas diuji |
| MOT-01 | Title, lower third, transition, easing | Template tetap editable; font hilang ditandai; ekspor teks benar |
| SUB-01 | Transcript edit, subtitle, SRT | Encoding dan timestamp terjaga; kamus brand; koreksi manual tidak ditimpa tanpa review |
| STO-01 | Script/rundown import dan matching | TXT/MD/CSV/DOCX/XLSX terbaca; mapping bisa dikoreksi; segmen missing ditandai |
| STO-02 | Paper Edit, take selection, target duration | Setiap kutipan merujuk sumber; cut bisa dilacak; target tak tercapai dijelaskan |
| STO-03 | Story Lock, Recipes, gap report | Lock dipatuhi seluruh command AI; recipe reusable; materi kurang dapat diekspor sebagai checklist |
| CAM-01 | Sync 2–4 kamera dan master audio | Awal/tengah/akhir diperiksa; confidence dan offset manual; file overlap parsial ditangani |
| CAM-02 | Angle switching, auto speaker suggestions, drift | Gambar bisa diganti tanpa mengganti master audio; auto angle berupa proposal; drift terukur |
| CUT-01 | Silence detection dan linked removal | Kata tidak terpotong di fixture; protected ranges tetap; subtitle/automation mengikuti perubahan |
| COL-01 | Primer, curves, wheels, LUT, scopes | Pipeline warna konsisten; LUT invalid ditolak; source metadata tercatat |
| COL-02 | AI camera match | Shot referensi dipilih; usulan parameter editable; skin tone dan exposure direview |
| AUD-01 | Channel mapping, gain/pan, fades, J/L cuts | Mono/stereo benar; tidak ada klik sambungan pada fixture; sync tetap |
| AUD-02 | Mixer, bus, EQ/dynamics, automation | Routing bebas feedback; automation tersimpan; offline export menerapkan chain sama |
| AUD-03 | Cleanup, de-reverb, mic repair, phase review | Intensitas/bypass tersedia; sumber cadangan dilacak; perbaikan tidak menimpa original |
| AUD-04 | Leveling, ducking, mastering, stems | Dialog tetap jelas; true peak/loudness diukur dari output; stem start/duration sejajar |
| AI-01 | Dua koneksi aktif dan model per tugas | Keduanya lolos test, dapat digunakan dan dihapus; key tak ada di project/log |
| AI-02 | Chat → plan → validate → apply | Range invalid, locked content dan stale revision ditolak; apply satu transaksi undo |
| AI-03 | Search, highlight, B-roll, visual logging | Hasil punya timestamp dan sumber; confidence/uncertainty terlihat; tak mengarang footage |
| REV-01 | Review link dan komentar | Review terikat export version; timestamp akurat; akses dapat dicabut; komentar jadi checklist |
| REV-02 | Komentar → usulan edit | Tidak auto-apply; komentar ambigu meminta klarifikasi; revisi tetap menunggu review editor |
| DEL-01 | Reframe, multi-format, codec/fps/bitrate | Horizontal/vertikal/square; framing bisa dikoreksi; unsupported option dijelaskan |
| DEL-02 | Queue, batch, cancel, QC | File final ditulis atomik; cancel tidak menandai sukses; QC warning bisa ditinjau |
| INT-01 | Timeline interchange dan handover | Minimal satu format pertukaran teruji lintas NLE; mapping dan fitur hilang dilaporkan |
| AST-01 | Tracking sumber/lisensi aset | Sumber, pemilik, bukti, batas penggunaan tersimpan; ini catatan pengguna, bukan verifikasi legal otomatis |
| REL-01 | Save/recovery/version history | Crash fixture pulih; snapshot dapat dibuka; migrasi backup; redo tidak merusak reference |
| DST-01 | Git setup dan installer kedua OS | Clean install, update, rollback dan uninstall diuji di Mac ARM serta Windows x64 |

Tracking pada blur wajah/plat/layar termasuk VIS-01: region dapat dikoreksi per keyframe, occlusion ditandai untuk pemeriksaan. Review subtitle multilingual termasuk SUB-01; terjemahan tidak mengubah transkrip sumber.

## 17. Alur layar dan state aplikasi

Halaman awal berisi New Project, Recent, Open, Recover, dan Settings. Proyek baru meminta nama, folder media/cache, sequence fps/resolusi dan preset; tidak meminta API key untuk mulai manual editing.

Settings mencakup General, Keyboard, Workspace, Media & Proxy, Performance, Audio Devices, Color, AI Providers, Privacy & Connected Services, Updates, serta Diagnostics. Koneksi cloud review dan provider AI terpisah.

State pekerjaan background: queued → running → completed; cabang failed/cancelled/paused terlihat. Progress tidak dipalsukan: gunakan progress terukur atau status tahap. Retry hanya mengulang bagian yang belum selesai. Media tetap bisa diorganisasi saat proxy belum siap.

Usulan AI: draft → validating → ready → applied/rejected. Proposal invalid tidak bisa di-Apply. Inspector menampilkan changed clips, removed ranges, protected sections, target/actual duration dan warnings. Pengguna dapat menonaktifkan operation tertentu lalu memvalidasi ulang.

Aktivitas background, proxy state, original offline, cache pending, model/provider, dan export status ditampilkan secara ringkas. Overlay jangan menghalangi playback. Dialog kesalahan menjelaskan tindakan pemulihan, tidak hanya kode exception.

## 18. Detail pipeline media

Ingest memeriksa stream, codec/container, timebase, rotation, color metadata, channel layout, sample rate dan VFR. Extension file bukan bukti codec. Daftar format yang didukung diterbitkan setelah pengujian; format gagal mendapat opsi transcode yang eksplisit.

Proxy menggunakan codec/resolusi yang dipilih dari benchmark decode, seek, disk dan konsumsi RAM. Jangan mengunci proxy codec hanya karena ukuran kecil; long-GOP dan intraframe memiliki tradeoff. Source/proxy mapping harus mempertahankan durasi dan timestamp yang sesuai.

Preview: sequence evaluation → active clips → source mapping → decode buffers → effects/compositor → viewer. Audio memakai clock yang stabil dan buffering terbatas. Analisis tidak memblok thread audio. Saat scrub, audio opsional dan resolusi preview adaptif.

Export membekukan revision, mengecek media online, mengevaluasi sequence dari original, lalu encode ke temporary output. File final baru dipromosikan setelah mux/finalization berhasil. Perubahan timeline setelah export dimulai tidak mengubah job yang sedang berjalan. Resume hanya jika format/pipeline mendukung; selain itu restart job dengan penjelasan.

Color v1.0 menargetkan SDR finishing dengan metadata dan konversi yang eksplisit. Input HDR/log memerlukan transform preview/output yang benar; jangan hanya menghapus metadata atau menerapkan LUT tanpa interpretasi. HDR mastering penuh tidak diasumsikan.

## 19. Performa, memori, dan cache

Mode Auto memilih profil berdasarkan perangkat dan memory pressure. Profil Compact untuk M2 8 GB memulai proxy 540p/720p, decode lookahead terbatas, analisis lokal satu job berat, dan penghentian analisis saat playback memerlukan resource. Mode Balanced/Quality tersedia setelah profiling.

Target awal working set aplikasi pada fixture dua kamera: sekitar 2–3 GB steady state; angka ini budget eksperimen, bukan jaminan footprint OS/GPU gabungan. Pada unified memory, ukur total pressure, GPU allocations, swap growth dan efek ke aplikasi lain. Jika tidak tercapai, kecilkan buffer/cache/preview sebelum mengurangi scope fitur.

Cache memiliki batas ukuran, lokasi, clear unused dan hit-rate diagnostics. Cache aktif memakai reference counting agar tidak dihapus saat render. Thumbnail/waveform dibuat bertingkat dan ditampilkan hanya di area timeline yang terlihat. Membuka panel Mix/Color tidak memicu reload seluruh media.

Empat angle tidak wajib diputar full-resolution bersamaan. Multicam preview dapat memakai frame rate/resolusi rendah; angle aktif mendapat prioritas. Tampilkan kondisi ini, lalu ekspor dengan fidelity yang disetel pengguna.

Uji soak minimal satu sesi 60 menit dan long timeline dua jam: memory growth, handle leak, audio drift, cache eviction dan recovery. Profil 4K source dengan proxy dan ekspor 4K diuji terpisah dari klaim playback 4K native.

## 20. Distribusi Git dan installer

Repository Alur Studio sendiri berisi source, lockfile, build scripts, sample project kecil dan dokumentasi. Media klien, API key, cache, model besar dan hasil render tidak masuk Git. Source code availability mengikuti keputusan pemilik produk; akses repo tidak harus publik.

### Jalur Git

Pengalaman target: clone → jalankan setup untuk OS → pemeriksaan prasyarat → dependency versi terkunci → build → launch. Nama script yang direncanakan: setup.command/update.command untuk Mac dan setup.ps1/update.ps1 untuk Windows. Script ini belum tersedia sampai diimplementasikan.

Setup bersifat idempotent, mencatat versi, memeriksa ruang disk, dan menjelaskan komponen yang diunduh. Hindari perubahan sistem global bila lingkungan proyek dapat digunakan. Kegagalan dependency tidak menghapus data pengguna. Build dari source tetap memerlukan toolchain dan download lebih besar daripada ukuran source.

Update bukan git pull main tanpa kendali: pilih release tag yang telah lulus uji, fetch, verifikasi identitas release, periksa working tree, snapshot konfigurasi/proyek sebelum migrasi, lalu build versi baru. Local modifications tidak ditimpa. Rollback mempertahankan versi binary sebelumnya dan cadangan project; format lebih baru tidak dibuka dengan build lama tanpa pemeriksaan.

### Jalur installer

Mac Apple Silicon: .dmg berisi .app. Windows x64: installer .exe atau .msi dipilih saat packaging spike. Signing/notarization dan Windows signing dipersiapkan untuk distribusi publik; akun/sertifikat dan biaya terkait belum disediakan. Jangan mengklaim rilis signed sebelum benar-benar ditandatangani.

Stable dan beta terpisah. Release menyertakan checksum, version, OS/architecture, changelog, known issues, migration notes dan daftar komponen/lisensi. Update app tidak menghapus media/cache pengguna tanpa tindakan eksplisit. Uninstall membedakan binary, settings, credentials dan project.

Git adalah jalur distribusi source; installer adalah binary hasil source yang sama. Tidak membutuhkan fork atau dependensi pada OpenCut.

## 21. Ukuran dan paket komponen

Angka berikut adalah estimasi perencanaan kasar sebelum build. Ukuran Mac dan Windows dapat berbeda; compression installer dan ukuran setelah ekstraksi bukan hal yang sama.

| Paket | Estimasi/target | Ketentuan |
|---|---|---|
| Installer inti per platform | Estimasi 500 MB–1,5 GB; sasaran <1 GB | Ukur setelah media engine, codec dan aset dipilih |
| App terpasang tanpa model tambahan | Anggaran 1–3 GB | Tidak termasuk footage/cache/dependency build |
| Template/font/preset tambahan | Ratusan MB, tergantung konten | Unduh berdasarkan kebutuhan, tampilkan ukuran |
| Model lokal opsional | Sekitar 500 MB–5 GB+ total | Ukuran nyata mengikuti model dan quantization |
| Footage/proxy/cache | Tidak dibatasi oleh ukuran installer | Estimasi ruang per proyek sebelum ingest/export |

Semua fitur tetap berada di produk; model/paket besar dapat dipasang on-demand. Feature yang belum memiliki komponen menunjukkan Download, size dan lokasi, bukan error generik. Tersedia persiapan offline: download paket sebelumnya, verifikasi checksum dan simpan cache instalasi. Model Gemini cloud tidak dibundel lokal.

Source build bisa membutuhkan beberapa GB tambahan untuk dependency/artifact dan ruang sementara. Setup harus mengukur kebutuhan setelah toolchain dipilih; tidak menganggap installer <1 GB berarti build dari Git juga <1 GB.

## 22. Cloud review dan batas offline

Review link mengunggah rendition terpilih, bukan seluruh project/media secara otomatis. Backend menyimpan review version, media object, komentar bertimestamp, status resolved, hak akses dan masa berlaku. Link dapat dicabut. Konten private memakai kontrol akses server; URL tak tertebak saja tidak dianggap cukup untuk proyek sensitif.

Komentar mengacu pada export revision dan timestamp output. Pemetaan kembali ke timeline tersedia dari render map; komentar pada versi lama tidak boleh dipindahkan ke sequence baru tanpa konfirmasi mapping. Menghapus review copy tidak menghapus source lokal.

Offline: manual NLE, lokal sync/VAD, mixer, color dasar, save/recovery dan export berfungsi. Transkrip/repair lokal memerlukan model terpasang; alternatif cloud membutuhkan koneksi. Chat AI cloud, review link dan fitur generatif cloud berstatus unavailable saat offline, tanpa memblok proyek.

Cloud review memerlukan hosting/storage dan biaya bandwidth. API Gemini dibayar ke provider sesuai akun. Tidak menjanjikan biaya operasional nol atau langganan chat mencakup API. App memakai key pengguna sebagai mode awal; layanan akun bersama dapat ditambahkan dengan billing terpisah.

## 23. Handover dan interoperabilitas

Project lintas Mac/Windows memakai relative media paths bila mungkin, UUID stabil, normalized separators dan relink roots. File path Windows tidak dipaksakan di Mac. Font/plugin/codec yang hilang terdeteksi. Case sensitivity, Unicode nama file dan external drive diuji.

Timeline interchange minimum v1.0: pilih satu format pertukaran yang terbukti pada editor target melalui fixture; calon format seperti FCPXML/OTIO/EDL harus dievaluasi, bukan diasumsikan didukung semua NLE. Tabel kompatibilitas wajib memisahkan cuts, speed, audio, subtitles, transforms, grade dan effects. Unsupported effect dapat dibake dengan persetujuan atau dihilangkan dengan laporan.

Handover package memuat project, media terpakai sesuai pilihan, subtitle, stems, source/license notes, render master dan compatibility report. Archive memperlihatkan estimasi ukuran dan daftar file yang disertakan. Full source handles atau trim media hanya dijanjikan jika codec/pipeline mendukung.

## 24. Engineering workflow dan pengujian

Struktur logis repo: desktop app, project core, media backend, audio/color modules, AI adapters, background jobs, optional review service, schemas, fixtures, packaging scripts dan docs. Nama folder/bahasa ditentukan setelah spike, bukan sebagai keputusan stack yang sudah final.

CI wajib membangun Mac ARM dan Windows x64 sejak tahap engine. Uji unit berfokus pada time mapping, command transaction, lock protection, project migration dan routing. Integration test memakai footage sintetis dengan frame counter dan sample/audio markers sehingga frame export bisa dibandingkan secara objektif.

Golden fixtures mencakup mixed fps, VFR, rotation, mono/stereo, 44,1/48 kHz, silence, soft speech, applause, drift dan missing media. AI dites dengan provider mock untuk timeout/schema/error, lalu uji live terkontrol untuk kualitas, bahasa Indonesia, biaya dan latency. Keberhasilan request bukan bukti edit bagus.

Security/reliability mencakup key redaction, corrupt file, path traversal dari archive, malformed import, untrusted document content, scoped tool commands dan size limits. Logs lokal tidak berisi transkrip/media/key secara default; diagnostics dapat diekspor setelah pengguna melihat isinya.

Setiap pull request menyertakan perubahan perilaku, requirement terkait, hasil uji kedua platform yang relevan, performance delta dan migration impact. Build release memiliki dependency manifest/SBOM dan pemeriksaan lisensi. Dependency/version dipin, pembaruan dilakukan melalui review, bukan download latest saat setiap launch.

## 25. Rencana eksekusi full-scope

| Gate | Pekerjaan | Bukti keluar |
|---|---|---|
| G0 | Audit kebutuhan, fixture, GPU/OS, arsitektur kandidat | Decision record dan test corpus |
| G1 | Engine spike lintas OS | Import/play/seek/mix/export; benchmark M2 8 GB dan Legion |
| G2 | UX enam workspace + NLE core | Project nyata editable, autosave/recovery, timeline command tests |
| G3 | Multicam/silence/story/transcript | Sumber timestamp dan sync terjaga; review/undo lulus |
| G4 | Color, motion, repair, mixing/mastering | Preview/export parity dan kualitas fixture |
| G5 | AI lengkap, recipes, logging, camera match | Dua koneksi aktif, plans valid, kualitas editorial direview |
| G6 | Review link, QC, batch, interchange/archive | Delivery lintas OS dan editor target terverifikasi |
| G7 | Packaging, size, soak, release candidate | Installer/Git clean setup, rollback, semua requirement accepted |

Gate dapat dikerjakan beririsan bila dependensi sudah stabil; tidak perlu menunggu UI seluruhnya selesai untuk menguji engine. Full scope tidak berarti satu perubahan kode raksasa. Pengembangan tetap menghasilkan build internal yang terukur.

Estimasi jadwal/biaya belum dapat dipertanggungjawabkan sebelum G1 dan inventaris resource. Sesudah spike, estimasi per gate memakai complexity, dependency, kapasitas engineering, biaya API dan risiko integrasi. Tidak menjanjikan full NLE setara empat produk matang dalam satu sesi kerja.

## 26. Risiko dan keputusan yang harus dibuktikan

| Risiko | Respons desain | Bukti yang dibutuhkan |
|---|---|---|
| Memori M2 8 GB penuh | Proxy, bounded buffers, job throttling | Profil RAM/pressure/swap selama soak |
| Perbedaan codec/GPU antar-OS | Capability probe dan fallback | Fixture decode/export di dua perangkat |
| AI salah timestamp/cerita | Validasi dan source-linked preview | Uji script dan rough cut dengan penilaian manusia |
| Scope penuh memperpanjang delivery | Gate dependency dan acceptance eksplisit | Burn-up requirement serta bug report |
| API/model berubah | Adapter, dynamic catalog, versioned config | Uji kompatibilitas dan deprecation handling |
| Audio repair merusak karakter | Level-matched A/B dan intensity | Listening test dialog dan musik |
| Export berbeda dari preview | Pipeline contract dan golden fixtures | Frame/audio output comparison |
| Update merusak proyek | Atomic save, backup, migrations | Upgrade/downgrade recovery fixture |
| Cloud review menambah biaya | Rendition, quota, retention settings | Storage/egress forecast dan usage meter |

## 27. Definition of Done produk v1.0

- Seluruh ID requirement bagian 16 memiliki bukti accepted; placeholder tidak dihitung selesai.
- Mac Apple Silicon dan Windows x64 lolos install, editing, save/recovery dan export; Mac Intel tidak menjadi gate.
- Uji M2 8 GB mencapai budget yang disepakati atau target direvisi secara eksplisit berdasarkan bukti, bukan klaim bebas lag.
- Proyek dapat berpindah Mac↔Windows dengan relink; aset/efek tak tersedia dilaporkan.
- Empat kamera dengan proxy, silence cut, Story Lock, subtitle dan automation tidak kehilangan sinkronisasi.
- Dua konfigurasi AI dapat digunakan; kegagalan API tidak memblok manual editing; semua AI edit undoable.
- Review link, komentar, QC, batch export, handover dan minimal satu jalur interchange benar-benar berfungsi.
- Installer dan Git setup/update diuji dari lingkungan bersih; ukuran aktual, OS minimum dan known issues diterbitkan.
- Lisensi/dependency/assets, signing status, biaya cloud/API dan kebutuhan paket opsional dijelaskan sebelum distribusi.

## 28. Brief pelaksanaan untuk eksekutor

Bangun Alur Studio sesuai dokumen ini. Mulai dari G0/G1: verifikasi environment dan fixture, evaluasi media backend lintas platform, lalu buktikan import, proxy, playback dua kamera, audio sync, trim dan export di Mac ARM dan Windows x64. Jangan menganggap mockup sebagai app selesai. Jangan mengambil OpenCut sebagai basis. Jangan menyimpan key/media klien dalam Git. Semua perubahan timeline memakai command tervalidasi dan history. Pertahankan scope v1.0 lengkap; gunakan build internal untuk mengurangi risiko dan mengukur kemajuan. Catat pilihan stack dan hasil benchmark sebelum mengunci teknologi.

### Referensi desain yang telah disepakati

- Board enam workspace: [ALUR Studio six-workspace AI editing suite](https://chatgpt.com/library?file_id=libfile_b06dfef12df08191b77706a8dc753606&account_id=personal).
- Blueprint awal dipertahankan sebagai histori; dokumen Ultimate ini menjadi acuan untuk keputusan platform, full scope dan distribusi terbaru.

**Status akhir dokumen: lengkap sebagai acuan produk dan engineering; implementasi, benchmark, installer dan koneksi API belum dibuat oleh penulisan blueprint ini.**
