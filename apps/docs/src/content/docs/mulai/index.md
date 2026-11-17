---
title: Model pertama
description: Tulis model dim kecil langkah demi langkah, dari orang dan sistem sampai fungsi, lalu cek dengan dim check.
---

Panduan ini membangun satu model kecil, toko online, dalam tiga langkah. Setiap langkah adalah model yang valid. Kamu bisa berhenti di langkah mana pun, karena model dim memang boleh sedetail yang kamu tahu saja.

## 1. Orang dan sistem

Mulai dari level paling luar: siapa yang memakai, dan sistem apa yang dipakai. Buat file `toko.dim`:

```dim
person pembeli "Pembeli";
system toko "Toko Online";

pembeli -> toko "Belanja";
```

- Setiap elemen ditulis `<jenis> <id> "<nama>"`. `id` dipakai untuk merujuk elemen, dan `nama` adalah label yang dibaca manusia.
- `pembeli -> toko "Belanja"` adalah relasi. Panahnya dari pihak yang memulai interaksi.
- Statement tanpa blok diakhiri `;`.

Ini sudah model yang lengkap, setara dengan diagram *system context* di C4.

## 2. Isi sistemnya

Sekarang buka `toko` dan tulis container-nya, yaitu bagian yang dijalankan atau di-deploy sendiri-sendiri:

```dim
person pembeli "Pembeli";

system toko "Toko Online" {
  container web "Web" {
    tech "Astro";
    ui;
  }
  container api "API" {
    tech "Rust";
  }
  container db "Postgres" {
    shape database;
  }
}

pembeli -> toko.web "Belanja";
toko.web -> toko.api "POST /pesanan" { op call; data push "Pesanan"; data pull "IdPesanan" }
toko.api -> toko.db "INSERT pesanan" { op write; data "Pesanan" }
```

Yang berubah:

- Elemen bersarang di dalam blok `{ … }`. Elemen di dalamnya dirujuk dengan path: `toko.web`, `toko.api`.
- Atribut seperti `tech`, `ui`, dan `shape` menjelaskan elemen. `ui` menandai bagian yang dipakai langsung oleh manusia. Tanpa `ui`, relasi `pembeli -> toko.web` mendapat warning `W010`.
- Relasi `pembeli -> toko` diganti `pembeli -> toko.web`. Kamu tidak kehilangan apa-apa: saat peta di-zoom out sampai `toko` tertutup, relasi ini tetap tampil sebagai `pembeli → toko`.
- `op` menyatakan jenis interaksi (`call`, `read`, `write`, …), dan `data` menyatakan apa yang mengalir. `push` berarti dikirim oleh pemula, `pull` berarti diambil dari target. `op write` sudah berarti `push`, jadi arahnya tidak perlu ditulis. Penjelasannya ada di [Interaksi dan aliran data](/konsep/aliran-data/).

## 3. Turun ke kode

Begitu kamu tahu fungsi mana yang menulis ke database, tulis relasinya dari fungsi itu:

```dim ins={10-12} ins="toko.api.pesanan.simpan"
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

- `container` berisi `component` (modul), dan `component` berisi `code` (class, fungsi, method). `code` tidak boleh langsung di dalam `container`.
- Relasi `toko.api -> toko.db` **diganti**, bukan ditambah. Saat `api` tertutup, relasi dari `simpan_pesanan()` tetap tampil sebagai `api → db`, jadi relasi di level container tidak perlu ditulis lagi.

Ini inti dim: relasi ditulis di level paling detail yang kamu tahu, dan level di atasnya dihitung. Cara kerjanya ada di [Peta yang bisa di-zoom](/konsep/peta-zoom/).

## 4. Cek modelnya

CLI `dim` membaca model dan menjalankan semua aturan bahasa. Cara memasangnya ada di [CLI](/referensi/cli/).

```bash
dim check toko.dim
```

```text
ok: 1 file, 7 elemen, 3 relasi, 0 flow
```

## 5. Saat ada yang salah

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

`op call` tidak punya arah default, karena panggilan biasanya mengirim request dan menerima response, jadi arahnya wajib ditulis. Daftar semua kode error dan warning ada di [spesifikasi §8](/referensi/spesifikasi/#8-validasi).

## Selanjutnya

- [Elemen dan atribut](/menulis/elemen/) dan [Relasi dan path](/menulis/relasi/): dasar bahasanya secara lengkap.
- [Cara memodelkan sistem](/menulis/memodelkan/): langkah-langkah untuk sistem yang sudah ada.
- [Level kode](/konsep/level-kode/): class, function, dan method lengkap dengan parameter, nilai kembali, dan keterangan.
- [Komposisi file](/konsep/komposisi/): memecah model ke beberapa file, dan membuat model turunan untuk rencana arsitektur.
