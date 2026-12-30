# DESIGN.md: arah tampilan Alur Studio

Pemilik produk mengirim target tampilan pada 30 Desember 2026: satu papan berisi enam layar kerja dan satu layar pembuka. **Gelap keunguan, aksen ungu, playhead tosca.** Arah ini menggantikan arah abu-abu netral dengan aksen kuning dari 29 Desember 2026.

Kalau aturan umum desain bertentangan dengan gambar target, gambar target yang diikuti. Karena itu gradasi ungu di tombol utama dan cahaya di layar pembuka dipakai dengan sengaja.

Gambar di `docs/design/` adalah tangkapan layar aplikasi yang sebenarnya dengan rekaman uji, bukan rancangan.

Dial: ENERGY 2 / RHYTHM 1 / MOTION 1

## Karakter

Ruang kerja editor yang padat: panel bersudut bulat di atas latar gelap, gambar kecil di mana-mana, dan satu warna ungu yang menunjukkan tempat kerja sekarang. Pita **Alur cerita** tetap ada di atas track di setiap layar yang memiliki timeline.

Tidak ada tombol untuk fitur yang belum ada. Bagian target yang belum punya mesin ditinggalkan sampai fiturnya dibuat; daftarnya di akhir berkas ini.

## Warna

Nilainya ada di `:root` pada `crates/alur-app/ui/style.css`. Kanvas timeline membaca token yang sama.

| Token | Nilai | Dipakai untuk |
|---|---|---|
| `--gap` | `#14151b` | Latar di antara panel |
| `--bg` | `#1b1d24` | Bar atas, bar status |
| `--panel` | `#1f2129` | Isi panel, kepala track |
| `--panel-2` | `#2b2d38` | Kepala panel, tombol biasa |
| `--field` | `#16171d` | Kolom isian |
| `--lane` | `#191b21` | Lajur track kosong |
| `--text` | `#edeef5` | Teks utama |
| `--muted` | `#aaaebf` | Teks pendukung, 6,2:1 di `--panel-2` |
| `--accent-top` ke `--accent-low` | `#9149ee` ke `#7730d8` | Tombol utama, layar aktif. Teks putih minimal 4,8:1 |
| `--accent-soft` | `#4c2f7c` | Alat dan sakelar aktif, track tujuan, folder terpilih |
| `--select` | `#e4d4ff` | Garis klip terpilih |
| `--play` | `#35dfe4` | Playhead, timecode, rentang In/Out, kamera yang dipakai, fokus keyboard |
| `--ok`, `--warn`, `--danger` | `#4fdc95`, `#ffc44d`, `#ffb4a3` | Lolos, perlu dilihat, gagal atau file pindah |

| Klip | Dasar | Gelombang |
|---|---|---|
| Judul, subtitle, Alur cerita | `#6936ad` | |
| Dialog | `#0f4a2f` | `#62e6a5` |
| Musik | `#1a4b93` | `#8dc1ff` |
| Suasana, efek suara | `#74421f` | `#ffb27c` |
| Video | gambar rekamannya, bilah nama `#41345f` | |

**Ungu** berarti pilihan atau tindakan utama. **Tosca** berarti waktu sekarang. Keduanya tidak ditukar. Satu panel punya paling banyak satu tombol ungu penuh.

Status tidak dibedakan dengan warna saja. File pindah juga memakai garis putus-putus dan tulisan. Kamera yang dipakai bertulisan "dipakai".

Latar yang sedikit ungu memengaruhi penilaian warna. Di sekeliling gambar pada viewer dipakai warna yang nyaris hitam (`#0c0d11`), dan keputusan warna dibantu scope.

## Huruf

- **Noto Sans SemiCondensed** (400 sampai 700) untuk seluruh ruang kerja. Bentuknya mendekati target, dan nama klip muat di ruang sempit.
- **Montserrat** hanya untuk nama ALUR STUDIO dan layar pembuka.

Keduanya berlisensi OFL dan ikut di dalam aplikasi. Teks yang dibakar ke video tetap memakai IBM Plex Sans supaya proyek lama tidak berubah.

Teks panel 13px, menu layar 14px, label klip dan status 12px, angka kecil 11px sebagai batas. Angka memakai `tabular-nums`. Tidak ada teks panjang yang seluruhnya kapital.

## Logo dan ikon

`crates/alur-app/ui/logo.svg`: huruf A dengan pita film, ungu ke biru ke tosca. Ikon aplikasi dibuat dari gambar yang sama oleh `crates/alur-app/icons/src/logo.py`. Bar atas memakai tanda segitiga ungu yang disederhanakan karena pita film tidak terbaca di 27px.

## Layar pembuka

Logo, ALUR STUDIO, "Dari naskah ke cerita.", bar pemuatan, dan nomor versi dari aplikasi.

- Bar bergerak hanya ketika satu langkah nyata selesai: font, layar video, perangkat audio, proyek, lalu ruang kerja. Tulisan di bawahnya menyebut langkah yang berjalan.
- Layar pembuka tampil paling sebentar satu detik, supaya tidak hanya berkedip di komputer cepat. Kalau proses buka lebih lama, tidak ada tambahan waktu.
- Kalau gagal, alasannya tertulis di tempat yang sama.
- Setelah itu halaman mulai memakai latar dan logo yang sama, dengan isian proyek menggantikan bar.

## Susunan bersama

- Bar atas 44px: tanda, nama, enam layar, status simpan, Koneksi AI. Di bawahnya nama proyek dan versi, 20px.
- Panel bersudut 8px, tombol 5px, klip 4px, jarak antarpanel 6px. Tidak ada bayangan atau blur.
- Kepala track 178px, bar status 24px.
- Ukuran jendela 1440x900, terkecil 1024x640. Isi yang tidak muat digulir di dalam panelnya. Di jendela pendek, panel tambahan (Alur AI di Edit, Daftar kamera di Multicam) disembunyikan karena alatnya tetap ada di tempat lain.
- Area viewer mengikuti ukuran sequence. Jangan mengunci ke 16:9.

| Layar | Susunan |
|---|---|
| Story | Naskah dan rundown di kiri dengan naskah bagian ini di kertas terang; Program di atas transkrip; Alur AI di kanan; timeline pendek |
| Edit | Media dengan folder dan kartu gambar; Program; Inspektor dengan pintasan Alur AI; timeline separuh tinggi |
| Multicam | Hasil dan daftar kamera; kisi 2x2; sinkronisasi dan potong jeda; satu baris timeline per kamera, bagian yang tidak dipakai diredupkan |
| Color | LUT dengan pratinjau dari klip ini; viewer dengan pembanding; Dasar dan Kurva; roda warna; scope; deretan klip |
| Mix | Program; gelombang tiap track; efek dengan grafik EQ dari filter yang dipakai; mixer; Mastering |
| Deliver | Versi dengan bentuk rasionya; bingkai; setelan; antrean; pemeriksaan; tombol ekspor besar |

Gambar: [Story](docs/design/story-workspace.png), [Edit](docs/design/edit-workspace.png), [Multicam](docs/design/multicam-workspace.png), [Color](docs/design/color-workspace.png), [Mix](docs/design/mix-workspace.png), [Deliver](docs/design/deliver-workspace.png), [halaman mulai](docs/design/start.png).

## Komponen

- Alat timeline memakai ikon dengan nama dan tombol pintasnya di tooltip. Tindakan yang jarang dikenali tetap memakai kata.
- Klip video diisi gambar dari rekamannya. Gambar dimuat saat pemutaran berhenti supaya tidak mengganggu.
- Tanda kilau hanya di judul "Alur AI", mengikuti target. Isi panelnya hanya alat yang bekerja.
- Jeda yang akan dipotong digambar dengan arsiran kuning sampai diterapkan.
- Meter hijau sampai -12 dB, kuning sampai -3 dB, lalu merah.
- Fokus keyboard: garis 2px `--play`.

## Batas teknis

- Di Mac dan Windows, video digambar GPU di bawah webview transparan. Area viewer dan semua lapisan induknya harus transparan. Celah antarpanel memperlihatkan warna dasar GPU, jadi `BG` di `viewer.rs` harus sama dengan `--gap`, dan `PANEL_RGBA` sama dengan latar `.screen`.
- `backdrop-filter` tidak dapat mengaburkan video tersebut, jadi jangan dipakai di atas viewer.
- CSP hanya mengizinkan berkas lokal. Font dan gambar harus ikut dalam aplikasi, dan gaya tidak boleh ditulis di atribut HTML.

## Ada di target, belum ada di aplikasi

Alur AI Chat, Match Script to Footage, Build Rough Cut, AI Match Cameras, Auto Angle, Noise Reduction, De-Reverb, De-Esser, garis volume di timeline, Looks, Presets, HSL, Log dan Qualifier, sakelar Snap, layar penuh viewer, jeda di tengah ekspor, kolaborator, notifikasi, dan akun. Tidak ada tombol untuk ini sampai fiturnya bekerja.

## Bahasa

Bahasa Indonesia yang langsung; nama enam layar tetap dalam bahasa Inggris. Tombol menyebut tindakannya, seperti "Cari file". Pesan kesalahan menyebut apa yang gagal dan langkah berikutnya.
