---
title: CLI
description: Perintah dim parse dan dim check, output, dan exit code.
---

CLI `dim` membaca satu file `.dim` beserta semua file yang di-`import` atau di-`amends`, menjalankan semua validasi di [spesifikasi](/referensi/spesifikasi/), lalu menulis model JSON atau hanya laporan validasi.

## Pasang

CLI `dim` ditulis di Rust. Dengan [Rust](https://rustup.rs) terpasang:

```bash
cargo install --git https://github.com/a-man-called-q/dim dim-cli
```

Perintah ini memasang binary `dim` ke `~/.cargo/bin`.

## Perintah

| Perintah | Output |
|---|---|
| `dim parse <file.dim>` | model JSON (pretty-printed) ke stdout |
| `dim parse <file.dim> --compact` | model JSON dalam satu baris |
| `dim check <file.dim>` | hanya validasi; ringkasan `ok: 3 file, 31 elemen, 15 relasi, 1 flow` ke stderr |
| `dim help` | ringkasan pemakaian |

Diagnostik (error dan warning) selalu ditulis ke **stderr**, jadi stdout `dim parse` aman untuk di-pipe:

```bash
dim parse examples/shop/main.dim --compact > shop.json
```

Path di `import` dan `amends` dibaca relatif terhadap file yang menulisnya. `span.file` di output dan nama file di diagnostik relatif terhadap folder file utama, mis. `shop.dim`, bukan `examples/shop/shop.dim`.

## Exit code

| Kode | Arti |
|---|---|
| `0` | valid; warning boleh ada |
| `1` | ada minimal satu error. Untuk error biasa tidak ada JSON yang ditulis. Kalau semua errornya pelanggaran [rule](/konsep/rule/) (`E071`–`E074`), modelnya tetap valid, jadi `dim parse` tetap menulis JSON |
| `2` | salah pemakaian, atau file utama tidak bisa dibaca |

File yang di-import tapi tidak bisa dibaca dilaporkan sebagai error `E040` (exit code `1`), lengkap dengan lokasi `import`-nya.

Untuk mengecek rule arsitektur, jalankan CLI pada file yang berisi rule dan meng-`import` model:

```bash
dim check examples/shop/rules.dim
```

Ringkasan `ok` hanya ditulis kalau tidak ada error. Kalau ada pelanggaran rule, baris terakhirnya `gagal: 1 pelanggaran rule`.

## Format diagnostik

```text
warning[W010]: `p` (person) terhubung ke `s.api.h`, tapi tidak ada container/component bertanda `ui` di jalurnya
 --> bad.dim:6:1
  |
6 | p -> s.api.h;
  | ^^^^^^^^^^^^
```

Baris dan kolom dihitung mulai dari 1; kolom dihitung per karakter, bukan per byte. Arti setiap kode ada di [spesifikasi §8](/referensi/spesifikasi/#8-validasi).
