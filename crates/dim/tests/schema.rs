//! `crates/dim/model.schema.json` adalah JSON Schema output (SPEC §16), sumber tipe TypeScript di `@dim/sdk`.
//! Test ini gagal kalau salinannya basi; `UPDATE_SCHEMA=1 cargo test -p dim --test schema` menulisnya ulang.

mod common;

use common::*;

#[test]
fn schema_json_is_current() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/model.schema.json");
    let want = dim::model::schema_json();
    if std::env::var_os("UPDATE_SCHEMA").is_some() {
        std::fs::write(path, &want).unwrap();
        return;
    }
    let have = std::fs::read_to_string(path).unwrap_or_default();
    assert!(
        have == want,
        "crates/dim/model.schema.json basi; jalankan `UPDATE_SCHEMA=1 cargo test -p dim --test schema`"
    );
}

#[test]
fn schema_describes_one_shape_per_kind() {
    let schema: serde_json::Value = serde_json::from_str(&dim::model::schema_json()).unwrap();
    let text = schema.to_string();
    assert_eq!(schema["title"], "Model");
    for kind in ["person", "system", "container", "component", "endpoint", "code"] {
        assert!(
            text.contains(&format!("\"const\":\"{kind}\"")),
            "kind `{kind}` tidak ada di schema"
        );
    }
    for form in [
        "module",
        "function",
        "class",
        "interface",
        "method",
        "constructor",
        "record",
        "enum",
        "union",
        "alias",
    ] {
        assert!(
            text.contains(&format!("\"const\":\"{form}\"")),
            "form `{form}` tidak ada di schema"
        );
    }
    for protocol in ["http", "grpc", "graphql", "event"] {
        assert!(
            text.contains(&format!("\"const\":\"{protocol}\"")),
            "protocol `{protocol}` tidak ada di schema"
        );
    }
    let required = &schema["required"];
    for key in ["version", "config", "elements", "relations", "flows", "environments"] {
        assert!(
            required.as_array().unwrap().iter().any(|k| k == key),
            "`{key}` wajib di tingkat atas"
        );
    }
}

#[test]
fn schema_accepts_a_real_model_shape() {
    // Tanpa validator JSON Schema, cukup pastikan setiap key teratas model ada di `properties` schema.
    let schema: serde_json::Value = serde_json::from_str(&dim::model::schema_json()).unwrap();
    let m = ok(compile_files(&v("person p \"P\";"), &[]));
    let value = serde_json::to_value(&m).unwrap();
    for key in value.as_object().unwrap().keys() {
        assert!(
            schema["properties"].get(key).is_some(),
            "`{key}` tidak dijelaskan schema"
        );
    }
}
