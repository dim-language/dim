---
title: Spesifikasi bahasa
description: Spesifikasi normatif bahasa dim v0.1, dari struktur leksikal sampai semantik zoom.
---

Versi: **0.1 (draft)** · Ekstensi file: `.dim`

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
| `import`, `extend`, `amends`, `remove`, `flow`, `this` | dicadangkan untuk versi berikutnya (§11) |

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
              | attribute ;
compound      = element_head block
              | relation_head block ;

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
| `::` | apa pun | relation |
| `IDENT` | `.`, `->`, atau `:` | relation |
| `IDENT` | lainnya | attribute |

Contoh: `tech "Next.js"` adalah atribut, sedangkan `tech -> db` adalah relasi dari elemen bernama `tech`.

### 4.4 Relasi
```dim
[<id>:] <path> -> <path> ["<label>"] [{ ... }]
```
Blok relasi hanya boleh berisi atribut.

`<id>:` opsional, untuk memberi relasi nama yang stabil supaya bisa dirujuk (mis. oleh `flow` nanti). Lihat §9 untuk id default kalau tidak ditulis.

```dim
checkout_post: button -> handler "POST /checkout" { op call }
```

**Arah panah = siapa yang memulai interaksi**, bukan arah aliran data. `api -> db { op read }` berarti `api` yang membaca dari `db`; datanya mengalir dari `db` ke `api`, tapi panahnya tetap `api -> db`. Arah data dinyatakan lewat atribut `data` (§6.3).

### 4.5 Atribut
```dim
<key> [value ...]
```
Atribut adalah pasangan key dengan nol atau lebih nilai. Atribut tanpa nilai disebut *flag* (misalnya `external`). Atribut yang dikenal dan tipenya ada di §6. Atribut di top-level file adalah error di v0.1.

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

Atribut di luar daftar ini adalah **error** di v0.1. Ini disengaja supaya typo (`desciption`) langsung ketahuan; atribut bebas bisa ditaruh di `tags`.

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

Setiap atribut paling banyak muncul **satu kali** per elemen. Duplikat adalah error.

### 6.2 Atribut relasi

| Atribut | Nilai | Keterangan |
|---|---|---|
| `op` | 1 IDENT | jenis interaksi, lihat di bawah |
| `data` | `[push\|pull]` + ≥0 STRING | aliran data, lihat §6.3 |
| `tech` | 1 STRING | protokol/teknologi, mis. `"HTTPS/JSON"` |
| `description` | 1 STRING | penjelasan tambahan |
| `tags` | ≥1 STRING | label bebas |

Setiap atribut relasi paling banyak muncul satu kali, **kecuali `data`** yang boleh muncul berkali-kali.

Nilai `op` yang dikenal:

| `op` | Arti (dari sisi pemula interaksi) |
|---|---|
| `use` | interaksi umum (default kalau `op` tidak ditulis) |
| `call` | panggilan sinkron (fungsi, HTTP, RPC) |
| `read` | mengambil data dari target |
| `write` | mengirim/menyimpan data ke target |
| `publish` | mengirim pesan async ke target (queue, topic) |
| `subscribe` | menerima pesan async dari target |

Nilai `op` lain menghasilkan **warning** dan tetap diteruskan apa adanya ke output.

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
| `E011` | id duplikat di antara saudara |
| `E020` | path tidak bisa di-resolve |
| `E021` | relasi ke diri sendiri (`a -> a`) |
| `E022` | relasi antara elemen dan leluhur/keturunannya sendiri (mis. `shop.api.orders -> shop.api`) |
| `E023` | id relasi eksplisit duplikat (id eksplisit unik di seluruh model) |
| `E030` | atribut tidak dikenal |
| `E031` | atribut tidak berlaku untuk jenis elemen ini |
| `E032` | jumlah/tipe nilai atribut salah |
| `E033` | atribut duplikat (kecuali `data` di relasi) |
| `E034` | atribut di top-level, atau elemen/relasi di dalam blok relasi |
| `E035` | arah `data` tidak ditulis dan tidak bisa diambil dari `op` (`call`, `use`, atau `op` tak dikenal) |

`E022` ada karena relasi seperti itu selalu hilang saat lifting (kedua ujung naik ke node yang sama) dan hampir pasti kesalahan model.

### 8.2 Warning (output tetap dihasilkan)

| Kode | Kondisi |
|---|---|
| `W001` | nilai `shape` tidak dikenal |
| `W002` | nilai `op` tidak dikenal |
| `W003` | arah `data` yang ditulis bertentangan dengan arah default `op` (mis. `op read; data push`) |
| `W010` | `person` terhubung ke container, component, atau code, tapi tidak ada elemen bertanda `ui` di jalur dari elemen itu naik sampai container-nya. Relasi ke `person` atau `system` tidak diperiksa. |
| `W011` | nama di scope dalam menutupi nama di scope luar dan dipakai di path. Pesan warning menyarankan path absolut ke elemen yang tertutup. |

Setiap diagnostik menyertakan lokasi sumber (file, baris, kolom, rentang).

---

## 9. Format output (JSON)

Parser menghasilkan satu dokumen JSON:

```json
{
  "version": "0.1",
  "nodes": [
    {
      "id": "shop.api.orders.repo.find",
      "kind": "code",
      "name": "find_by_id()",
      "parent": "shop.api.orders.repo",
      "description": null,
      "tech": null,
      "shape": "box",
      "tags": [],
      "external": false,
      "ui": false,
      "span": { "file": "shop.dim", "line": 24, "col": 9, "endLine": 24, "endCol": 34 }
    }
  ],
  "edges": [
    {
      "id": "shop.api.orders.repo.find->shop.db#0",
      "from": "shop.api.orders.repo.find",
      "to": "shop.db",
      "label": "SELECT orders",
      "op": "read",
      "data": [
        { "dir": "pull", "payload": ["Order"] }
      ],
      "tech": null,
      "description": null,
      "tags": [],
      "span": { "file": "shop.dim", "line": 41, "col": 1, "endLine": 41, "endCol": 56 }
    }
  ]
}
```

Aturan:
- `nodes` berurutan sesuai urutan kemunculan di sumber (pre-order). Parent selalu muncul sebelum anaknya.
- `parent` bernilai `null` untuk elemen top-level.
- `from`/`to` selalu path lengkap ke elemen yang ditulis, **tidak pernah** di-lift oleh parser.
- `op` selalu terisi (`"use"` kalau tidak ditulis).
- `data` berisi satu entri per atribut `data`, dengan `dir` yang sudah diisi (dari tulisan atau default `op`). Kalau tidak ada atribut `data` tapi `op` punya arah default, `data` berisi satu entri dengan `payload: []`. Kalau keduanya tidak ada, `data` bernilai `[]`.
- `from`/`to` ditulis tanpa `::`, meskipun di sumber ditulis sebagai path absolut.
- `edges[].id`:
  - Kalau relasi punya id eksplisit (`checkout_post: a -> b`), itu id-nya.
  - Kalau tidak, id default adalah `<from>-><to>#<k>`, dengan `k` urutan kemunculan (mulai 0) di antara **semua** relasi yang punya pasangan `from`/`to` sama, termasuk yang punya id eksplisit.
  - Id default stabil terhadap penambahan, penghapusan, atau pemindahan relasi lain. Id baru berubah kalau ujung relasinya sendiri berubah, atau kalau urutan relasi dengan pasangan `from`/`to` yang sama berubah.
  - Id default selalu mengandung `->`, jadi tidak pernah bentrok dengan id eksplisit (yang berupa IDENT).
- `span.file` adalah path file sumber, relatif terhadap file utama yang diberikan ke parser.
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
- Kalau `vis(a) == vis(b)`: edge **internal**, tidak digambar.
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

## 11. Rencana versi berikutnya

Bagian ini **belum normatif**. Isinya arah desain yang sudah disepakati supaya keputusan v0.1 tidak menghalanginya. Keyword yang dipakai di sini sudah dicadangkan di §3.5.

### 11.1 Komposisi: `import` dan `extend` (v0.2)

Untuk memecah model besar ke beberapa file.

```dim
// main.dim
import "systems/shop.dim";
import "systems/payment.dim";

extend shop.api {
  component audit "Audit Log";
  audit -> ::shop.db "Simpan log" { op write; data "AuditEntry" }
}
```

- `import "<path>";` menggabungkan semua elemen dan relasi top-level dari file itu ke model yang sama. Path relatif terhadap file yang meng-import. Satu file hanya dimuat sekali walau di-import berkali-kali; import melingkar adalah error.
- Top-level id yang sama dideklarasikan di dua file adalah error. Untuk menambah isi elemen yang sudah ada, pakai `extend`.
- `extend <path> { … }` membuka kembali elemen yang sudah dideklarasikan (di file mana pun) untuk menambah anak, relasi, atau atribut yang **belum** diisi. Mengisi ulang atribut yang sudah ada adalah error, supaya pemecahan file tidak diam-diam mengubah isi.
- Path di `extend` di-resolve seperti path relasi.

### 11.2 Varian: `amends` (v0.2 atau v0.3)

Terinspirasi `amends` di Pkl: satu file menjadi **turunan** dari model lain, lalu mengubahnya. Kasus pakainya: arsitektur *as-is* vs *to-be*, proposal migrasi, atau varian per environment.

```dim
// to-be.dim
amends "as-is.dim";

extend shop.api {
  tech "Go";                     // boleh menimpa, karena file ini amends
  component audit "Audit Log";
}

remove shop.legacy_worker;       // hapus elemen beserta anak dan relasinya
remove checkout_post;            // hapus relasi lewat id eksplisit
```

- File dengan `amends` dimulai dari model lengkap file dasar, lalu menerapkan perubahannya. File dasar tetap bisa dipakai sendiri.
- Di dalam file `amends`, `extend` boleh **menimpa** atribut, dan `remove` boleh menghapus elemen atau relasi.
- Karena id elemen (path) dan id relasi (§9) stabil, frontend bisa menampilkan **diff** antara model dasar dan turunannya: apa yang ditambah, diubah, dan dihapus.
- Bedanya dengan Pkl: di Pkl, `amends` dan `extends` bekerja di level modul, dan `amends` tidak boleh menambah properti baru. Di `dim`, `extend` bekerja di level elemen, sedangkan `amends` di level file dan boleh menambah elemen baru, karena arsitektur memang berevolusi.

Belum diputuskan: apakah `import` dan `amends` boleh dipakai di file yang sama, dan bagaimana urutan penerapannya.

### 11.3 `flow` (v0.2)

Menandai urutan relasi sebagai satu user journey yang bisa di-highlight di semua level zoom. Step merujuk id relasi.

```dim
flow checkout "Checkout" {
  step checkout_click;
  step checkout_post;
  step save_order;
}
```

Saat zoom out, step yang edge-nya menjadi internal (§10.2) ikut tersembunyi, dan step berurutan yang di-lift ke pasangan node yang sama digabung.

### 11.4 Di luar bahasa

- **Styling** tidak masuk bahasa. Warna, ikon, dan gaya garis diatur di konfigurasi/theme frontend, dengan selector berdasarkan field yang sudah ada di output JSON: `kind`, `tags`, `shape`, `external`, `ui`, `op`.
- **Petunjuk layout** ditunda sampai frontend ada dan masalah layout yang konkret sudah kelihatan.
