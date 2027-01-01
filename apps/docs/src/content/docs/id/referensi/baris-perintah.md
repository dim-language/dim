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
dim check <file.dim> [--json] [--verbose] [--sources [--deny-unknown] [--symbols] [--openapi <file>]] [--root <id>=<folder>]...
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

### Memeriksa perubahan implementasi

```sh
dim check main.dim --sources --root shopRepo=../shop --symbols --openapi openapi.json
```

Secara bawaan, hasil `unknown` hanya memicu peringatan. Untuk CI yang mewajibkan hasil pasti, jalankan `dim check main.dim --sources --openapi openapi.yaml --deny-unknown --json`. Opsi `--deny-unknown` memerlukan `--sources` dan mengembalikan kode keluar 1 jika setidaknya satu pemeriksaan path, simbol, atau OpenAPI menghasilkan `unknown`. Laporan JSON tetap membedakan `unknown` dari `failed`.

Kedua opsi bisa dipakai sendiri-sendiri bersama `--sources`. Pemeriksaan berjalan offline tanpa membangun atau menjalankan kode proyek.

- `--symbols` membandingkan deklarasi Dim dengan file Rust dan TypeScript yang ditunjuk oleh `source`. Tambahkan `source` pada setiap deklarasi yang ingin diperiksa, termasuk method.
- `--openapi` membaca OpenAPI 3 dalam JSON atau YAML (`.yaml` atau `.yml`). Dim mencocokkan setiap endpoint HTTP di model berdasarkan metode dan path lengkap setelah penerapan `prefix`. Diagnostik menyertakan lokasi model dan JSON pointer operasi.

**Pemeriksaan kontrak HTTP**

- Dim membandingkan parameter path, query, header, cookie, serta body permintaan dan respons. Parameter operasi menggantikan parameter path dengan nama dan lokasi yang sama. Input wajib tambahan dan perbedaan tipe menyebabkan kegagalan.
- Gunakan `T?` jika nilai boleh absen atau `null`. Nilai `T` wajib ada dan tidak boleh `null`. Dim memeriksa `required`, `nullable`, tipe gabungan dengan `null`, format seperti `uuid` dan `date-time`, array, map dengan key string, field record dan class, alias, enum, serta union dengan varian bertipe. Dim menggabungkan syarat `allOf` dan mencocokkan alternatif `oneOf` atau `anyOf` dengan tipe model.
- Status respons dicari berdasarkan kode persis, rentang seperti `2XX`, lalu `default`. Dim memeriksa body yang hilang atau tak terduga, beberapa tipe `throws` untuk status yang sama, header dan cookie `sets`, serta kode eksplisit tambahan. Status tersirat 401 untuk autentikasi dan 429 untuk pembatasan laju diperbolehkan.
- Dim memakai `auth` efektif setelah pewarisan dan `security` operasi atau dokumen. Skema HTTP basic dan bearer, API key di header atau query, serta cookie didukung. OAuth2 dan OpenID Connect dicocokkan dengan bearer dan nilai scope dari `dim.config`.

**Referensi lokal dan batas pemeriksaan**

Dim mengikuti `$ref` di dalam dokumen serta file relatif terhadap dokumen perujuk, misalnya `schemas/order.yaml#/Order`. Semua file harus berada di folder dokumen utama atau subfoldernya. Batasnya 64 file rujukan termasuk percobaan yang gagal, dan 32 MiB untuk seluruh masukan. Referensi URL, path absolut, symlink, escape persen, rujukan rusak, siklus, atau kombinasi skema yang melampaui batas menghasilkan `unknown`. Dim tidak mengakses jaringan.

`checked` berarti bentuk data yang dimodelkan cocok. Dim tidak memvalidasi semua batasan JSON Schema seperti pola, rentang, atau eksklusivitas alternatif untuk setiap nilai. Jika format khusus tidak tertulis, nama cookie tidak bisa ditentukan dari `Set-Cookie`, atau kontrak membutuhkan fitur yang tidak didukung, hasilnya `unknown`.

`dim check main.dim --sources --symbols --json` menulis satu objek JSON ke stdout dengan `schemaVersion: 1`, `command`, `diagnostics` dari compiler, dan `drift`. Jika pemeriksaan sumber tidak dijalankan, nilai `drift` adalah `null`. Jika dijalankan, `drift` memuat daftar `errors` dan `warnings` serta jumlah `checked`, `unknown`, dan `failed` untuk `paths`, `symbols`, dan `openapi`. Opsi `--verbose` juga menampilkan jumlah ini di stderr. Tiap tautan sumber, deklarasi kode tertaut, atau endpoint HTTP dihitung sekali dalam kategorinya. Satu ketidakcocokan membuat hasilnya `failed` meski ada bagian yang belum bisa dipastikan.

Untuk CI, kode keluar `0` berarti tidak ada ketidakcocokan yang terkonfirmasi. Peringatan `unknown` di stderr menunjukkan bagian yang belum bisa diverifikasi. Kode `1` berarti validasi gagal atau ada ketidakcocokan. Kode `2` berarti argumen keliru, file utama tidak terbaca, atau masukan OpenAPI tidak valid.

### Coba pemeriksaan Rust dan TypeScript

Dari folder utama repo Dim, periksa contoh yang memuat `cart.ts` dan `orders.rs`.

```sh
cd apps/docs/examples/symbols
dim check main.dim --sources --symbols --root shopRepo=.
```

Ubah parameter pertama `calculateTotal` di `cart.ts` dari `quantity: number` menjadi `quantity: string`, lalu jalankan ulang perintah. Dim melaporkan parameter yang berbeda dan lokasi deklarasi di model. Kembalikan tipenya ke `number` agar pemeriksaan lolos.

| Deklarasi Dim | Rust | TypeScript |
| --- | --- | --- |
| `function` | Fungsi tingkat atas | Fungsi tingkat atas dan arrow function dengan anotasi tipe |
| `record` | `struct` dengan field bernama | `interface` atau alias objek |
| `class` dan `method` | `struct` dan method dalam `impl` | Class dan method |
| `interface` dan `method` | Trait dan method | Interface dan method |

Label seperti `"calculate_total()"` memilih nama fungsi atau method. Untuk tipe, gunakan label seperti `"Item"`. Jika label tidak mengikuti pola ini, Dim memakai ID lokal. Jika ada, `line` harus menunjuk ke baris nama deklarasi. Dim memeriksa field yang tertulis di model dan mengizinkan field tambahan di kode.

Dim membandingkan jumlah dan urutan tipe parameter, tipe hasil, `async`, dan `static`. Parameter penerima Rust seperti `&self` tidak ikut dihitung. Dim mengenali tipe bernama sederhana, slice, `Vec<T>`, `Option<T>`, `HashMap<K, V>`, dan `BTreeMap<K, V>` di Rust, serta array, `Record<K, V>`, properti opsional, dan hasil async `Promise<T>` di TypeScript. `number` cocok dengan `int` dan `float`. Pemeriksaan ini tidak menjamin nilai bulat atau rentang angka saat program berjalan.

Analisis hanya membaca deklarasi di file yang ditunjuk. Untuk relasi `implements`, Dim mencari implementasi eksplisit di file class. Jika bukti itu tidak ada, hasilnya `unknown`. Overload, anotasi yang hilang, dan deklarasi bersyarat juga bisa menghasilkan `unknown`. Dim tidak memeriksa logika di dalam fungsi.

## dim verify

Tulis theorem dan proof di file Lean. Di Dim, tautkan satu file per elemen secara langsung atau lewat `extend`. Contoh ini memakai file terpisah agar tim bisa meninjau perubahan spesifikasi secara mandiri.

```dim
// verification.dim
dim "0.6";
import "main.dim";

extend shop {
  verify lean "proofs/Shop.lean";
}
```

Jalankan dari root repo Dim. Tiga perintah pertama bisa berjalan tanpa Lean.

```sh
cd apps/docs/examples/lean
dim check verification.dim
dim verify verification.dim --list
dim verify verification.dim --export-lean
dim verify verification.dim
dim verify verification.dim --scope shop.api.payment --json
```

Path file `.lean` relatif terhadap folder file utama dan harus tetap di dalamnya. `--scope` memilih elemen beserta turunannya. Elemen tanpa tautan tidak mewarisi status dari elemen lain. `dim parse` dan MCP `dim_inspect` menampilkan `verify.lean`. Peta HTML menampilkan path saat elemen dipilih.

**Jalankan verifikasi hanya pada proyek tepercaya.** Lean dapat menjalankan kode saat memeriksa file. Pasang Lean 4 agar `lean` tersedia di PATH. Dim membuat ulang modul sementara `DimModel` setiap kali dijalankan. Gunakan `import DimModel` untuk mengakses `elements` (ID, jenis), `relations` (ID, asal, operasi, tujuan), `containerRoles` (ID container, peran), dan `dataFlows` (ID relasi, arah, ekspresi tipe Dim) dari seluruh model. Gunakan `--export-lean` untuk membaca modul ini. Dim tidak menjalankan Lake atau membangun dependensi lain.

Contoh `proofs/Shop.lean` memeriksa siapa yang menulis ke database, peran `shop.db`, dan tipe data yang dikirim `persist`. Ubah `data push string` menjadi `data push int` di `main.dim` untuk melihat theorem `ordersPayload` gagal.

`--json` menghasilkan laporan versi 1 dengan `diagnostics`, `bindings`, dan `summary`. Tiap tautan memuat `id`, `file`, `status`, dan `message`. Opsi `--list` memberi status `listed` tanpa menjalankan Lean. Jika Lean tidak bisa disiapkan, hasilnya `unknown`. File yang hilang atau ditolak Lean menghasilkan `failed`. Keduanya mengembalikan 1. Jika model tidak valid, `summary` bernilai `null`. Gunakan `--export-lean` secara terpisah.

Status `checked` berarti Lean menerima file. Manusia tetap perlu meninjau pernyataan theorem, asumsi, dan kaitannya dengan model atau implementasi. Dim tidak mensyaratkan keberadaan theorem dalam file. Peringatan Lean diperlakukan sebagai error secara default. File yang hilang, Lean yang tidak tersedia saat diperlukan, atau pemeriksaan gagal menghasilkan kode keluar 1. Jika tidak ada tautan dalam cakupan, perintah melaporkannya dan mengembalikan 0.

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
dim render main.dim --environment production -o production.html
dim dev main.dim --environment production
dim diff --base HEAD main.dim
dim diff main.dim to-be.dim
dim lint main.dim --strict
```

`dim dev` membuka layanan lokal di 127.0.0.1 dan memuat ulang setelah file disimpan. Tanpa argumen, perintah ini memakai `main.dim`. Pilih port dengan `--port`. `dim render` membuat peta HTML interaktif yang bisa dibuka offline. Pilih `--view <id>` untuk tampilan software atau `--environment <id>` untuk [peta deployment](/id/konsep/deployment/). Gunakan satu opsi saja.

`dim diff` membandingkan dua model hasil kompilasi. Dengan `--base`, konfigurasi dan import lama dibaca dari commit Git tanpa mengubah checkout. Perbedaan yang ditemukan tetap menghasilkan kode keluar 0.

`dim lint` memeriksa kualitas model. Opsi `--strict` menghasilkan kode keluar 1 bila ada peringatan aktif. Lihat [aturan, tampilan dan pengaturan lint](/id/referensi/spesifikasi/arsitektur/).

### Laporan CI

Gunakan `--json` untuk menulis satu objek ke stdout dengan `schemaVersion: 1`, `command`, dan array `diagnostics`. File di lokasi sumber relatif terhadap folder file utama. Baris dan kolom dihitung mulai dari 1. Untuk E802, `location` menunjuk aturan dan `relationLocation` menunjuk relasi pelanggar.

```sh
dim lint main.dim --strict --json > lint.json
dim diff --base origin/main main.dim --json > diff.json
dim diff main.dim to-be.dim --json > proposal.json
```

- `findings` memuat `code`, `id`, `severity`, `message`, `location`, dan `cycle`. Satu temuan W003 per kelompok siklik menyertakan contoh lintasan tertutup. Lint mengembalikan 1 jika kompilasi gagal, ada temuan tingkat `error`, atau ada peringatan dengan `--strict`.
- Setiap entri `changes` memuat `entity`, `id`, dan `kind` berupa `added`, `removed`, `moved`, atau `field`. Gunakan `beforeLocation` dan `afterLocation` bila tersedia. Jika salah satu model gagal dikompilasi, diff mengembalikan 2 dan mengisi `failedSide` serta `diagnostics`. Kesalahan argumen, Git, atau pembacaan file utama dilaporkan ke stderr tanpa laporan JSON.

## Exit code

| Kode | Arti |
|---|---|
| `0` | Berhasil, termasuk ketika `dim diff` menemukan perubahan. |
| `1` | Validasi model atau pemeriksaan sumber gagal, verifikasi Lean gagal atau hasilnya tidak diketahui, lint menemukan error atau peringatan dengan `--strict`, format perlu diperbaiki, atau `dim init` menemukan `dim.config` yang sudah ada. |
| `2` | Argumen salah, terjadi kegagalan operasional seperti kesalahan Git atau I/O, atau `dim diff` gagal mengompilasi salah satu model. |

Secara bawaan, diagnostik ditulis ke stderr. Dengan `--json`, `check`, `lint`, `diff`, dan `verify` menulis satu laporan ke stdout, termasuk diagnostik jika kompilasi gagal. Kesalahan argumen dan kegagalan operasional dilaporkan ke stderr. Periksa kode keluar sebelum membaca laporan. `dim parse` dan `dim fmt` dalam mode cetak menulis hasilnya ke stdout.
