//! Kosakata bahasa dim di satu tempat: keyword, atribut, dan nilai yang dikenal. Analyzer memakai daftar ini
//! untuk memeriksa model, dan alat lain (pewarnaan sintaks di editor) memakainya supaya tidak menyalin.

pub use crate::ast::{FUTURE_KEYWORDS, KINDS, STATEMENT_KEYWORDS};
pub use crate::code::{CODE_ATTRS, KNOWN_FORMS, VISIBILITIES};
pub use crate::http::{AUTH_SCHEMES, ENDPOINT_ATTRS, METHODS, SCOPE_ATTRS};

/// Keyword di dalam blok `rule` (SPEC §15). Hanya keyword di sana, jadi tetap boleh dipakai sebagai id.
pub const RULE_KEYWORDS: &[&str] = &["forbid", "require", "allow"];

/// Atribut elemen di semua jenis (SPEC §6.1). Atribut `code` ada di [`CODE_ATTRS`], dan endpoint di
/// [`ENDPOINT_ATTRS`] dan [`SCOPE_ATTRS`].
pub const ELEMENT_ATTRS: &[&str] = &["description", "tech", "tags", "shape", "external", "ui"];
/// Atribut relasi (SPEC §6.2).
pub const RELATION_ATTRS: &[&str] = &["op", "data", "tech", "description", "tags"];
/// Atribut `flow` (SPEC §12).
pub const FLOW_ATTRS: &[&str] = &["step", "description", "tags"];

pub const KNOWN_SHAPES: &[&str] = &[
    "box", "person", "database", "queue", "browser", "mobile", "folder", "cylinder",
];
pub const INTERACTION_OPS: &[&str] = &["use", "call", "read", "write", "publish", "subscribe"];
/// Relasi struktural antar elemen kode (spesifikasi §6.2): tidak punya aliran data.
pub const STRUCTURAL_OPS: &[&str] = &["extends", "implements", "owns", "refers"];
/// Arah `data` di relasi (SPEC §6.3): `data push "Order"`, `data pull "OrderId"`.
pub const DATA_DIRS: &[&str] = &["push", "pull"];

/// Semua atribut yang dikenal, di elemen, relasi, flow, `code`, dan endpoint, tanpa duplikat.
pub fn attributes() -> Vec<&'static str> {
    union(&[
        ELEMENT_ATTRS,
        RELATION_ATTRS,
        FLOW_ATTRS,
        CODE_ATTRS,
        ENDPOINT_ATTRS,
        SCOPE_ATTRS,
    ])
}

/// Semua nilai yang dinamai bahasa: `op`, arah `data`, `shape`, `form`, `visibility`, method HTTP, dan skema
/// `auth`, tanpa duplikat.
pub fn values() -> Vec<&'static str> {
    union(&[
        INTERACTION_OPS,
        STRUCTURAL_OPS,
        DATA_DIRS,
        KNOWN_SHAPES,
        KNOWN_FORMS,
        VISIBILITIES,
        METHODS,
        AUTH_SCHEMES,
    ])
}

fn union(lists: &[&[&'static str]]) -> Vec<&'static str> {
    let mut out: Vec<&'static str> = Vec::new();
    for w in lists.iter().flat_map(|l| l.iter()) {
        if !out.contains(w) {
            out.push(w);
        }
    }
    out
}

/// Kosakata ini sebagai JSON, untuk pewarnaan sintaks di luar Rust: grammar TextMate docs dan editor web
/// lama. Disimpan di `crates/dim/vocab.json`; `tests/vocab.rs` memastikan file itu tidak basi.
pub fn to_json() -> String {
    let kinds: Vec<&str> = KINDS.iter().map(|k| k.as_str()).collect();
    let v = serde_json::json!({
        "kinds": kinds,
        "statementKeywords": STATEMENT_KEYWORDS,
        "futureKeywords": FUTURE_KEYWORDS,
        "ruleKeywords": RULE_KEYWORDS,
        "attributes": attributes(),
        "values": values(),
    });
    serde_json::to_string_pretty(&v).unwrap() + "\n"
}
