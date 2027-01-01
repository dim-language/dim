![Dim — Diagram In Markup. One architecture model at every scale.](design/readme.svg)

# Dim

Describe software architecture in text, from the people who use a system to the functions that write its data. Dim derives the arrows at each [C4](https://c4model.com) level from the most detailed relationships you know.

## Try it locally

From this checkout with the Rust toolchain installed, run

```sh
cargo install --locked --path apps/cli
dim init my-architecture
cd my-architecture
dim check main.dim
dim dev
```

Open the local URL printed by `dim dev`. Edit and save `main.dim` to refresh the map. The starter creates a matching `dim.config` alongside this model.

```dim
dim "0.6";

person customer "Customer";

system shop "Online Shop" {
  container web "Web App" {
    role app;
  }

  container api "API" {
    role service;
  }

  container db "Postgres" {
    role database;
  }
}

browse: customer -> shop.web {
  op use;
}

placeOrder: shop.web -> shop.api "POST /orders" {
  op call;
}

saveOrder: shop.api -> shop.db "INSERT orders" {
  op write;
}
```

At the system level the customer interacts with Online Shop. Zoom in to see the call from Web App to API and the write to Postgres. Move the write down to a function as the model grows and the container map still shows API → Postgres.

## Review a change

Run these commands from the repository root after installation.

```sh
dim diff apps/docs/examples/shop/main.dim apps/docs/examples/shop/to-be.dim
dim diff --base HEAD apps/docs/examples/shop/main.dim
dim lint apps/docs/examples/review/main.dim --strict
dim render apps/docs/examples/review/main.dim --view onboarding -o onboarding.html
```

The [review example](apps/docs/examples/review/main.dim) groups elements across the hierarchy, limits an onboarding view to direct dependencies, records a design decision, and rejects direct app access to databases. [Read the language guide](apps/docs/src/content/docs/referensi/spesifikasi/arsitektur.md) for the syntax.

- [Optional Lean verification](apps/cli/README.md#dim-verify) links a trusted Lean file to a system, component or code unit. The [example](apps/docs/examples/lean/) keeps bindings and theorems separate from the base architecture.
- [Semantic diff](apps/cli/DIFF.md) compares compiled models from files or Git. Optional `meta.stableId` tracks elements across moves.
- [Rust and TypeScript checks](apps/cli/README.md#try-rust-and-typescript-checks) compare the model with local function signatures, methods and fields. The [mixed-language example](apps/docs/examples/symbols/) checks a TypeScript cart and Rust orders module together.
- [Interactive HTML](apps/cli/RENDER.md) works offline and preserves zoom, inspection and flow highlighting.
- [Rust language server](crates/dim-lsp/) and [VS Code extension](packages/vscode/) provide diagnostics, completion, rename and navigation.
- [MCP server](crates/dim-mcp/) answers read-only questions about dependencies, callers, paths and impact.

## Core ideas

- **One model for every level.** `system`, `container`, `component`, and code declarations nest inside one model, and the map can be opened or closed at any level.
- **Write each relation at the most detailed level you know.** If you only know the container, write it from the container. Once you know the function, write it from the function. Higher levels are derived, so they can't go stale or contradict the details.
- **Arrows and data are recorded separately.** An arrow points from whoever starts the interaction. What flows is written with `data push` or `data pull`, so `load: api -> db { op read; }` points from `api` even though the data flows out of `db`.
- **Plain text.** A model can be diffed, reviewed in a pull request, and checked in CI with `dim check`. A typo in an attribute or a path is an error, not a box that is quietly wrong.

## What you can write

| | |
|---|---|
| Elements | `person`, `system`, `container`, `component`, `endpoint` and code declarations, with properties such as `role`, `tech`, `tags` and `source` |
| Architecture | `group`, `view`, `rule`, `decision` and optional `meta.stableId` |
| Runtime | Timeouts, retries, backoff, idempotency, delivery, ordering and dead-letter queues |
| Relations | `op` (`call`, `read`, `write`, `publish`, `subscribe`, `inherits`, `implements`, …) and `data push`/`pull` |
| Code level | classes, interfaces, functions, methods, and fields, with parameters, return values, and errors |
| HTTP, gRPC, GraphQL and event endpoints | contracts, typed payloads, responses and inherited policies |
| Flows | a sequence of relations as a user journey, highlighted at every zoom level |
| File composition | `import` and `extend` to split a model, `amends` and `remove` for derived models (e.g. a *to-be* architecture) |

## Development

The CLI, editor, libraries, documentation, and examples share one checkout. Cargo manages the Rust workspace and Bun manages the JavaScript packages.

| Path | Project |
|---|---|
| `apps/cli/` | [Dim CLI](apps/cli/), the `dim` command-line tool |
| `apps/docs/` | [DIM documentation and examples](apps/docs/) |
| `apps/editor/` | Exact editor |
| `crates/dim-core/` | Language compiler, formatter, model, diagnostics and vocabulary |
| `crates/dim-lsp/` | Rust language server |
| `crates/dim-mcp/` | Read-only MCP server |
| `packages/vscode/` | VS Code language client |
| `crates/dim-sdk/` | Shared project API, lint, semantic diff, map layout and editing operations |
| `crates/dim-web/` | WebAssembly bindings for the shared SDK |
| `packages/sdk-rust/` | [Rust SDK](packages/sdk-rust/), imported as `dim` |
| `packages/sdk-typescript/` | [TypeScript SDK](packages/sdk-typescript/), imported as `@dim/sdk` |

The documentation includes the shop fixture used by the editor and Rust tests.

### SDK architecture

```text
dim-core
└── dim-sdk
    ├── dim (Rust SDK) → CLI, editor, language server and MCP server
    └── dim-web (WASM) → @dim/sdk → documentation site
```

Language rules belong in `dim-core`. The compiler resolves syntax into facts for the model. The compiler and editor share relation eligibility, and `model::ElementId` owns path ancestry. The SDK exposes `dim::lint::lint` and `dim::diff::compare` independently of the CLI's formatting and exit policy.

The shared `dim-sdk` layer turns compiler output into project results with bilingual diagnostics and one-based positions. Its optional `map` and `edit` features add layout, view state and source edits. The editor enables both. The CLI enables `map` for HTML export and live preview.

The Rust package defines the public `dim::` imports. The WASM adapter uses `dim-sdk` directly with `map` enabled. TypeScript loads the bundled WASM in browsers, Node and Bun. The separate `@dim/sdk/map` entry renders HTML and handles the camera, tabs and controls.

Run `bun scripts/check-architecture.mjs` to check dependency direction. CI also tests the Rust SDK with neither optional feature and with each feature alone. If the output shape changes, regenerate the schema with `UPDATE_SCHEMA=1 cargo test -p dim-core --test schema` before syncing the SDK. Keep public TypeScript aliases in `model.ts`.

### Local checks

```sh
proto use
bun install --frozen-lockfile
bun run check
bun run --cwd apps/docs build
cargo test --workspace --locked
cargo build --locked -p dim-lsp
bun run --cwd packages/vscode test
```

### Compiler architecture

The Rust compiler lives in one crate. Start at [the pipeline](crates/dim-core/src/compiler/pipeline.rs) to follow a compilation from source files to a model and diagnostics.

| Module under `crates/dim-core/src` | Responsibility |
|---|---|
| `syntax/` | Tokenize, parse and format Dim source. The AST retains source spans. |
| `compiler/` | Load files, pass each stage its inputs and assemble the model, spans and references. |
| `domain/` | Own model types and policies independent of syntax, loading and diagnostics. |
| `compiler/lowering/` | Resolve declarations and convert syntax into domain values, preserving source locations for diagnostics. |
| `resolution/` | Maintain declaration order, look up names and paths, and collect references for edits. |
| `model/` | Export the public model types, source spans and JSON Schema. |
| `diagnostics/` | Track source positions, localize messages and render terminal output. |

Composition applies files in order before the compiler indexes live software paths. The symbol table keeps separate root namespaces for software and environments. It retains removed declarations so a later reference can explain what happened. Traversal follows declaration order even when lookups use a hash map.

The pipeline owns the order of validation. Domain modules have no dependency on the compiler module. After composition, `ElementTree` provides a read-only view of symbols and element properties. The type resolver owns the alias cache. Endpoint checks and relation construction share an index that borrows the built endpoints. Flow validation receives active and removed relation IDs so it can distinguish unknown steps from steps dropped by amendments.

For a new rule, isolate the decision in the domain and pass its inputs explicitly. The [relation policy](crates/dim-core/src/domain/relation/policy.rs) accepts resolved facts. Its [compiler adapter](crates/dim-core/src/compiler/lowering/relation/ends.rs) reads the symbol table and maps violations to diagnostics. Keep public import paths stable through the re-exports in [lib.rs](crates/dim-core/src/lib.rs) and [model](crates/dim-core/src/model/mod.rs).

Run `cargo test --workspace --locked` to check the compiler and schema. Run `cargo bench -p dim-core --bench lookup` to measure in-memory compilation with different numbers of siblings and relations.

### CLI

```sh
cargo install --locked --path apps/cli
dim check apps/docs/examples/shop/main.dim
dim parse apps/docs/examples/shop/main.dim > model.json
dim fmt apps/docs/examples/shop/main.dim --check
```

### Editor

Choose **Format file** from the file menu or command palette to apply the same rules as `dim fmt`. By default, switching to another file formats the code you typed. Turn off **Format on file switch** in the file menu to format manually. Files with syntax errors stay unchanged. Undo restores the text before formatting.

Set `EXACT` to a checkout of [Exact](https://github.com/expo/exact) at commit `87e54bef26a99e068ccb04cc82c9d2965fa39651`. Run `moon run editor:build` and then `bun run --cwd apps/editor start --loopback`. For web tests, set `CHROME` to the Chrome or Edge executable. Use `moon run editor:test editor:test-web editor:test-mac` on macOS.

The pinned Exact web build needs a separate nightly toolchain with Rust sources and LLVM tools. It also reads Cargo metadata offline, so fetch the SDK dependencies on first setup and after clearing the Cargo cache.

```sh
rustup toolchain install nightly-2026-08-21 --profile minimal --component rust-src,llvm-tools-preview
cargo fetch --locked --manifest-path "$EXACT/Cargo.toml"
```

Exact also uses `nightly-2026-08-21` with `rust-src` and `llvm-tools` to build the web artifact. The editor deployment workflow uses the `dim-editor` Cloudflare Worker and the `CLOUDFLARE_ACCOUNT_ID` and `CLOUDFLARE_API_TOKEN` repository secrets.

### SDK runtime release

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130 --locked
bun run sync:sdk
bun run check
bun packages/sdk-typescript/scripts/test-package.mjs
```

Run `bun run sync:sdk` after changing the core or bindings. It generates `packages/sdk-typescript/src/model.generated.ts` from the core JSON Schema, builds `dim-web` in release mode, refreshes `packages/sdk-typescript/wasm/` from `target/dim-runtime/` and builds the TypeScript SDK. The runtime workflow uploads the same bundle from the target directory.

The SDK build verifies the bundled files and checks the manifest against the Rust sources, Cargo manifests, lockfile, toolchain, vocabulary and model schema. Commit the updated runtime with its source changes. Bump the Rust workspace version for a runtime release.

## License

Copyright (c) 2026 Muhammad Tsany Qudsi

Dim's code, documentation, examples, and original assets are licensed under the [GNU General Public License, version 2 only](LICENSE) (`GPL-2.0-only`). Third-party components retain their own licenses. See the [runtime notices](packages/sdk-typescript/wasm/THIRD_PARTY_NOTICES.txt).
