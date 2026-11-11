---
title: Mulai
description: Build CLI dim, tulis file .dim pertama, lalu validasi dan ambil model JSON-nya.
---

Panduan ini membawa kamu dari repo kosong sampai punya file `.dim` yang valid dan model JSON-nya.

## 1. Siapkan tool

Versi tool dipin di `.prototools` di root repo (moon, Rust, bun). Dengan [proto](https://moonrepo.dev/proto) terpasang, jalankan di root repo:

```bash
proto use
```

## 2. Build CLI

```bash
moon run dim-cli:build
```

Binary-nya ada di `target/release/dim`. Kalau tidak memakai moon, perintah yang sama bisa dijalankan langsung:

```bash
cargo build --release -p dim-cli
```

## 3. Tulis peta pertama

Buat file `toko.dim`:

```dim
person pembeli "Pembeli";

system toko "Toko Online" {
  container web "Web" {
    tech "Astro";
    ui;
  }
  container api "API" {
    tech "Rust";
    component pesanan "Pesanan" {
      code simpan "simpan_pesanan()";
    }
  }
  container db "Postgres" {
    shape database;
  }
}

pembeli -> toko.web "Belanja";
toko.web -> toko.api "POST /pesanan" { op call; data push "Pesanan"; data pull "IdPesanan" }
toko.api.pesanan.simpan -> toko.db "INSERT pesanan" { op write; data "Pesanan" }
```

Beberapa hal yang terlihat di sini:

- Elemen bersarang mengikuti level C4: `system` berisi `container`, `container` berisi `component`, `component` berisi `code`.
- Relasi terakhir ditulis dari **fungsi** `simpan_pesanan()`, bukan dari container `api`. Saat di-zoom out, relasi ini tampil sebagai `api → db`.
- `ui` menandai container yang dipakai langsung oleh manusia. Tanpa penanda ini, `pembeli -> toko.web` akan mendapat warning `W010`.

## 4. Validasi

```bash
dim check toko.dim
```

```text
ok: 1 file, 7 elemen, 3 relasi, 0 flow
```

## 5. Ambil modelnya

```bash
dim parse toko.dim
```

Outputnya satu dokumen JSON berisi `nodes`, `edges`, dan `flows`. Ini satu edge dari output di atas:

```json
{
  "id": "toko.api.pesanan.simpan->toko.db#0",
  "from": "toko.api.pesanan.simpan",
  "to": "toko.db",
  "label": "INSERT pesanan",
  "op": "write",
  "category": "interaction",
  "data": [{ "dir": "push", "payload": ["Pesanan"] }],
  "tech": null,
  "description": null,
  "tags": [],
  "span": { "file": "toko.dim", "line": 21, "col": 1, "endLine": 21, "endCol": 81 }
}
```

`from` dan `to` selalu path lengkap ke elemen yang kamu tulis. Parser tidak melakukan lifting; itu tugas tampilan, supaya setiap level zoom bisa dihitung dari model yang sama. Format lengkapnya ada di [spesifikasi §9](/referensi/spesifikasi/#9-format-output-json).

## 6. Saat ada yang salah

Kalau `data push "Pesanan"` diganti `data "Pesanan"`, dan `toko.db` salah ketik jadi `toko.dbx`, `dim check` melaporkan dua-duanya sekaligus:

```text
error[E035]: arah `data` wajib ditulis (`push` atau `pull`) karena `op call` tidak punya arah default
  --> salah.dim:20:49
   |
20 | toko.web -> toko.api "POST /pesanan" { op call; data "Pesanan"; data pull "IdPesanan" }
   |                                                 ^^^^^^^^^^^^^^

error[E020]: `toko` tidak punya anak bernama `dbx`
  --> salah.dim:21:33
   |
21 | toko.api.pesanan.simpan -> toko.dbx "INSERT pesanan" { op write; data "Pesanan" }
   |                                 ^^^

gagal: 2 error
```

Exit code-nya `1`, jadi `dim check` bisa dipasang di CI. Daftar semua kode ada di [spesifikasi §8](/referensi/spesifikasi/#8-validasi).

## Selanjutnya

- [Peta yang bisa di-zoom](/konsep/peta-zoom/): bagaimana satu model menghasilkan banyak level diagram.
- [Interaksi dan aliran data](/konsep/aliran-data/): kenapa arah panah dan arah data dipisah.
- [Level kode](/konsep/level-kode/): class, function, dan method lengkap dengan parameter, nilai kembali, dan keterangan.
- [Alur](/konsep/alur/): urutan relasi sebagai user journey yang bisa disorot di setiap level.
- [Komposisi file](/konsep/komposisi/): memecah model ke beberapa file, dan membuat model turunan untuk rencana arsitektur.
