use dim::load::MemLoader;
use serde_json::Value;

fn model(entry: &str, project: &MemLoader) -> Value {
    let output = dim::compile_with(entry, &project.files[entry], project);
    assert!(!output.has_errors(), "{}", output.render_diagnostics());
    let mut json = serde_json::to_value(output.model.unwrap()).unwrap();
    for list in ["nodes", "edges", "flows"] {
        for item in json[list].as_array_mut().unwrap() {
            item.as_object_mut().unwrap().remove("span");
        }
    }
    json
}

fn compare_project(files: &[(&str, &str)], entries: &[&str]) {
    let mut original = MemLoader::default();
    let mut formatted = MemLoader::default();
    for &(name, text) in files {
        let canonical = dim::format::format(text).unwrap();
        assert_eq!(dim::format::format(&canonical).unwrap(), canonical, "{name}");
        original.files.insert(name.into(), text.into());
        formatted.files.insert(name.into(), canonical);
    }
    for &entry in entries {
        assert_eq!(model(entry, &original), model(entry, &formatted), "{entry}");
    }
}

#[test]
fn formatting_the_shop_preserves_both_architectures() {
    compare_project(
        &[
            ("main.dim", include_str!("../../../public/examples/shop/main.dim")),
            ("shop.dim", include_str!("../../../public/examples/shop/shop.dim")),
            ("payment.dim", include_str!("../../../public/examples/shop/payment.dim")),
            ("to-be.dim", include_str!("../../../public/examples/shop/to-be.dim")),
        ],
        &["main.dim", "to-be.dim"],
    );
}

#[test]
fn formatting_preserves_composed_v05_models() {
    compare_project(
        &[
            (
                "main.dim",
                r#"dim "0.5"; import "modules/api.dim"; person buyer;
visit: buyer->shop.api.orders.find "Look up" { op call; data pull "Order" }
flow lookup { step visit }"#,
            ),
            (
                "modules/api.dim",
                r#"system shop { container api { ui; component orders {
code order "Order" {form struct; source "../src/order.rs:8" }
code find {form function; returns "Option<Order>"; this->this "Retry" {op call} }
} } }"#,
            ),
            (
                "future.dim",
                r#"dim "0.5"; amends "main.dim"; extend shop.api {unset ui;}"#,
            ),
        ],
        &["main.dim", "future.dim"],
    );
}
