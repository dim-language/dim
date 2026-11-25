//! What opens at which zoom, for the shop example.
use std::collections::HashSet;

#[test]
fn levels_by_zoom() {
    let files: std::collections::HashMap<String, String> = [
        ("dim.config", include_str!("../../../../docs/examples/shop/dim.config")),
        ("main.dim", include_str!("../../../../docs/examples/shop/main.dim")),
        ("shop.dim", include_str!("../../../../docs/examples/shop/shop.dim")),
        (
            "payment.dim",
            include_str!("../../../../docs/examples/shop/payment.dim"),
        ),
    ]
    .iter()
    .map(|(n, t)| (n.to_string(), t.to_string()))
    .collect();
    let mut prev = HashSet::new();
    for zoom in [
        0.2f32, 0.3, 0.38, 0.45, 0.55, 0.6, 0.7, 0.8, 0.9, 1.0, 1.3, 0.9, 0.6, 0.35,
    ] {
        let c = dim_editor_data::view_for_tests(&files, zoom, &prev);
        println!(
            "zoom {zoom}: {}x{} map, {} boxes, {} edges, level {}, open {:?}",
            c.0,
            c.1,
            c.2,
            c.3,
            c.4,
            {
                let mut v: Vec<_> = c.5.iter().cloned().collect();
                v.sort();
                v
            }
        );
        prev = c.5;
    }
}
