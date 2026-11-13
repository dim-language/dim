# DESIGN.md: app Mac dim

Arah visual untuk `apps/mac`. Turunan dari [`apps/docs/DESIGN.md`](../docs/DESIGN.md) dan [`apps/web-editor/DESIGN.md`](../web-editor/DESIGN.md): identitas "peta cetak" dan paletnya sama. File ini hanya mencatat keputusan yang khusus untuk app Mac.

## Design Read

Reading this as: penampil peta satu jendela untuk engineer yang menulis `.dim` di editor mereka sendiri, dalam bahasa visual **kartografi** yang sama dengan docs dan editor web, dial **ENERGY 2 / RHYTHM 1 / MOTION 1**.

## Keputusan

| Keputusan | Alasan |
|---|---|
| App ini penampil, bukan editor: buka satu file utama, peta ikut berubah saat file disimpan | Teks tetap sumber kebenaran, dan ditulis di editor yang sudah dipakai. Editor kode di dalam app menyusul setelah teks di gpui-ce stabil. |
| Kanvas peta memenuhi jendela; kotak legenda mengambang: alat di kiri atas, alur dan panah di kanan, status di kiri bawah | Sama dengan editor web: peta adalah satu-satunya titik fokus. Kotak legenda: permukaan solid, garis tinta 1,5px, radius 2px, tanpa bayangan atau blur. |
| Level Z1–Z4 dan ukuran tampilan berada di kotak yang sama tapi kelompok terpisah, masing-masing berlabel ("Level", "Ukuran") | Z1–Z4 mengubah isi peta, `−`/`+` hanya mengubah ukuran. Label dan garis pemisah menjaga keduanya tidak tertukar. |
| Tombol setinggi 28px, bukan 44px | 44px adalah ukuran target sentuh. App ini hanya dipakai dengan pointer dan keyboard; 28px adalah ukuran kontrol yang wajar di macOS. |
| Font sistem (San Francisco) dan Menlo, bukan Source Sans 3 dan IBM Plex Mono | Font identitas belum dibundel ke app. Ini penyimpangan sementara, bukan keputusan identitas. |
| Vermilion hanya untuk yang sedang dilihat: panah dan nomor langkah alur yang disorot, dan garis panah yang disematkan di daftar | Aturan yang sama dengan docs. Test jendela memeriksa bahwa tanpa sorotan tidak ada piksel vermilion. |
| Tombol yang sedang aktif (level, alur) dibalik: latar tinta, teks kertas | Keadaan aktif terbaca dari kontras, bukan dari warna aksen. |
| Error dan warning diberi label teks ("Error", "Peringatan") dan kodenya | Tidak dibedakan dengan warna saja. |
| Tanpa file: hanya ajakan membuka file di tengah jendela | Kontrol peta tanpa peta tidak punya arti. |
| Tema mengikuti pengaturan sistem | Belum ada pemilih tema di app. |

## Yang belum ada

- Navigasi keyboard di dalam peta (membuka kotak dengan keyboard). Level, ukuran, geser, dan semua tombol panel sudah bisa dengan keyboard.
- Label aksesibilitas untuk VoiceOver di kanvas peta.
