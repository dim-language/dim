# Audit Dim, 22 November 2026

## Prioritas berdasarkan bukti

| Urutan | Skenario dan bukti | Keputusan, risiko, dan verifikasi |
|---|---|---|
| 1 · Editor | Saat edit atau zoom, `view::render` memindai teks dari awal file dua kali per kotak untuk menghitung posisi UTF-16. Biaya zoom paling terlihat pada file panjang dengan banyak elemen terbuka. | Indeks awal baris per file sekali per render. Tes membandingkan posisi dengan implementasi lama pada CRLF, karakter non-BMP, file kosong, dan posisi di luar teks. Suite web dan macOS memeriksa pemilihan elemen, navigasi ke kode, dan peta terakhir saat teks invalid. |
| 2 · Rust SDK dan fixture docs | Commit docs `a0f72c8` menambahkan `record_refund`, memberi nama `select_order`, dan menggeser deklarasi Postgres ke baris 137. Dua tes proyeksi SDK dan satu tes editor masih menyimpan hasil fixture lama. | Perbarui ekspektasi sumber, payload, jumlah relasi, dan baris. Tetap periksa urutan langkah checkout dan nomor baris persis. Jalankan ketiga tes lintas repo ketika contoh toko berubah. |
| 3 · CLI | Manifest CLI publik mewarisi metadata dan dependency Rust dari workspace privat. Clone mandiri belum cukup untuk membangun CLI. | Prasyarat tercantum di README CLI. Jika distribusi mandiri menjadi target, putuskan apakah konsumen perlu membangun dari source atau cukup mengunduh binary. Uji instalasi dari lingkungan kosong serta `check`, `parse`, dan `fmt` sebelum merilis jalur baru. |
| 4 · Editor | Query `project` memanggil `view::used_files`, yang mengompilasi ulang teks tersimpan. Query `compile` memelihara snapshot terpisah yang juga dapat mencakup ketikan sementara. | Ukur frekuensi query saat ganti file dan undo sebelum membagi cache. Pengujian harus mencakup file tak terpakai, perubahan entry dan import, serta teks invalid. |
| 5 · WASM, SDK TypeScript, dan docs | `WebMap::at_zoom` dan `WebMap::view` membangun indeks pohon masing-masing. Controller TypeScript meminta view saat perubahan zoom mengubah elemen terbuka. Docs memakai controller yang sama melalui `mountAll`. | Pada dua model di bawah, satu klik zoom hangat memakan sekitar 0,2 ms di handler. Tunda cache lintas panggilan sampai profil interaksi menunjukkan biaya yang berarti. Tes SDK mencakup perubahan zoom, alur, pin, dan penggantian model. |

## Pengukuran lokal

Fixture kecil memakai tiga file dari `docs/examples/shop/main.dim` (8.984 byte, 34 elemen, 22 relasi). Fixture besar menambahkan 256 deklarasi top-level `person person_N;` di akhir `shop.dim` (13.738 byte, 290 elemen, 22 relasi). Angka berlaku untuk model dengan banyak elemen dan jumlah relasi yang sama. Baseline source repo induk adalah `5278816`, Rust 1.99.1 dan Exact `87e54be`.

| Median dalam ms | Toko | Toko + 256 |
|---|---:|---:|
| CLI release, proses baru hingga `dim check` selesai | 2,32 | 2,49 |
| Editor Rust debug, edit + highlight, sebelum → sesudah | 3,08 → 2,33 | 33,77 → 6,07 |
| Editor Rust debug, zoom dengan teks sama, sebelum → sesudah | 1,01 → 0,49 | 30,55 → 1,82 |
| Editor web sesudah perubahan, input sampai kotak baru muncul di DOM | 21,92 | 103,01 |
| Docs, navigasi sampai viewport peta memiliki `data-ready` | 44,5 | 52,7 |
| Docs, bagian inisialisasi WASM melalui `instantiateStreaming` | 1,5 | 1,5 |
| Docs, handler klik zoom sesudah peta siap | 0,2 | 0,2 |

- CLI dan editor Rust memakai 31 sampel setelah satu pemanasan. CLI mengukur proses dengan cache filesystem hangat. Tes editor mengganti whitespace setiap edit agar cache parse terlewati, lalu bergantian antara zoom 0,8 dan 1,0 dengan teks tetap. Ulangi dari `apps/editor` menggunakan `cargo test --manifest-path data/Cargo.toml --test speed -- --nocapture`.
- Editor web memakai build Exact lokal di Chromium Headless Shell, viewport 1440 × 1000. Sebelas sampel setelah satu pemanasan mengganti nama satu elemen penanda dalam input dan menunggu kotak dengan ID baru melalui MutationObserver. Angka ini mencakup pembaruan DOM sampai sebelum paint.
- Docs memakai HTML beranda Astro dan bundle SDK 0.2.0 dari build lokal di Edge headless. Harness memberikan JSON masing-masing fixture ke elemen data peta. Sebelas konteks browser baru setelah satu pemanasan mengukur kesiapan dari awal navigasi dan satu klik hangat yang mengubah persentase zoom. Aset dilayani lokal, dan waktu inisialisasi WASM tercakup dalam waktu navigasi. Durasi handler berakhir sebelum paint.
