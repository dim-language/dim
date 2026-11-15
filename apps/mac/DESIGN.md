# DESIGN.md: app Mac dim

Arah visual untuk `apps/mac`. Turunan dari [`apps/docs/DESIGN.md`](../docs/DESIGN.md) dan [`apps/web-editor/DESIGN.md`](../web-editor/DESIGN.md): palet, bentuk kotak peta, dan aturan aksennya sama dengan editor web (gaya aplikasi macOS, bukan lagi "peta cetak" milik docs). File ini hanya mencatat keputusan yang khusus untuk app Mac.

## Design Read

Reading this as: editor satu jendela untuk engineer yang menulis model `.dim`, dengan tampilan yang sama dengan editor web: kanvas penuh, panel kode di kiri, panel mengambang bersudut besar, tombol kapsul, font sistem.

## Keputusan

| Keputusan | Alasan |
|---|---|
| Panel kode di kiri, di bawah toolbar: satu tab per file proyek (file utama dan semua yang di-import), editor teks, daftar masalah, lalu baris simpan | Teks adalah sumber kebenaran, peta adalah tampilannya; keduanya terlihat bersamaan, sama dengan editor web. Editor teksnya elemen `text_area` dari `gpui_ce_elements`. |
| Peta mengikuti ketikan, bukan simpanan: compiler membaca teks di editor lebih dulu, baru disk | Umpan balik langsung. File baru ditulis ke disk saat `⌘S`; titik di tab dan di tombol tutup jendela menandai perubahan yang belum disimpan. |
| File yang berubah di disk dimuat ulang. Kalau file itu sedang punya ketikan belum disimpan, tidak ada yang ditimpa: daftar masalah menawarkan "Pakai versi disk" atau "Pertahankan ketikanku", dan `⌘S` melewati file itu sampai dipilih | App tetap bisa dipakai berdampingan dengan editor lain, dan tidak ada sisi yang hilang diam-diam. |
| Warna sintaks dan nomor baris digambar app sendiri di atas `text_area` yang teksnya transparan | `text_area` gpui-ce hanya bisa satu warna, dan menyimpan warna itu sampai isinya berubah. Dengan teks transparan ia tinggal mengurus kursor, pilihan, ketikan, dan gulir; teks yang terlihat digambar `paint_code` mengikuti posisi gulirnya. Warna token sama dengan `--code-*` editor web; error bergaris bawah gelombang, peringatan lurus. |
| Tab menyisipkan dua spasi; Esc keluar dari kolom teks tanpa memindahkan kursor | Dua spasi adalah indentasi contoh di docs. Esc bawaan `text_area` melompatkan kursor ke awal file. |
| File proyek dikelola dari baris tab: `+` menambah file (dibuat kosong dan di-import dari file utama), `⋯` membuka "Ganti nama…" dan "Pindahkan ke Tong Sampah…" | Aksi yang jarang dipakai tidak perlu baris permanen. Ganti nama dan hapus menyimpan semua perubahan dulu, lalu memperbaiki `import` di file lain. Hapus memakai Tong Sampah macOS (`NSFileManager`), jadi file di disk eksternal masuk Tong Sampah disk itu dan "Kembalikan" di Finder tetap bekerja. File utama tidak bisa dihapus. |
| Ganti nama dan hapus file bisa diurungkan: `⌘Z` saat fokus di peta, atau tombol "Urungkan" di kabar yang muncul setelahnya | Isi disk dan ketikan yang belum disimpan dicatat sebelum dan sesudah aksi. Urungkan mengembalikan keduanya (file dari Tong Sampah diambil kembali), dan menolak kalau file atau ketikan sudah berubah lagi sejak itu, supaya tidak ada yang tertimpa. |
| Peta bisa dipakai mengedit: klik kanan kotak membuka popover untuk menambah isi, "Ganti nama…", "Pindahkan…" (lalu klik tujuannya), "Tarik panah", dan "Hapus…"; tombol "+ Elemen" menambah di tingkat teratas; Option-seret juga membuat relasi. Panah yang disematkan di daftar menampilkan relasi aslinya, masing-masing dengan "Label…" dan "Hapus" | Semua edit lewat peta ditulis ke teks sumber sebagai ketikan biasa (belum disimpan), jadi teks tetap satu-satunya sumber kebenaran. `⌘Z` di peta mengurungkan edit itu, dan kabar di daftar masalah punya tombol "Urungkan". Elemen baru masuk ke file tempat induknya ditulis; relasi baru ke akhir file utama. Id dibuat dari nama ("Admin Panel" jadi `admin_panel`). Ganti nama hanya mengubah nama tampilan, id-nya tetap. |
| Pindah dan hapus ikut merapikan rujukan: panah, `step` flow, dan `extend` yang merujuk elemen itu ditulis ulang atau dibuang | Hasilnya dikompilasi dulu sebelum masuk ke editor. Kalau ada rujukan yang tidak bisa dirapikan otomatis, edit ditolak dengan pesan error-nya, bukan menghasilkan teks rusak. Path rujukan yang dipindah ditulis seperti biasa; kalau itu membuat rujukan menunjuk elemen lain, dipakai path absolut (`::a.b`). |
| Selama teks punya error, peta (versi valid terakhir) tetap bisa dipakai mengedit | Edit dihitung dari teks versi valid itu, lalu dipindah ke teks yang sedang diketik lewat diff per baris. Kalau baris yang perlu diubah sedang diedit, edit ditolak dan pengguna diminta memperbaiki error-nya dulu. Elemen yang ditambah di akhir file masuk sebelum ketikan yang rusak, bukan ke dalam blok yang belum ditutup. |
| Membuka file lain, membuat file baru, menutup jendela, dan keluar menanyakan dulu kalau ada perubahan belum disimpan | Tiga pilihan: simpan, jangan simpan, batal. |
| Klik satu masalah memindahkan kursor ke tempatnya, dan membuka file-nya kalau perlu | Daftar masalah adalah jalan tercepat ke baris yang salah. |
| Panel kode bisa disembunyikan (`⌘E` atau tombol "Kode"); peta mengambil ruangnya, dan masalah pindah ke kotak di kiri bawah | Saat hanya membaca peta, panel kode tidak perlu memakan sepertiga jendela. |
| Kanvas peta memenuhi jendela; kotak legenda mengambang: alat di kiri atas, alur dan panah di kanan, status di kiri bawah | Sama dengan editor web: peta adalah satu-satunya titik fokus. Panel: permukaan solid bersudut 20px, garis rambut, bayangan lembut. Tanpa blur, karena gpui belum punya latar buram per elemen; warna tembus editor web dikomposisikan jadi warna solid di `theme.rs`. |
| Level Z1–Z4 di toolbar atas, ukuran tampilan (`−`, persen, `+`, "Pas ke layar") di kapsul bawah, di tengah ruang peta yang bebas | Z1–Z4 mengubah isi peta, kapsul bawah hanya mengubah ukuran; letak yang berseberangan membuat keduanya tidak tertukar. Sama dengan editor web, dan toolbar jadi cukup pendek untuk memuat nama file di jendela 1280px. |
| Tombol setinggi 28px, bukan 44px | 44px adalah ukuran target sentuh. App ini hanya dipakai dengan pointer dan keyboard; 28px adalah ukuran kontrol yang wajar di macOS. |
| Font sistem (San Francisco) dan Menlo | Sama dengan editor web, yang juga memakai font sistem. |
| Vermilion hanya untuk yang sedang dilihat: panah dan nomor langkah alur yang disorot, garis panah yang disematkan di daftar, dan panah yang sedang ditarik. Pengecualian: rute di logo, dan `->` di teks kode | Aturan yang sama dengan docs dan editor web. Test jendela memeriksa bahwa tanpa sorotan tidak ada piksel vermilion di luar panel kode selain di logo. |
| Logo dim dan nama app di ujung kiri toolbar; ikon app dirakit dari `bundle/icon.svg` | Sama dengan kepala panel editor web. Logo digambar langsung di kanvas (`paint_logo`), ikon dibuat `bundle/make.sh` dengan `sips` dan `iconutil`. Ikon hanya ada di `dim.app`; `cargo run` tetap memakai ikon generik. |
| Tombol yang sedang aktif (level, alur) berlatar abu dengan teks tebal | Keadaan aktif tidak memakai warna aksen, sama dengan segmen level di editor web. |
| Error dan warning diberi label teks ("Error", "Peringatan") dan kodenya | Tidak dibedakan dengan warna saja. |
| Tanpa file: hanya ajakan membuka file atau membuat file baru di tengah jendela | Kontrol peta tanpa peta tidak punya arti. File baru diisi contoh kecil supaya petanya langsung muncul. |
| Tema mengikuti pengaturan sistem | Belum ada pemilih tema di app. |

## Yang belum ada

- Mengubah id elemen lewat peta (ganti nama hanya mengubah nama tampilan), dan memindah elemen dengan menyeret kotaknya.
- Menggabungkan dua versi per baris saat file berubah di disk; pilihannya baru seluruh versi disk atau seluruh ketikan.
- Sorotan baris kursor dan kurung berpasangan di editor kode.
- Navigasi keyboard di dalam peta (membuka kotak dengan keyboard). Level, ukuran, geser, dan semua tombol panel sudah bisa dengan keyboard.
- Label aksesibilitas untuk VoiceOver di kanvas peta.
