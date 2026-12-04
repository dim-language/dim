//! Model hasil analisis dan format output JSON dim v0.6 (SPEC §16). Analisisnya ada di [`crate::analyze`].
//!
//! Prinsip output (SPEC §16.1): tidak ada `null`, properti opsional yang tidak ditulis tidak muncul, list kosong
//! tidak muncul kecuali di tingkat atas dokumen, dan setiap rujukan sudah di-resolve ke path penuh atau id.
//! Bentuk JSON-nya didefinisikan oleh JSON Schema dari [`schema`], yang dibuat dari tipe-tipe di modul ini.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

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

mod code;
mod config;
mod deployment;
mod element;
mod endpoint;
mod flow;
mod relation;
mod spans;
mod types;

pub use code::*;
pub use config::*;
pub use deployment::*;
pub use element::*;
pub use endpoint::*;
pub use flow::*;
pub use relation::*;
pub(crate) use spans::span_out;
pub use spans::{SourceSpan, Spans};
pub use types::*;

/// Versi bahasa yang didukung SDK ini.
pub const VERSION: &str = "0.6";

/// JSON Schema untuk [`Model`], sumber tipe TypeScript di `@dim/sdk`.
pub fn schema() -> schemars::Schema {
    schemars::schema_for!(Model)
}

/// [`schema`] sebagai teks JSON yang rapi, diakhiri baris baru.
pub fn schema_json() -> String {
    serde_json::to_string_pretty(&schema()).expect("schema JSON") + "\n"
}

fn is_false(b: &bool) -> bool {
    !*b
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Model {
    pub version: String,
    pub config: Config,
    pub elements: Vec<Element>,
    pub relations: Vec<Relation>,
    pub flows: Vec<Flow>,
    pub environments: Vec<Environment>,
    /// Lokasi sumber, hanya kalau diminta (`dim parse --spans`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spans: Option<Spans>,
}

impl Model {
    /// Model sebagai JSON. `spans` hanya ditulis kalau `with_spans`.
    pub fn to_json(&self, with_spans: bool) -> String {
        if with_spans || self.spans.is_none() {
            return serde_json::to_string_pretty(self).expect("model JSON");
        }
        let mut copy = self.clone();
        copy.spans = None;
        serde_json::to_string_pretty(&copy).expect("model JSON")
    }

    pub fn element(&self, id: &str) -> Option<&Element> {
        self.elements.iter().find(|e| e.id() == id)
    }

    pub fn relation(&self, id: &str) -> Option<&Relation> {
        self.relations.iter().find(|r| r.id == id)
    }

    pub fn flow(&self, id: &str) -> Option<&Flow> {
        self.flows.iter().find(|f| f.id == id)
    }

    pub fn environment(&self, id: &str) -> Option<&Environment> {
        self.environments.iter().find(|e| e.id == id)
    }
}
