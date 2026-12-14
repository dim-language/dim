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
dim check <file.dim> [--verbose] [--sources] [--root <id>=<folder>]...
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
dim diff --base HEAD main.dim
dim diff main.dim to-be.dim
dim lint main.dim --strict
```

`dim dev` serves a local map on 127.0.0.1 and reloads saved edits. It defaults to `main.dim` and accepts `--port`. `dim render` exports an interactive HTML map that works offline. Both commands support `--view <id>`.

`dim diff` compares two compiled models. With `--base`, Dim reads the old configuration and imports from the specified Git commit without changing the checkout. A successful comparison exits with 0 even when the models differ.

`dim lint` checks model quality. With `--strict`, any enabled warning returns exit code 1. See [rules, views and lint settings](/referensi/spesifikasi/arsitektur/).

## Exit codes

| Code | Meaning |
|---|---|
| `0` | success |
| `1` | the model has errors, a file isn't formatted, or `dim init` found an existing `dim.config` |
| `2` | wrong usage, or a file that can't be read or written |

Diagnostics go to stderr, and `dim parse` and `dim fmt` output goes to stdout.
