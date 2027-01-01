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
pub(crate) mod config;
pub(crate) mod deployment;
pub(crate) mod element;
pub(crate) mod endpoint;
pub(crate) mod flow;
pub(crate) mod identity;
pub(crate) mod kind;
pub(crate) mod relation;
pub(crate) mod types;
