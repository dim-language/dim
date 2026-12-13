---
title: Alat untuk bekerja dengan dim
description: Pilih alat untuk menulis, memvalidasi, atau membagikan peta.
---

## SDK TypeScript

Untuk mengecek model di terminal atau CI, jalankan skrip dari [tutorial](/id/mulai/). Untuk beberapa file, kirim file utama dan isi setiap import ke [`compileProject`](/id/referensi/cli/). Kode keluar skrip bisa dipakai sebagai hasil pemeriksaan CI.

## CLI dim

Kalau kamu mem-build dari repositori utama, [perintah `dim`](/id/referensi/baris-perintah/) memeriksa, mengekspor, dan memformat proyek secara langsung: `dim check main.dim` dan `dim fmt --check` di CI. Langkah `dim check` di panduan memakai perintah ini.

## Peta web

Kalau reviewer perlu menjelajahi model di browser, [pasang peta di halaman Astro](/id/ekosistem/peta-web/). Pembaca bisa memperbesar peta dan memilih relasi.

## Editor DIM

Pelajari [alur checkout](/id/konsep/alur/). Untuk menjalankan aplikasi editor dari source, gunakan checkout repo utama DIM dan siapkan toolchain proyek.

Setel `EXACT` ke checkout [Exact](https://github.com/expo/exact) pada commit `87e54bef26a99e068ccb04cc82c9d2965fa39651`.

```sh
moon run editor:build
bun run --cwd apps/editor start --loopback
```

Buka alamat lokal yang dicetak di terminal. Pilih panah API ke Postgres untuk menelusuri asal penulisan pesanan.
