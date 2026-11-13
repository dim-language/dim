# DESIGN.md: editor web dim

Arah visual untuk `apps/web-editor`. Editor **tidak lagi** mengikuti bahasa visual "peta cetak" milik [`apps/docs/DESIGN.md`](../docs/DESIGN.md): tampilannya mengikuti aplikasi macOS. Yang masih sama dengan docs hanya logo dan vermilion sebagai warna aksen.

## Design Read

Alat kerja satu layar untuk engineer dan arsitek yang menulis model dim, dengan rasa aplikasi Mac: kanvas penuh, panel kaca yang mengambang, kontrol kapsul, font sistem. Tenang, karena dipakai berjam-jam; satu-satunya warna adalah aksen vermilion.

## Komposisi

| Keputusan | Alasan |
|---|---|
| Kanvas peta memenuhi jendela; panel kode di kiri dan panel Rincian di kanan mengambang di atasnya | Teks adalah sumber kebenaran, peta adalah tampilannya; keduanya harus terlihat bersamaan. Peta tetap terlihat menerus di balik panel. |
| Panel dan kapsul adalah kaca buram: latar tembus dengan blur, bayangan lembut, sudut 20px, tanpa garis tepi | Bahan yang sama dengan sidebar dan toolbar macOS. Kalau blur tidak tersedia atau pengguna meminta transparansi dikurangi, permukaannya jadi solid. |
| Level Z1–Z4 di kapsul atas, ukuran tampilan (`−`, persen, `+`, "Pas ke layar") di kapsul bawah, keduanya di sumbu tengah ruang kanvas yang bebas | Z1–Z4 mengubah isi peta, kapsul bawah hanya mengubah ukuran. Letak yang berseberangan membuat keduanya tidak tertukar, dan sumbu yang sama dengan peta membuat komposisinya simetris. |
| Panel Rincian punya tiga tab: Elemen, Alur, Panah | Tiga daftar bertumpuk membuat panel harus digulir; tab menampilkan satu hal sekaligus. Tab Alur hilang kalau model tidak punya alur. |
| Aksi aplikasi (menu "Lainnya" dan "Unduh") berada di kepala panel Rincian | Pola toolbar macOS: aksi penutup berada di atas inspector. Panel yang dilipat, atau belum ada peta, tinggal baris kepalanya, jadi aksi itu selalu terjangkau. |
| File: satu tab per file dalam satu baris yang bisa digulir; "File baru" tombol `+`; ganti nama, jadikan utama, dan hapus di menu `⋯`. Klik ganda pada tab juga mengganti nama | Aksi yang jarang dipakai tidak perlu baris permanen di atas kode. |
| File utama ditandai titik aksen; nama file yang tidak ter-import dicoret. Keduanya juga ditulis sebagai teks untuk pembaca layar dan tooltip, dan file yang tidak dimuat menampilkan catatan saat dibuka | Tanda tidak boleh bergantung pada warna saja. |
| Masalah jadi satu baris di bilah status ("Tidak ada masalah", "2 error, 1 peringatan"); daftarnya terbuka di atasnya selama ada isinya, dan bisa ditutup dari bilah itu | Saat tidak ada masalah, daftar kosong hanya memakan ruang kode. |
| Tanpa peta (memuat, dokumen kosong, error tanpa model valid): kapsul level dan tampilan disembunyikan, panel Rincian tinggal kepalanya, kanvas berisi satu kotak keterangan dengan langkah berikutnya | Kontrol peta tanpa peta tidak punya arti. |
| Layar sempit (< 768px): bilah atas berisi tab Kode/Peta dan aksi aplikasi; panel kode memenuhi layar; Rincian jadi lembar dari bawah | Di bawah 768px panel yang mengambang menutupi lebih dari separuh peta. |

## Grid

Satuan dasar 8px, setengah langkah 4px untuk jarak di dalam kontrol. Semua jarak memakai token di `tokens.css`; tidak ada angka lepas di `app.css`.

| Token | Nilai | Dipakai untuk |
|---|---|---|
| `--s1` … `--s6` | 4, 8, 12, 16, 24px | Jarak |
| `--gutter` | 12px | Panel ke tepi jendela, dan antar-permukaan |
| `--margin` | 16px | Satu margin isi untuk semua baris di dalam panel |
| `--ctl` | 28px (44px di layar sentuh) | Tinggi kontrol |
| `--bar` | 36px | Tinggi kapsul: kontrol + 2 × 4px |
| `--r-panel`, `--r-inner` | 20px, 8px | Sudut konsentris: sudut dalam = sudut panel − gutter |
| `--r-place` | 12px | Kartu di peta, menu |

Kedua panel berbagi garis yang sama, diukur dari atas jendela pada kontrol 28px:

- kontrol baris kepala di y 24–52, sejajar dengan kapsul level (titik tengah y 38);
- baris tab (tab file, tab Rincian) di y 60–88;
- garis pemisah di y 100, isi mulai di y 112.

Di dalam panel, semua baris mulai di margin 16px. Di panel kode, nomor baris rata kanan di x 40 dan kode mulai di x 48. Tombol ikon di ujung baris digeser supaya glyph-nya, bukan kotak hover-nya, yang jatuh di margin.

Tinggi baris teks kelipatan 4px: 11/16, 12/16, 12/20 (kode), 13/20, 15/20, 20/24.

Garis rambut digambar dengan `box-shadow: inset`, bukan `border`, supaya tidak menambah tinggi dan menggeser isi dari grid.

Kotak di peta juga di grid: semua ukuran layout di `packages/zoom-map` (dan padanannya `crates/dim-map`) kelipatan 8, dan "pas ke layar" membulatkan posisi peta ke piksel utuh. Pada skala selain 100% kotak tentu tidak lagi jatuh di grid layar.

Yang tidak ikut grid: lebar tombol dan tab (mengikuti teksnya).

## Warna

| Token | Terang | Gelap | Dipakai untuk |
|---|---|---|---|
| `--paper` | `#F2F2F4` | `#161618` | Kanvas |
| `--glass` | putih 74% | `#28282B` 76% | Panel dan kapsul, di atas blur |
| `--surface` | `#FFFFFF` | `#2A2A2D` | Dialog, tooltip, dan pengganti kaca tanpa blur |
| `--fill`, `--hover` | abu 12%, 20% | abu 24%, 36% | Latar hover, daftar berkelompok, tab terpilih |
| `--ink`, `--text` | `#1D1D1F` | `#F5F5F7` | Teks |
| `--muted` | `#5F5F66` | `#B4B4BB` | Teks redup |
| `--route` | `#A8380A` | `#FF8F6B` | Aksen vermilion |
| `--error` | `#B3261E` | `#FF9D94` | Garis bawah error dan label "error" |
| `--ok` | `#1F7A3D` | `#5FD083` | Ikon "tidak ada masalah" |

**Vermilion untuk "yang sedang dilihat" dan satu aksi utama**: rute dan alur yang disorot, cincin elemen terpilih di peta, titik file utama, sakelar yang menyala, cincin fokus keyboard, dan tombol "Unduh". Tidak untuk dekorasi.

**Error dan warning tidak dibedakan dengan warna saja.** Error: garis bawah bergelombang, label teks "Error". Warning: garis bawah putus-putus, label "Peringatan". Di daftar masalah keduanya juga membawa kode (`E020`, `W001`), dan ringkasan di bilah status berupa teks.

Semua pasangan teks/latar dihitung dengan rumus kontras WCAG, dengan kaca dikomposisikan di atas warna kanvas (isi peta di balik blur tidak ikut dihitung). Teks minimal 4.5:1; rasio terendah 4.51:1 (aksen di atas latar hover, gelap). Garis panah dan jalur sakelar minimal 3:1. Level aktif dan file yang tidak dimuat tidak ditandai dengan warna aksen atau peredupan, karena keduanya gagal 4.5:1: level aktif memakai segmen putih dan teks tebal, file yang tidak dimuat dicoret.

## Tipografi

Font sistem: San Francisco di macOS (`-apple-system`), dan `ui-monospace` (SF Mono) untuk kode. Tidak ada font yang dibundel; di sistem lain jatuh ke font sistem setempat.

## Peta

Posisi dan ukuran kotak dihitung `packages/zoom-map`. Membuka elemen yang membuat peta keluar dari ruang bebas kanvas memicu "pas ke layar"; selain itu pandangan hanya berubah karena pengguna. `app.css` hanya menimpa permukaannya untuk editor, jadi docs tidak berubah:

- tempat: kartu bersudut 12px dengan bayangan tipis, tanpa garis tepi;
- wilayah: bidang lembut bersudut 28px (sudut kartu 12px + padding wilayah 16px), tanpa garis putus-putus;
- kartu tipe (class, interface): sudut 8px, karena baris terakhirnya berjarak 8px dari bawah;
- elemen yang sedang dilihat: cincin aksen 2px dengan pendar lembut.

## Kontrol

- Tombol polos sampai di-hover; hanya aksi utama yang berisi warna.
- Ikon digambar sebagai SVG sebaris (tanpa pustaka ikon), dan setiap tombol ikon punya `aria-label` dan tooltip.
- Fokus keyboard selalu terlihat: garis aksen 2px. Di editor kode, baris kursor disorot selama editor memegang fokus.
- Kotak di peta adalah tombol: tempat, wilayah, kartu, dan baris kartu bisa difokus dan diaktifkan dengan Enter/Spasi.
- Menu memakai Popover API, bisa dijelajahi dengan tombol panah, dan menutup dengan Escape.

## Yang sengaja tidak dipakai

Animasi transisi, gradien, kisi titik di kanvas, lencana angka, ilustrasi, dan pustaka ikon.
