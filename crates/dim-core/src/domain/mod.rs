//! Aturan bahasa dan tipe keluaran disusun per konsep Dim.
macro_rules! word_enum {
    ($(#[$m:meta])* $name:ident { $($variant:ident = $text:literal),+ $(,)? }) => {
        $(#[$m])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
        pub enum $name {
            $(#[serde(rename = $text)] $variant),+
        }

        impl $name {
            pub const ALL: &'static [$name] = &[$($name::$variant),+];
            pub const WORDS: &'static [&'static str] = &[$($text),+];

            pub fn as_str(self) -> &'static str {
                match self { $($name::$variant => $text),+ }
            }

            pub fn parse(word: &str) -> Option<Self> {
                match word { $($text => Some($name::$variant),)+ _ => None }
            }
        }
    };
}

pub(crate) mod architecture;
pub(crate) mod code;
pub(crate) mod composition;
pub(crate) mod config;
pub(crate) mod deployment;
pub(crate) mod element;
pub(crate) mod endpoint;
pub(crate) mod flow;
pub(crate) mod relation;
pub(crate) mod types;
pub(crate) mod values;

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

pub(crate) fn kind_list(kinds: &[crate::ast::Kind]) -> String {
    kinds
        .iter()
        .map(|k| format!("`{}`", k.as_str()))
        .collect::<Vec<_>>()
        .join(", ")
}
