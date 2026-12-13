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

## Development

The CLI, editor, libraries, documentation, and examples share one checkout. Cargo manages the Rust workspace and Bun manages the JavaScript packages.

| Path | Project |
|---|---|
| `docs/` | [DIM documentation and examples](docs/) |
| `sdk/typescript/` | [TypeScript SDK](sdk/typescript/), which wraps the Rust SDK compiled to WebAssembly |
| `apps/editor/` | Exact editor |
| `crates/dim/` | Rust SDK: the language, plus the zoom map (`map` feature) and map editing (`edit` feature) |
| `apps/cli/` | [Dim CLI](apps/cli/), the `dim` command-line tool |
| `crates/dim-web/` | WebAssembly bindings for the TypeScript SDK |

The documentation includes the shop fixture used by the editor and Rust tests.

The SDK has three layers, and each one only wraps the one below it:

1. **`dim` (Rust)** holds all of the logic and all user-facing text in Indonesian and English: compiling, the zoom layout, the map state (open elements, selected flow, pinned arrow) and its view model (`dim::map::view`), map text (`dim::map::text`), and the side panels (`dim::map::inspect`).
2. **`@dim/sdk` (TypeScript)** passes JSON to and from `dim-web`. It has no DOM code and no rules of its own.
3. **`@dim/sdk/map`** is the web map component. It turns the view model into HTML and handles the camera, tabs, and controls.

The editor uses layer 1 directly; the docs compile examples using layer 2. A new map rule or string goes into `crates/dim`, not into a wrapper.

```sh
proto use
bun install --frozen-lockfile
bun run check
bun run --cwd docs build
cargo test --workspace --locked
```

### CLI

```sh
cargo install --locked --path apps/cli
dim check docs/examples/shop/main.dim
dim parse docs/examples/shop/main.dim > model.json
dim fmt docs/examples/shop/main.dim --check
```

### Editor

Set `EXACT` to a checkout of [Exact](https://github.com/expo/exact) at commit `87e54bef26a99e068ccb04cc82c9d2965fa39651`. Run `moon run editor:build` and then `bun run --cwd apps/editor start --loopback`. For web tests, set `CHROME` to the Chrome or Edge executable. Use `moon run editor:test editor:test-web editor:test-mac` on macOS.

Exact also uses `nightly-2026-08-21` with `rust-src` and `llvm-tools` to build the web artifact. The editor deployment workflow uses the `dim-editor` Cloudflare Worker and the `CLOUDFLARE_ACCOUNT_ID` and `CLOUDFLARE_API_TOKEN` repository secrets.

### SDK runtime release

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130 --locked
bun scripts/build-runtime.mjs
```

The runtime workflow uploads the generated files and manifest in `target/dim-runtime/`. When changing the runtime, bump the Rust workspace version, regenerate the bundle and copy its contents into `sdk/typescript/wasm/`. Run `bun run check` and `bun sdk/typescript/scripts/test-package.mjs` from the repository root. Commit the runtime with its source changes.

## License

Copyright (c) 2026 Muhammad Tsany Qudsi

Dim's code, documentation, examples, and original assets are licensed under the [GNU General Public License, version 2 only](LICENSE) (`GPL-2.0-only`). Third-party components retain their own licenses. See the [runtime notices](sdk/typescript/wasm/THIRD_PARTY_NOTICES.txt).
