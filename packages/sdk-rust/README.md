# Dim Rust SDK

Use the public crate `dim` to compile a project in memory, format a file or build a zoomable map. From another Cargo project, point the dependency at this directory.

```toml
[dependencies]
dim = { path = "/path/to/dim/packages/sdk-rust", default-features = false }
```

```rust
use dim::{compile_project, load::MemLoader};

let files = MemLoader::new([
    ("dim.config", r#"dim "0.6";"#),
    ("main.dim", r#"dim "0.6"; system shop "Shop";"#),
]);
let result = compile_project("main.dim", &files);
assert!(result.diagnostics.is_empty());
assert!(result.model.unwrap().element("shop").is_some());
```

Use `format_file` for positioned formatter diagnostics. For compiler references and complete source files, use `compile_with` with a `MemLoader` or `FsLoader`.

Default features include `map` for layout and view state and `edit` for source edits. Enabling `edit` also enables `map`. Set `default-features = false` for compiler and project APIs alone.
