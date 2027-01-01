# Dim for VS Code

Open a local `.dim` file or `dim.config` in a trusted workspace to activate
the extension. Requires VS Code 1.85 or later and the [Dim language server](../../crates/dim-lsp/).

## Run from source

From the repository root with Cargo, Node.js and the VS Code CLI installed, run

```sh
cargo install --path crates/dim-lsp
cd packages/vscode
bun install --frozen-lockfile
code --extensionDevelopmentPath="$PWD" ../../apps/docs/examples/shop
```

If VS Code cannot find `dim-lsp`, set `dim.serverPath` in your user settings to
the absolute executable path and reload the window. The extension starts the
server over stdio and watches model and configuration files for changes.

Open `main.dim` first so the compiler can resolve its dependencies. Try
**Go to Definition**, **Find All References** or **Rename Symbol** on an
element identifier. Type a dot after a system identifier to complete child
paths. **Format Document** uses the SDK formatter. Use **Quick Fix** on a
missing or unsupported Dim version. The Problems panel shows compiler errors
from unsaved buffers as well as files loaded from disk.

Navigation and rename use the open entry point and its dependencies. Open
other importers before renaming so the server can detect shared files. Rename
requires a project without compiler errors.

## Tests

Run `cargo build -p dim-lsp` then `bun run test` here, or set `DIM_LSP` to the absolute
path of a development build. The tests exercise the client with a mock VS Code
host and send real JSON-RPC requests to the server.

## Extension Host and release

From the repository root run `bun install --frozen-lockfile`, then
`cargo build -p dim-lsp` and `bun run --cwd packages/vscode test:host`.
This downloads VS Code 1.110.0 unless VSCODE_EXECUTABLE_PATH points to a local
executable. The two runs use disposable profiles, including a missing server.
On Linux run under xvfb-run -a when no display is available.

For each release bump the extension version in package.json, refresh the Bun
lockfile, and run both test suites. Run `bun run --cwd packages/vscode package`.
Inspect the archive under target/ and install it using “Extensions: Install
from VSIX…” in a fresh profile. The language client is included. Install dim-lsp
separately as described above. If startup fails, run `which dim-lsp` in a
terminal, put that absolute path in the user setting dim.serverPath, reload,
and check the Dim output channel.

With a Marketplace token for publisher dim-language in VSCE_PAT, publish the
tested archive from the repository root using
`bunx --package @vscode/vsce@4.1.1 vsce publish --packagePath target/dim-vscode-0.6.0.vsix`
(adjust the version). Verify installation by ID dim-language.dim-vscode in
another clean profile before announcing the release.
