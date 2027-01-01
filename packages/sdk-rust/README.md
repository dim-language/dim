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

Default features include `map` for layout and view state and `edit` for source edits. Both features can be enabled independently. The lint and diff modules return structured findings and changes without requiring either feature. Set `default-features = false` for compiler and project APIs alone.

## Project a deployment map

Enable the `map` feature. Given the compiled shop model, open only the AWS region and trace the grouped routes.

```rust
# #[cfg(feature = "map")]
# {
# let files = dim::load::MemLoader::new([
#     ("dim.config", r#"dim "0.6";"#),
#     ("main.dim", r#"dim "0.6";
#         system shop "Shop" { container web "Web" { role app; } }
#         environment production "Production" { node aws "AWS" { deploy appPods shop.web { replicas 2; } } }"#),
# ]);
# let model = dim::compile_project("main.dim", &files).model.unwrap();
use dim::{i18n::Lang, map::DeploymentMap};
use std::collections::HashSet;

let map = DeploymentMap::new(&model, "production").unwrap();
let expanded = HashSet::from(["aws".to_owned()]);
let view = map.project(&expanded, Lang::En);
for route in view.routes {
    println!("{} -> {} {:?}", route.edge.from, route.edge.to, route.edge.sources);
}
# assert_eq!(view.boxes.len(), 2);
# }
```

Pass `map.expanded_for_depth(map.max_depth())` for all placements or an empty set for closed nodes. Each box includes a `scene` with coordinates and display text. Routes include an SVG path, operation and data summaries, and the original IDs. Infrastructure relation IDs use the `infra:` prefix. Use `map.lift_edges(&expanded)` to skip layout.
