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

## Architecture

The Rust crate `dim` owns the language model, compilation, diagnostics and canonical formatting. The CLI translates arguments into commands and handles terminal output. The source checker uses the `Checkout` trait for repository lookup and file inspection. Its local implementation caches line counts for one invocation.

Run `cargo test --locked -p dim-cli` from the workspace root to exercise the binary and its output contracts.

## License

[GPL-2.0-only](../../LICENSE)
