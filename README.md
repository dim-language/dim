# dim

Bahasa untuk mendeskripsikan arsitektur software sebagai satu model hierarkis yang bisa di-zoom, terinspirasi [C4 model](https://c4model.com). Spesifikasi bahasa ada di [docs/spec.md](docs/spec.md).

## Struktur

| Path | Isi |
|---|---|
| `crates/dim` | library: lexer, parser, analisis, output JSON |
| `crates/dim-cli` | binary `dim` |
| `docs/spec.md` | spesifikasi bahasa |
| `examples/` | contoh file `.dim` (juga dipakai sebagai fixture test) |

## Setup

Tool dipin lewat [proto](https://moonrepo.dev/proto) (`.prototools`), task dijalankan lewat [moon](https://moonrepo.dev/moon).

```bash
proto use
```

## Task

```bash
moon run :check :lint :test :format   # semua project
moon run dim:test                     # satu project
moon run dim-cli:smoke                # CLI terhadap examples/shop.dim
moon run dim-cli:build                # binary release di target/release/dim
```

CLI:

```bash
cargo run -q -p dim-cli -- parse examples/shop.dim
cargo run -q -p dim-cli -- check examples/shop.dim
```
