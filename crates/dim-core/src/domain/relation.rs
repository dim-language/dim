//! Relasi dan arah data (SPEC §9).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::model::{TypeRef, is_false};

word_enum!(
    /// Jenis relasi (SPEC §9.3).
    Op {
        Use = "use", Call = "call", Read = "read", Write = "write", Publish = "publish", Subscribe = "subscribe",
        Inherits = "inherits", Implements = "implements", Owns = "owns", Refers = "refers",
    }
);

impl Op {
    pub fn is_structural(self) -> bool {
        matches!(self, Op::Inherits | Op::Implements | Op::Owns | Op::Refers)
    }

    pub fn category(self) -> Category {
        if self.is_structural() {
            Category::Structure
        } else {
            Category::Interaction
        }
    }
}

word_enum!(Category { Interaction = "interaction", Structure = "structure" });

word_enum!(
    /// Arah data, dilihat dari pemulai relasi (SPEC §9.5).
    Dir { Push = "push", Pull = "pull" }
);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Relation {
    pub id: String,
    pub from: String,
    pub to: String,
    pub op: Op,
    pub category: Category,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runtime: Option<Runtime>,
    /// Hanya kalau ditulis; label turunan dihitung konsumen (SPEC §9.6).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub data: Vec<DataFlow>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub techs: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meta: Option<serde_json::Map<String, serde_json::Value>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct DataFlow {
    pub dir: Dir,
    #[serde(rename = "type")]
    pub ty: TypeRef,
    /// Diambil dari kontrak endpoint, bukan ditulis di relasi (SPEC §10.8).
    #[serde(default, skip_serializing_if = "is_false")]
    pub derived: bool,
}

word_enum!(Backoff { Fixed="fixed", Linear="linear", Exponential="exponential" });
word_enum!(Delivery { AtMostOnce="atMostOnce", AtLeastOnce="atLeastOnce", ExactlyOnce="exactlyOnce" });
word_enum!(Ordering { Unordered="unordered", Fifo="fifo", PerKey="perKey" });

#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Runtime {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retry: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backoff: Option<Backoff>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub idempotent: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delivery: Option<Delivery>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ordering: Option<Ordering>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retention_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dead_letter: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub consumer_group: Option<String>,
}

pub(crate) mod policy;
