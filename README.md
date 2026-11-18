# dim language

**dim** (*Diagram In Markup*) is a text language for describing software architecture as **one model you can zoom**, from the people and systems at the top down to the functions in your code. It borrows its levels from the [C4 model](https://c4model.com), but all four C4 levels live in a single model instead of separate diagrams.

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

customer -> shop.web "Shops";
shop.web -> shop.api "POST /orders" { op call; data push "Order"; data pull "OrderId" }
shop.api.orders.save -> shop.db "INSERT orders" { op write; data "Order" }
```

The last relation starts at the `save_order()` function. When the map is zoomed out to containers, it shows up as `api → db`. Zoomed out to systems, it disappears inside the `shop` box. Arrows at higher levels are never written by hand: dim derives them from the more detailed relations.

## Core ideas

- **One model for every level.** `system`, `container`, `component`, and `code` nest inside one model, and the map can be opened or closed at any level.
- **Write each relation at the most detailed level you know.** If you only know the container, write it from the container. Once you know the function, write it from the function. Higher levels are derived, so they can't go stale or contradict the details.
- **Arrows and data are recorded separately.** An arrow points from whoever starts the interaction. What flows is written with `data push` or `data pull`, so `api -> db { op read }` points from `api` even though the data flows out of `db`.
- **Plain text.** A model can be diffed, reviewed in a pull request, and checked in CI with `dim check`. A typo in an attribute or a path is an error, not a box that is quietly wrong.

## What you can write

| | |
|---|---|
| Elements | `person`, `system`, `container`, `component`, `code`, with `description`, `tech`, `tags`, `shape`, `external`, `ui` |
| Relations | `op` (`call`, `read`, `write`, `publish`, `subscribe`, `extends`, `implements`, …) and `data push`/`pull` |
| Code level | classes, interfaces, functions, methods, and fields, with parameters, return values, and errors |
| HTTP endpoints | method and path, `auth`, `rate`, inputs, and responses, inherited from containers and controllers |
| Flows | a sequence of relations as a user journey, highlighted at every zoom level |
| File composition | `import` and `extend` to split a model, `amends` and `remove` for derived models (e.g. a *to-be* architecture) |
| Rules | architecture rules checked by `dim check`: `forbid` a relation, a data flow, or a cycle, `require` attributes on relations, and `allow` exceptions with a reason |

## Getting started

The language documentation lives in [`apps/docs`](apps/docs/src/content/docs) and is written in Indonesian. Run it with `moon run docs:dev`.

- [What dim is](apps/docs/src/content/docs/mulai/apa-itu-dim.md)
- [Your first model](apps/docs/src/content/docs/mulai/index.md)
- [Modeling a system](apps/docs/src/content/docs/menulis/memodelkan.md)
- [Language specification](apps/docs/src/content/docs/referensi/spesifikasi.md)

The `dim` CLI validates a model and prints it as JSON. It needs [Rust](https://rustup.rs):

```bash
cargo install --git https://github.com/a-man-called-q/dim dim-cli
```

```bash
dim check model.dim
```

```bash
dim parse model.dim > model.json
```

A multi-file example model is in [`examples/shop`](examples/shop), with its architecture rules in [`rules.dim`](examples/shop/rules.dim):

```bash
dim check examples/shop/rules.dim
```

## Status

- **Language v0.4**: parser, CLI, and documentation.
- **Specification v0.5**: a draft. It adds a version declaration, `this`, `source`, type references, `unset`, a canonical text form, and architecture rules. Only rules are implemented so far.
- **Editor**: [`apps/editor`](apps/editor) is being built on [Exact](https://github.com/expo/exact), for the web and macOS. Its plan is in [RENCANA.md](apps/editor/RENCANA.md).

## Developing this repo

| Path | Contents |
|---|---|
| `crates/dim` | library: lexer, parser, analysis, JSON output |
| `crates/dim-cli` | the `dim` binary |
| `crates/dim-wasm` | the dim compiler for WebAssembly, used by the web editor |
| `crates/dim-map` | the zoom map in Rust: relation lifting, layout, arrow shapes (counterpart of `packages/zoom-map`) |
| `crates/dim-edit` | edits on the map: rewrites `.dim` text to add, rename, move, and delete elements and relations |
| `packages/zoom-map` | the zoom map (model, layout, render, controller, CSS), used by the docs and the web editor |
| `apps/docs` | the language documentation site (Astro + Starlight) |
| `apps/editor` | the dim editor on Exact, for the web and macOS |
| `apps/web-editor` | the old web editor (Vite + CodeMirror), to be replaced by `apps/editor` |
| `examples/shop/` | a multi-file example model: `main.dim`, its derived `to-be.dim`, and its rules in `rules.dim` |

### Setup

Tools are pinned with [proto](https://moonrepo.dev/proto) (`.prototools`), and tasks run through [moon](https://moonrepo.dev/moon).

```bash
proto use
bun install
moon setup   # wasm32-unknown-unknown target and wasm-bindgen-cli for crates/dim-wasm
```

The repo also registers the [Astro Docs](https://docs.astro.build/en/guides/build-with-ai/) MCP server in `.mcp.json`, so AI agents can read current Astro documentation while working on `apps/docs`.

### Tasks

```bash
moon run :check :lint :test :format   # every project
moon run dim:test                     # one project
moon run dim-cli:smoke                # the CLI against examples/shop/
moon run dim-cli:build                # release binary at target/release/dim
moon run docs:dev                     # docs site at http://localhost:4321
moon run docs:build                   # static build to apps/docs/dist
moon run docs:example-json            # zoom map and diff data for the docs, from examples/shop/
moon run dim-wasm:build               # wasm compiler to apps/web-editor/src/wasm (gitignored)
moon run web-editor:dev               # old web editor at http://localhost:5173
moon run editor:dev                   # Exact editor for the web, rebuilt on every save
moon run editor:mac                   # Exact editor for macOS
moon run editor:test-web              # app.test.contract tests on the web (also: editor:test-mac)
```

`apps/editor` uses an Exact checkout at `~/src/exact` (override it with `EXACT`). Its web tests need `CHROME` set to the path of Chrome or Edge.

The "Dokumentasi" link in the old web editor only shows when `VITE_DOCS_URL` is set, for example `VITE_DOCS_URL=https://docs.example.com moon run web-editor:build`.
