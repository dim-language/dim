# Dim language server

Install from the repository root with `cargo install --path crates/dim-lsp`.
Configure your editor to start `dim-lsp` over stdio for `*.dim` and `dim.config`.
The [VS Code extension](../../packages/vscode/) handles this automatically.

The server uses the Rust SDK for project compilation, diagnostics, vocabulary,
resolved element paths and formatting. It accepts file URIs and full document
changes, uses UTF-16 positions and gives open buffers precedence over disk.
Open the main model to include its imports and amendments in navigation.
An open file with no open importer is treated as a separate entry point.
The server also refreshes on save and workspace file change notifications.

Completion includes keywords, property values and element paths. Hover,
definition, references and rename cover element identifiers, including each
named segment in a resolved path. Rename requires a valid project and checks
the edited snapshot for errors and changed reference targets. It rejects edits
to files shared by multiple open entry points. It cannot discover unopened
importers. Version quick fixes add a missing declaration or update an
unsupported version. Formatting returns no edits if the SDK cannot format
the source.

Run `cargo test -p dim-lsp` for unit tests and follow the extension README
to run the end-to-end stdio test.
