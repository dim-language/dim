---
title: Review arsitektur
description: Definisikan grup, tampilan, aturan, keputusan, perilaku runtime dan pengaturan lint.
---

Jalankan contoh dari folder utama repositori Dim.

```sh
dim check apps/docs/examples/review/main.dim
dim lint apps/docs/examples/review/main.dim --strict
dim dev apps/docs/examples/review/main.dim --view onboarding
```

## Grup dan aturan

Tulis deklarasi berikut di tingkat atas file. Setiap ID harus unik dalam jenisnya dan memakai camelCase. Compiler memeriksa path setelah semua file digabungkan. Path ke elemen yang sudah dihapus tetap menghasilkan error.

```dim
group frontend "Pengalaman pelanggan" { include buyer shop.web; }

rule noDirectDatabase {
  from role app;
  to role database;
  message "Gunakan API layanan.";
}

rule isolateOrders {
  from any;
  to shop.db;
  except shop.api;
  op write;
}

rule noCycles { acyclic container; }
```

Aturan melarang relasi yang cocok dengan kedua selector. Pilih path lengkap, `any`, `role <peran>`, atau `group <id>`. Path mencakup semua turunannya. Tulis `::any` untuk elemen bernama any. Peran diwariskan dari container yang membungkus elemen. Gunakan `except` untuk mengecualikan **pemulai** tertentu dan `op` untuk membatasi jenis operasi. Arah relasi mengikuti pemulai interaksi, termasuk saat membaca data.

`acyclic container` melarang siklus interaksi antar-container. Relasi struktural dan interaksi di dalam container yang sama diabaikan. Pelanggaran aturan menghasilkan E802 saat kompilasi, termasuk di SDK dan language server.

## Tampilan

```dim
view onboarding "Ringkasan checkout" {
  focus group frontend;
  dependencies;
  depth container;
  hideExternal;
}
```

`focus` menerima beberapa path yang dipisahkan spasi atau satu grup. Anggota tampilan mencakup elemen fokus, leluhur, dan turunannya. `dependencies` menambahkan tujuan relasi keluar dari fokus atau turunannya, beserta leluhur dan turunan tujuan. Penelusuran berhenti setelah satu langkah. `hideExternal` menyembunyikan elemen eksternal beserta turunannya.

`depth` membatasi jenis elemen yang terlihat. Pilih `system`, `container`, `component`, atau `code` (bawaan). Pada `depth component`, tampilan membuka induk hingga semua component terpilih terlihat, termasuk component bersarang. Endpoint dan kode tetap tersembunyi. MCP menampilkan path yang terlihat pada batas ini. [Penampil HTML](/id/referensi/baris-perintah/) mengangkat relasi anggota tersembunyi ke leluhur yang terlihat pada setiap level. Tampilan mengatur presentasi dan tidak membatasi hak akses.

## Keputusan

```dim
decision durableCheckout "Simpan sebelum mengirim event" {
  status accepted;
  date "2026-12-13";
  affects shop.api shop.db shop.events;
  context "Pesanan harus tetap tersimpan jika notifikasi gagal.";
  consequence "Konsumen bisa menerima notifikasi yang sama dua kali.";
}
```

Pilih status `proposed`, `accepted`, `rejected`, `deprecated`, atau `superseded`. Tanggal bersifat opsional dan memakai format YYYY-MM-DD. Klik elemen yang disebut di `affects` pada peta HTML untuk membaca keputusannya. Pada tampilan terfilter, keputusan disertakan jika semua elemen terkait ikut terpilih. Tool MCP `dim_inspect` juga bisa membaca keputusan lewat ID.

## Perilaku runtime

```dim
checkout: shop.web -> shop.api {
  op call;
  timeout 3s;
  retry 2;
  backoff exponential;
  idempotent;
}

notify: shop.api -> shop.events {
  op publish;
  delivery atLeastOnce;
  ordering perKey;
  retention 24h;
  deadLetter shop.failed;
}
```

Dim memvalidasi deklarasi tanpa menjalankan permintaan atau menyimulasikan kegagalan. Durasi di JSON memakai milidetik. Jumlah `retry` tidak termasuk percobaan pertama. `backoff` memerlukan jumlah retry positif dan menerima `fixed`, `linear` atau `exponential`.

Publish dan subscribe mendukung `delivery` (`atMostOnce`, `atLeastOnce`, `exactlyOnce`), `ordering` (`unordered`, `fifo`, `perKey`), `retention` positif, serta path queue untuk `deadLetter`. Hanya subscribe yang menerima `consumerGroup "nama";`. Relasi struktural tidak menerima pengaturan runtime.

## Identitas dan lint

Path menjadi identitas bawaan. Jika sebuah elemen akan dipindah, tambahkan `meta { "stableId": "orders-api" }` yang unik sebelum pemindahan dan pertahankan nilainya di kedua revisi. Semua rujukan di dalam model tetap memakai path.

Jalankan `dim lint main.dim` untuk membaca peringatan. Opsi `--strict` menggagalkan pemeriksaan bila ada peringatan aktif. Atur setiap kode paling banyak satu kali di `dim.config`.

```dim
dim "0.6";
lint "W002" off;
lint "W004" error;
lint "W008" warn;
```

| Kode | Pemeriksaan | Bawaan |
|---|---|---|
| W001 | Component beserta turunannya tanpa relasi | warn |
| W002 | Service tanpa interaksi masuk dari luar | warn |
| W003 | Container berada dalam siklus interaksi | warn |
| W004 | Endpoint selain event tanpa autentikasi efektif | warn |
| W005 | Container internal tanpa `meta.owner` lokal atau warisan | warn |
| W006 | Record, enum, union atau alias tanpa rujukan | warn |
| W007 | Alur tanpa pemulai berupa person atau elemen eksternal | off |
| W008 | Deklarasi kode tanpa lokasi source sendiri | off |

Level `error` menggagalkan `dim lint` meski tanpa `--strict`. Perintah `dim check` memvalidasi konfigurasi dan aturan arsitektur secara terpisah dari hasil lint.
