# dim

Bahasa untuk mendeskripsikan arsitektur software sebagai satu model hierarkis yang bisa di-zoom, terinspirasi [C4 model](https://c4model.com). Spesifikasi bahasa ada di [apps/docs/src/content/docs/referensi/spesifikasi.md](apps/docs/src/content/docs/referensi/spesifikasi.md), dan versi situsnya bisa dijalankan dengan `moon run docs:dev`.

## Struktur

| Path | Isi |
|---|---|
| `crates/dim` | library: lexer, parser, analisis, output JSON |
| `crates/dim-cli` | binary `dim` |
| `apps/docs` | situs dokumentasi (Astro + Starlight), termasuk spesifikasi bahasa |
| `examples/shop/` | contoh model multi-file: `main.dim` dan turunannya `to-be.dim` (juga dikompilasi di test) |

## Setup

Tool dipin lewat [proto](https://moonrepo.dev/proto) (`.prototools`), task dijalankan lewat [moon](https://moonrepo.dev/moon).

```bash
proto use
bun install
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
```

CLI:

```bash
cargo run -q -p dim-cli -- parse examples/shop/main.dim
cargo run -q -p dim-cli -- check examples/shop/to-be.dim
```
