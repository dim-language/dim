---
title: Indeks referensi
description: Temukan aturan bahasa dan antarmuka SDK.
---

Sedang membaca diagnostik? Mulai dari aturan validasi. Untuk bentuk data hasil kompilasi, buka output compiler.

- [SDK TypeScript](/id/referensi/cli/)
- [CLI dim](/id/referensi/baris-perintah/)
- [Sintaks](/id/referensi/spesifikasi/sintaks/)
- [Elemen, atribut, dan relasi](/id/referensi/spesifikasi/model/)
- [Aturan validasi](/id/referensi/spesifikasi/validasi/)
- [Output compiler](/id/referensi/spesifikasi/output/)
- [Spesifikasi bahasa lengkap](/id/referensi/spesifikasi/)

## Dukungan alat

| Alat | Peta software | Deployment | Peninjauan | Verifikasi Lean |
| --- | --- | --- | --- | --- |
| CLI | `dev`, `render` | `dev` atau `render` dengan `--environment` | `check`, `lint`, `diff` | `verify` menjalankan Lean di proyek tepercaya |
| SDK Rust | Proyeksi peta | Proyeksi environment | Aturan compiler, lint, dan diff | Membaca tautan bukti |
| SDK TypeScript | Peta interaktif | Proyeksi environment | Aturan dan diagnostik compiler | Membaca tautan bukti |
| Editor | Peta interaktif | Pemilih environment, zoom, dan rincian (web dan macOS) | Diagnostik compiler | Tidak menjalankan Lean |
| MCP | Kueri graf | Periksa data environment dengan `dim_inspect` | Periksa aturan, view, dan keputusan | Tidak menjalankan Lean |
