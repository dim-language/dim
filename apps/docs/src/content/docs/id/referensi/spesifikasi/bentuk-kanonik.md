---
title: Bentuk kanonik
description: Satu bentuk teks untuk setiap model dim, termasuk urutan isi blok.
---

## 17. Bentuk kanonik

Setiap teks dim yang valid punya **satu** bentuk kanonik. `dim fmt` menghasilkan bentuk ini, dan alat yang menulis teks dim (misalnya editor yang mengedit lewat peta) wajib menulis bagian yang ia ubah dalam bentuk ini.

Formatter mengubah spasi, baris baru, indentasi, dan **urutan statement di dalam blok**. Formatter tidak pernah mengubah id, nama, prosa, nilai, path, atau komentar, jadi model hasil parse-nya sama persis kecuali `spans`. Memformat teks yang sudah kanonik tidak mengubah apa-apa.

Formatter hanya bekerja pada teks yang valid. Teks dengan error tidak diformat.

### 17.1 Tata letak

1. **File.** UTF-8 tanpa BOM, baris baru `\n`, diakhiri tepat satu `\n`, tanpa spasi di akhir baris di luar literal dan komentar.
2. **Indentasi.** Dua spasi per tingkat blok, tanpa tab.
3. **Satu statement per baris.** Setiap statement dimulai di baris baru.
4. **Blok berisi.** Tulis `{` setelah kepala statement dengan satu spasi. Mulai isi di baris berikutnya, satu tingkat lebih dalam. Tulis `}` di baris tersendiri, sejajar dengan awal baris yang memuat `{`.
5. **Relasi panjang.** Jika kepala relasi beserta indentasi dan ` {` atau `;` melebihi 80 karakter, tulis `id:` di baris tersendiri. Indentasi sumber dan baris `-> tujuan` satu tingkat. Label yang tidak muat pindah ke baris berikutnya dengan indentasi yang sama. Isi blok satu tingkat lebih dalam dari panah.
6. **Blok kosong** pada elemen atau relasi tidak ditulis: `container db "Orders DB";` hanya valid kalau elemen itu tidak punya properti wajib. `extend`, `flow`, `environment`, dan cabang flow selalu memakai blok.
7. **Spasi dalam baris.** Token dipisah satu spasi, kecuali: tanpa spasi di sekitar `.`, setelah `::` di awal path, sebelum `;`, `,`, `:` member, dan `[]`; tanpa spasi di dalam `<` `>`; `:` id relasi menempel ke id-nya; satu spasi setelah `,`.
8. **Baris kosong.** Satu baris kosong wajib ada di antara kelompok statement ([§17.2](#172-urutan-isi-blok)), dan di sekitar elemen, relasi, atau `extend` yang ditulis dengan blok banyak baris. Di tempat lain, baris kosong yang ditulis penulis dipertahankan, paling banyak satu berturut-turut. Tidak ada baris kosong di awal file, tepat setelah `{`, atau tepat sebelum `}`.
9. **Komentar.** Isinya tidak diubah. Komentar menempel ke statement di bawahnya dan ikut berpindah bersamanya. Komentar di akhir baris tetap di baris itu, dipisah satu spasi.
10. **Prosa multi-baris.** `"""` pembuka di akhir baris propertinya. Baris isi dan `"""` penutup diindentasi satu tingkat lebih dalam dari propertinya.
11. **`meta`.** Isinya ditulis sebagai JSON dengan indentasi dua spasi, key dalam urutan tulisan.
12. **Baris panjang.** Targetnya 80 karakter termasuk indentasi. Baris lanjutan menjorok satu tingkat. String, path, dan komentar tetap utuh meskipun lebih panjang. Ukuran jendela tidak memengaruhi hasil.

### 17.2 Urutan isi blok

Formatter mempertahankan urutan semua statement di tingkat atas, termasuk `import`, `extend`, `remove`, dan deklarasi di `dim.config`. Urutan ini menentukan kapan target tersedia dan bagaimana style diterapkan.

Di dalam blok, formatter hanya mengurutkan rangkaian properti dan member yang bersebelahan. Elemen anak, relasi, `extend`, `unset`, `deploy`, `omit`, langkah dan cabang flow tetap di tempatnya. Misalnya, `unset description` harus tetap mendahului nilai penggantinya. Urutan relasi tetap sama meski ditulis di tingkat yang berbeda.

1. **Properti**, dalam urutan tetap: `description`, `role`, baris protokol endpoint, `paradigm`, properti khusus kind (dalam urutan tabelnya di bab masing-masing), `tech`, `tags`, `external`, `source`, `verify`, `meta`.
2. **Member**, dalam urutan tabel [§7.4](/id/referensi/spesifikasi/level-kode/#74-member) dan [§10.3](/id/referensi/spesifikasi/endpoint/#103-http). Member sejenis tetap dalam urutan tulisan, karena urutan `param` dan `field` bermakna.

Dalam blok relasi, urutannya adalah `op`, `data` (dalam urutan tulisan), `tech`, `description`, `tags`, `meta`. Properti runtime menyusul sesuai urutan tulisan.

### 17.3 Contoh

Contoh ini memakai `dim.config` dengan tech `postgres` dan `kotlin`, serta tag `pci`.

Sebelum:

```dim
dim "0.6";
system shop "Online Shop"{
  container db "Orders DB" { tags pci ; role database; tech postgres;}
  saveOrder:api.orders->db { data push string; op write; }
  container api "API" {
    tech kotlin;
    component orders "Orders" { description "Menyimpan order."; }
    role service;
  }
}
```

Sesudah:

```dim
dim "0.6";

system shop "Online Shop" {
  container db "Orders DB" {
    role database;
    tech postgres;
    tags pci;
  }

  saveOrder: api.orders -> db {
    op write;
    data push string;
  }

  container api "API" {
    tech kotlin;

    component orders "Orders" {
      description "Menyimpan order.";
    }

    role service;
  }
}
```

Formatter mengurutkan properti `db` dan `saveOrder`. Relasi tetap di atas `api`, dan `role service` tetap di bawah `orders`.
