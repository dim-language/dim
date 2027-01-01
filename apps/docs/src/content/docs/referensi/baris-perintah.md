---
title: dim CLI
description: Check, export, format, and start dim projects from a terminal with the dim command.
---

The `dim` command runs the same compiler as the [TypeScript SDK](/referensi/cli/) from a terminal or CI. It reads `dim.config` from the main file's folder, follows `import` and `amends`, and prints diagnostics in the format shown on these pages.

## Install

From the root of the dim repository, install the CLI using the project’s Rust toolchain.

```sh
cargo install --locked --path apps/cli
```

Without the CLI, the `check.mjs` script from the [tutorial](/mulai/) gives the same result through the SDK.

## dim init

```sh
dim init [<folder>]
```

Creates a starting `dim.config` in the folder (the current folder by default), with a style for every container role:

```dim
// dim.config
dim "0.6";

style role app { icon browser; background blue; }
style role service { icon server; background accent; }
style role database { icon database; background neutral; }
style role queue { icon queue; background purple; }
style role storage { icon storage; background orange; }
style role cache { icon cache; background teal; }
```

An existing `dim.config` is never overwritten: `dim init` stops with an error instead. Add `tech`, `tag`, `scope`, and `root` declarations as the model needs them. See [Set up dim.config](/menulis/konfigurasi/).

A missing `main.dim` is created with a working example. Existing model files are preserved.

## dim check

```sh
dim check <file.dim> [--json] [--verbose] [--sources [--deny-unknown] [--symbols] [--openapi <file>]] [--root <id>=<folder>]...
```

Validates the project that starts at `<file.dim>`. A valid model prints nothing. Every problem is an error with a code, a file, a line, and a column. This is the `op read` change from [Connect two elements](/menulis/relasi/#check-the-result):

```text
error[E406]: `read` only pulls
  --> main.dim:19:56
   |
19 |     saveOrder: orders -> db "INSERT orders" { op read; data push orders.order; }
   |                                                        ^^^^^^^^^^^^^^^^^^^^^^^

failed: 1 error
```

- `-v` or `--verbose` prints element, relation and flow counts and elapsed time to stderr on success.
- `--sources` also checks every `source` against a local checkout of its root: the path must exist, and a `line` must be within the file.
- `--root <id>=<folder>` names the checkout of one root and requires `--sources`. Without it, `dim check` uses the git repository that holds the main file when one of its remotes matches the root's `repo`. A root with no checkout is an error.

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
// verification.dim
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

## dim parse

```sh
dim parse <file.dim> [--compact] [--spans]
```

Prints the compiled model as JSON on stdout, in the [output format](/referensi/spesifikasi/output/). `--compact` prints it on one line. `--spans` adds the source location of every element, relation, and flow. A model with errors prints only its diagnostics.

## dim fmt

```sh
dim fmt [<path>...] [--check | --write]
```

Formats files in [canonical form](/referensi/spesifikasi/bentuk-kanonik/).

- With one file and no option, prints the formatted file on stdout.
- With a folder (the current folder by default) or several files, give `--check` or `--write`. Every `.dim` file and `dim.config` below the folder is included, except hidden files and folders.
- `--check` names each file that isn't in canonical form. `--write` rewrites those files.

In CI, run `dim check main.dim` and `dim fmt --check` together.

## Maps and review

```sh
dim dev main.dim
dim render main.dim -o map.html
dim render main.dim --environment production -o production.html
dim dev main.dim --environment production
dim diff --base HEAD main.dim
dim diff main.dim to-be.dim
dim lint main.dim --strict
```

`dim dev` serves a local map on 127.0.0.1 and reloads saved edits. It defaults to `main.dim` and accepts `--port`. `dim render` exports an interactive HTML map that works offline. Both accept either `--view <id>` for a named software view or `--environment <id>` for a [deployment map](/konsep/deployment/).

`dim diff` compares two compiled models. With `--base`, Dim reads the old configuration and imports from the specified Git commit without changing the checkout. A successful comparison exits with 0 even when the models differ.

`dim lint` checks model quality. With `--strict`, any enabled warning returns exit code 1. See [rules, views and lint settings](/referensi/spesifikasi/arsitektur/).

### CI reports

Use `--json` to write one object to stdout with `schemaVersion: 1`, `command` and a `diagnostics` array. Locations use paths relative to the entry folder and one-based lines and columns. E802 points to the rule in `location` and the offending relation in `relationLocation`.

```sh
dim lint main.dim --strict --json > lint.json
dim diff --base origin/main main.dim --json > diff.json
dim diff main.dim to-be.dim --json > proposal.json
```

- Each entry in `findings` has `code`, `id`, `severity`, `message`, `location` and `cycle`. One W003 per cyclic component includes a closed example path. Lint returns 1 for compiler errors, findings configured as errors or warnings under `--strict`.
- Each entry in `changes` has `entity`, `id` and a `kind` of `added`, `removed`, `moved` or `field`. Use `beforeLocation` and `afterLocation` when available. If either model fails to compile, diff returns 2 and sets `failedSide` and `diagnostics`. Invalid arguments, Git failures and unreadable entry files produce an error on stderr without a JSON report.

## Exit codes

| Code | Meaning |
|---|---|
| `0` | Success, including when `dim diff` finds changes. |
| `1` | Model validation or source checks failed, Lean verification failed or returned an unknown result, lint reported an error or a warning under `--strict`, formatting needs correction, or `dim init` found an existing `dim.config`. |
| `2` | Invalid arguments, an operational failure such as a Git or I/O error, or failure to compile either model in `dim diff`. |

Diagnostics go to stderr by default. With `--json`, `check`, `lint`, `diff` and `verify` write one report to stdout, including diagnostics if compilation fails. Argument and operational errors go to stderr. Check the exit code before reading the report. `dim parse` and `dim fmt` in print mode write their output to stdout.
