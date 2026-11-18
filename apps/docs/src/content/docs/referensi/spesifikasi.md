---
title: Spesifikasi bahasa
description: Spesifikasi normatif bahasa dim v0.5, dari struktur leksikal sampai semantik zoom, level kode, komposisi file, flow, endpoint HTTP, bentuk kanonik, dan rule arsitektur.
---

Versi: **0.5 (draft)** · Ekstensi file: `.dim`

:::caution[Belum diimplementasikan]
Parser, CLI, dan editor masih v0.4. Bagian yang baru di 0.5 di bawah ini adalah rancangan dan belum dibaca oleh `dim`, kecuali `rule` (§15), yang sudah dibaca parser dan CLI.
:::

:::note[Perubahan dari 0.4]
- Deklarasi versi `dim "0.5";` di awal file (§4.6).
- `this` sebagai awal path, merujuk elemen yang bloknya sedang ditulis (§7.1).
- Atribut `source`: lokasi implementasi elemen, berupa path atau URL (§6.5).
- Rujukan tipe: nama di string tipe (`data`, `param`, `returns`, dst.) dihubungkan ke elemen `code` berform tipe, dan nama elemen tipe wajib unik di seluruh model (§6.6).
- `unset` di file `amends` untuk menghapus atribut, termasuk mematikan flag (§11.3).
- Bentuk kanonik teks `.dim`, yang wajib dihasilkan formatter dan editor (§14).
- `rule`: aturan arsitektur (`forbid`, `require`, `allow`) yang dicek terhadap model (§15).
- `dim`, `this`, `unset`, dan `rule` menjadi keyword, jadi tidak bisa lagi dipakai sebagai id elemen.
- Output JSON: `source` di node, `refs` di setiap tempat yang memuat tipe, dan `code.typeRefs` (§9).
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
| `rule` | dipakai (§15) |
| `dim` | dipakai (deklarasi versi, §4.6) |
| `this` | dipakai (awal path, §7.1) |
| `unset` | dipakai (menghapus atribut di file `amends`, §11.3) |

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

`*`, `[`, dan `]` hanya dipakai di selector di dalam `rule` (§15.2). Di tempat lain ketiganya adalah `E001`.

Lexer memakai *maximal munch*: `::` selalu dibaca sebagai satu token. Jadi `a:::shop` dibaca `a` `::` `:` `shop` (error); tulis `a: ::shop` dengan spasi.

### 3.9 Bilangan bulat
```
INT = [0-9]+
```
Bilangan hanya dipakai sebagai nilai atribut, mis. status HTTP (§13). Tidak ada tanda minus, pecahan, atau pemisah ribuan. Bilangan yang langsung diikuti huruf atau `_` (mis. `60s`) adalah error `E001`; nilai seperti itu ditulis sebagai string (`"5/60s"`).

Identifier tidak boleh diawali angka (§3.4), jadi bilangan tidak pernah bentrok dengan id.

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
              | "dim" STRING
              | "import" STRING
              | "amends" STRING
              | "remove" path
              | "unset" IDENT { value } ;
compound      = element_head block
              | relation_head block
              | "extend" path block
              | "flow" IDENT [ STRING ] block
              | "rule" IDENT [ STRING ] rule_block ;

element_head  = KIND IDENT [ STRING ] ;
relation_head = [ IDENT ":" ] path "->" path [ STRING ] ;
attribute     = IDENT { value } ;

path          = [ "::" ] IDENT { "." IDENT }
              | "this" { "." IDENT } ;
value         = STRING | IDENT | INT ;

KIND          = "person" | "system" | "container" | "component" | "code" ;

rule_block    = "{" { rule_item } [ rule_simple ] "}" ;
rule_item     = rule_simple ";" | rule_compound | ";" ;
rule_simple   = "forbid" selector "->" selector
              | "forbid" "data" STRING { STRING } "->" selector
              | "forbid" "cycle" KIND
              | "allow" path "->" path [ STRING ]
              | attribute ;
rule_compound = "forbid" selector "->" selector block
              | "require" selector "->" selector block ;
selector      = [ "not" ] ( path | KIND | "*" ) { "[" attribute "]" } ;
```

`not`, `data`, dan `cycle` hanya bermakna di posisi di atas, jadi elemen tetap boleh bernama begitu. `forbid data -> x` adalah relasi dari elemen `data`; `forbid data "Order" -> x` adalah aturan aliran data, karena `data` diikuti string.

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
| `dim` | apa pun | deklarasi versi (§4.6) |
| `import`, `amends`, `extend`, `remove`, `unset` | apa pun | komposisi (§11) |
| `flow` | apa pun | flow (§12) |
| `rule` | apa pun | rule (§15) |
| `::`, `this` | apa pun | relation |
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

### 4.6 Deklarasi versi
```dim
dim "0.5";
amends "main.dim";
```

`dim "<MAJOR>.<MINOR>";` menyatakan versi bahasa yang dipakai untuk menulis file ini.

- Opsional. File tanpa deklarasi dibaca dengan versi terbaru yang didukung parser.
- Kalau ditulis, harus menjadi statement pertama di file (sebelum `amends`), hanya sekali, dan hanya di top-level (`E005`).
- Nilainya dua bilangan bulat dipisah `.`, tanpa nol di depan (`"0.5"`, `"1.0"`). Format lain, atau versi yang lebih baru dari yang didukung parser, adalah `E006`. Pesannya menyebut versi yang didukung.
- Versi yang lebih lama dari parser tetap dibaca dengan aturan parser. Selama masih 0.x, versi minor boleh tidak kompatibel dengan sebelumnya, jadi diagnostik untuk file seperti itu boleh menyebut versi yang ditulisnya.
- Setiap file punya deklarasinya sendiri. File yang di-`import` atau di-`amends` boleh menulis versi yang berbeda dengan file yang memuatnya.
- `version` di output JSON (§9) adalah versi format output parser, bukan versi yang ditulis di file.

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
| `source` | 1 STRING | semua kecuali `person` | lokasi implementasi: path atau URL, lihat §6.5 |
| `auth` | IDENT [STRING ...] | `container`, `component`, `code` | siapa yang boleh memanggil endpoint di bawahnya, lihat §13.3 |
| `rate` | IDENT STRING, boleh berulang | `container`, `component`, `code` | batas laju endpoint di bawahnya, lihat §13.3 |
| `prefix` | 1 STRING | `container`, `component`, `code` | awalan path endpoint di bawahnya, lihat §13.3 |

Nilai `shape` yang dikenal: `box` (default), `person`, `database`, `queue`, `browser`, `mobile`, `folder`, `cylinder`. Nilai lain menghasilkan **warning** dan diperlakukan sebagai `box`.

Setiap atribut paling banyak muncul **satu kali** per elemen, kecuali `param` dan `throws` (§6.4), serta `rate`, `query`, `header`, `cookie`, dan `sets` (§13). Duplikat adalah error.

Elemen `code` punya atribut tambahan untuk detail kode; lihat §6.4. Endpoint HTTP punya atributnya sendiri; lihat §13.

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
| `param` | IDENT STRING [STRING], boleh berulang | `function`, `method`, `class`, `struct`, `endpoint` | nama, tipe, keterangan. Untuk `class`/`struct`: parameter konstruktor. Untuk `endpoint`: parameter path (§13.2) |
| `returns` | STRING [STRING] | `function`, `method`, `endpoint` | tipe nilai kembali dan keterangannya. Untuk `endpoint`: body respons sukses |
| `throws` | STRING [STRING], boleh berulang | `function`, `method`, `endpoint` | error yang bisa terjadi dan kapan. Untuk `endpoint`: INT [STRING], status HTTP (§13.2) |

Nilai `form` yang dikenal: `module`, `class`, `interface`, `struct`, `enum`, `trait`, `function`, `method`, `field`, `endpoint`. Nilai lain menghasilkan warning `W004` dan diteruskan apa adanya. `endpoint` dijelaskan di §13.

Aturan:
- Atribut di tabel ini hanya berlaku untuk elemen `code` (`E031`).
- Urutan atribut bebas. Kecocokan atribut dengan `form` dicek setelah seluruh blok dibaca; atribut yang tidak cocok adalah `E031`. Kalau `form` tidak ditulis atau tidak dikenal, semua atribut di tabel diterima.
- Nama `param` adalah IDENT dan unik dalam satu elemen (`E036`).
- Tipe ditulis sebagai string bebas (`"Option<Order>"`, `"&str"`, `"Promise<void>"`), karena dim tidak terikat ke satu bahasa pemrograman.

**Keterangan wajib.** Elemen dengan `form` `class`, `interface`, `struct`, `enum`, `trait`, `function`, `method`, atau `endpoint` tanpa `description` mendapat warning `W020`. Unit-unit ini dipanggil atau dipakai pihak lain, jadi tugasnya harus tertulis. `field` dan `module` tidak wajib.

**Penempatan anggota.** `method` sebaiknya berada di dalam `code` dengan form `class`, `interface`, `struct`, `enum`, atau `trait`; `field` di dalam salah satu dari itu atau `module`. `endpoint` sebaiknya langsung di dalam `component`, atau di dalam `code` dengan form `module` atau `class` (mis. class controller). Di luar itu warning `W021`.

### 6.5 Lokasi implementasi (`source`)

`source` menunjuk tempat elemen itu diimplementasikan: folder, file, baris di file, atau URL.

```dim
system shop "Online Shop" {
  source "https://github.com/acme/shop";
  container api "API" {
    source "../../services/api";
    component orders "Orders" {
      code repo "OrderRepository" { form class; source "../../services/api/src/orders/repo.rs:42" }
    }
  }
}

system payment "Payment Gateway" {
  external;
  source "https://docs.gateway.example/api";
}
```

- **Opsional.** Elemen tanpa `source` berarti implementasinya belum ada atau belum dicatat, mis. elemen baru di model *to-be* (§11.3). Tidak ada warning untuk itu, dan `source` tidak diwariskan ke anak.
- **URL** adalah nilai yang diawali skema dan `://` (`https://…`). URL diteruskan apa adanya.
- **Path** selain itu. Path ditulis dengan pemisah `/`, relatif terhadap folder **file `.dim` yang menulisnya**, sama seperti `import` (§11.1), dan `..` boleh dipakai. Path absolut (`/…`, `C:\…`), `\`, dan path kosong adalah `E039`.
- Path boleh diakhiri `:<baris>`, dengan baris bilangan bulat ≥ 1. Selain itu, `:` di path adalah `E039`.
- Parser tidak memeriksa apakah path atau URL itu ada. Pemeriksaan seperti itu urusan alat lain.
- Di output (§9), path ditulis relatif terhadap folder file utama, sama seperti `span.file`, dengan `.` dan `..` yang bisa diringkas sudah diringkas.

### 6.6 Rujukan tipe

Tipe di dim adalah string bebas (§6.4), tapi nama di dalamnya dihubungkan ke elemen `code` yang mendeskripsikan tipe itu. Dengan begitu konsumen (editor, ekspor OpenAPI) tidak perlu menebak sendiri, dan semuanya sampai ke elemen yang sama.

**Elemen tipe** adalah elemen `code` dengan `form` `struct`, `class`, `interface`, `enum`, atau `trait`. Nama elemen tipe adalah `nama`-nya (§4.2), bukan id-nya.

**String tipe** adalah nilai di posisi berikut:

| Tempat | Nilai |
|---|---|
| `data` di relasi | setiap payload |
| `type` | tipe field |
| `param`, `query`, `header`, `cookie` | tipe (nilai kedua) |
| `returns`, `body` | tipe (nilai pertama) |
| `throws` | tipe (nilai pertama), kecuali di endpoint, yang berisi status HTTP |

Aturan:
1. Dari setiap string tipe diambil semua **kata**: potongan terpanjang yang cocok dengan `[A-Za-z_][A-Za-z0-9_]*`. Jadi `"Option<Order>"` menjadi `Option` dan `Order`, `"Result<(), DbError>"` menjadi `Result` dan `DbError`, dan `"orders::Order[]"` menjadi `orders` dan `Order`.
2. Setiap kata dibandingkan dengan nama semua elemen tipe di model akhir (setelah §11.4), persis sama termasuk huruf besar-kecil.
3. Kata yang tidak cocok dengan elemen mana pun diabaikan. Tipe bawaan atau pustaka (`Option`, `Vec`, `string`) tidak perlu dimodelkan.
4. Nama elemen tipe **unik di seluruh model**, termasuk di system yang berbeda. Dua elemen tipe dengan nama yang sama adalah error `E025`, walaupun nama itu tidak pernah dirujuk, supaya rujukan tidak pernah ambigu dan tidak tiba-tiba rusak saat rujukan pertamanya ditulis. Pesannya menyebut semua elemen bernama sama; perbaiki dengan memberi nama yang berbeda (mis. `"PaymentConfig"` dan `"ShopConfig"`). Kontrak yang sama di dua sisi (mis. `CheckoutRequest` di web dan di API) cukup dimodelkan sekali.
5. Elemen tipe yang namanya bukan satu kata (mis. `"Order Entity"`) tidak pernah cocok dengan apa pun, dan tidak ikut dicek keunikannya.

Hasilnya ditulis sebagai `refs` di output (§9): id elemen tipe yang cocok, urut sesuai kemunculan pertama di string, tanpa duplikat.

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

### 7.1 `this`

`this` di awal path merujuk elemen yang bloknya sedang ditulis, yaitu scope `S` itu sendiri. Path `this.p1.….pn` melewati langkah 1–3: `p1 … pn` harus berupa anak langsung berturut-turut dari `S`.

```dim
code total "total_price()" {
  form method;
  this -> this "Isi bundel" { op call }        // rekursi
}

component orders "Orders" {
  code repo "OrderRepository" {
    code save "save()";
  }
  this.repo.save -> db "INSERT orders" { op write }
}
```

- Di dalam blok `extend X { … }`, `this` merujuk `X`, karena isi blok itu diperlakukan seperti isi deklarasi aslinya (§11.2).
- `this` di top-level (termasuk di `remove`, yang hanya ada di top-level), atau di posisi selain awal path, adalah `E024`.
- `this` tidak bisa tertutup shadowing. Kalau `orders` punya anak bernama `orders`, `orders -> db` di dalam bloknya merujuk anak itu, sedangkan `this -> db` tetap merujuk `orders` sendiri.
- Relasi yang ditulis dengan `this` tidak perlu dirapikan saat elemennya dipindah, karena tidak menyebut path elemen itu sama sekali.
- Aturan relasi tetap berlaku pada elemen hasil resolusi. `this -> this` hanya boleh untuk rekursi (`E021`), dan relasi antara `this` dan leluhur atau keturunannya (mis. `this -> this.repo`) adalah `E022`.
- Di output, `this` sudah di-resolve menjadi path lengkap (§9), sama seperti path lain.

---

## 8. Validasi

### 8.1 Error (parsing gagal, tidak ada output model)

| Kode | Kondisi |
|---|---|
| `E001` | sintaks tidak valid |
| `E002` | string tidak valid: escape tidak dikenal, tidak ditutup, atau `"""` pembuka tidak langsung diikuti baris baru |
| `E003` | keyword reserved dipakai sebagai id |
| `E004` | indentasi string multi-baris tidak konsisten dengan `"""` penutup |
| `E005` | `dim` bukan statement pertama di file, ditulis lebih dari sekali, atau di dalam blok |
| `E006` | versi di `dim` bukan `MAJOR.MINOR`, atau lebih baru dari versi yang didukung parser |
| `E010` | nesting melanggar §5.1 |
| `E011` | id duplikat di antara saudara, termasuk elemen top-level yang sama di dua file. Pesannya menyarankan `extend`. |
| `E020` | path tidak bisa di-resolve, atau menunjuk elemen yang sudah dihapus dengan `remove` |
| `E021` | relasi ke diri sendiri (`a -> a`), kecuali rekursi: elemen `code` dengan `op call` |
| `E022` | relasi antara elemen dan leluhur/keturunannya sendiri (mis. `shop.api.orders -> shop.api`) |
| `E023` | id relasi eksplisit duplikat (id eksplisit unik di seluruh model) |
| `E024` | `this` di top-level, atau bukan di awal path |
| `E025` | dua elemen tipe dengan nama yang sama di seluruh model (§6.6) |
| `E030` | atribut tidak dikenal |
| `E031` | atribut tidak berlaku untuk jenis elemen atau `form` ini |
| `E032` | jumlah/tipe nilai atribut salah, termasuk `auth none` yang menulis syarat |
| `E033` | atribut duplikat (kecuali `data` di relasi) |
| `E034` | atribut di top-level, statement selain atribut di dalam blok relasi, selain `step`/atribut di dalam blok `flow`, atau selain atribut di dalam blok `forbid`/`require` |
| `E035` | arah `data` tidak ditulis dan tidak bisa diambil dari `op` (`call`, `use`, atau `op` tak dikenal) |
| `E036` | nama `param`, `query`, `cookie`, atau `header` duplikat dalam satu elemen (`header` tanpa membedakan huruf besar-kecil), atau kunci `rate` duplikat |
| `E037` | relasi struktural (`extends`, `implements`, `owns`, `refers`) dengan ujung yang bukan `code`, atau yang salah satu ujungnya `endpoint` |
| `E038` | relasi struktural yang menulis `data` |
| `E039` | `source` berisi path kosong, path absolut, `\`, atau `:` yang bukan `:<baris>` dengan baris ≥ 1 |
| `E040` | file yang di-`import` atau di-`amends` tidak bisa dibaca |
| `E041` | import melingkar |
| `E042` | `import`, `amends`, `remove`, `flow`, atau `rule` di dalam blok, bukan di top-level |
| `E043` | `amends` bukan statement pertama di file (setelah `dim`, kalau ada), atau ditulis lebih dari sekali |
| `E044` | `extend` mengisi atribut yang sudah terisi, di file yang bukan `amends` |
| `E045` | `remove` atau `unset` di file yang bukan `amends` |
| `E046` | target `remove` bisa berarti elemen top-level dan id relasi/flow sekaligus |
| `E047` | `unset` tidak langsung di dalam blok `extend`, atau atribut (atau entri dengan kunci itu) tidak ada di elemen target |
| `E050` | `step` merujuk id relasi yang tidak ada |
| `E051` | id flow duplikat |
| `E060` | `form endpoint` tanpa `http` |
| `E061` | method `http` tidak dikenal |
| `E062` | path `http` atau `prefix` tidak diawali `/`, diakhiri `/` (kecuali path `"/"`), atau berisi placeholder yang namanya bukan IDENT |
| `E063` | `param` endpoint tanpa placeholder yang cocok di path lengkap, atau placeholder tanpa `param` |
| `E064` | `status` di luar 200–399, status `throws` endpoint di luar 400–599, atau format `rate` salah |
| `E065` | dua endpoint dalam satu container dengan method dan path lengkap yang sama |
| `E070` | id rule duplikat |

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
| `W020` | `code` dengan form `class`, `interface`, `struct`, `enum`, `trait`, `function`, `method`, atau `endpoint` tanpa `description` |
| `W021` | `method`, `field`, atau `endpoint` di luar tempat yang bisa menampungnya (§6.4) |
| `W030` | `step` dibuang karena relasinya dihapus oleh `remove` (langsung, atau karena ujungnya dihapus) |
| `W031` | `flow` tanpa `step` |
| `W040` | skema `auth` tidak dikenal |
| `W041` | kunci `rate` tidak dikenal |
| `W042` | `body` pada endpoint `GET` atau `HEAD` |
| `W043` | `auth`, `rate`, atau `prefix` di elemen yang bukan endpoint dan tidak punya endpoint di bawahnya |
| `W050` | `allow` yang tidak mengecualikan pelanggaran apa pun |
| `W051` | `rule` tanpa `forbid` atau `require` |

### 8.3 Pelanggaran rule (error, output tetap dihasilkan)

Pelanggaran rule (§15) adalah error, tapi modelnya sendiri valid, jadi output JSON tetap dihasilkan. Rule hanya dicek kalau tidak ada error di §8.1.

| Kode | Kondisi |
|---|---|
| `E071` | relasi cocok dengan `forbid <sel> -> <sel>` |
| `E072` | data yang dilarang mengalir masuk ke himpunan `forbid data` |
| `E073` | siklus yang dilarang `forbid cycle` |
| `E074` | relasi cocok dengan `require` tapi tidak memenuhi syaratnya |

Pesannya diawali ``melanggar rule `<id>` (<nama>)``, dan lokasinya menunjuk relasi yang melanggar, karena di situlah perbaikannya.

Setiap diagnostik menyertakan lokasi sumber (file, baris, kolom, rentang).

---

## 9. Format output (JSON)

Parser menghasilkan satu dokumen JSON:

```json
{
  "version": "0.5",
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
      "source": { "path": "services/api/src/orders/repo.rs", "line": 42, "url": null },
      "httpDefaults": null,
      "code": {
        "form": "method",
        "visibility": null,
        "static": false,
        "abstract": false,
        "async": true,
        "type": null,
        "typeRefs": [],
        "params": [
          { "name": "id", "type": "OrderId", "description": null, "refs": [] }
        ],
        "returns": {
          "type": "Option<Order>",
          "description": "None kalau order tidak ada",
          "refs": ["shop.api.orders.order"]
        },
        "throws": [],
        "http": null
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
        { "dir": "push", "payload": ["Order"], "refs": ["shop.api.orders.order"] }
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
- `source` bernilai `null` kalau tidak ditulis. Kalau ditulis, berupa objek `{ "path", "line", "url" }`: untuk URL, `url` terisi dan dua lainnya `null`; untuk path, `path` relatif terhadap folder file utama (§6.5), dan `line` bernilai `null` kalau tidak ditulis.
- `refs` berisi id elemen tipe yang dirujuk string tipe di objek yang sama (§6.6), dan `[]` kalau tidak ada. Field ini ada di setiap entri `data`, `code.params`, `code.returns`, `code.throws`, serta `body`, `query`, `headers`, dan `cookies` di `code.http`. Untuk `code.type`, yang berupa string, rujukannya ada di `code.typeRefs`.
- `code.http` berisi kontrak endpoint yang sudah diwariskan (§13.6) untuk `form endpoint`, dan `null` untuk form lain.
- `httpDefaults` berisi `prefix`, `auth`, dan `rate` yang ditulis di elemen itu sendiri (§13.6), dan `null` kalau tidak ada atau elemennya endpoint.
- `op` selalu terisi: `"call"` kalau tidak ditulis dan targetnya endpoint (§13.5), selain itu `"use"`.
- `category` bernilai `"structure"` untuk `extends`, `implements`, `owns`, `refers`, dan `"interaction"` untuk sisanya, termasuk `op` tak dikenal.
- `data` berisi satu entri per atribut `data`, dengan `dir` yang sudah diisi (dari tulisan atau default `op`). Kalau tidak ada atribut `data` dan targetnya endpoint, `data` diambil dari kontrak endpoint (§13.5). Kalau tidak ada atribut `data` tapi `op` punya arah default, `data` berisi satu entri dengan `payload: []`. Kalau semuanya tidak ada, `data` bernilai `[]`.
- `label` bernilai `null` kalau tidak ditulis, kecuali targetnya endpoint (§13.5).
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
    { "dir": "push", "payload": ["Order"], "refs": ["shop.api.orders.order"] },
    { "dir": "pull", "payload": ["Order"], "refs": ["shop.api.orders.order"] }
  ]
}
```

- `sources`: id edge asal, untuk ditelusuri balik.
- `ops`: himpunan `op` unik dari edge asal, urut sesuai urutan kemunculan pertama.
- Relasi struktural ikut di-lift dengan aturan yang sama. Class di komponen A yang `extends` class di komponen B tetap terlihat sebagai `A → B` di level komponen, karena itu dependency yang nyata. Konsumen disarankan menggambar kelompok yang hanya berisi relasi struktural dengan garis putus-putus, dan kelompok campuran sebagai panah interaksi biasa.
- `data`: entri `data` dari semua edge asal, digabung per `dir` (paling banyak satu entri `push` dan satu `pull`). `payload` dan `refs` adalah gabungan unik, urut sesuai kemunculan pertama. Arah tetap valid setelah lifting karena kelompok dibentuk dari pasangan berarah.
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
  - `extend` boleh **menimpa** atribut. `param` dengan nama yang sudah ada menggantikan yang lama, begitu juga `throws` dengan tipe yang sama.
  - `unset <atribut> [<kunci>];` di dalam blok `extend` menghapus atribut dari elemen itu, termasuk mematikan flag (lihat di bawah).
  - `remove <target>;` menghapus elemen (beserta semua turunannya dan semua relasi yang menyentuhnya), relasi (lewat id eksplisit), atau flow (lewat id-nya).
- `remove` dan `unset` di file biasa adalah error `E045`.

**`unset`.** Kasus pakainya: `main.dim` menandai `payment` sebagai `external`, lalu di model *to-be* payment dibangun sendiri.

```dim
// to-be.dim
amends "main.dim";

extend payment {
  unset external;
  tech "Rust/axum";
}

extend shop.api.orders.repo.save {
  unset throws "DbError";
  unset param order;
}
```

- `unset` hanya boleh langsung di dalam blok `extend` (`E047`). Elemen baru tidak punya atribut lama untuk dihapus.
- Untuk atribut yang paling banyak muncul sekali, `unset <atribut>;` menghapusnya.
- Untuk atribut yang boleh berulang, `unset <atribut>;` menghapus semua entrinya, dan `unset <atribut> <kunci>;` hanya menghapus entri dengan kunci itu. Kuncinya sama dengan yang dipakai untuk mengecek duplikat:

| Atribut | Kunci |
|---|---|
| `param` | nama (IDENT) |
| `query`, `cookie` | nama (STRING) |
| `header` | nama (STRING), tanpa membedakan huruf besar-kecil |
| `rate` | kunci rate (IDENT) |
| `throws` | tipe (STRING), atau status (INT) di endpoint; semua entri dengan tipe/status itu |
| `sets` | jenis dan nama, mis. `unset sets cookie "refreshToken";` |

- Atribut yang tidak dikenal adalah `E030`. Atribut, atau entri dengan kunci itu, yang tidak ada di elemen target adalah `E047`, supaya salah ketik tidak lolos diam-diam.
- `unset` dan pengisian ulang atribut yang sama di satu blok diterapkan berurutan. Untuk mengganti nilai, cukup tulis atributnya lagi tanpa `unset`.
- Model setelah `unset` divalidasi ulang seperti biasa. Menghapus `http` dari endpoint, misalnya, tetap `E060`.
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

## 13. Endpoint HTTP

Elemen `code` dengan `form endpoint` adalah satu route HTTP: method dan path, siapa yang boleh memanggilnya, batas lajunya, input yang diterima, dan respons yang mungkin. Tujuannya sama dengan §6.4: kontrak endpoint terbaca dari model tanpa membuka source.

dim tidak menggantikan OpenAPI. Contoh request/response, skema field, dan pesan validasi per field tetap di dokumen referensi API. Di dim, tipe body cukup ditulis sebagai nama (`"LoginRequest"`), dan kalau perlu dideskripsikan sebagai `code` berform `struct`.

### 13.1 Contoh

```dim
system app "App" {
  container web "Web App" {
    ui;
    component login "Login Page" {
      code submit "LoginForm.submit()" {
        form function;
        description "Mengirim email dan password ke API.";
        async;
      }
    }
  }

  container api "API" {
    tech "NestJS";
    prefix "/v1";
    auth bearer;
    rate ip "100/1m";
    rate session "200/1m";

    component auth "AuthController" {
      prefix "/auth";

      code login "login()" {
        form endpoint;
        http POST "/login";
        auth none;
        rate ip "5/1m";
        description "Masuk dengan email atau username dan password.";
        body "LoginRequest" "identifier dan password";
        returns "AuthSession" "access token, masa berlaku, dan langkah berikutnya";
        sets cookie "refreshToken" "httpOnly, hanya dikirim ke /v1/auth/refresh";
        throws 401 "Identifier atau password salah";
        throws 403 "Sudah login";
      }

      code refresh "refresh()" {
        form endpoint;
        http POST "/refresh";
        auth cookie;
        rate ip "10/1m";
        description "Menukar refresh token dengan access token baru. Refresh token ikut dirotasi.";
        header "X-Refresh-Request-Id" "UUID" "Mencegah dua tab me-refresh bersamaan";
        cookie "refreshToken" "string";
        returns "AuthSession";
        sets cookie "refreshToken" "Refresh token baru";
        throws 401 "Sesi kedaluwarsa atau token tidak valid";
        throws 403 "Origin tidak dipercaya";
      }
    }

    component memberships "MembershipsController" {
      prefix "/memberships";
      auth bearer "members:manage";
      rate session "5/1m";

      code suspend "suspend()" {
        form endpoint;
        http POST "/{id}/suspend";
        description "Menangguhkan anggota. Anggota yang ditangguhkan tidak bisa masuk ke akun ini sampai diaktifkan lagi.";
        param id "UUID" "Id membership";
        returns "MembershipStatus";
        throws 403 "Mengubah membership sendiri";
        throws 404 "Membership tidak ditemukan";
        throws 409 "Membership tidak aktif";
      }
    }
  }

  login_post: web.login.submit -> api.auth.login;
}
```

Relasi `login_post` tidak menulis `op`, label, maupun `data`. Semuanya diambil dari endpoint (§13.5): `op call`, label `"POST /v1/auth/login"`, `data push "LoginRequest"`, dan `data pull "AuthSession"`.

### 13.2 Atribut endpoint

| Atribut | Nilai | Keterangan |
|---|---|---|
| `http` | METHOD STRING | wajib. Method dan path, relatif terhadap `prefix` leluhur (§13.4) |
| `param` | IDENT STRING [STRING], boleh berulang | parameter path: nama, tipe, keterangan |
| `query` | STRING STRING [STRING], boleh berulang | parameter query: nama, tipe, keterangan |
| `header` | STRING STRING [STRING], boleh berulang | header request: nama, tipe, keterangan |
| `cookie` | STRING STRING [STRING], boleh berulang | cookie request: nama, tipe, keterangan |
| `body` | STRING [STRING] | tipe body request dan keterangannya |
| `status` | INT | status respons sukses. Default `200` |
| `returns` | STRING [STRING] | tipe body respons sukses dan keterangannya |
| `throws` | INT [STRING], boleh berulang | status error dan kapan terjadi |
| `sets` | `cookie`\|`header` STRING [STRING], boleh berulang | cookie atau header yang di-set di respons: jenis, nama, keterangan |
| `auth`, `rate` | | lihat §13.3 |

Endpoint hanya boleh memakai atribut di tabel ini, ditambah `form`, `description`, `tags`, dan `source`; atribut lain adalah `E031`. Sebaliknya, `http`, `query`, `header`, `cookie`, `body`, `status`, dan `sets` hanya berlaku untuk endpoint (`E031`).

Aturan:
- `http` wajib (`E060`). Method yang dikenal: `GET`, `POST`, `PUT`, `PATCH`, `DELETE`, `HEAD`, `OPTIONS`, huruf besar semua. Selain itu `E061`.
- Path diawali `/` dan tidak diakhiri `/`, kecuali path `"/"` itu sendiri. Parameter path ditulis `{nama}`, dengan `nama` berupa IDENT. Pelanggaran adalah `E062`.
- Setiap placeholder di path lengkap (termasuk yang berasal dari `prefix`) harus punya tepat satu `param` dengan nama yang sama, dan setiap `param` harus punya placeholder-nya (`E063`).
- `status` harus 200–399. Status `throws` harus 400–599. Pelanggaran adalah `E064`.
- `throws` dengan status yang sama boleh ditulis berkali-kali untuk alasan yang berbeda.
- Nama `param`, `query`, dan `cookie` unik dalam satu endpoint. Nama `header` juga unik, tanpa membedakan huruf besar-kecil. Duplikat adalah `E036`.
- `body` pada `GET` atau `HEAD` mendapat warning `W042`.
- Endpoint wajib punya `description` (`W020`) dan aturan penempatannya ada di §6.4 (`W021`).

Respons 401 untuk endpoint yang `auth`-nya bukan `none`, dan 429 untuk endpoint yang punya `rate`, tidak perlu ditulis di `throws`. Konsumen disarankan menampilkannya sebagai respons tersirat.

### 13.3 `auth`, `rate`, dan `prefix`

Ketiga atribut ini boleh ditulis di `container`, `component`, dan `code` berform `module`, `class`, atau `endpoint` (`prefix` tidak di `endpoint`). Di luar endpoint, nilainya menjadi default untuk semua endpoint di bawahnya (§13.4). Kalau elemen itu bukan endpoint dan tidak punya endpoint di bawahnya, warning `W043`.

**`auth <skema> ["<syarat>" ...]`** menyatakan cara memanggil endpoint.

| Skema | Arti |
|---|---|
| `none` | publik, tanpa kredensial |
| `bearer` | header `Authorization: Bearer <token>` |
| `cookie` | sesi dari cookie |
| `basic` | HTTP Basic |
| `apikey` | API key di header atau query |

Skema lain menghasilkan warning `W040` dan diteruskan apa adanya. `syarat` adalah string bebas yang semuanya harus terpenuhi, mis. role, permission, atau kondisi sesi (`"owner"`, `"members:manage"`, `"reauth"`). `none` tidak boleh punya syarat (`E032`).

**`rate <kunci> "<n>/<jendela>"`** menyatakan batas laju. `kunci` adalah dasar penghitungannya:

| Kunci | Dihitung per |
|---|---|
| `ip` | alamat IP client |
| `session` | sesi login |
| `user` | user |
| `account` | akun/tenant |
| `key` | API key |

Kunci lain menghasilkan warning `W041`. `n` adalah bilangan bulat ≥ 1, `jendela` adalah bilangan bulat ≥ 1 diikuti satuan `s`, `m`, `h`, atau `d`. Jadi `"5/60s"` dan `"5/1m"` sama artinya. Format lain adalah `E064`. Satu kunci paling banyak sekali per elemen (`E036`); kunci berbeda boleh ditulis bersamaan.

**`prefix "<path>"`** menyatakan awalan path untuk semua endpoint di bawahnya. Aturan penulisannya sama dengan path `http` (`E062`), termasuk boleh berisi placeholder. `param` untuk placeholder di `prefix` ditulis di setiap endpoint.

### 13.4 Pewarisan

Nilai efektif setiap endpoint dihitung dari endpoint itu dan leluhurnya:

1. **Path lengkap** adalah semua `prefix` leluhur, dari atas ke bawah, disambung dengan path `http`. Path `"/"` tidak menambah apa-apa ke prefix; kalau tidak ada prefix sama sekali, path lengkapnya `/`.
2. **`auth`** diambil dari elemen terdekat yang menulisnya: endpoint itu sendiri, lalu parent-nya, terus ke atas. Skema dan syaratnya diambil utuh, tidak digabung dengan level lain. Kalau tidak ada yang menulis, `auth` tidak diketahui.
3. **`rate`** diambil per kunci, dari elemen terdekat yang menulis kunci itu. Kunci yang berbeda dari level berbeda berlaku bersamaan.

Pewarisan dihitung dari model akhir, setelah semua `import`, `extend`, `amends`, dan `remove` diterapkan (§11.4). Jadi `extend app.api { auth bearer }` berlaku untuk semua endpoint di dalam `app.api`.

Nilai efektif untuk contoh di §13.1:

| Endpoint | Route | `auth` | `rate` |
|---|---|---|---|
| `login` | `POST /v1/auth/login` | `none` | ip 5/1m, session 200/1m |
| `refresh` | `POST /v1/auth/refresh` | `cookie` | ip 10/1m, session 200/1m |
| `suspend` | `POST /v1/memberships/{id}/suspend` | `bearer "members:manage"` | ip 100/1m, session 5/1m |

Dua endpoint dalam satu container tidak boleh punya method dan path lengkap yang sama (`E065`). Nama placeholder diabaikan saat membandingkan, jadi `/{id}` dan `/{membershipId}` dianggap sama. Endpoint di container berbeda boleh sama, karena itu dua service yang berbeda.

### 13.5 Relasi ke endpoint

Untuk relasi interaksi yang targetnya (`to`) endpoint, bagian yang tidak ditulis diambil dari kontrak endpoint:

| Bagian | Kalau tidak ditulis |
|---|---|
| `op` | `call` |
| label | `"<METHOD> <path lengkap>"`, mis. `"POST /v1/auth/login"` |
| `data` | `push` tipe `body` dan `pull` tipe `returns`, yang ada saja. Kalau endpoint tidak punya keduanya, aturan biasa §6.3 berlaku. |

- Yang ditulis selalu menang, per bagian. Kalau `data` ditulis sekali saja, semua data relasi itu diambil dari tulisan.
- Panah hasil lifting (§10.3) memakai label dan `data` hasil isian ini.
- Relasi yang berawal dari endpoint (mis. `login -> db`) tidak terpengaruh.

Alasannya sama dengan prinsip kedua di §1: kontrak endpoint cukup ditulis sekali. Relasi dari beberapa client ke endpoint yang sama tidak perlu mengulang method, path, dan tipe datanya, jadi tidak bisa basi saat endpoint berubah.

### 13.6 Output

Untuk `form endpoint`, `code.http` berisi kontrak yang sudah diwariskan. Untuk `login` di §13.1:

```json
{
  "method": "POST",
  "path": "/v1/auth/login",
  "status": 200,
  "auth": { "scheme": "none", "requires": [], "from": "app.api.auth.login" },
  "rate": [
    { "key": "ip", "limit": 5, "window": 60, "from": "app.api.auth.login" },
    { "key": "session", "limit": 200, "window": 60, "from": "app.api" }
  ],
  "query": [],
  "headers": [],
  "cookies": [],
  "body": { "type": "LoginRequest", "description": "identifier dan password", "refs": [] },
  "sets": [
    { "kind": "cookie", "name": "refreshToken", "description": "httpOnly, hanya dikirim ke /v1/auth/refresh" }
  ]
}
```

- `path` adalah path lengkap (§13.4).
- `from` adalah id elemen yang menulis nilai itu, supaya konsumen bisa menunjukkan asal nilai warisan.
- `auth` bernilai `null` kalau tidak diketahui. `body` bernilai `null` kalau tidak ditulis.
- `window` dalam detik.
- `rate` urut berdasarkan kunci: `ip`, `session`, `user`, `account`, `key`, lalu kunci lain sesuai abjad.
- Entri `query`, `headers`, dan `cookies` berbentuk `{ "name", "type", "description", "refs" }`, urut sesuai tulisan.
- `param`, `returns`, dan `throws` tetap di `code.params`, `code.returns`, dan `code.throws`. `throws[].type` berisi status sebagai string (`"401"`), supaya bentuk `throws` sama untuk semua form.

Elemen lain yang menulis `prefix`, `auth`, atau `rate` mendapat `httpDefaults` berisi nilai yang ditulis di elemen itu saja, tanpa warisan. Untuk `app.api` di §13.1:

```json
{
  "prefix": "/v1",
  "auth": { "scheme": "bearer", "requires": [] },
  "rate": [
    { "key": "ip", "limit": 100, "window": 60 },
    { "key": "session", "limit": 200, "window": 60 }
  ]
}
```

Field yang tidak ditulis bernilai `null` (`prefix`, `auth`) atau `[]` (`rate`).

---

## 14. Bentuk kanonik

Setiap teks `.dim` yang valid punya satu bentuk kanonik. Formatter menghasilkan bentuk ini, dan alat yang menulis teks `.dim` (mis. editor yang mengedit lewat peta) wajib menulis bagian yang ia ubah dalam bentuk ini. Bagian yang tidak diubah tidak boleh ikut diformat ulang, supaya diff tetap kecil.

**Prinsipnya:** formatter hanya mengubah spasi, baris baru, indentasi, dan `;`. Token lain (id, nama, string, bilangan, path, komentar) dan urutan statement tetap seperti yang ditulis, jadi model hasil parse-nya sama persis kecuali `span`. Memformat teks yang sudah kanonik tidak mengubah apa-apa.

### 14.1 Aturan

1. **File.** UTF-8 tanpa BOM, baris baru `\n`, diakhiri tepat satu `\n`, dan tanpa spasi di akhir baris.
2. **Indentasi.** Dua spasi per tingkat blok, tanpa tab.
3. **Satu statement per baris**, kecuali di dalam blok satu baris (aturan 5).
4. **Blok banyak baris.** `{` di baris yang sama dengan kepala statement, dipisah satu spasi. Setiap isi blok di barisnya sendiri, satu tingkat lebih dalam. `}` di barisnya sendiri, sejajar dengan kepala statement.
5. **Blok satu baris** ditulis `kepala { a; b }`. Bentuk ini dipertahankan hanya kalau semua syarat terpenuhi:
   - penulis menulisnya dalam satu baris (tidak ada baris baru antara `{` dan `}`),
   - isinya hanya atribut (termasuk `step` di flow), tanpa elemen, relasi, `extend`, atau `unset`,
   - tidak ada komentar atau string multi-baris di dalamnya,
   - barisnya, termasuk indentasi, paling panjang 100 karakter.

   Kalau salah satu tidak terpenuhi, blok ditulis banyak baris. Formatter tidak pernah menggabung blok banyak baris menjadi satu baris.
6. **Blok kosong** (`{}`) ditulis tanpa blok: `container db "Postgres";`.
7. **`;`.** Di top-level dan di blok banyak baris, setiap statement tanpa blok diakhiri `;`, termasuk yang terakhir sebelum `}`. Statement dengan blok tidak diikuti `;`. Di blok satu baris, `;` hanya di antara isi, tidak setelah isi terakhir. `;` berlebih dibuang.
8. **Spasi di dalam baris.** Token dipisah satu spasi, kecuali: tanpa spasi di sekitar `.`, tanpa spasi setelah `::` di awal path, tanpa spasi sebelum `;`, `:` id relasi menempel ke id-nya (`checkout_post: a -> b`), dan filter selector menempel tanpa spasi di sekitar `[` dan `]` (`container[shape database]`).
9. **Baris kosong.** Baris kosong yang ditulis penulis dipertahankan, tapi paling banyak satu berturut-turut. Tidak ada baris kosong di awal file, tepat setelah `{`, atau tepat sebelum `}`.
10. **Komentar.** Isinya tidak diubah. Komentar di barisnya sendiri diindentasi sesuai tingkat blok tempatnya berada. Komentar `//` di akhir statement tetap di baris itu, dipisah satu spasi.
11. **String multi-baris.** `"""` pembuka tetap di akhir baris atributnya. Baris isi dan `"""` penutup diindentasi satu tingkat lebih dalam dari atributnya. Indentasi tambahan di dalam isi dipertahankan, jadi nilai string tidak berubah (§3.7).
12. **Panjang baris.** Selain aturan 5, formatter tidak memecah baris yang panjang.

### 14.2 Contoh

Sebelum:

```dim
system shop "Online Shop"{
	container api "API" { tech "Rust/axum"; component orders "Orders" {} }


  container db "Postgres" { tech "PostgreSQL" ; shape database ; }
  api->db "SELECT"{op read;data "Order";};
}
```

Sesudah:

```dim
system shop "Online Shop" {
  container api "API" {
    tech "Rust/axum";
    component orders "Orders";
  }

  container db "Postgres" { tech "PostgreSQL"; shape database }
  api -> db "SELECT" { op read; data "Order" }
}
```

Blok `api` menjadi banyak baris karena berisi elemen, `orders` kehilangan blok kosongnya, dan blok `db` serta relasinya tetap satu baris karena penulis menulisnya begitu dan isinya hanya atribut.

---

## 15. Rule

`rule` menulis aturan arsitektur yang dicek terhadap model: relasi yang dilarang, data yang tidak boleh keluar, siklus, dan syarat yang wajib dipenuhi relasi. Semuanya dicek dari graf model, tanpa solver, jadi hasilnya pasti dan cepat.

```dim
import "main.dim";

rule db_lewat_api "Database hanya disentuh lewat API" {
  description "Skema bisa diubah di satu tempat.";
  forbid not shop.api -> shop.db;
  allow shop.reports -> shop.db "Skrip lama; diganti di to-be.dim";
}

rule ui_tidak_ke_db "UI tidak bicara langsung ke database" {
  forbid container[ui] -> *[shape database];
}

rule order_tetap_di_dalam "Data Order tidak keluar ke pihak ketiga" {
  forbid data "Order" -> *[external];
}

rule eksternal_pakai_https "Panggilan ke pihak ketiga wajib HTTPS" {
  require * -> *[external] { tech "HTTPS" }
}

rule tanpa_siklus "Tidak ada ketergantungan melingkar antar-container" {
  forbid cycle container;
}
```

Rule hanya memeriksa **model**. Relasi yang ada di kode tapi tidak ditulis di model tidak terlihat oleh rule.

### 15.1 Deklarasi

- `rule <id> ["<nama>"] { … }` hanya boleh di top-level (`E042`). Id rule unik di seluruh model (`E070`) dan punya namespace sendiri, terpisah dari id elemen, relasi, dan flow.
- Rule boleh ditulis di file mana pun. Konvensinya: rule ditulis di file terpisah (mis. `rules.dim`) yang meng-`import` model, supaya pemiliknya jelas.
- Isi blok: `forbid`, `require`, `allow`, dan atribut `description`. Atribut lain adalah `E030`.
- Rule tanpa `forbid` atau `require` mendapat warning `W051`.
- Rule tidak muncul di output JSON (§9).

### 15.2 Selector

Selector memilih **sekumpulan elemen beserta semua keturunannya**. Karena keturunan ikut, rule yang ditulis di level container juga berlaku untuk relasi yang ditulis dari component atau code di dalamnya, sama seperti lifting (§10).

| Bentuk | Memilih |
|---|---|
| `<path>` | elemen di path itu dan keturunannya. Path di-resolve dari top-level (§7). |
| `<KIND>` | setiap elemen berjenis itu dan keturunannya, mis. `container` |
| `*` | semua elemen |
| `… [<filter>]` | hanya elemen yang lolos filter (lalu keturunannya ikut). Beberapa filter berarti semuanya harus lolos. |
| `not …` | semua elemen yang **tidak** dipilih selector setelahnya |

Filter ditulis dengan bentuk atribut. Kalau nilainya lebih dari satu, cukup salah satu yang cocok.

| Filter | Lolos kalau elemen |
|---|---|
| `[ui]` | punya flag `ui` |
| `[external]` | punya flag `external` |
| `[shape <ident>]` | punya `shape` itu (default `box`) |
| `[tags "<s>" …]` | punya salah satu tag itu |
| `[tech "<s>" …]` | `tech`-nya sama persis dengan salah satu string itu |

Filter lain adalah `E030`; nilai yang salah bentuk adalah `E032`. Path yang tidak bisa di-resolve, atau menunjuk elemen yang sudah dihapus dengan `remove`, adalah `E020`.

Contoh: `system[external]` memilih `payment` dan `payment.gateway`. `shop[shape database]` memilih setiap elemen ber-`shape database` di dalam `shop`. `not shop.api` memilih semua elemen di luar `shop.api`.

### 15.3 `forbid`

**Relasi terlarang.** `forbid <sel> -> <sel>` melarang setiap relasi yang pemulanya ada di selector kiri dan targetnya ada di selector kanan (`E071`). Semua relasi dihitung, termasuk relasi struktural.

Blok opsional mempersempit relasi yang dilarang. Kalau ada beberapa kondisi, semuanya harus cocok:

| Kondisi | Cocok kalau relasi |
|---|---|
| `op <ident> …` | `op`-nya salah satu nilai itu |
| `data "<payload>" …` | membawa salah satu payload itu, ke arah mana pun |

```dim
forbid not shop.api -> shop.db { op write };
```

**Aliran data terlarang.** `forbid data "<payload>" … -> <sel>` melarang payload itu **masuk** ke selector (`E072`). Data masuk kalau tujuannya ada di selector dan asalnya tidak. Tujuan dan asal ditentukan dari arah `data` (§6.3): `push` mengalir dari pemula ke target, `pull` dari target ke pemula. Pemeriksaan hanya per relasi. Data yang berganti nama di tengah jalan (mis. `Order` menjadi `ChargeRequest`) tidak dilacak.

**Siklus terlarang.** `forbid cycle <KIND>` melarang siklus di antara elemen berjenis itu (`E073`). Setiap relasi interaksi di-lift ke elemen berjenis `KIND` terdekat di atas kedua ujungnya, sama seperti lifting di §10.2. Relasi yang kedua ujungnya jatuh ke elemen yang sama, atau yang salah satu ujungnya tidak punya leluhur berjenis itu, diabaikan. Relasi struktural tidak dihitung. Setiap siklus dilaporkan sekali, di relasi yang membentuk langkah pertamanya.

### 15.4 `require`

`require <sel> -> <sel> { <syarat> }` mewajibkan setiap relasi yang cocok memenuhi semua syarat di blok (`E074`). Blok wajib ditulis dan tidak boleh kosong (`E032`).

| Syarat | Terpenuhi kalau relasi |
|---|---|
| `op <ident> …` | `op`-nya salah satu nilai itu |
| `tech "<s>" …` | `tech`-nya sama persis dengan salah satu string itu |
| `tags "<s>" …` | punya salah satu tag itu |

Syarat lain adalah `E030`, dan syarat yang ditulis dua kali adalah `E033`.

### 15.5 `allow`

`allow <path> -> <path> "<alasan>"` mengecualikan relasi yang pemulanya ada di path kiri dan targetnya ada di path kanan, keturunan termasuk, dari semua `forbid` dan `require` di rule yang sama. Untuk `forbid cycle`, relasi itu tidak ikut membentuk graf.

- Alasan wajib ditulis (`E032`), supaya setiap pengecualian punya penjelasan.
- `allow` hanya berlaku di rule tempat ia ditulis.
- `allow` yang tidak lagi mengecualikan pelanggaran apa pun mendapat warning `W050`, supaya pengecualian lama tidak menumpuk.

### 15.6 Hasil

Rule dicek setelah model selesai dibangun, dan hanya kalau tidak ada error lain. Pelanggaran adalah error (§8.3), tapi model tetap dihasilkan. Alat boleh menampilkan peta beserta pelanggarannya, dan CLI tetap keluar dengan kode `1`.

---

## 16. Rencana versi berikutnya

Bagian ini **belum normatif**.

- **Envelope respons**, mis. `{ success, statusCode, data }` yang membungkus semua respons sukses, belum punya atribut. Kandidatnya atribut di container yang diwariskan seperti `auth`.
- **Protokol lain** (gRPC, GraphQL, WebSocket) direncanakan sebagai atribut saudara `http` di `form endpoint`, bukan form baru.
- **Ekspor OpenAPI** dari CLI, berdasarkan `code.http` dan rujukan tipe (§6.6) ke elemen berform `struct`.
- **Flow bercabang** (alternatif, opsional, paralel). Sementara ini, setiap jalur ditulis sebagai flow terpisah. Dibahas di [a-man-called-q/dim#2](https://github.com/a-man-called-q/dim/issues/2).
- **Deployment view**: di mana container berjalan (region, cluster, node). Dibahas di [a-man-called-q/dim#3](https://github.com/a-man-called-q/dim/issues/3).

**Di luar bahasa.** Hal-hal berikut sengaja tidak diatur di spesifikasi ini. Semuanya bagian dari alat yang memakainya:

- styling: warna, ikon, dan gaya garis, dengan selector berdasarkan field di output JSON (`kind`, `tags`, `shape`, `external`, `ui`, `op`),
- layout dan posisi kotak di peta,
- format diff antara model dasar dan turunannya (§11.3),
- format diagnostik untuk alat lain, dan perilaku editor selama teks punya error.
