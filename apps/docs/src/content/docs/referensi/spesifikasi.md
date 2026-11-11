---
title: Spesifikasi bahasa
description: Spesifikasi normatif bahasa dim v0.3, dari struktur leksikal sampai semantik zoom, level kode, komposisi file, dan flow.
---

Versi: **0.3 (draft)** · Ekstensi file: `.dim`

:::note[Perubahan dari 0.2]
- Komposisi file: `import`, `extend`, serta `amends` dan `remove` untuk model turunan (§11).
- `flow` untuk menandai urutan relasi sebagai satu user journey (§12).
- Output JSON: array `flows` (§9). `span.file` sekarang bisa menunjuk file yang di-import.
- `import`, `amends`, `extend`, `remove`, dan `flow` sekarang keyword yang dipakai; hanya `this` yang masih dicadangkan (§3.5).
:::

`dim` adalah bahasa untuk mendeskripsikan arsitektur software sebagai **satu model hierarkis** yang bisa di-zoom. Konsepnya diambil dari [C4 model](https://c4model.com), dengan dua perbedaan utama:

1. Semua level (system, container, component, code) ada di **satu model**, bukan diagram terpisah.
2. Relasi boleh menghubungkan elemen di **level mana pun**. Relasi di level yang lebih tinggi tidak ditulis, tapi **diturunkan** dari relasi yang lebih detail (lihat [§10 Semantik zoom](#10-semantik-zoom-lifting)).

---

## 1. Prinsip desain

1. **Tulis relasi di level paling detail yang kamu tahu.** Kalau tahu fungsinya, tulis dari fungsi. Kalau cuma tahu container-nya, tulis dari container. Keduanya valid.
2. **Level tinggi itu turunan, bukan tulisan.** `system → system` muncul otomatis dari relasi di bawahnya, jadi diagram level tinggi tidak bisa basi atau bertentangan dengan detailnya.
3. **Zoom out meringkas, tidak membuang.** Relasi hasil lifting tetap membawa daftar relasi asalnya.
4. **Parser tidak tahu soal tampilan.** Parser hanya menghasilkan model (node + edge). Zoom, lifting, aggregasi, dan layout dikerjakan konsumen (frontend).

---

## 2. Contoh singkat

```dim
person customer "Customer" {
  description "Belanja online";
}

system shop "Online Shop" {
  container web "Web App" {
    tech "Next.js";
    ui;
    component checkout "Checkout Page" {
      code button "CheckoutButton.onClick()";
    }
  }

  container api "API" {
    tech "Rust/axum";
    component checkout "Checkout" {
      code handler "handle_checkout()";
    }
    component orders "Orders" {
      code repo "OrderRepository" {
        code find "find_by_id()";
        code save "save()";
      }
    }
  }

  container db "Postgres" {
    tech "PostgreSQL";
    shape database;
  }
}

system payment "Payment Gateway" {
  external;
  container gateway "Gateway API";
}

customer -> shop.web.checkout.button "Klik checkout";
shop.web.checkout.button -> shop.api.checkout.handler "POST /checkout" {
  op call;
  tech "HTTPS/JSON";
  data push "CheckoutRequest";
  data pull "OrderId";
}
shop.api.checkout.handler -> shop.api.orders.repo.save "Simpan order" { op call; data push "Order" }
shop.api.orders.repo.save -> shop.db "INSERT orders" { op write; data "Order" }
shop.api.orders.repo.find -> shop.db "SELECT orders" { op read; data "Order" }
shop.api.checkout.handler -> payment.gateway "Charge" {
  op call;
  tech "HTTPS";
  data push "ChargeRequest";
  data pull "ChargeResult";
}
```

---

## 3. Struktur leksikal

### 3.1 Encoding
File `.dim` di-encode sebagai UTF-8. Identifier dibatasi ke ASCII. String boleh berisi Unicode apa pun.

### 3.2 Whitespace
Spasi, tab, dan baris baru (`\n`, `\r\n`) diabaikan, kecuali sebagai pemisah token. Baris baru **tidak** bermakna: akhir statement ditandai `;` atau `}` (lihat §4.1). Jadi satu statement boleh dipecah ke beberapa baris, dan beberapa statement boleh ditulis dalam satu baris.

### 3.3 Komentar
```dim
// komentar sampai akhir baris
/* komentar blok,
   boleh lintas baris, tidak boleh nested */
```

### 3.4 Identifier
```
IDENT = [A-Za-z_][A-Za-z0-9_]*
```
Case-sensitive. Tanda `-` tidak diizinkan supaya tidak bentrok dengan `->`.

### 3.5 Keyword
Keyword berikut **reserved** dan tidak boleh dipakai sebagai identifier elemen:

| Keyword | Status |
|---|---|
| `person`, `system`, `container`, `component`, `code` | dipakai (jenis elemen) |
| `import`, `amends`, `extend`, `remove` | dipakai (komposisi file, §11) |
| `flow` | dipakai (§12) |
| `this` | dicadangkan untuk versi berikutnya |

Nama atribut (`tech`, `description`, dst.) **bukan** keyword. Elemen boleh bernama `tech`; parser membedakannya dari konteks (§4.3).

### 3.6 String
```dim
"teks biasa"
"dengan \"kutip\" dan \\ backslash"
```
Escape yang didukung: `\"`, `\\`, `\n`, `\t`. Escape lain adalah error. String biasa tidak boleh mengandung baris baru literal; untuk teks panjang, pakai string multi-baris.

### 3.7 String multi-baris
```dim
container api "API" {
  description """
    Backend utama.
    Menangani checkout dan order.
    """;
}
```
Nilai string di atas adalah `"Backend utama.\nMenangani checkout dan order."`.

Aturan:
1. `"""` pembuka harus langsung diikuti baris baru. Baris itu tidak ikut jadi isi.
2. `"""` penutup harus berada di barisnya sendiri, hanya didahului spasi/tab. Baris baru sebelum penutup tidak ikut jadi isi.
3. Indentasi di depan `"""` penutup dibuang dari **setiap** baris isi. Setiap baris isi yang tidak kosong harus diawali indentasi yang persis sama; kalau tidak, error `E004`.
4. Escape sama dengan string biasa. `"` tunggal di dalam isi tidak perlu di-escape.

Di semua tempat yang menerima STRING, string biasa dan multi-baris setara.

### 3.8 Simbol
`{` `}` `->` `.` `::` `:` `;`

Lexer memakai *maximal munch*: `::` selalu dibaca sebagai satu token. Jadi `a:::shop` dibaca `a` `::` `:` `shop` (error); tulis `a: ::shop` dengan spasi.

---

## 4. Grammar

### 4.1 EBNF

```text
file          = { item } [ simple ] EOF ;
block         = "{" { item } [ simple ] "}" ;

item          = simple ";"
              | compound
              | ";" ;

simple        = element_head
              | relation_head
              | attribute
              | "import" STRING
              | "amends" STRING
              | "remove" path ;
compound      = element_head block
              | relation_head block
              | "extend" path block
              | "flow" IDENT [ STRING ] block ;

element_head  = KIND IDENT [ STRING ] ;
relation_head = [ IDENT ":" ] path "->" path [ STRING ] ;
attribute     = IDENT { value } ;

path          = [ "::" ] IDENT { "." IDENT } ;
value         = STRING | IDENT ;

KIND          = "person" | "system" | "container" | "component" | "code" ;
```

Aturan `;` dalam bahasa sehari-hari:

1. Statement **tanpa blok** diakhiri `;`: `tech "Next.js";`, `container gateway "Gateway API";`, `a -> b "label";`.
2. Statement **dengan blok** berakhir di `}`, tanpa `;` setelahnya.
3. `;` pada statement terakhir sebelum `}` (atau sebelum akhir file) **boleh dihilangkan**, jadi `{ op call }` dan `{ op call; tech "HTTPS" }` valid.
4. `;` berlebih (mis. `;;` atau `};`) diabaikan.

```dim
container api "API" {
  tech "Rust/axum";      // ✅ diakhiri ;
  component orders;      // ✅ elemen tanpa blok
}                        // ✅ tidak perlu ; setelah }

container api "API"
{                        // ✅ baris baru tidak bermakna
  tech "Rust/axum"
  ui                     // ❌ E032: dibaca sebagai tech "Rust/axum" ui (dua nilai)
}
```

### 4.2 Elemen
```dim
<kind> <id> ["<nama>"] [{ ... }]
```
- `id` dipakai untuk referensi (path). `nama` adalah label untuk manusia.
- Kalau `nama` tidak ditulis, nilainya sama dengan `id`.
- Blok elemen boleh berisi atribut, elemen anak, dan relasi.

### 4.3 Membedakan statement
Parser cukup melihat paling banyak dua token ke depan:

| Token pertama | Token kedua | Statement |
|---|---|---|
| `KIND` | apa pun | element |
| `import`, `amends`, `extend`, `remove` | apa pun | komposisi (§11) |
| `flow` | apa pun | flow (§12) |
| `::` | apa pun | relation |
| `IDENT` | `.`, `->`, atau `:` | relation |
| `IDENT` | lainnya | attribute |

Contoh: `tech "Next.js"` adalah atribut, sedangkan `tech -> db` adalah relasi dari elemen bernama `tech`.

### 4.4 Relasi
```dim
[<id>:] <path> -> <path> ["<label>"] [{ ... }]
```
Blok relasi hanya boleh berisi atribut.

`<id>:` opsional, untuk memberi relasi nama yang stabil supaya bisa dirujuk oleh `step` di `flow` (§12) dan oleh `remove` (§11.3). Lihat §9 untuk id default kalau tidak ditulis.

```dim
checkout_post: button -> handler "POST /checkout" { op call }
```

**Rekursi.** Relasi dari sebuah elemen ke dirinya sendiri hanya boleh untuk rekursi langsung: kedua ujungnya elemen `code` yang sama dan `op`-nya `call`. Selain itu error `E021`. Rekursi tidak langsung (`a → b → a`) cukup ditulis sebagai relasi biasa; konsumen bisa mendeteksinya sebagai siklus.

```dim
walk -> walk "telusuri anak berikutnya" { op call }
```

**Arah panah = siapa yang memulai interaksi**, bukan arah aliran data. `api -> db { op read }` berarti `api` yang membaca dari `db`; datanya mengalir dari `db` ke `api`, tapi panahnya tetap `api -> db`. Arah data dinyatakan lewat atribut `data` (§6.3).

### 4.5 Atribut
```dim
<key> [value ...]
```
Atribut adalah pasangan key dengan nol atau lebih nilai. Atribut tanpa nilai disebut *flag* (misalnya `external`). Atribut yang dikenal dan tipenya ada di §6. Atribut di top-level file adalah error.

---

## 5. Model elemen

### 5.1 Jenis elemen dan aturan nesting

| Kind | Boleh berada di dalam | Contoh |
|---|---|---|
| `person` | top-level | user, admin, operator |
| `system` | top-level | sistem yang dikelola satu tim/organisasi |
| `container` | `system` | web app, mobile app, API, database, queue |
| `component` | `container`, `component` | modul, service internal, halaman UI |
| `code` | `component`, `code` | class, fungsi, method, handler |

Konsekuensinya:
- `person` tidak punya anak.
- `component` dan `code` boleh nested tanpa batas kedalaman (misalnya class → method).
- Level di bawah `container` **opsional**. Container tanpa component, atau component tanpa code, itu valid.
- `code` tidak boleh langsung di dalam `container`; harus ada `component` di antaranya.

**Rasional: kenapa `code` harus di dalam `component`?**

1. **Definisi C4.** Di C4, level Code adalah zoom ke dalam *satu component*: code adalah implementasi dari sebuah component. Parent `code` karenanya selalu `component` (atau `code` lain, untuk class → method).
2. **Satu level abstraksi per zoom.** Saat container dibuka, isinya selalu component. Kalau `code` boleh langsung di container, membuka `api` bisa menampilkan `Orders` (modul) bersebelahan dengan `parse_date()` (fungsi lepas), dan relasi dari fungsi itu tampil setara dengan relasi antar-modul. Diagram di level itu jadi tidak konsisten.
3. **Setiap fungsi punya pemilik yang bernama.** Aturan ini memaksa model menjawab "fungsi ini bagian dari modul apa?". Untuk container yang sangat kecil (mis. satu Lambda dengan satu handler), cukup buat satu component; biayanya satu baris.

Di dalam `component`, anak boleh campuran `component` dan `code`. Ini pengecualian yang disengaja: modul yang berisi submodul sekaligus fungsi lepas itu umum di kode nyata, dan di level ini pembaca memang sudah melihat detail implementasi.

### 5.2 Identitas
- `id` harus unik di antara **saudara** (anak dari parent yang sama), apa pun jenisnya.
- Identitas global elemen adalah **path lengkap**: gabungan `id` dari top-level sampai elemen tersebut, dipisah `.`. Contoh: `shop.api.orders.repo.find`.
- `id` yang sama boleh muncul di parent berbeda (`shop.web.checkout` dan `shop.api.checkout`).

---

## 6. Atribut yang dikenal

Atribut di luar daftar ini adalah **error**. Ini disengaja supaya typo (`desciption`) langsung ketahuan; atribut bebas bisa ditaruh di `tags`.

### 6.1 Atribut elemen

| Atribut | Nilai | Berlaku untuk | Keterangan |
|---|---|---|---|
| `description` | 1 STRING | semua | deskripsi bebas |
| `tech` | 1 STRING | semua kecuali `person` | teknologi, mis. `"Rust/axum"` |
| `tags` | ≥1 STRING | semua | label bebas untuk filter/styling |
| `shape` | 1 IDENT | semua | petunjuk bentuk, lihat di bawah |
| `external` | flag | semua | elemen di luar kepemilikan kita |
| `ui` | flag | `container`, `component` | elemen yang berinteraksi langsung dengan manusia |

Nilai `shape` yang dikenal: `box` (default), `person`, `database`, `queue`, `browser`, `mobile`, `folder`, `cylinder`. Nilai lain menghasilkan **warning** dan diperlakukan sebagai `box`.

Setiap atribut paling banyak muncul **satu kali** per elemen, kecuali `param` dan `throws` (§6.4). Duplikat adalah error.

Elemen `code` punya atribut tambahan untuk detail kode; lihat §6.4.

### 6.2 Atribut relasi

| Atribut | Nilai | Keterangan |
|---|---|---|
| `op` | 1 IDENT | jenis interaksi, lihat di bawah |
| `data` | `[push\|pull]` + ≥0 STRING | aliran data, lihat §6.3 |
| `tech` | 1 STRING | protokol/teknologi, mis. `"HTTPS/JSON"` |
| `description` | 1 STRING | penjelasan tambahan |
| `tags` | ≥1 STRING | label bebas |

Setiap atribut relasi paling banyak muncul satu kali, **kecuali `data`** yang boleh muncul berkali-kali.

Nilai `op` dibagi dua kategori. **Interaksi** menggambarkan sesuatu yang terjadi saat program berjalan:

| `op` | Arti (dari sisi pemula interaksi) |
|---|---|
| `use` | interaksi umum (default kalau `op` tidak ditulis) |
| `call` | panggilan sinkron (fungsi, HTTP, RPC) |
| `read` | mengambil data dari target |
| `write` | mengirim/menyimpan data ke target |
| `publish` | mengirim pesan async ke target (queue, topic) |
| `subscribe` | menerima pesan async dari target |

**Struktural** menggambarkan bentuk kode, bukan kejadian saat berjalan. Dipakai untuk class diagram:

| `op` | Arti | Arah panah |
|---|---|---|
| `extends` | pewarisan | dari turunan ke induk |
| `implements` | memenuhi kontrak (interface/trait) | dari implementasi ke kontrak |
| `owns` | komposisi: target hidup dan mati bersama pemilik | dari pemilik ke yang dimiliki |
| `refers` | asosiasi: menyimpan referensi tanpa memiliki | dari yang menyimpan ke yang dirujuk |

Aturan relasi struktural:
- Kedua ujungnya harus elemen `code` (`E037`).
- Tidak punya aliran data; `data` dilarang (`E038`).
- Di output, `category` bernilai `"structure"` (interaksi: `"interaction"`).

Nilai `op` lain menghasilkan **warning** dan tetap diteruskan apa adanya ke output sebagai interaksi.

### 6.3 Aliran data

Relasi punya dua aspek yang terpisah:

- **Panah (`->`) = siapa yang memulai interaksi.** Selalu dari pemula ke target.
- **`data` = ke mana data mengalir, dan data apa.** Arahnya dilihat dari sisi pemula:

| Arah | Arti | Relatif ke panah |
|---|---|---|
| `push` | pemula mengirim data ke target | searah |
| `pull` | pemula mengambil data dari target | berlawanan |

Sintaks:

```dim
data [push|pull] ["<payload>" ...];
```

- `payload` adalah nama data yang mengalir, bebas (mis. `"Order"`, `"Order[]"`, `"CheckoutRequest"`).
- Minimal salah satu dari arah atau payload harus ditulis. `data;` saja adalah error.
- `data` boleh ditulis berkali-kali dalam satu relasi, mis. untuk request dan response.

**Arah default dari `op`.** Kalau arah tidak ditulis, arah diambil dari `op`:

| `op` | Arah default |
|---|---|
| `read`, `subscribe` | `pull` |
| `write`, `publish` | `push` |
| `call`, `use`, `op` tak dikenal | tidak ada: arah **wajib** ditulis |
| `extends`, `implements`, `owns`, `refers` | tidak ada aliran data; `data` dilarang |

`call` dan `use` tidak punya default karena datanya bisa dua arah (request dikirim, response diterima).

Contoh:

```dim
repo.find -> db "SELECT orders" { op read; data "Order" }     // pull "Order"
repo.save -> db "INSERT orders" { op write; data "Order" }    // push "Order"

button -> handler "POST /checkout" {
  op call;
  data push "CheckoutRequest";
  data pull "OrderId";
}

worker -> queue "Antrian email" { op publish }                // push, tanpa payload
```

**Kenapa panah tidak dipakai untuk arah data?**

1. `call` mengalirkan data dua arah, sedangkan satu panah hanya punya satu arah.
2. Panah sebagai arah data membalik arah dependency: `api` yang membaca `db` akan digambar `db → api`, padahal `api` yang bergantung pada `db`.
3. Simbol panah tambahan (`=>`, `<-`) memaksa pembaca menghafal arti simbol. `push`/`pull` bisa dibaca langsung.

### 6.4 Detail kode

Elemen `code` bisa menjelaskan bentuknya, parameternya, nilai kembalinya, dan error yang mungkin terjadi. Tujuannya dua: editor bisa menggambar **class diagram** dan **call graph**, dan siapa pun yang membaca model, manusia atau AI, tahu persis tugas dan kontrak setiap unit tanpa membuka source.

```dim
code repo "OrderRepository" {
  form class;
  description "Implementasi OrderStore di atas Postgres.";
  param pool "PgPool" "Koneksi database bersama";

  code pool "pool" { form field; type "PgPool"; visibility private }

  code save "save()" {
    form method;
    description "Menyimpan order baru dalam satu transaksi.";
    param order "&Order";
    returns "Result<()>";
    throws "DbError" "Gagal menulis ke database";
    async;
  }
}
```

| Atribut | Nilai | Berlaku untuk `form` | Keterangan |
|---|---|---|---|
| `form` | 1 IDENT | | bentuk elemen, lihat di bawah |
| `visibility` | `public`, `private`, `protected`, `internal` | semua | |
| `static` | flag | `function`, `method`, `field` | |
| `abstract` | flag | `class`, `method` | |
| `async` | flag | `function`, `method` | |
| `type` | 1 STRING | `field` | tipe field |
| `param` | IDENT STRING [STRING], boleh berulang | `function`, `method`, `class`, `struct` | nama, tipe, keterangan. Untuk `class`/`struct`: parameter konstruktor |
| `returns` | STRING [STRING] | `function`, `method` | tipe nilai kembali dan keterangannya |
| `throws` | STRING [STRING], boleh berulang | `function`, `method` | error yang bisa terjadi dan kapan |

Nilai `form` yang dikenal: `module`, `class`, `interface`, `struct`, `enum`, `trait`, `function`, `method`, `field`. Nilai lain menghasilkan warning `W004` dan diteruskan apa adanya.

Aturan:
- Atribut di tabel ini hanya berlaku untuk elemen `code` (`E031`).
- Urutan atribut bebas. Kecocokan atribut dengan `form` dicek setelah seluruh blok dibaca; atribut yang tidak cocok adalah `E031`. Kalau `form` tidak ditulis atau tidak dikenal, semua atribut di tabel diterima.
- Nama `param` adalah IDENT dan unik dalam satu elemen (`E036`).
- Tipe ditulis sebagai string bebas (`"Option<Order>"`, `"&str"`, `"Promise<void>"`), karena dim tidak terikat ke satu bahasa pemrograman.

**Keterangan wajib.** Elemen dengan `form` `class`, `interface`, `struct`, `enum`, `trait`, `function`, atau `method` tanpa `description` mendapat warning `W020`. Unit-unit ini dipanggil atau dipakai pihak lain, jadi tugasnya harus tertulis. `field` dan `module` tidak wajib.

**Penempatan anggota.** `method` sebaiknya berada di dalam `code` dengan form `class`, `interface`, `struct`, `enum`, atau `trait`; `field` di dalam salah satu dari itu atau `module`. Di luar itu warning `W021`.

---

## 7. Resolusi path

Path di relasi di-resolve relatif terhadap **scope** tempat relasi itu ditulis. Scope adalah elemen yang bloknya berisi relasi tersebut, atau root untuk relasi top-level.

Algoritma untuk path `p1.p2.….pn` di scope `S`:

1. Mulai dari `S`. Cari anak langsung bernama `p1`.
2. Kalau tidak ketemu, naik ke parent `S`, ulangi. Terus sampai root.
3. Scope pertama yang punya anak bernama `p1` menang. Kalau sampai root tidak ketemu: error *unresolved reference*.
4. Dari elemen `p1` itu, `p2 … pn` harus berupa anak langsung berturut-turut. Tidak ada pencarian ulang ke atas di tengah path.

**Path absolut.** Path yang diawali `::` (mis. `::shop.api.checkout`) melewati langkah 1–3: `p1` dicari langsung di antara elemen top-level.

Contoh:

```dim
system shop {
  container api {
    component orders {
      code repo;
    }
    orders.repo -> db { op write }   // orders → shop.api.orders, db → shop.db
  }
  container db;
}
```

**Shadowing.** Nama di scope dalam menutupi nama yang sama di scope luar. Di dalam `shop.web`, `checkout` merujuk ke `shop.web.checkout`, bukan `shop.api.checkout`. Untuk merujuk yang lain, tulis path yang lebih panjang (`api.checkout`) atau path absolut (`::shop.api.checkout`).

---

## 8. Validasi

### 8.1 Error (parsing gagal, tidak ada output model)

| Kode | Kondisi |
|---|---|
| `E001` | sintaks tidak valid |
| `E002` | string tidak valid: escape tidak dikenal, tidak ditutup, atau `"""` pembuka tidak langsung diikuti baris baru |
| `E003` | keyword reserved dipakai sebagai id |
| `E004` | indentasi string multi-baris tidak konsisten dengan `"""` penutup |
| `E010` | nesting melanggar §5.1 |
| `E011` | id duplikat di antara saudara, termasuk elemen top-level yang sama di dua file. Pesannya menyarankan `extend`. |
| `E020` | path tidak bisa di-resolve, atau menunjuk elemen yang sudah dihapus dengan `remove` |
| `E021` | relasi ke diri sendiri (`a -> a`), kecuali rekursi: elemen `code` dengan `op call` |
| `E022` | relasi antara elemen dan leluhur/keturunannya sendiri (mis. `shop.api.orders -> shop.api`) |
| `E023` | id relasi eksplisit duplikat (id eksplisit unik di seluruh model) |
| `E030` | atribut tidak dikenal |
| `E031` | atribut tidak berlaku untuk jenis elemen ini |
| `E032` | jumlah/tipe nilai atribut salah |
| `E033` | atribut duplikat (kecuali `data` di relasi) |
| `E034` | atribut di top-level, statement selain atribut di dalam blok relasi, atau selain `step`/atribut di dalam blok `flow` |
| `E035` | arah `data` tidak ditulis dan tidak bisa diambil dari `op` (`call`, `use`, atau `op` tak dikenal) |
| `E036` | nama `param` duplikat dalam satu elemen |
| `E037` | relasi struktural (`extends`, `implements`, `owns`, `refers`) dengan ujung yang bukan `code` |
| `E038` | relasi struktural yang menulis `data` |
| `E040` | file yang di-`import` atau di-`amends` tidak bisa dibaca |
| `E041` | import melingkar |
| `E042` | `import`, `amends`, `remove`, atau `flow` di dalam blok, bukan di top-level |
| `E043` | `amends` bukan statement pertama di file, atau ditulis lebih dari sekali |
| `E044` | `extend` mengisi atribut yang sudah terisi, di file yang bukan `amends` |
| `E045` | `remove` di file yang bukan `amends` |
| `E046` | target `remove` bisa berarti elemen top-level dan id relasi/flow sekaligus |
| `E050` | `step` merujuk id relasi yang tidak ada |
| `E051` | id flow duplikat |

`E022` ada karena relasi seperti itu selalu hilang saat lifting (kedua ujung naik ke node yang sama) dan hampir pasti kesalahan model.

### 8.2 Warning (output tetap dihasilkan)

| Kode | Kondisi |
|---|---|
| `W001` | nilai `shape` tidak dikenal |
| `W002` | nilai `op` tidak dikenal |
| `W004` | nilai `form` tidak dikenal |
| `W003` | arah `data` yang ditulis bertentangan dengan arah default `op` (mis. `op read; data push`) |
| `W010` | `person` terhubung ke container, component, atau code, tapi tidak ada elemen bertanda `ui` di jalur dari elemen itu naik sampai container-nya. Relasi ke `person` atau `system` tidak diperiksa. |
| `W011` | nama di scope dalam menutupi nama di scope luar dan dipakai di path. Pesan warning menyarankan path absolut ke elemen yang tertutup. |
| `W020` | `code` dengan form `class`, `interface`, `struct`, `enum`, `trait`, `function`, atau `method` tanpa `description` |
| `W021` | `method` atau `field` di luar `code` yang bisa menampungnya (§6.4) |
| `W030` | `step` dibuang karena relasinya dihapus oleh `remove` (langsung, atau karena ujungnya dihapus) |
| `W031` | `flow` tanpa `step` |

Setiap diagnostik menyertakan lokasi sumber (file, baris, kolom, rentang).

---

## 9. Format output (JSON)

Parser menghasilkan satu dokumen JSON:

```json
{
  "version": "0.3",
  "nodes": [
    {
      "id": "shop.api.orders.repo.find",
      "kind": "code",
      "name": "find_by_id()",
      "parent": "shop.api.orders.repo",
      "description": "Mengambil satu order beserta item-itemnya.",
      "tech": null,
      "shape": "box",
      "tags": [],
      "external": false,
      "ui": false,
      "code": {
        "form": "method",
        "visibility": null,
        "static": false,
        "abstract": false,
        "async": true,
        "type": null,
        "params": [
          { "name": "id", "type": "OrderId", "description": null }
        ],
        "returns": { "type": "Option<Order>", "description": "None kalau order tidak ada" },
        "throws": []
      },
      "span": { "file": "shop.dim", "line": 101, "col": 9, "endLine": 107, "endCol": 10 }
    }
  ],
  "edges": [
    {
      "id": "insert_order",
      "from": "shop.api.orders.repo.save",
      "to": "shop.db",
      "label": "INSERT orders",
      "op": "write",
      "category": "interaction",
      "data": [
        { "dir": "push", "payload": ["Order"] }
      ],
      "tech": null,
      "description": null,
      "tags": [],
      "span": { "file": "shop.dim", "line": 150, "col": 3, "endLine": 150, "endCol": 86 }
    }
  ],
  "flows": [
    {
      "id": "checkout",
      "name": "Checkout",
      "description": "Dari pembeli menekan bayar sampai order tersimpan.",
      "tags": [],
      "steps": [
        { "edge": "checkout_click", "label": null },
        { "edge": "charge", "label": "Tagih dulu" }
      ],
      "span": { "file": "main.dim", "line": 25, "col": 1, "endLine": 34, "endCol": 2 }
    }
  ]
}
```

Aturan:
- `nodes` berurutan sesuai urutan kemunculan di sumber (pre-order), dengan file yang di-import atau di-amends lebih dulu (§11.4). Parent selalu muncul sebelum anaknya. Anak yang ditambahkan lewat `extend` muncul di posisi `extend`-nya.
- `parent` bernilai `null` untuk elemen top-level.
- `from`/`to` selalu path lengkap ke elemen yang ditulis, **tidak pernah** di-lift oleh parser.
- `code` selalu berupa objek untuk `kind: "code"` (semua field ada, nilai default `null`/`false`/`[]`), dan `null` untuk jenis elemen lain. Isinya mengikuti §6.4.
- `op` selalu terisi (`"use"` kalau tidak ditulis).
- `category` bernilai `"structure"` untuk `extends`, `implements`, `owns`, `refers`, dan `"interaction"` untuk sisanya, termasuk `op` tak dikenal.
- `data` berisi satu entri per atribut `data`, dengan `dir` yang sudah diisi (dari tulisan atau default `op`). Kalau tidak ada atribut `data` tapi `op` punya arah default, `data` berisi satu entri dengan `payload: []`. Kalau keduanya tidak ada, `data` bernilai `[]`.
- `from`/`to` ditulis tanpa `::`, meskipun di sumber ditulis sebagai path absolut.
- `edges[].id`:
  - Kalau relasi punya id eksplisit (`checkout_post: a -> b`), itu id-nya.
  - Kalau tidak, id default adalah `<from>-><to>#<k>`, dengan `k` urutan kemunculan (mulai 0) di antara **semua** relasi yang punya pasangan `from`/`to` sama, termasuk yang punya id eksplisit.
  - Id default stabil terhadap penambahan, penghapusan, atau pemindahan relasi lain. Id baru berubah kalau ujung relasinya sendiri berubah, atau kalau urutan relasi dengan pasangan `from`/`to` yang sama berubah.
  - Id default selalu mengandung `->`, jadi tidak pernah bentrok dengan id eksplisit (yang berupa IDENT).
- `span.file` adalah path file sumber, relatif terhadap folder file utama yang diberikan ke parser.
- `flows` berurutan sesuai kemunculan. `steps[].edge` selalu id eksplisit sebuah edge yang ada di `edges`. `name` sama dengan `id` kalau tidak ditulis.
- Elemen, relasi, dan flow yang dihapus dengan `remove` tidak muncul sama sekali.
- Field opsional yang tidak diisi bernilai `null` (string) atau `[]` (list), bukan dihilangkan.

---

## 10. Semantik zoom (lifting)

Bagian ini normatif untuk **konsumen** (frontend), bukan parser. Ditulis di sini supaya semua konsumen menghasilkan diagram yang sama dari model yang sama.

### 10.1 State tampilan
Konsumen menyimpan himpunan elemen yang sedang **terbuka** (`expanded`). Elemen top-level selalu terlihat.

- Elemen **terlihat** kalau semua leluhurnya terbuka.
- Elemen **frontier** adalah elemen terlihat yang tertutup atau tidak punya anak. Elemen frontier digambar sebagai node; elemen terbuka digambar sebagai boundary yang membungkus anak-anaknya.

### 10.2 Lifting
Untuk setiap elemen `x`, `vis(x)` adalah leluhur-atau-diri-sendiri dari `x` yang berada di frontier: telusuri dari top-level ke bawah, berhenti di elemen pertama yang tertutup atau tidak punya anak.

Untuk setiap edge `a -> b`:
- Hitung `vis(a)` dan `vis(b)`.
- Kalau `a == b` (rekursi, §4.4) dan `vis(a) == a`: edge digambar sebagai **loop** di elemen itu.
- Kalau `vis(a) == vis(b)` selain kasus di atas: edge **internal**, tidak digambar. Rekursi di dalam elemen yang tertutup ikut menjadi internal.
- Selain itu: edge digambar sebagai `vis(a) -> vis(b)`.

Karena frontier tidak pernah berisi dua elemen yang saling leluhur, dan `E022` melarang edge antara leluhur–keturunan, `vis(a)` dan `vis(b)` selalu sama atau saling lepas.

### 10.3 Aggregasi
Edge yang sudah di-lift dikelompokkan berdasarkan pasangan berarah `(vis(a), vis(b))`. Setiap kelompok digambar sebagai satu panah:

```json
{
  "from": "shop.api",
  "to": "shop.db",
  "sources": [
    "shop.api.orders.repo.save->shop.db#0",
    "shop.api.orders.repo.find->shop.db#0"
  ],
  "ops": ["write", "read"],
  "labels": ["INSERT orders", "SELECT orders"],
  "data": [
    { "dir": "push", "payload": ["Order"] },
    { "dir": "pull", "payload": ["Order"] }
  ]
}
```

- `sources`: id edge asal, untuk ditelusuri balik.
- `ops`: himpunan `op` unik dari edge asal, urut sesuai urutan kemunculan pertama.
- Relasi struktural ikut di-lift dengan aturan yang sama. Class di komponen A yang `extends` class di komponen B tetap terlihat sebagai `A → B` di level komponen, karena itu dependency yang nyata. Konsumen disarankan menggambar kelompok yang hanya berisi relasi struktural dengan garis putus-putus, dan kelompok campuran sebagai panah interaksi biasa.
- `data`: entri `data` dari semua edge asal, digabung per `dir` (paling banyak satu entri `push` dan satu `pull`). `payload` adalah gabungan unik, urut sesuai kemunculan pertama. Arah tetap valid setelah lifting karena kelompok dibentuk dari pasangan berarah.
- Konsumen disarankan menggambar arah data sebagai indikator di sepanjang garis (mis. titik bergerak atau chevron), terpisah dari kepala panah: `push` searah panah, `pull` berlawanan, keduanya ada berarti `⇄`.
- `a -> b` dan `b -> a` adalah dua kelompok berbeda.
- Kalau kelompok hanya berisi satu edge dan edge itu tidak di-lift, konsumen boleh menampilkan labelnya apa adanya.

### 10.4 Contoh
Dari contoh di §2:

| Yang terbuka | Panah yang tampil |
|---|---|
| (tidak ada) | `customer → shop`, `shop → payment` (⇄ ChargeRequest / ChargeResult) |
| `shop` | `customer → web`, `web → api` (⇄ CheckoutRequest / OrderId), `api → db` (⇄ Order), `api → payment` (⇄ ChargeRequest / ChargeResult) |
| `shop`, `api` | `customer → web`, `web → checkout` (⇄ CheckoutRequest / OrderId), `checkout → orders` (push Order), `orders → db` (⇄ Order), `checkout → payment` (⇄ ChargeRequest / ChargeResult) |

Relasi `handler -> repo.save` hilang di level `shop` saja karena kedua ujungnya ada di `api`, lalu muncul kembali sebagai `checkout → orders` saat `api` dibuka.

---

## 11. Komposisi file

Model besar bisa dipecah ke beberapa file. Semua file tetap membentuk **satu model**: path, lifting, dan id relasi bekerja seolah semuanya ditulis di satu file.

### 11.1 `import`

```dim
// main.dim
import "shop.dim";
import "payment.dim";

person customer "Customer";
checkout_click: customer -> shop.web.checkout.button "Klik bayar";
```

- `import "<path>";` memuat semua elemen, relasi, dan flow top-level dari file itu ke model yang sama.
- Path relatif terhadap **file yang menulis `import`**. `..` boleh dipakai.
- Satu file hanya dimuat sekali, walau di-import dari beberapa file. Import melingkar adalah error `E041`.
- `import` hanya boleh di top-level (`E042`), boleh di posisi mana pun di file.
- Elemen top-level dengan id yang sama di dua file adalah error `E011`, sama seperti dua saudara dengan id sama. Untuk menambah isi elemen yang sudah ada, pakai `extend`.

### 11.2 `extend`

```dim
extend shop.db {
  description "Satu instance primer dengan satu replika baca.";
}

extend shop {
  container replica "Read Replica" { shape database }
  replica -> db "Replikasi" { op subscribe; data "WAL" }
}
```

- `extend <path> { … }` membuka kembali elemen yang sudah dideklarasikan, di file mana pun. Isi bloknya diperlakukan seperti isi deklarasi aslinya: boleh berisi atribut, elemen anak, relasi, dan `extend` lain. Path relasi di dalamnya di-resolve dari scope elemen itu.
- Path target di-resolve seperti path relasi (§7), dari scope tempat `extend` ditulis. `extend` boleh di top-level maupun di dalam blok elemen.
- Elemen target harus **sudah dideklarasikan sebelumnya**: di file yang di-import, atau lebih atas di file yang sama. Kalau tidak, error `E020`.
- `extend` hanya boleh **mengisi atribut yang belum ada**. Mengisi ulang atribut yang sudah terisi adalah error `E044`, supaya memecah file tidak diam-diam mengubah isi. Atribut yang boleh berulang (`param`, `throws`) tetap ditambahkan; `param` dengan nama yang sudah ada tetap `E036`.
- Nesting anak divalidasi terhadap elemen target (§5.1).

### 11.3 `amends` dan `remove`

Satu file bisa menjadi **turunan** dari model lain lalu mengubahnya. Kasus pakainya: arsitektur *as-is* vs *to-be*, proposal migrasi, atau varian per environment. Idenya dari `amends` di [Pkl](https://pkl-lang.org).

```dim
// to-be.dim
amends "main.dim";

remove shop.reports;               // elemen beserta anak dan relasinya

extend shop.api {
  tech "Rust/axum 0.8";            // menimpa: boleh karena file ini amends
  component audit "Audit Log";
}
```

- `amends "<path>";` harus menjadi statement pertama di file, dan hanya sekali (`E043`). File dasar dimuat dulu (beserta semua import-nya), lalu isi file turunan diterapkan di atasnya. File dasar tetap bisa dipakai sendiri.
- Di dalam file `amends`:
  - `extend` boleh **menimpa** atribut. `param` dengan nama yang sudah ada menggantikan yang lama, begitu juga `throws` dengan tipe yang sama. Flag (`ui`, `external`, `async`, …) belum bisa dimatikan di v0.3.
  - `remove <target>;` menghapus elemen (beserta semua turunannya dan semua relasi yang menyentuhnya), relasi (lewat id eksplisit), atau flow (lewat id-nya).
- `remove` di file biasa adalah error `E045`.
- Target `remove` berupa path. Nama satu segmen tanpa `::` bisa berarti elemen top-level, id relasi, atau id flow; kalau lebih dari satu cocok, error `E046`. Tulis `remove ::nama` untuk elemen.
- Elemen yang dihapus boleh dideklarasikan ulang dengan id yang sama. Relasi yang ditulis sebelum `remove` tetap merujuk elemen lama, jadi ikut hilang.
- Relasi atau `extend` yang ditulis **setelah** `remove` dan merujuk elemen yang dihapus adalah error `E020`.
- `step` yang relasinya hilang karena `remove` dibuang dari flow-nya dengan warning `W030`.
- File `amends` boleh juga memakai `import`. File dasar diterapkan lebih dulu, lalu file yang di-import, lalu isi file turunan.

Karena id elemen (path) dan id relasi (§9) stabil, konsumen bisa menampilkan **diff** antara model dasar dan turunannya: elemen dan relasi yang ditambah, diubah, dan dihapus. Relasi yang dihapus tetap dihitung saat memberi id default (§9), jadi id relasi lain di model turunan sama persis dengan di model dasar.

Bedanya dengan Pkl: di Pkl, `amends` tidak boleh menambah properti baru. Di dim, file `amends` boleh menambah elemen, karena arsitektur memang berevolusi.

### 11.4 Urutan penerapan

1. File utama dibaca. File yang ditulisnya di `amends` dan `import` dimuat lebih dulu, rekursif, dengan urutan: `amends`, lalu `import` sesuai urutan tulisan.
2. Statement di setiap file diterapkan berurutan. Urutan ini menentukan:
   - `extend` hanya melihat elemen yang sudah ada,
   - `remove` hanya mengenai apa yang ditulis sebelumnya,
   - urutan `nodes`, `edges`, dan `flows` di output.
3. Relasi dan `step` di-resolve setelah semua file selesai diterapkan, jadi relasi boleh merujuk elemen yang dideklarasikan lebih bawah, seperti di satu file.

---

## 12. Flow

`flow` menandai urutan relasi sebagai satu user journey, supaya konsumen bisa menyorotnya di semua level zoom.

```dim
flow checkout "Checkout" {
  description "Dari pembeli menekan bayar sampai order tersimpan.";
  step checkout_click;
  step checkout_post;
  step charge "Tagih dulu";
  step save_order;
}
```

- `flow <id> ["<nama>"] { … }` hanya boleh di top-level (`E042`). Id flow unik di seluruh model (`E051`) dan punya namespace sendiri, terpisah dari id elemen dan relasi.
- Isi blok: `step`, `description`, dan `tags`. Statement lain adalah `E030`/`E034`.
- `step <id-relasi> ["<keterangan>"]` merujuk relasi lewat **id eksplisit**-nya (§4.4), boleh relasi di file lain atau yang ditulis lebih bawah. Id yang tidak ada adalah `E050`. Id default (`a->b#0`) tidak bisa dipakai, karena berubah kalau ujung relasinya berubah.
- Satu relasi boleh muncul di beberapa step atau beberapa flow. Step tidak harus bersambung (ujung step sebelumnya tidak harus sama dengan pangkal step berikutnya), karena journey sering melewati kerja asinkron.
- Flow tanpa step mendapat warning `W031`.

**Semantik zoom (untuk konsumen).** Di setiap level, setiap step di-lift seperti relasinya (§10.2):

1. Step yang relasinya menjadi internal disembunyikan.
2. Step **berurutan** yang jatuh ke panah lift yang sama digabung menjadi satu langkah.
3. Langkah yang tersisa dinomori ulang 1..n untuk level itu.

Contoh di Z2 untuk flow di atas: `customer → web` (1), `web → api` (2), lalu `charge` dan `save_order` hilang karena keduanya di dalam `api`.

---

## 13. Rencana versi berikutnya

Bagian ini **belum normatif**.

- **`this`** tetap dicadangkan, untuk merujuk elemen yang sedang dibuka di dalam blok (mis. `this -> db`).
- **Mematikan flag** di file `amends` (mis. `external` yang tidak lagi berlaku) belum ada sintaksnya.
- **Styling** tidak masuk bahasa. Warna, ikon, dan gaya garis diatur di konfigurasi/theme frontend, dengan selector berdasarkan field yang sudah ada di output JSON: `kind`, `tags`, `shape`, `external`, `ui`, `op`.
- **Petunjuk layout** ditunda sampai frontend ada dan masalah layout yang konkret sudah kelihatan.
