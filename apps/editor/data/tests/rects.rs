//! Box sizes in the everything-open layout of the shop example.
#[test]
fn rects() {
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
    let c = dim_editor_data::view_rects_for_tests(&files);
    for (id, w, h) in c {
        println!("{id:40} {w:>6} x {h:>6}");
    }
}
