---
title: CLI
description: Perintah dim parse dan dim check, output, dan exit code.
---

CLI `dim` membaca satu file `.dim` beserta semua file yang di-`import` atau di-`amends`, menjalankan semua validasi di [spesifikasi](/referensi/spesifikasi/), lalu menulis model JSON atau hanya laporan validasi.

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
| `1` | ada minimal satu error; tidak ada JSON yang ditulis |
| `2` | salah pemakaian, atau file utama tidak bisa dibaca |

File yang di-import tapi tidak bisa dibaca dilaporkan sebagai error `E040` (exit code `1`), lengkap dengan lokasi `import`-nya.

## Format diagnostik

```text
warning[W010]: `p` (person) terhubung ke `s.api.h`, tapi tidak ada container/component bertanda `ui` di jalurnya
 --> bad.dim:6:1
  |
6 | p -> s.api.h;
  | ^^^^^^^^^^^^
```

Baris dan kolom dihitung mulai dari 1; kolom dihitung per karakter, bukan per byte. Arti setiap kode ada di [spesifikasi §8](/referensi/spesifikasi/#8-validasi).

## Lewat moon

Di repo ini, task yang memanggil CLI:

| Task | Isi |
|---|---|
| `moon run dim-cli:build` | build binary release ke `target/release/dim` |
| `moon run dim-cli:smoke` | `dim check` terhadap `examples/shop/main.dim` dan `to-be.dim` |
| `moon run docs:example-json` | membuat data peta zoom dan tabel diff di docs dari `examples/shop/` |
