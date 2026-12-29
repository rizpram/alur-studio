# DESIGN.md: arah tampilan Alur Studio

Dipilih pemilik produk pada 29 Desember 2026 dari tiga contoh: **timeline besar, abu-abu gelap netral**.
Acuan gambarnya [docs/design/edit-workspace.png](docs/design/edit-workspace.png). Gambar itu contoh diam; nama proyek, orang, dan ucapannya karangan.
Yang dipilih pemilik produk adalah tampilannya. Angka dan aturan di bawah diturunkan dari gambar tersebut dan boleh dikoreksi.

Dial: ENERGY 1 / RHYTHM 1 / MOTION 1

## Karakter

Meja kerja editor yang padat dan tenang. Semua track dan alat terlihat sekaligus, dan timeline mendapat ruang terbesar. Layar gelap dipakai karena warna video perlu dinilai di sekeliling yang netral.

Ciri khasnya **pita Alur cerita**: baris bernomor di atas track yang menunjukkan bagian naskah tepat di atas klipnya. Pita ini tetap ada di setiap layar yang memiliki timeline.

## Warna

Permukaan harus abu-abu murni (R=G=B) supaya tidak memengaruhi penilaian warna video.

| Token | Nilai | Dipakai untuk |
|---|---|---|
| `--gap` | `#161616` | Celah 2px antarpanel |
| `--bg` | `#1d1d1d` | Bar atas, bar status, kolom isian |
| `--panel` | `#2a2a2a` | Isi panel, kepala track |
| `--panel-2` | `#343434` | Baris atau tab aktif, tombol |
| `--lane` | `#232323` | Lajur track yang kosong |
| `--field-line` | `#4a4a4a` | Garis kolom isian |
| `--text` | `#ececec` | Teks utama |
| `--muted` | `#b4b4b4` | Teks pendukung, 6,0:1 di `--panel-2` |
| `--accent` | `#f2b233` | Lihat aturan aksen |
| `--on-accent` | `#1a1a1a` | Teks di atas aksen, 9,3:1 |
| `--danger` | `#ffb4a3` | File pindah, gagal, 8,4:1 di `--panel` |
| `--clip-video` | `#4d6883` | Klip kamera dan B-roll |
| `--clip-audio` | `#40594b` | Klip audio |
| `--wave` | `#a9cdb6` | Gelombang suara dialog |
| `--clip-text` | `#5e5e5e` | Teks dan subtitle |
| `--story-active` | `#4a4130` | Bagian cerita di bawah playhead |

**Aksen kuning** hanya menandai tempat kerja sekarang: playhead dan timecode-nya, klip terpilih, rentang In/Out, alat aktif, nomor di pita Alur cerita, dan fokus keyboard. Tombol biasa, termasuk Ekspor, memakai abu-abu.

Status tidak boleh dibedakan dengan warna saja. File pindah juga memakai garis putus-putus dan tulisan "File pindah".

## Huruf

**IBM Plex Sans Condensed** (400, 600, 700). Bentuknya ramping, jadi nama klip dan setelan muat di ruang sempit tanpa mengecilkan huruf. Berkas fontnya disertakan dalam aplikasi bersama lisensi OFL, tidak diunduh saat aplikasi berjalan.

| Bagian | Ukuran |
|---|---|
| Timecode playhead | 17px, 600 |
| Judul klip di inspector | 15px, 600 |
| Tab layar kerja, nama sequence | 14px |
| Teks panel dan tombol | 13px |
| Label klip, penggaris, bar status | 12px, batas terkecil |

Timecode dan angka memakai `font-variant-numeric: tabular-nums`. Label memakai huruf kapital di awal saja.

## Tata letak layar Edit

- Bar atas 36px: nama proyek, enam layar kerja, status simpan, Ekspor.
- Baris atas sekitar 43% sisa tinggi: media 24% lebar (minimal 334px), viewer mengisi sisanya, inspector 272px.
- Timeline sekitar 53% sisa tinggi, dengan meter master 62px di kanan.
- Bar status 26px: proxy, file bermasalah, dan usulan Alur AI.
- Kepala track 132px. Urutan dari atas: penggaris, Alur cerita, Teks, B-roll, Kamera, Dialog, Suasana, Musik.
- Perbandingan tinggi track: Kamera 72, Dialog 66, B-roll 46, Suasana 40, Musik 40, Teks 26.
- Ukuran jendela terkecil 1024x640. Panel yang tidak muat digulir di dalam panelnya sendiri.

Layar yang belum dibuat tidak ditampilkan di bar atas.

## Komponen

- Sudut 2px untuk tombol dan kolom isian. Panel dan klip bersudut siku.
- Panel dipisahkan celah gelap. Tidak memakai bayangan, blur, gradasi, atau cahaya.
- Tombol alat memakai kata. Ikon hanya untuk pemutaran dan kunci.
- Klip kamera menampilkan satu gambar kecil di kiri, lalu namanya. Klip terpilih diberi garis 2px kuning, termasuk audio pasangannya.
- Bagian yang dilindungi Story Lock menampilkan ikon kunci dan kata "Terkunci".
- Usulan Alur AI menyebut perubahan dan selisih durasinya, lalu menunggu diperiksa. Tidak ada ikon bintang atau kilau.
- Fokus keyboard: garis 2px `--accent` berjarak 1px.
- Gerakan hanya untuk perubahan hover dan fokus. Playhead bergerak karena pemutaran.

## Batas teknis

- Di Mac dan Windows, video digambar GPU di bawah webview transparan. Area viewer dan semua lapisan induknya harus transparan. Panel lain tetap buram.
- `backdrop-filter` tidak dapat mengaburkan video tersebut, jadi jangan dipakai di atas viewer.
- CSP aplikasi hanya mengizinkan berkas lokal. Font dan gambar harus ikut dalam aplikasi.

## Layar lain

Story, Multicam, Color, Mix, dan Deliver memakai warna, huruf, bar atas, dan bar status yang sama. Tata letak masing-masing belum dirancang dan perlu contoh sendiri sebelum dibuat.

## Bahasa

Bahasa Indonesia yang langsung. Tombol menyebut tindakannya, seperti "Cari file" atau "Periksa usulan". Pesan kesalahan menyebut apa yang gagal dan langkah berikutnya.
