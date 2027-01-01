//! Terjemahkan deklarasi sintaks ke model Dim dan laporkan kesalahan pada lokasi sumber.
pub(super) mod code;
pub(super) mod composition;
pub(super) mod config;
pub(super) mod deployment;
pub(super) mod element;
pub(super) mod endpoint;
pub(super) mod flow;
pub(super) mod relation;
pub(super) mod types;
pub(super) mod values;

/// Properti yang boleh ditulis berkali-kali.
pub(crate) fn repeatable(key: &str) -> bool {
    matches!(key, "rate" | "data")
}

/// `a` atau `an` di depan sebuah kata kunci dalam pesan bahasa Inggris: "an `endpoint`", "a `container`".
pub(crate) fn article(word: &str) -> &'static str {
    match word.chars().next() {
        Some('a' | 'e' | 'i' | 'o' | 'u') => "an",
        _ => "a",
    }
}

pub(crate) fn kind_list(kinds: &[crate::model::Kind]) -> String {
    kinds
        .iter()
        .map(|k| format!("`{}`", k.as_str()))
        .collect::<Vec<_>>()
        .join(", ")
}
