//! `crates/dim-core/model.schema.json` adalah JSON Schema output (SPEC §16), sumber tipe TypeScript di `@dim/sdk`.
//! Test ini gagal kalau salinannya basi; `UPDATE_SCHEMA=1 cargo test -p dim-core --test schema` menulisnya ulang.

#[test]
fn schema_json_is_current() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/model.schema.json");
    let want = dim_core::model::schema_json();
    if std::env::var_os("UPDATE_SCHEMA").is_some() {
        std::fs::write(path, &want).unwrap();
        return;
    }
    let have = std::fs::read_to_string(path).unwrap_or_default();
    assert!(
        have == want,
        "crates/dim-core/model.schema.json basi; jalankan `UPDATE_SCHEMA=1 cargo test -p dim-core --test schema`"
    );
}
