//! Model hasil analisis dan format output JSON dim v0.6 (SPEC §16). Analisisnya ada di [`crate::analyze`].
//!
//! Prinsip output (SPEC §16.1): tidak ada `null`, properti opsional yang tidak ditulis tidak muncul, list kosong
//! tidak muncul kecuali di tingkat atas dokumen, dan setiap rujukan sudah di-resolve ke path penuh atau id.
//! Bentuk JSON-nya didefinisikan oleh JSON Schema dari [`schema`], yang dibuat dari tipe-tipe di modul ini.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

mod architecture;
pub use crate::domain::identity::{ElementId, within};
pub use crate::domain::kind::Kind;
pub use architecture::*;
mod index;
pub use index::ModelIndex;
mod read;
mod schema;
mod spans;
pub use crate::domain::code::*;
pub use crate::domain::config::*;
pub use crate::domain::deployment::*;
pub use crate::domain::element::*;
pub use crate::domain::endpoint::*;
pub use crate::domain::flow::*;
pub use crate::domain::relation::*;
pub use crate::domain::types::*;
pub use schema::{schema, schema_json};
pub(crate) use spans::span_out;
pub use spans::{SourceSpan, Spans};

/// Versi bahasa yang didukung SDK ini.
pub const VERSION: &str = "0.6";

pub(crate) fn is_false(b: &bool) -> bool {
    !*b
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Model {
    #[schemars(extend("const" = VERSION))]
    pub version: String,
    pub config: Config,
    #[serde(default, skip_serializing_if = "Architecture::is_empty")]
    pub architecture: Architecture,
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

    /// Direct children in declaration order, or roots for None.
    pub fn children<'a>(&'a self, parent: Option<&'a str>) -> impl Iterator<Item = &'a Element> {
        self.elements.iter().filter(move |e| e.parent() == parent)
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
