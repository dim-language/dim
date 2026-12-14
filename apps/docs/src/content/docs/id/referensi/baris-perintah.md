---
title: CLI dim
description: Periksa, ekspor, format, dan mulai proyek dim dari terminal dengan perintah dim.
---

Perintah `dim` menjalankan compiler yang sama dengan [SDK TypeScript](/id/referensi/cli/), dari terminal atau CI. Perintah ini membaca `dim.config` dari folder file utama, mengikuti `import` dan `amends`, dan mencetak diagnostik dengan format yang sama seperti di halaman-halaman ini.

## Instalasi

Dari folder utama repositori dim, gunakan toolchain Rust proyek untuk memasang CLI.

```sh
cargo install --locked --path apps/cli
```

Tanpa CLI, script `check.mjs` dari [tutorial](/id/mulai/) memberi hasil yang sama lewat SDK.

## dim init

```sh
dim init [<folder>]
```

Membuat `dim.config` awal di folder itu (default-nya folder sekarang), berisi style untuk setiap peran container:

```dim
// dim.config
dim "0.6";

style role app { icon browser; background blue; }
style role service { icon server; background accent; }
style role database { icon database; background neutral; }
style role queue { icon queue; background purple; }
style role storage { icon storage; background orange; }
style role cache { icon cache; background teal; }
```

`dim.config` yang sudah ada tidak pernah ditimpa: `dim init` berhenti dengan error. Tambahkan deklarasi `tech`, `tag`, `scope`, dan `root` sesuai kebutuhan model. Lihat [Siapkan dim.config](/id/menulis/konfigurasi/).

File `main.dim` yang belum ada akan dibuat dengan contoh yang langsung bisa dibuka. File yang sudah ada tetap utuh.

## dim check

```sh
dim check <file.dim> [--verbose] [--sources] [--root <id>=<folder>]...
```

Memvalidasi proyek yang dimulai dari `<file.dim>`. Model yang valid tidak mencetak apa pun. Setiap masalah adalah error dengan kode, file, baris, dan kolom. Ini hasil mengganti ke `op read` di [Hubungkan dua elemen](/id/menulis/relasi/#cek-hasilnya):

```text
error[E406]: `read` only pulls
  --> main.dim:19:56
   |
19 |     saveOrder: orders -> db "INSERT orders" { op read; data push orders.order; }
   |                                                        ^^^^^^^^^^^^^^^^^^^^^^^

failed: 1 error
```

- `-v` atau `--verbose` menampilkan jumlah elemen, relasi, flow, dan waktu pemeriksaan ke stderr saat berhasil.
- `--sources` juga memeriksa setiap `source` terhadap checkout lokal root-nya: path-nya harus ada, dan `line` harus berada di dalam file.
- `--root <id>=<folder>` menyebut checkout satu root dan memerlukan `--sources`. Tanpa opsi ini, `dim check` memakai repositori git yang memuat file utama kalau salah satu remote-nya cocok dengan `repo` milik root. Root tanpa checkout adalah error.

## dim parse

```sh
dim parse <file.dim> [--compact] [--spans]
```

Mencetak model hasil compile sebagai JSON ke stdout, dengan [format output](/id/referensi/spesifikasi/output/). `--compact` mencetaknya dalam satu baris. `--spans` menambahkan lokasi source setiap elemen, relasi, dan flow. Model yang punya error hanya mencetak diagnostiknya.

## dim fmt

```sh
dim fmt [<path>...] [--check | --write]
```

Memformat file ke [bentuk kanonik](/id/referensi/spesifikasi/bentuk-kanonik/).

- Untuk satu file tanpa opsi, file yang sudah diformat dicetak ke stdout.
- Untuk folder (default-nya folder sekarang) atau beberapa file, tambahkan `--check` atau `--write`. Semua file `.dim` dan `dim.config` di bawah folder itu ikut, kecuali file dan folder tersembunyi.
- `--check` menyebut setiap file yang belum berbentuk kanonik. `--write` menulis ulang file-file itu.

Di CI, jalankan `dim check main.dim` dan `dim fmt --check` bersama-sama.

## Peta dan review

```sh
dim dev main.dim
dim render main.dim -o map.html
dim diff --base HEAD main.dim
dim diff main.dim to-be.dim
dim lint main.dim --strict
```

`dim dev` membuka layanan lokal di 127.0.0.1 dan memuat ulang setelah file disimpan. Tanpa argumen, perintah ini memakai `main.dim`. Pilih port dengan `--port`. `dim render` membuat peta HTML interaktif yang bisa dibuka offline. Keduanya mendukung `--view <id>`.

`dim diff` membandingkan dua model hasil kompilasi. Dengan `--base`, konfigurasi dan import lama dibaca dari commit Git tanpa mengubah checkout. Perbedaan yang ditemukan tetap menghasilkan kode keluar 0.

`dim lint` memeriksa kualitas model. Opsi `--strict` menghasilkan kode keluar 1 bila ada peringatan aktif. Lihat [aturan, tampilan dan pengaturan lint](/id/referensi/spesifikasi/arsitektur/).

## Exit code

| Kode | Arti |
|---|---|
| `0` | berhasil |
| `1` | model punya error, ada file yang belum diformat, atau `dim init` menemukan `dim.config` yang sudah ada |
| `2` | pemakaian salah, atau file yang tidak bisa dibaca atau ditulis |

Diagnostik ditulis ke stderr, sedangkan output `dim parse` dan `dim fmt` ke stdout.
