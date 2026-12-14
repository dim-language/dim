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

## Simulate a dependency outage

Use a relation ID from `dim parse`. Try these commands from the workspace root with the [review example](../docs/examples/review/main.dim).

```sh
dim simulate apps/docs/examples/review/main.dim --relation checkout
dim simulate apps/docs/examples/review/main.dim --relation checkout --outage 5s
dim simulate apps/docs/examples/review/main.dim --relation checkout --outage 30s
```

The baseline succeeds at 0 ms. With a 5-second outage, the initial call times out at 3 seconds. The first retry starts at 4 seconds and times out at 7 seconds. The second retry starts at 9 seconds and succeeds. With a 30-second outage, that last attempt times out at 12 seconds and exhausts the two retries.

The simulator uses a virtual clock and never contacts the dependency. It models one interaction and ignores message delivery, side effects and downstream calls. Structural relations cannot be simulated. A completed simulation exits with code 0 even when the simulated call fails.

- The outage begins at time zero. Specify a nonnegative whole number with `ms`, `s`, `m`, `h` or `d`. Omitting the option means zero downtime.
- An attempt starting during the outage fails after its full timeout, even if service resumes in the meantime. At or after recovery, a new attempt succeeds immediately. Missing timeout means immediate failure during the outage.
- `retry` counts additional attempts. Missing retry means zero retries. Missing backoff means no delay.
- Backoff starts after each failed attempt with retries remaining. Dim specifies the strategy only, so the simulator assumes a one-second base without jitter. Fixed delays are 1, 1, 1 seconds, linear delays are 1, 2, 3 seconds and exponential delays are 1, 2, 4 seconds, continuing in the same pattern.
- The trace flags assumed settings. After 1,000 retries it summarizes intervening failures and still shows the final retry and outcome.

## Architecture

The Rust crate `dim` owns the language model, compilation, diagnostics and canonical formatting. The CLI translates arguments into commands and handles terminal output. The source checker uses the `Checkout` trait for repository lookup and file inspection. Its local implementation caches line counts for one invocation.

Run `cargo test --locked -p dim-cli` from the workspace root to exercise the binary and its output contracts.

## License

[GPL-2.0-only](../../LICENSE)
