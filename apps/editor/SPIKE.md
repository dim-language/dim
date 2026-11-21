# Spike: editor dim di Exact (16 Nov 2026)

Catatan spike yang dibuat di luar repo (`~/src/dim-exact-spike`) sebelum app ini dipindah ke `apps/editor`. Exact commit 87e54bef. Waktu itu dim diambil dari snapshot commit 890ab49, dengan `serde_json` dilonggarkan ke 1.0.151 karena lock Exact mengunci versi itu. Sekarang app ini memakai `crates/dim` dari repo, dan `bun exact.mjs lock` menyimpan `Cargo.lock` sendiri, jadi dim tidak perlu diubah.

## Isi

- `data/src/view.rs` memanggil `dim::compile_with`, lalu `project_map` dan `ZoomLayout` dari `dim::map` (dulu crate `dim-map`). Hasilnya kotak, panah (SVG path dan kepala panah), nomor langkah alur, diagnostik dengan offset UTF-16, dan span warna sintaks (kategorinya sama dengan mode CodeMirror di editor web).
- `data/src/lib.rs` adalah DataSource Exact dengan source `fileNames`, `fileText`, `putFile`, `compile` dan `highlight`. Selama teks punya error, peta valid terakhir tetap ditampilkan.
- `app.contract` (±280 baris) memuat panel kode (textarea + `decorations` + kolom nomor baris), peta di dalam `scroll` yang bisa di-zoom (detail ikut zoom, tanpa Z1–Z4), sorotan alur, klik kanan (`contextPopover`) dengan "Tampilkan di kode", dan panel Rincian.
- `app.test.contract` berisi 4 tes (termasuk zoom out → hanya sistem, zoom in → sampai kode). Keempatnya lolos di web dan macOS dengan file tes yang sama.
- `data/tests/speed.rs` mengukur satu ketikan (compile + peta + warna): 0,2 ms di Z2/Z3 dan 0,3 ms di Z4, native, release.

## Kriteria

| Kriteria | Hasil |
|---|---|
| `dim` dan `dim-map` sebagai data source Rust di web dan Mac | Lulus. Crate yang sama jalan sebagai wasm di web dan native di Mac; app Mac tidak memuat mesin JavaScript. |
| Peta bisa di-zoom dan digeser, plus klik kanan di kotak | Lulus di web dan Mac. Pinch di trackpad Mac sudah dicoba dengan tangan: detail muncul selama gerakan. Menu klik kanan di Mac (NSMenu menurut dokumen Exact) tesnya lolos, tapi belum dilihat langsung. |
| Textarea dengan warna sintaks dan penanda error | Jalan di dua platform, dengan batasan di bawah. |

## Yang ketemu

- Garis gelombang ditolak compiler (`wavy` tidak didukung). Error diberi warna, latar merah tipis, dan garis bawah lurus.
- Di Mac, textarea native mengabaikan `white-space: pre` dan melipat baris panjang, sehingga nomor baris jadi tidak sejajar. Solusinya: lebar textarea diatur ke baris terpanjang (`cols` dari Rust). Scroll horizontal belum dicoba.
- Spellcheck mati lewat `spellcheck=false autocorrect=false`. Atribut ini tidak ada di kartu `vocab`, ketemunya dari tes compiler.
- Belum ada bracket matching, sorot baris aktif, atau indentasi otomatis. Dua yang pertama kemungkinan bisa dibuat lewat `decorations` plus `selectionchange`.
- Exact mengunci versi crate. dim harus mengikuti lock Exact, atau lock Exact yang diperbarui.
- Compiler memberi 24 peringatan warna: hex tidak ikut mode gelap, dan Exact minta role atau token `app.forma`.
- Kontrol jadi milik platform. Di Mac, tab file berubah jadi segmented control AppKit dan tombol zoom jadi tombol native. Di web, tombol alur tampil bergaris.
- Waktu build: build Mac pertama 3 menit, build Mac berikutnya beberapa detik, build web untuk agent sekitar 1 menit.
- Layout peta masih layout `dim-map` yang sekarang (susun vertikal, panah kurva, pill kadang bertumpuk). Ini pekerjaan `dim::map`, bukan batasan Exact.

## Zoom seperti peta (tanpa Z1–Z4)

- Layout dihitung sekali dengan semua elemen terbuka (`layout()` dengan `expanded_for_level(4)`), jadi posisi kotak tidak pernah berubah. Zoom hanya menentukan seberapa banyak yang tampil.
- Elemen terbuka kalau tiap anaknya dapat ≥ 22.400 px² di layar dan anak terkecilnya ≥ 72 px lebar. Elemen menutup lagi di 85% batas itu (histeresis). Aturan "anak terkecil cukup besar" saja tidak bisa dipakai: kotak paling dalam selalu 168×64, jadi semua level akan terbuka bersamaan di zoom ~100%.
- Contoh shop: 38% → 3 sistem; 45% → container dan komponen API; 70% → komponen dan kartu kode; 100–130% → kelas terbuka sampai field/method, dan panah ikut menempel ke method.
- Label, pill, dan kepala panah tetap seukuran layar: ukurannya ditulis dalam satuan peta (`13 / zoom`), garis panah pakai `vector-effect="non-scaling-stroke"`. Versi pertama memakai `scale=(1/zoom)`; di web tajam, tapi di Mac buram karena AppKit membesarkan bitmap-nya. Jangan pakai `scale` untuk teks.
- Kotak yang terlalu kecil di layar (tinggi < 40 px atau lebar < 112 px) digambar sebagai label kompak, supaya namanya tidak terpotong.
- Pinch di Mac mengubah `zoom`, dan levelnya ikut berubah. Ini berlaku di tes (`tap map-scroll pinch`) dan di trackpad sungguhan. Di trackpad, detail muncul selama gerakan, tidak menunggu jari dilepas.

## Menjalankan

Lihat bagian Task di README repo (`moon run editor:dev`, `editor:mac`, `editor:test-web`, `editor:test-mac`).
