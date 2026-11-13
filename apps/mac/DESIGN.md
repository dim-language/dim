# DESIGN.md: app Mac dim

Arah visual untuk `apps/mac`. Turunan dari [`apps/docs/DESIGN.md`](../docs/DESIGN.md) dan [`apps/web-editor/DESIGN.md`](../web-editor/DESIGN.md): palet, bentuk kotak peta, dan aturan aksennya sama dengan editor web (gaya aplikasi macOS, bukan lagi "peta cetak" milik docs). File ini hanya mencatat keputusan yang khusus untuk app Mac.

## Design Read

Reading this as: penampil peta satu jendela untuk engineer yang menulis `.dim` di editor mereka sendiri, dengan tampilan yang sama dengan editor web: kanvas penuh, panel mengambang bersudut besar, tombol kapsul, font sistem.

## Keputusan

| Keputusan | Alasan |
|---|---|
| App ini penampil, bukan editor: buka satu file utama, peta ikut berubah saat file disimpan | Teks tetap sumber kebenaran, dan ditulis di editor yang sudah dipakai. Editor kode di dalam app menyusul setelah teks di gpui-ce stabil. |
| Kanvas peta memenuhi jendela; kotak legenda mengambang: alat di kiri atas, alur dan panah di kanan, status di kiri bawah | Sama dengan editor web: peta adalah satu-satunya titik fokus. Panel: permukaan solid bersudut 20px, garis rambut, bayangan lembut. Tanpa blur, karena gpui belum punya latar buram per elemen; warna tembus editor web dikomposisikan jadi warna solid di `theme.rs`. |
| Level Z1–Z4 dan ukuran tampilan berada di kotak yang sama tapi kelompok terpisah, masing-masing berlabel ("Level", "Ukuran") | Z1–Z4 mengubah isi peta, `−`/`+` hanya mengubah ukuran. Label dan garis pemisah menjaga keduanya tidak tertukar. |
| Tombol setinggi 28px, bukan 44px | 44px adalah ukuran target sentuh. App ini hanya dipakai dengan pointer dan keyboard; 28px adalah ukuran kontrol yang wajar di macOS. |
| Font sistem (San Francisco) dan Menlo | Sama dengan editor web, yang juga memakai font sistem. |
| Vermilion hanya untuk yang sedang dilihat: panah dan nomor langkah alur yang disorot, dan garis panah yang disematkan di daftar | Aturan yang sama dengan docs. Test jendela memeriksa bahwa tanpa sorotan tidak ada piksel vermilion. |
| Tombol yang sedang aktif (level, alur) berlatar abu dengan teks tebal | Keadaan aktif tidak memakai warna aksen, sama dengan segmen level di editor web. |
| Error dan warning diberi label teks ("Error", "Peringatan") dan kodenya | Tidak dibedakan dengan warna saja. |
| Tanpa file: hanya ajakan membuka file di tengah jendela | Kontrol peta tanpa peta tidak punya arti. |
| Tema mengikuti pengaturan sistem | Belum ada pemilih tema di app. |

## Yang belum ada

- Navigasi keyboard di dalam peta (membuka kotak dengan keyboard). Level, ukuran, geser, dan semua tombol panel sudah bisa dengan keyboard.
- Label aksesibilitas untuk VoiceOver di kanvas peta.
