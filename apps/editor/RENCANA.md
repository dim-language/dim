# Rencana: editor dim di Exact

`apps/editor` adalah satu app Exact untuk web dan macOS. App ini sudah menggantikan app Mac lama (gpui-ce, sudah dihapus), dan akan menggantikan `apps/web-editor` (Vite + CodeMirror). Editor web lama dihapus setelah semua yang ia bisa sudah ada di sini. Tampilannya mengikuti [mockup](https://claude.ai/artifact/8ejh7dFzPrtjwtjUmp7deu): panel kiri berlabuh (`Kode | Struktur`), kanvas berkisi titik, kartu dua lapis, dan inspector putih di kanan. Hasil dan temuan spike ada di [SPIKE.md](SPIKE.md).

## Sudah ada (dari spike)

- `dim` dan `dim-map` sebagai data Rust: wasm di web, native di Mac.
- Panel kode: textarea dengan warna sintaks dan penanda error lewat `decorations`, plus nomor baris.
- Peta yang di-zoom seperti peta: posisi kotak tetap, dan detail muncul makin dalam saat di-zoom. Tidak ada Z1–Z4.
- Sorotan alur, klik kanan "Tampilkan di kode", dobel klik untuk zoom ke kotak, dan panel Rincian sederhana.
- Peta valid terakhir tetap tampil selama teks punya error.

## Tahap 1: proyek dan file (selesai)

Proyek adalah satu folder berisi file `.dim`. Ada tiga jenis (`data/src/project.rs`):

- **Proyek lokal**: folder `app:/data/proyek` di storage app. Isinya contoh shop saat pertama kali dibuka, dan setiap ketikan langsung ditulis, jadi tidak ada tombol Simpan. Web memakai ini.
- **Folder**: folder yang dipilih pengguna (`doc:`). Ketikan disimpan dengan ⌘S.
- **Satu file**: file yang dibuka sendirian, misalnya dari Finder. Handle-nya tidak menjangkau file di sebelahnya, jadi app menawarkan "Buka folder…".

Yang sudah jalan:

- [x] Buka folder dengan ⌘O (picker folder Exact). Di web, picker ini hanya ada di Chromium. Folder terakhir dibuka lagi saat app dijalankan (`persist` + `doc.keep`).
- [x] ⌘S menyimpan dengan `expect` (ditolak kalau file berubah di disk sejak dibaca). Tab yang belum disimpan diberi "•", dan tombol tutup jendela diberi titik (`head edited`). Menutup jendela, keluar, atau membuka proyek lain menanyakan dulu lewat NSAlert asli di Mac.
- [x] Perubahan dari program lain muncul sekitar 2 detik kemudian (dicek dengan tangan di Mac). Kalau file itu punya ketikan yang belum disimpan, app menawarkan "Pakai versi disk" atau "Pertahankan ketikanku".
- [x] Tab file: `+` untuk file baru (otomatis di-import dari file utama), dan `⋯` untuk Ganti nama… (memperbaiki `import`/`amends` di file lain), Jadikan utama, Unduh, dan Hapus… (baris import-nya ikut dibuang). Ganti nama dan hapus bisa diurungkan.
- [x] File yang tidak di-import dicoret, dan file utama diberi titik merah. `to-be.dim` ikut dimuat.

Yang belum:

- [ ] Hapus memakai `fs.rm`, bukan Tong Sampah, karena Exact belum punya Tong Sampah. Urungkan hanya bisa selama app masih terbuka.
- [ ] File utama yang dipilih belum diingat setelah app ditutup; defaultnya `main.dim`.
- [ ] Hanya file `.dim` langsung di dalam folder yang terbaca; subfolder belum.
- [ ] Dicek lewat tes dan agent, belum dengan tangan: membuka file dari Finder atau Open Recent, membuka ulang folder terakhir setelah relaunch, dan izin akses di web yang ditolak setelah reload (sekarang jatuh ke proyek lokal dengan pesan).

## Tahap 2: tampilan baru (selesai)

Tampilannya mengikuti mockup. Satu bilah di atas selebar jendela: logo di atas panel kiri, lalu letak yang sedang dilihat (`Proyek › Online Shop › API`), Simpan, dan menu `⋯` (Buka folder…, Buka proyek lokal). Rincian panel samping dihitung di `data/src/inspect.rs`.

- [x] Panel kiri berlabuh dengan `Kode | Struktur` (segmented control asli di Mac). Struktur berisi pohon elemen, terbuka sampai level container, dengan kolom cari dan daftar alur. Memilih elemen di pohon menggeser peta ke elemen itu, dan memperbesar peta kalau elemennya masih tertutup.
- [x] Rincian di kanan menampilkan yang dipilih, seperti di mockup (bukan tab):
  - **Elemen**: Id, Jenis, Tech, "Ditulis di" (membuka kodenya), Deskripsi, Isi, Relasi yang keluar-masuk (disebut di level elemen itu), dan Alur yang melewatinya.
  - **Alur**: langkah-langkahnya dan switch "Sorot di peta".
  - **Panah**: klik label panah di peta untuk melihat relasi asli yang digabung panah itu.
- [x] Bilah status ("Tidak ada masalah", "1 error, 2 peringatan"). Kliknya membuka daftar masalah, dan klik satu masalah membuka file-nya di tempat masalah itu.
- [x] Warna teks, garis, dan isian pakai role platform. Warna khas dim (peta, kartu, oranye-merah penanda, logo) jadi token di `app.forma`, dan warna kode pakai pasangan `light-dark()`. Mode gelap jalan di web dan Mac, dan peringatan warna dari compiler hilang.
- [x] Panel kiri bisa disembunyikan dengan ⌃⌘S (shortcut sidebar di macOS; ⌘E sudah dipakai "Use Selection for Find").
- [x] Web di bawah 768px: tab Kode/Struktur/Peta, dan Rincian jadi lembar dari bawah. Memilih elemen di Struktur pindah ke Peta.
- [x] Logo di bilah atas, dan ikon app (`assets/icon.png`, `assets/icon.svg`). Ikon di dalam app memakai SF Symbols di Mac dan `assets/icons/*.svg` di web. SVG-nya dibuat oleh `scripts/icons.py`, karena web hanya mewarnai ikon yang berupa path terisi.

Yang belum:

- [ ] Belum dicek dengan tangan di Mac: ⌃⌘S muncul di menu View, dan tab Kode/Struktur di menu Go. Agent tidak bisa mengeceknya, karena menu bar hanya memuat item dari jendela yang sedang aktif.
- [ ] Di layar sempit, peta memusatkan elemen di seluruh area peta, jadi sebagian elemennya tertutup lembar Rincian.
- [ ] Titik-titik kanvas hanya ada di area isi peta. Kalau peta digeser melewati tepinya, latarnya polos.
- [ ] Label kotak region bisa tertutup label panah (misalnya `API` di bawah `POST /checkout`). Ini masuk Tahap 5.

## Tahap 3: edit lewat peta (selesai)

Logika edit lewat peta ada di `crates/dim-edit`, diambil dari app Mac lama. Setiap edit dihitung dari teks versi valid terakhir, diperiksa compiler, lalu ditulis ke teks seperti ketikan biasa. Di proyek lokal langsung tersimpan; di folder menunggu ⌘S.

- [x] Klik kanan kotak (atau `⋯` di Rincian): Tampilkan di kode, Tambah isi…, Ganti nama…, Pindahkan…, Tarik panah…, Hapus…. Tombol "+ Elemen" di peta menambah sistem atau orang di tingkat teratas.
- [x] Pindahkan dan Tarik panah menunggu tujuan, yang dipilih di peta atau di pohon Struktur. Ada bannernya di atas peta, dan bisa dibatalkan dengan Esc.
- [x] Pindah dan hapus ikut merapikan rujukan (panah, `step` flow, `extend`). Edit yang hasilnya error atau yang rujukannya tidak bisa dirapikan ditolak, dan alasannya tampil di atas peta.
- [x] Panah di Rincian Panah bisa diganti labelnya atau dihapus.
- [x] Urungkan dan Ulangi di pojok kiri atas peta, juga ⌘Z dan ⇧⌘Z selama kursor tidak di editor kode (di sana ⌘Z milik teks). Urungkan berlaku juga untuk ganti nama dan hapus file. Urungkan ditolak kalau file itu sudah diketik lagi sejak edit tersebut.
- [x] Edit tetap jalan selama teks punya error: dihitung dari teks valid terakhir, lalu dipindah ke teks yang sedang diketik, selama bagian yang diubah tidak sedang diedit.

Yang belum:

- [ ] Option-seret dari satu kotak ke kotak lain untuk membuat panah. Sekarang lewat menu Tarik panah… lalu klik tujuan.
- [ ] Pesan penolakan memakai nama jenis dari bahasa dim, misalnya "container di dalam person".

## Tahap 4: editor kode (selesai, kecuali dua hal dari Exact)

- [x] Baris kursor disorot dan nomornya digelapkan. Saat editor tidak fokus, yang disorot baris elemen yang dipilih di peta (kalau ditulis di file yang terbuka), seperti di mockup.
- [x] Kurung di samping kursor dan pasangannya ditandai. Kurung di dalam string dan komentar tidak dihitung (`view::caret`).
- [x] Tab menyisipkan dua spasi. Shift-Tab tetap pindah ke kontrol sebelumnya, dan Esc keluar dari editor tanpa memindahkan kursor. Memilih sesuatu di peta juga melepas fokus dari editor, supaya ⌘Z kembali milik peta (di Mac, klik tidak memindahkan fokus).
- [x] Warna untuk sintaks HTTP v0.4: atribut endpoint dan scope, `endpoint`, method HTTP, skema auth, dan angka. Daftarnya diambil dari `dim::http`.
- [x] Panel kode satu scroller untuk dua arah: textarea setinggi semua barisnya dan selebar baris terpanjang, jadi tidak pernah membungkus baris. Di web, mengetik di ujung baris panjang ikut menggeser panel.

Yang belum, karena Exact:

- [ ] Di Mac, menggulir dengan trackpad atau wheel **di atas teks** tidak menggeser panel kode, vertikal maupun horizontal; dari kolom nomor baris bisa. Scroll view textarea Exact (`TextAreaScroll`) menelan event yang tidak bisa ia pakai, sedangkan `scroll` biasa meneruskannya. Sudah dicatat di feedback Exact (belum dikirim). Kalau Exact memperbaikinya, panel ini langsung ikut.
- [ ] Garis gelombang untuk error. Exact belum mendukung `wavy`.

## Tahap 5: peta

- [ ] Layout `dim-map`: panah siku, dan pill yang tidak bertumpuk.
- [ ] Kotak bisa difokus dan dibuka dengan keyboard, plus label untuk VoiceOver dan pembaca layar.
- [ ] Cek dengan tangan: menu klik kanan native (NSMenu) di Mac.

## Tahap 6: pindah

- [ ] Bundle `dim.app` dan build web statis dari app ini.
- [x] Hapus app Mac lama (`apps/mac`).
- [ ] Hapus `apps/web-editor` dan `crates/dim-wasm` (docs tidak memakainya). `packages/zoom-map` tetap ada karena dipakai docs.
- [ ] Perbarui README dan tautan dari docs.
