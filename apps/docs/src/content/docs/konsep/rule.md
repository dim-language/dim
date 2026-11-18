---
title: Rule arsitektur
description: Menulis aturan arsitektur yang dicek dim check, seperti relasi yang dilarang, data yang tidak boleh keluar, siklus, dan syarat relasi.
---

Model dim mencatat apa yang **ada**. Rule mencatat apa yang **boleh**. Dengan rule, `dim check` tidak hanya memastikan model konsisten, tapi juga memastikan model mengikuti keputusan arsitektur tim, misalnya "UI tidak boleh bicara langsung ke database".

```dim
// rules.dim
import "main.dim";

rule ui_tidak_ke_db "UI tidak bicara langsung ke database" {
  forbid container[ui] -> *[shape database];
}
```

```bash
dim check rules.dim
```

## Satu rule, semua level

Rule di atas ditulis di level container, tapi berlaku untuk relasi yang ditulis di level mana pun. Misalnya suatu hari ada yang menambah relasi dari sebuah fungsi:

```dim
shop.web.checkout.button -> shop.db "Cek stok" { op read }
```

`button` ada di dalam `web`, yang bertanda `ui`, jadi relasi ini kena:

```text
error[E071]: melanggar rule `ui_tidak_ke_db` (UI tidak bicara langsung ke database): relasi `shop.web.checkout.button -> shop.db` dilarang
```

Ini karena selector selalu ikut memilih semua keturunan elemennya, sama seperti relasi naik ke container saat peta di-zoom out. Rule cukup ditulis sekali di level yang paling masuk akal.

## Memilih elemen

Kedua sisi `->` di rule adalah **selector**:

| Selector | Memilih |
|---|---|
| `shop.api` | `shop.api` dan isinya |
| `container` | semua container dan isinya |
| `*` | semua elemen |
| `container[ui]` | container bertanda `ui` dan isinya |
| `*[shape database]` | elemen ber-`shape database` dan isinya |
| `system[external]` | system pihak ketiga dan isinya |
| `*[tags "legacy"]` | elemen dengan tag `legacy` dan isinya |
| `not shop.api` | semua elemen di luar `shop.api` |

Filter memakai atribut yang memang sudah ditulis di model (`ui`, `external`, `shape`, `tags`, `tech`). Jadi rule tidak perlu menyebut nama elemen satu per satu, dan tetap berlaku untuk elemen yang ditambah belakangan.

## Empat jenis aturan

**Relasi terlarang.** Tidak boleh ada relasi dari kiri ke kanan:

```dim
rule db_lewat_api "Database hanya disentuh lewat API" {
  forbid not shop.api -> shop.db;
}
```

Blok opsional mempersempit relasi yang dilarang, misalnya hanya yang menulis:

```dim
forbid not shop.api -> shop.db { op write };
```

**Data yang tidak boleh keluar.** Payload ini tidak boleh mengalir masuk ke selector:

```dim
rule order_tetap_di_dalam "Data Order tidak keluar ke pihak ketiga" {
  forbid data "Order" -> *[external];
}
```

Arah alirannya diambil dari `data push`/`pull` (lihat [aliran data](/konsep/aliran-data/)), bukan dari arah panah. Jadi sistem pihak ketiga yang **mengambil** `Order` dari API juga kena, walaupun panahnya dari pihak ketiga ke API.

**Siklus.** Tidak boleh ada ketergantungan melingkar di antara container:

```dim
rule tanpa_siklus "Tidak ada ketergantungan melingkar antar-container" {
  forbid cycle container;
}
```

Siklusnya dihitung setelah relasi di-lift ke container, jadi `api.orders.find → worker` dan `worker → api` sudah cukup membentuk siklus `api → worker → api`.

**Syarat relasi.** Setiap relasi yang cocok wajib memenuhi syarat ini:

```dim
rule eksternal_pakai_https "Panggilan ke pihak ketiga wajib HTTPS" {
  require * -> *[external] { tech "HTTPS" }
}
```

## Pengecualian

Kadang aturan sudah disepakati tapi kodenya belum mengikuti. Pengecualian ditulis eksplisit, dan **alasannya wajib**:

```dim
rule db_lewat_api "Database hanya disentuh lewat API" {
  forbid not shop.api -> shop.db;
  allow shop.reports -> shop.db "Skrip lama; diganti endpoint laporan di to-be.dim";
}
```

Begitu skrip lamanya dihapus dari model, `allow` ini tidak lagi mengecualikan apa pun, dan `dim check` memberi warning `W050` supaya pengecualiannya ikut dibersihkan.

## Rule dipegang manusia

Rule paling berguna kalau pemiliknya jelas. Polanya:

1. Tulis rule di file sendiri, misalnya `rules.dim`, yang meng-`import` model.
2. Jalankan `dim check rules.dim` di CI. Pelanggaran membuat exit code `1`.
3. Kalau model diubah oleh agent AI, tulis di `AGENTS.md` bahwa agent boleh mengubah model tapi tidak boleh mengubah `rules.dim`, dan `dim check rules.dim` wajib lolos sebelum commit.

Dengan begitu, siapa pun yang menambah container, komponen, atau relasi baru langsung tahu kalau perubahannya melanggar arsitektur.

## Batasnya

Rule memeriksa **model**, bukan kode. Kalau kode memanggil database tanpa relasinya ditulis di model, rule tidak bisa melihatnya. Rule juga tidak memeriksa perilaku, seperti urutan kejadian atau race condition, dan tidak membuktikan fungsi benar. Untuk itu tetap perlu test, dan untuk desain yang rumit, alat seperti TLA+.

Detail lengkapnya ada di [spesifikasi §15](/referensi/spesifikasi/#15-rule).
