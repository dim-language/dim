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
