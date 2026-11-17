# dim

Bahasa untuk mendeskripsikan arsitektur software sebagai satu model hierarkis yang bisa di-zoom, terinspirasi [C4 model](https://c4model.com). Spesifikasi bahasa ada di [apps/docs/src/content/docs/referensi/spesifikasi.md](apps/docs/src/content/docs/referensi/spesifikasi.md), dan versi situsnya bisa dijalankan dengan `moon run docs:dev`.

## Struktur

| Path | Isi |
|---|---|
| `crates/dim` | library: lexer, parser, analisis, output JSON |
| `crates/dim-cli` | binary `dim` |
| `crates/dim-wasm` | compiler dim untuk WebAssembly, dipakai editor web |
| `crates/dim-map` | peta zoom di Rust: lifting relasi, layout, bentuk panah (padanan `packages/zoom-map`) |
| `crates/dim-edit` | edit lewat peta: menulis ulang teks `.dim` untuk menambah, mengganti nama, memindah, dan menghapus elemen dan relasi, dipakai `apps/mac` dan `apps/editor` |
| `packages/zoom-map` | peta zoom (model, layout, render, controller, CSS), dipakai docs dan editor |
| `apps/docs` | situs dokumentasi (Astro + Starlight), termasuk spesifikasi bahasa |
| `apps/web-editor` | editor web (Vite + CodeMirror 6): tulis `.dim` di kiri, peta zoom langsung di kanan |
| `apps/mac` | app macOS (gpui-ce): buka file `.dim`, lihat peta zoom-nya, peta ikut berubah saat file disimpan |
| `apps/editor` | editor baru di [Exact](https://github.com/expo/exact): satu app untuk web dan macOS, dengan `dim` dan `dim-map` sebagai data Rust. Sedang dibangun untuk menggantikan `apps/web-editor` dan `apps/mac`; yang belum pindah ada di [apps/editor/RENCANA.md](apps/editor/RENCANA.md) |
| `examples/shop/` | contoh model multi-file: `main.dim` dan turunannya `to-be.dim` (juga dikompilasi di test, dan dimuat editor web saat pertama dibuka) |

## Setup

Tool dipin lewat [proto](https://moonrepo.dev/proto) (`.prototools`), task dijalankan lewat [moon](https://moonrepo.dev/moon).

```bash
proto use
bun install
moon setup   # target wasm32-unknown-unknown dan wasm-bindgen-cli untuk crates/dim-wasm
```

Repo ini juga mendaftarkan server MCP [Astro Docs](https://docs.astro.build/en/guides/build-with-ai/) di `.mcp.json`, supaya agent AI bisa membaca dokumentasi Astro terbaru saat mengerjakan `apps/docs`.

## Task

```bash
moon run :check :lint :test :format   # semua project
moon run dim:test                     # satu project
moon run dim-cli:smoke                # CLI terhadap examples/shop/
moon run dim-cli:build                # binary release di target/release/dim
moon run docs:dev                     # situs docs di http://localhost:4321
moon run docs:build                   # build statis ke apps/docs/dist
moon run dim-wasm:build               # compiler wasm ke apps/web-editor/src/wasm (di-gitignore)
moon run web-editor:dev               # editor web di http://localhost:5173
moon run web-editor:build             # build statis ke apps/web-editor/dist
moon run mac:dev                      # app Mac dengan examples/shop/main.dim
moon run mac:bundle                   # target/release/dim.app
moon run editor:dev                   # editor Exact versi web, dibangun ulang tiap simpan
moon run editor:mac                   # editor Exact versi macOS
moon run editor:test-web              # tes app.test.contract di web (juga: editor:test-mac)
```

`apps/editor` memakai checkout Exact di `~/src/exact` (variabel `EXACT` menggantinya), dan tes web-nya butuh `CHROME` berisi path ke Chrome atau Edge.

Tautan "Dokumentasi" di editor hanya tampil kalau `VITE_DOCS_URL` diisi, misalnya `VITE_DOCS_URL=https://docs.example.com moon run web-editor:build`.

CLI:

```bash
cargo run -q -p dim-cli -- parse examples/shop/main.dim
cargo run -q -p dim-cli -- check examples/shop/to-be.dim
```
