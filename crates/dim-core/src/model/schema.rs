use super::Model;
/// JSON Schema untuk [`Model`], sumber tipe TypeScript di `@dim/sdk`.
pub fn schema() -> schemars::Schema {
    schemars::schema_for!(Model)
}

/// [`schema`] sebagai teks JSON yang rapi, diakhiri baris baru.
pub fn schema_json() -> String {
    serde_json::to_string_pretty(&schema()).expect("schema JSON") + "\n"
}
