# Dim CLI

The `dim` command validates Dim diagrams, prints their JSON model, and formats source files.

## Build from source

Run the following command from the root of the Dim workspace.

```sh
cargo install --locked --path apps/cli
```

## Usage

```sh
dim init                      # create dim.config and a working main.dim
dim check main.dim            # no output when the model is valid
dim check main.dim --verbose  # counts and elapsed time on stderr
dim check main.dim --sources  # also check every `source` against a local checkout
dim parse main.dim --compact  # JSON model; add --spans for source locations
dim fmt --check               # every .dim file and dim.config under this folder
dim fmt --write
dim dev                       # preview main.dim and reload on save
dim render main.dim -o map.html
dim diff --base HEAD main.dim
dim lint main.dim --strict
```

`dim check --sources` finds each root's checkout from `--root <id>=<folder>`, or from the git repository that holds the main file when one of its remotes matches the root's `repo`.

Use `--root` with `--sources`. The CLI rejects a mapping without source validation.

Run `dim --help` for the command list, `dim check --help` for command examples, or `dim --version` for the CLI and language versions.

See [architecture declarations and linting](../docs/src/content/docs/referensi/spesifikasi/arsitektur.md), [semantic comparison](DIFF.md) and [HTML maps](RENDER.md).

### Check implementation drift

```sh
dim check main.dim --sources --root shopRepo=../shop --symbols --openapi openapi.json
```

By default an `unknown` result only produces a warning. For CI that requires conclusive results, run `dim check main.dim --sources --openapi openapi.yaml --deny-unknown --json`. The `--deny-unknown` flag requires `--sources` and returns exit code 1 if any path, symbol or OpenAPI check is `unknown`. The JSON report still distinguishes `unknown` from `failed`.

Use either flag independently with `--sources`. Both checks run offline without building or executing the checkout.

- `--symbols` compares Dim declarations with Rust and TypeScript files linked by `source`. Give each declaration you want to check its own `source`, including methods.
- `--openapi` reads OpenAPI 3 in JSON or YAML (`.yaml` or `.yml`). Dim looks up each modeled HTTP endpoint by method and full path after applying `prefix`. Diagnostics include the model location and the operation's JSON pointer.

**HTTP contract checks**

- Dim compares path, query, header and cookie parameters and request and response bodies. Operation parameters override path parameters with the same name and location. Extra required inputs and incompatible types fail the check.
- Use `T?` when a value may be absent or `null`. A plain `T` must be present and non-null. Dim compares `required`, `nullable`, type arrays containing `null`, formats such as `uuid` and `date-time`, arrays, string-keyed maps, record and class fields, aliases, enums and unions with typed variants. It combines `allOf` constraints and matches `oneOf` or `anyOf` alternatives against the modeled types.
- Response lookup tries the exact status, a range such as `2XX`, then `default`. Dim checks missing and unexpected bodies, repeated `throws` for one status, `sets` headers and cookies, and extra explicit statuses. It allows an implied 401 for authentication and 429 for rate limits.
- Dim uses inherited `auth` and operation or document `security`. It recognizes HTTP basic and bearer, header or query API keys, and cookies. OAuth2 and OpenID Connect match bearer authentication with scope values from `dim.config`.

**Local references and limits**

Dim follows `$ref` within the document and relative to the referring file, for example `schemas/order.yaml#/Order`. Files must stay inside the entry document's directory tree. The limits are 64 referenced files including failed attempts, and 32 MiB across all input. URL references, absolute paths, symlinks, percent escapes, broken references, cycles and overly complex schema combinations yield `unknown`. Dim never accesses the network.

`checked` means the modeled wire shapes match. Dim does not validate every JSON Schema constraint such as patterns, ranges or exclusivity of alternatives for every value. A missing specialized format, a cookie name that cannot be established from `Set-Cookie`, or an unsupported schema shape produces `unknown`.

`dim check main.dim --sources --symbols --json` writes one JSON object to stdout with `schemaVersion: 1`, `command`, compiler `diagnostics` and `drift`. When source checks do not run, `drift` is `null`. Otherwise it contains `errors` and `warnings` arrays and counts of `checked`, `unknown` and `failed` for `paths`, `symbols` and `openapi`. Use `--verbose` to see these counts on stderr. Each linked path, linked code declaration or HTTP endpoint counts once in its category. A confirmed mismatch makes that target `failed` even if another part is inconclusive.

For CI, exit code `0` means no confirmed mismatch. Read `unknown` warnings on stderr for gaps in coverage. Code `1` means a validation error or mismatch. Code `2` indicates invalid arguments, an unreadable entry file, or invalid OpenAPI input.

### Try a multi-file OpenAPI contract

From the repository root, check the orders example with inherited bearer authentication and a response schema in a second YAML file.

```sh
dim check apps/docs/examples/openapi/main.dim --sources \
  --openapi apps/docs/examples/openapi/api.yaml --deny-unknown --json
```

The expected result is one checked operation. Change the type of `total` in `schemas.yaml` to `string` to see a failed check. A missing schema file produces an unknown result. Both conditions fail this command in CI.

### Try Rust and TypeScript checks

From the Dim repository root, check the example that links `cart.ts` and `orders.rs`.

```sh
cd apps/docs/examples/symbols
dim check main.dim --sources --symbols --root shopRepo=.
```

Change the first parameter of `calculateTotal` in `cart.ts` from `quantity: number` to `quantity: string` and rerun the check. Dim identifies the parameter and the location of the model declaration. Restore `number` to pass the check.

| Dim declaration | Rust | TypeScript |
| --- | --- | --- |
| `function` | Top-level function | Annotated top-level function or arrow function |
| `record` | Struct with named fields | Interface or object type alias |
| `class` and `method` | Struct and methods in an `impl` | Class and methods |
| `interface` and `method` | Trait and methods | Interface and methods |

A label like `"calculate_total()"` selects the function or method name. For types, use an identifier like `"Item"`. Otherwise Dim uses the local ID. An optional `line` must match the line of the declaration name. Dim checks the fields in the model and allows extra fields in the code.

Dim compares parameter count, ordered parameter types, return type, `async` and `static`. Rust receivers such as `&self` do not count as parameters. Dim recognizes simple named types, Rust slices, `Vec<T>`, `Option<T>`, `HashMap<K, V>` and `BTreeMap<K, V>`, and TypeScript arrays, `Record<K, V>`, optional properties and async `Promise<T>` results. TypeScript `number` matches both `int` and `float`. This check cannot guarantee integer values or numeric ranges at runtime.

Analysis stays within each linked file. For an `implements` relation, Dim looks for an explicit implementation in the class source file. Missing evidence gives `unknown`. Overloads, missing annotations and conditional declarations can also produce `unknown`. Dim does not verify function bodies.

## dim verify

Keep theorems and proofs in Lean. Link one file per element inline or in an `extend` block. A separate entry lets reviewers inspect the bindings independently of the base architecture.

```dim
dim "0.6";
import "main.dim";

extend shop {
  verify lean "proofs/Shop.lean";
}
```

Run from the Dim repository root. The first three commands work without Lean.

```sh
cd apps/docs/examples/lean
dim check verification.dim
dim verify verification.dim --list
dim verify verification.dim --export-lean
dim verify verification.dim
dim verify verification.dim --scope shop.api.payment --json
```

Paths to `.lean` files are relative to the entry directory and must stay inside it. `--scope` includes descendants. Bindings and results never propagate to other elements. Both `dim parse` and MCP `dim_inspect` expose `verify.lean`. Select an element on the HTML map to see the linked path.

**Only verify trusted projects.** Lean can execute code while checking files. Put Lean 4 on PATH as `lean`. Dim rebuilds a temporary `DimModel` module on each run. Use `import DimModel` to access `elements` (ID, kind), `relations` (ID, source, operation, target), `containerRoles` (container ID, role) and `dataFlows` (relation ID, direction, Dim type expression) for the entire model. Inspect that module with `--export-lean`. Dim does not run Lake or build other dependencies.

The example `proofs/Shop.lean` checks who writes to the database, the role of `shop.db` and the type pushed by `persist`. Change `data push string` to `data push int` in `main.dim` to see the `ordersPayload` theorem fail.

`--json` produces a version 1 report with `diagnostics`, `bindings` and `summary`. Each binding includes `id`, `file`, `status` and `message`. With `--list`, the status is `listed` and Lean never runs. If Lean cannot be prepared, the status is `unknown`. Missing files and rejected proofs produce `failed`. Both outcomes return 1. If the model is invalid, `summary` is `null`. Use `--export-lean` separately.

A `checked` result means Lean accepted the file. Review the theorem statement, assumptions and connection to the model or implementation separately. Dim does not require the file to contain a theorem. Lean warnings are errors by default. Missing files, an unavailable Lean executable when needed, or failed checks return exit code 1. An empty scope reports no bindings and exits with 0.

### Reproduce the Lean checks

The example pins Lean 4.37.1 in `apps/docs/examples/lean/lean-toolchain`. With Elan on PATH, run these commands from the repository root. Elan selects the pinned release inside the example folder. A standalone installation of the same version also works.

```sh
(cd apps/docs/examples/lean && lean --version)
DIM_TEST_LEAN=1 cargo test --locked -p dim-cli --test verify
```

The integration tests check the sample proofs and confirm that changing the model or inserting an unfinished proof fails verification. The runtime workflow runs them on main and manual dispatches. Pull requests run the CLI tests with Lean disabled.

## Architecture

The Rust crate `dim` owns the language model, compilation, diagnostics and canonical formatting. The CLI translates arguments into commands and handles terminal output. The source checker uses the `Checkout` trait for repository lookup and file inspection. Its local implementation caches line counts for one invocation.

Run `cargo test --locked -p dim-cli` from the workspace root to exercise the binary and its output contracts.

## License

[GPL-2.0-only](../../LICENSE)
