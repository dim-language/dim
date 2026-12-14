//! Kosakata bahasa dim di satu tempat: keyword, properti, dan nilai yang dikenal (SPEC §3.5). Analyzer memakai
//! daftar di [`crate::ast`] dan [`crate::model`]; alat lain (pewarnaan sintaks di docs dan editor) memakai
//! [`to_json`] supaya tidak menyalin.

use crate::ast::{
    CONFIG_KEYWORDS, Kind, MEMBER_KEYWORDS, PRIMITIVES, PROPERTY_KEYWORDS, PROTOCOL_KEYWORDS, STATEMENT_KEYWORDS,
};
use crate::model::{
    AuthScheme, Background, ContainerRole, GraphqlOperation, GrpcCode, GrpcStream, HttpMethod, Icon, InfraRole, Op,
    Paradigm, RateKey, SetsTarget, Visibility,
};

/// Semua kind elemen yang bisa ditulis (SPEC §6.1, §7.2, §13).
pub fn kinds() -> Vec<&'static str> {
    Kind::ALL.iter().map(|k| k.as_str()).collect()
}

/// Kata pembuka statement selain kind: komposisi, flow, deployment, dan konfigurasi.
pub fn statement_keywords() -> Vec<&'static str> {
    union(&[STATEMENT_KEYWORDS, CONFIG_KEYWORDS, &["lint"], crate::ast::ARCHITECTURE])
}

/// Properti, member, dan baris protokol.
pub fn attributes() -> Vec<&'static str> {
    union(&[
        PROPERTY_KEYWORDS,
        crate::ast::OPTIONS,
        &["tech"],
        MEMBER_KEYWORDS,
        PROTOCOL_KEYWORDS,
    ])
}

/// Tipe primitif dim dan `map` (SPEC §8).
pub fn types() -> Vec<&'static str> {
    union(&[PRIMITIVES, &["map"]])
}

/// Nilai enum yang dikenali di posisi properti (bukan keyword).
pub fn values() -> Vec<&'static str> {
    union(&[
        Op::WORDS,
        ContainerRole::WORDS,
        InfraRole::WORDS,
        Paradigm::WORDS,
        Visibility::WORDS,
        HttpMethod::WORDS,
        GraphqlOperation::WORDS,
        GrpcStream::WORDS,
        GrpcCode::WORDS,
        AuthScheme::WORDS,
        RateKey::WORDS,
        SetsTarget::WORDS,
        Icon::WORDS,
        Background::WORDS,
        &["push", "pull", "per", "on", "kind", "role", "tag"],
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

/// Kosakata ini sebagai JSON, untuk pewarnaan sintaks di luar Rust. Disimpan di `crates/dim-core/vocab.json`;
/// `tests/vocab.rs` memastikan file itu tidak basi.
pub fn to_json() -> String {
    let v = serde_json::json!({
        "version": crate::model::VERSION,
        "kinds": kinds(),
        "statementKeywords": statement_keywords(),
        "attributes": attributes(),
        "types": types(),
        "values": values(),
        "futureKeywords": [],
    });
    serde_json::to_string_pretty(&v).unwrap() + "\n"
}
