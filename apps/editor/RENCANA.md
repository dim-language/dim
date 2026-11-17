# Rencana: editor dim di Exact

`apps/editor` adalah satu app Exact untuk web dan macOS. App ini akan menggantikan `apps/web-editor` (Vite + CodeMirror) dan `apps/mac` (gpui-ce). Kedua app lama dihapus setelah semua yang mereka bisa sudah ada di sini. Tampilannya mengikuti [mockup](https://claude.ai/artifact/8ejh7dFzPrtjwtjUmp7deu): panel kiri berlabuh (`Kode | Struktur`), kanvas berkisi titik, kartu dua lapis, dan inspector putih di kanan. Hasil dan temuan spike ada di [SPIKE.md](SPIKE.md).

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

## Tahap 2: tampilan baru

- [ ] Panel kiri berlabuh dengan segmented `Kode | Struktur`. Struktur berisi pohon elemen yang bisa diklik.
- [ ] Inspector putih di kanan dengan tab Elemen, Alur, dan Panah. Panah yang disematkan menampilkan relasi aslinya.
- [ ] Daftar masalah dan bilah status ("Tidak ada masalah", "2 error, 1 peringatan"). Klik satu masalah memindahkan kursor ke tempatnya dan membuka file-nya.
- [ ] Warna lewat `app.forma` dan role, bukan hex, supaya mode gelap ikut. Ini juga menghapus 24 peringatan compiler.
- [ ] Panel kode bisa disembunyikan (⌘E).
- [ ] Web di layar sempit (< 768px): tab Kode/Peta, dan Rincian jadi lembar dari bawah.
- [ ] Logo dan ikon app.

## Tahap 3: edit lewat peta (dari app Mac)

- [ ] Pindahkan logika edit `apps/mac/src/edit.rs` ke crate bersama (misalnya `crates/dim-edit`) supaya bisa dipakai data Rust editor ini.
- [ ] Klik kanan kotak: tambah isi, Ganti nama…, Pindahkan… (lalu klik tujuan), Tarik panah, Hapus…. Juga tombol "+ Elemen", dan Option-seret untuk membuat relasi.
- [ ] Pindah dan hapus ikut merapikan rujukan (panah, `step` flow, `extend`). Edit yang tidak bisa dirapikan ditolak.
- [ ] Edit ditulis ke teks sebagai ketikan biasa, bisa diurungkan dengan ⌘Z di peta atau tombol "Urungkan".
- [ ] Edit tetap bisa jalan selama teks punya error (dihitung dari teks valid terakhir).

## Tahap 4: editor kode

- [ ] Sorot baris kursor dan kurung berpasangan, lewat `decorations` dan event perubahan seleksi.
- [ ] Tab menyisipkan dua spasi, dan Esc keluar dari editor tanpa memindahkan kursor.
- [ ] Scroll horizontal untuk baris panjang di Mac.
- [ ] Warna untuk sintaks HTTP v0.4 (`crates/dim/src/http.rs`).
- [ ] Garis gelombang untuk error. Belum bisa: Exact belum mendukung `wavy`.

## Tahap 5: peta

- [ ] Layout `dim-map`: panah siku, dan pill yang tidak bertumpuk.
- [ ] Kotak bisa difokus dan dibuka dengan keyboard, plus label untuk VoiceOver dan pembaca layar.
- [ ] Cek dengan tangan: menu klik kanan native (NSMenu) di Mac.

## Tahap 6: pindah

- [ ] Bundle `dim.app` dan build web statis dari app ini.
- [ ] Hapus `apps/web-editor`, `apps/mac`, dan `crates/dim-wasm` (docs tidak memakainya). `packages/zoom-map` tetap ada karena dipakai docs.
- [ ] Perbarui README dan tautan dari docs.
