# DESIGN.md: arah tampilan Alur Studio

Dipilih pemilik produk pada 29 Desember 2026 dari tiga contoh: **timeline besar, abu-abu gelap netral**.
Acuan gambarnya [docs/design/edit-workspace.png](docs/design/edit-workspace.png). Gambar itu contoh diam; nama proyek, orang, dan ucapannya karangan.
Yang dipilih pemilik produk adalah tampilannya. Angka dan aturan di bawah diturunkan dari gambar tersebut dan boleh dikoreksi.

Dial: ENERGY 1 / RHYTHM 1 / MOTION 1

## Karakter

Meja kerja editor yang padat dan tenang. Semua track dan alat terlihat sekaligus, dan di layar Edit timeline mendapat ruang terbesar. Layar gelap dipakai karena warna video perlu dinilai di sekeliling yang netral.

Ciri khasnya **pita Alur cerita**: baris bernomor di atas track yang menunjukkan bagian naskah tepat di atas klipnya. Pita ini tetap ada di setiap layar yang memiliki timeline. Di Color, nomornya pindah ke strip klip.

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
- Panel dipisahkan celah gelap. Tidak memakai bayangan, blur, gradasi, atau cahaya. Pengecualiannya hanya cincin roda warna di Color.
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

Kelima layar ini rancangan Claude yang mengikuti arah pilihan pemilik produk. Pemilik produk belum meninjaunya satu per satu, jadi susunannya masih bisa berubah. Isi, angka loudness, offset, dan status di gambar adalah contoh. Aplikasi hanya boleh menampilkan nilai yang benar-benar diukur.

Semua layar memakai warna, huruf, bar atas, bar status, playhead, dan klip terpilih yang sama. Tiap layar punya satu bagian yang paling besar, sesuai pekerjaannya.

### Story: menyusun cerita dari ucapan

Acuan: [story-workspace.png](docs/design/story-workspace.png)

- Tiga kolom: rundown 25% (minimal 330px), susunan kutipan mengisi sisanya, lalu Program dan Usulan Alur AI 24% (minimal 300px). Timeline 212px di bawah: Kamera dan Dialog.
- Kutipan memakai huruf 16px. Tiap kutipan menampilkan kamera dan timecode sumbernya.
- Bagian rundown tanpa rekaman tetap terlihat, dengan tulisan "Belum ada rekaman".
- Jeda yang diusulkan untuk dipotong dicoret di dalam kalimat. Setiap potongan bisa dimatikan sendiri sebelum diterapkan.
- Panel AI menyebut data yang dikirim ke penyedia.

### Multicam: memilih kamera

Acuan: [multicam-workspace.png](docs/design/multicam-workspace.png)

- Kisi 2x2 untuk 2 sampai 4 kamera, viewer Hasil, dan panel Sinkronisasi 300px. Timeline sekitar 46%.
- Tiap kamera punya track sendiri. Bagian yang dipakai berwarna klip video, sisanya `#2c3339`.
- Sinkronisasi menampilkan selisih frame di awal, tengah, dan akhir rekaman, serta isian geser manual.
- Pergantian usulan AI berada di track terpisah dengan garis putus-putus sampai diterapkan.
- Kisi dan viewer Hasil digambar pada satu permukaan GPU yang dibagi beberapa area. Semua area itu harus transparan di webview.

### Color: menyamakan warna

Acuan: [color-workspace.png](docs/design/color-workspace.png)

- Viewer terbesar, dengan pembanding Sebelum dan Sesudah. Scope 30% (minimal 330px): RGB parade dan vectorscope.
- Timeline diganti strip klip 132px yang tetap bernomor bagian cerita dan menampilkan status koreksi.
- Alat 232px: roda Bayangan, Tengah, Terang; pengaturan dasar; kurva; LUT.
- Cincin roda warna adalah satu-satunya gradasi dalam aplikasi, karena menunjukkan arah warna.
- LUT yang tidak terbaca tetap terlihat dengan alasannya.

### Mix: menyeimbangkan suara

Acuan: [mix-workspace.png](docs/design/mix-workspace.png)

- Timeline audio dengan gelombang tinggi dan garis volume, mixer 318px di bawah, kolom kanan 300px untuk Program, loudness, dan efek track terpilih.
- Urutan mixer dari kiri: track, bus, master, dengan celah 6px antarkelompok.
- Tiap strip menampilkan efek, fader, meter, nilai dB, bisu, dan solo.
- Loudness menampilkan hasil ukur dan selisihnya dari target pilihan pengguna.

### Deliver: membuat file jadi

Acuan: [deliver-workspace.png](docs/design/deliver-workspace.png)

- Versi yang dibuat 19% (minimal 250px), bingkai tiap rasio berdampingan, setelan 312px. Di bawahnya pemeriksaan dan antrean 206px, lalu timeline 146px.
- Hasil pemeriksaan bertulisan "Tahan", "Tinjau", atau "Lolos", dan punya tautan ke tempat memperbaikinya. Hanya "Tahan" yang menghentikan ekspor.
- Antrean menampilkan persentase terukur, alasan gagal, dan tindakan berikutnya.

## Bahasa

Bahasa Indonesia yang langsung. Tombol menyebut tindakannya, seperti "Cari file" atau "Periksa usulan". Pesan kesalahan menyebut apa yang gagal dan langkah berikutnya.
