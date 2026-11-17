# dim language

**dim** (*Diagram In Markup*) adalah bahasa teks untuk menulis arsitektur software sebagai **satu model yang bisa di-zoom**, mulai dari orang dan sistem sampai fungsi di dalam kode. Konsepnya diambil dari [C4 model](https://c4model.com). Bedanya, keempat level C4 ada di satu model, bukan digambar sebagai diagram terpisah.

```dim
person customer "Customer";

system shop "Online Shop" {
  container web "Web App" { tech "Next.js"; ui }
  container api "API" {
    tech "Rust/axum";
    component orders "Orders" {
      code save "save_order()";
    }
  }
  container db "Postgres" { shape database }
}

customer -> shop.web "Belanja";
shop.web -> shop.api "POST /orders" { op call; data push "Order"; data pull "OrderId" }
shop.api.orders.save -> shop.db "INSERT orders" { op write; data "Order" }
```

Relasi terakhir ditulis dari fungsi `save_order()`. Kalau peta di-zoom out sampai level container, relasi itu tampil sebagai `api → db`. Kalau di-zoom out sampai level sistem, ia masuk ke dalam kotak `shop`. Panah di level atas tidak pernah ditulis, karena semuanya dihitung dari relasi yang lebih detail.

## Ide dasarnya

- **Satu model untuk semua level.** `system`, `container`, `component`, dan `code` ditulis bersarang dalam satu model, dan peta bisa dibuka atau ditutup di level mana pun.
- **Relasi ditulis di level paling detail yang kamu tahu.** Kalau baru tahu container-nya, tulis dari container. Kalau sudah tahu fungsinya, tulis dari fungsi. Level di atasnya diturunkan otomatis, jadi diagram level tinggi tidak bisa basi atau bertentangan dengan detailnya.
- **Panah dan data dicatat terpisah.** Arah panah menunjukkan siapa yang memulai interaksi. Data yang mengalir ditulis dengan `data push` atau `data pull`, jadi `api -> db { op read }` tetap ditulis dari `api` walaupun datanya mengalir dari `db`.
- **Teks biasa.** Model bisa di-diff, di-review di pull request, dan dicek di CI dengan `dim check`. Typo pada atribut atau path langsung jadi error, bukan kotak yang diam-diam salah.

## Yang bisa ditulis

| | |
|---|---|
| Elemen | `person`, `system`, `container`, `component`, `code`, dengan `description`, `tech`, `tags`, `shape`, `external`, `ui` |
| Relasi | `op` (`call`, `read`, `write`, `publish`, `subscribe`, `extends`, `implements`, …) dan `data push`/`pull` |
| Level kode | class, interface, function, method, field, lengkap dengan parameter, nilai kembali, dan error |
| Endpoint HTTP | method dan path, `auth`, `rate`, input, dan respons, diwariskan dari container dan controller |
| Alur | urutan relasi sebagai user journey, yang bisa disorot di setiap level zoom |
| Komposisi file | `import` dan `extend` untuk memecah model, serta `amends` dan `remove` untuk model turunan (mis. arsitektur *to-be*) |

## Mulai

Dokumentasi bahasanya ada di [`apps/docs`](apps/docs/src/content/docs), dan bisa dijalankan dengan `moon run docs:dev`:

- [Apa itu dim](apps/docs/src/content/docs/mulai/apa-itu-dim.md)
- [Model pertama](apps/docs/src/content/docs/mulai/index.md)
- [Cara memodelkan sistem](apps/docs/src/content/docs/menulis/memodelkan.md)
- [Spesifikasi bahasa](apps/docs/src/content/docs/referensi/spesifikasi.md)

CLI `dim` memvalidasi model dan menghasilkan model JSON-nya. CLI ini butuh [Rust](https://rustup.rs):

```bash
cargo install --git https://github.com/a-man-called-q/dim dim-cli
```

```bash
dim check model.dim
```

```bash
dim parse model.dim > model.json
```

Contoh model multi-file ada di [`examples/shop`](examples/shop).

## Status

- **Bahasa v0.4**: parser, CLI, dan dokumentasi.
- **Spesifikasi v0.5**: masih draf, belum diimplementasikan. Isinya deklarasi versi, `this`, `source`, rujukan tipe, `unset`, dan bentuk kanonik.
- **Editor**: [`apps/editor`](apps/editor) sedang dibangun di [Exact](https://github.com/expo/exact), untuk web dan macOS. Rencananya ada di [RENCANA.md](apps/editor/RENCANA.md).

## Mengembangkan repo ini

| Path | Isi |
|---|---|
| `crates/dim` | library: lexer, parser, analisis, output JSON |
| `crates/dim-cli` | binary `dim` |
| `crates/dim-wasm` | compiler dim untuk WebAssembly, dipakai editor web |
| `crates/dim-map` | peta zoom di Rust: lifting relasi, layout, bentuk panah (padanan `packages/zoom-map`) |
| `crates/dim-edit` | edit lewat peta: menulis ulang teks `.dim` untuk menambah, mengganti nama, memindah, dan menghapus elemen dan relasi |
| `packages/zoom-map` | peta zoom (model, layout, render, controller, CSS), dipakai docs dan editor web |
| `apps/docs` | situs dokumentasi bahasa (Astro + Starlight) |
| `apps/editor` | editor dim di Exact, untuk web dan macOS |
| `apps/web-editor` | editor web lama (Vite + CodeMirror), akan digantikan `apps/editor` |
| `examples/shop/` | contoh model multi-file: `main.dim` dan turunannya `to-be.dim` |

### Setup

Tool dipin lewat [proto](https://moonrepo.dev/proto) (`.prototools`), dan task dijalankan lewat [moon](https://moonrepo.dev/moon).

```bash
proto use
bun install
moon setup   # target wasm32-unknown-unknown dan wasm-bindgen-cli untuk crates/dim-wasm
```

Repo ini juga mendaftarkan server MCP [Astro Docs](https://docs.astro.build/en/guides/build-with-ai/) di `.mcp.json`, supaya agent AI bisa membaca dokumentasi Astro terbaru saat mengerjakan `apps/docs`.

### Task

```bash
moon run :check :lint :test :format   # semua project
moon run dim:test                     # satu project
moon run dim-cli:smoke                # CLI terhadap examples/shop/
moon run dim-cli:build                # binary release di target/release/dim
moon run docs:dev                     # situs docs di http://localhost:4321
moon run docs:build                   # build statis ke apps/docs/dist
moon run docs:example-json            # data peta zoom dan tabel diff di docs, dari examples/shop/
moon run dim-wasm:build               # compiler wasm ke apps/web-editor/src/wasm (di-gitignore)
moon run web-editor:dev               # editor web lama di http://localhost:5173
moon run editor:dev                   # editor Exact versi web, dibangun ulang tiap simpan
moon run editor:mac                   # editor Exact versi macOS
moon run editor:test-web              # tes app.test.contract di web (juga: editor:test-mac)
```

`apps/editor` memakai checkout Exact di `~/src/exact` (variabel `EXACT` menggantinya), dan tes web-nya butuh `CHROME` berisi path ke Chrome atau Edge.

Tautan "Dokumentasi" di editor web lama hanya tampil kalau `VITE_DOCS_URL` diisi, misalnya `VITE_DOCS_URL=https://docs.example.com moon run web-editor:build`.
