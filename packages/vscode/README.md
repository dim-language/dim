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
