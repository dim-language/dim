# DESIGN.md: editor web dim

Arah visual untuk `apps/web-editor`. Turunan dari [`apps/docs/DESIGN.md`](../docs/DESIGN.md): identitas, palet, dan tipografi sama persis. File ini hanya mencatat keputusan yang khusus untuk editor.

## Design Read

Reading this as: alat kerja satu layar untuk engineer dan arsitek yang menulis model dim, dalam bahasa visual **kartografi** (peta cetak) yang sama dengan docs, dial **ENERGY 2 / RHYTHM 1 / MOTION 1**.

- **ENERGY 2**: karakter peta cetak tetap terasa (kertas, tinta, garis putus-putus wilayah, satu rute vermilion), tapi ini alat yang dipakai berjam-jam, jadi tenang.
- **RHYTHM 1**: satu layar kerja, tidak ada bagian yang berganti komposisi. Keseragaman ini disengaja.
- **MOTION 1**: hanya state hover/focus. Ganti level, pas ke layar, buka/tutup panel, dan pindah tab terjadi instan.

## Komposisi

| Keputusan | Alasan |
|---|---|
| Kanvas peta memenuhi layar, panel kode mengambang di kiri | Teks adalah sumber kebenaran, peta adalah tampilannya; keduanya harus terlihat bersamaan saat menulis. |
| Panel mengambang digambar seperti **kotak legenda di peta cetak**: permukaan kertas solid, garis tinta 1.5px, radius 2px (sama dengan skala Z1–Z4) | Di peta cetak, legenda dan skala adalah kotak yang menempel di atas peta. Tanpa blur, glass, glow, atau bayangan: kotak legenda tidak melayang, ia dicetak di atas kertas yang sama. |
| Kanvas kertas polos, **tanpa kisi titik** | `apps/docs/DESIGN.md` melarang background grid. Editor acuan (Mermaid Chart) memakai kisi titik; di sini tidak, karena peta cetak tidak punya kisi di bawah tempat dan wilayah. |
| Skala level Z1–Z4 (motif identitas docs) di kotak legenda atas; tombol `−`, `+`, "Pas ke layar" di kotak terpisah di kanan bawah, berlabel "Tampilan" | Z1–Z4 mengubah isi peta, `+`/`−` hanya mengubah ukuran tampilan. Letak, bentuk, dan label yang berbeda membuat keduanya tidak tertukar. |
| Panel "Rincian" (elemen terpilih, alur, panah) mengambang di kanan, tepat di atas kotak Tampilan, bisa dilipat | Isi yang sama dengan panel di bawah peta docs, tapi di samping supaya kanvas tetap penuh. Terlipat, ia hanya sebaris judul di pojok bawah, jadi skala level di atas tidak pernah tertutup. |
| Tanpa peta (memuat, dokumen kosong, error tanpa model valid), skala level, kotak Tampilan, dan panel alur disembunyikan; kanvas hanya berisi satu kotak keterangan dengan langkah berikutnya | Kontrol peta tanpa peta tidak punya arti; keterangan menyebut sebab dan apa yang bisa dilakukan. |
| Satu titik fokus per layar: peta. Panel kode adalah alat, bukan pusat | Di layar sempit, tab Kode dan Peta bergantian menjadi satu-satunya isi. |
| Layar sempit (< 768px): dua tab Kode dan Peta; panel alur/panah jadi lembar dari bawah | Di bawah 768px panel kode yang mengambang menutupi lebih dari separuh peta, jadi keduanya tidak lagi berguna berdampingan. |

## Palet

Palet sama dengan docs. Satu-satunya tambahan adalah warna error, plus satu abu-abu hover untuk mode gelap.

| Token | Terang | Gelap | Dipakai untuk |
|---|---|---|---|
| `--paper` | `#F5F1E6` | `#10181D` | Kanvas |
| `--surface` | `#FAF7EF` | `#18232A` | Kotak legenda (panel, toolbar, bilah atas) |
| `--code-bg` | `#FAF7EF` | `#141E24` | Area kode, sama dengan blok kode docs (`themes.mjs`) |
| `--ink` | `#15232B` | `#F7F3E8` | Teks kuat, garis kotak legenda |
| `--text` | `#2C3A41` | `#CFCBBE` | Teks |
| `--muted` | `#4F5A5E` | `#8E9893` | Teks redup |
| `--rule` | `#CFC6B0` | `#26333B` | Garis tipis pemisah |
| `--hover` | `#ECE5D3` | `#22303A` | Latar hover. Di docs gelap hover sama dengan warna kotak; di editor kotak legenda memakai warna itu, jadi hover perlu satu tingkat lebih terang (turunan tinta di atas kertas, bukan warna baru). |
| `--route` | `#B23A16` | `#F0997A` | Vermilion, lihat aturan di bawah |
| `--error` | `#9E1B3F` | `#FF9CB4` | Garis bawah error dan label "Error". **Warna baru**: error harus terbaca sebagai masalah, dan vermilion sudah berarti "yang sedang dilihat"; memakai vermilion untuk error akan membuat rute yang disorot terbaca sebagai kesalahan. Merah tua keunguan dipilih supaya tetap berbeda dari vermilion di kedua mode. |

**Vermilion hanya untuk "yang sedang dilihat"**: rute dan alur yang disorot, kotak `is-current` (elemen tempat kursor berada), garis bawah tab yang aktif di layar sempit, dan cincin fokus keyboard. Tombol level yang aktif tetap diisi tinta seperti di docs. Tidak untuk dekorasi, tombol utama, tautan, atau ikon.

**Error dan warning tidak dibedakan dengan warna saja.** Error: garis bawah bergelombang berwarna `--error`, label teks "Error". Warning: garis bawah putus-putus berwarna tinta redup, label teks "Peringatan". Di daftar masalah keduanya juga membawa kode (`E020`, `W001`).

Semua pasangan teks/latar dicek dengan skrip kontras (`antislop-human/contrast-check.py`). Rasio terendah untuk teks: 4.55:1 (`--muted` di atas `--hover` gelap). `--error` 7.31:1 (terang, di atas `--surface`) dan 8.13:1 (gelap). Warna token kode di atas `--code-bg` sama dengan blok kode docs, jadi rasionya sama (sudah lolos AA di docs).

## Tipografi

Sama dengan docs, lewat `@fontsource` (tidak ada request ke pihak ketiga):

| Peran | Font | Alasan |
|---|---|---|
| Teks UI | Source Sans 3 | Label peta; jelas di ukuran kecil. |
| Nama aplikasi | Source Serif 4 (600) | Judul peta cetak, sama dengan judul situs docs. |
| Kode, kode diagnostik | IBM Plex Mono | Sama dengan blok kode docs. |

## Kontrol

- Semua kontrol berlabel teks. Ikon hanya untuk `+`, `−`, dan tutup (`×`), masing-masing dengan `aria-label`. Tidak memakai pustaka ikon: ketiga glyph itu karakter teks biasa.
- Target sentuh minimal 44px. Fokus keyboard selalu terlihat (cincin vermilion 2px).
- Kotak di peta adalah tombol: tempat, wilayah, kartu, dan baris kartu bisa difokus dan diaktifkan dengan Enter/Spasi.

## Yang sengaja tidak dipakai

Kisi titik, gradien, glow, glassmorphism, bayangan lembut, animasi transisi, angka atau lencana status, ilustrasi, dan pustaka ikon.
