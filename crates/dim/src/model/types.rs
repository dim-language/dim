//! Ekspresi tipe (SPEC §8, §16.3).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

word_enum!(
    Primitive {
        String = "string", Int = "int", Float = "float", Decimal = "decimal", Bool = "bool", Bytes = "bytes",
        Date = "date", Datetime = "datetime", Duration = "duration", Uuid = "uuid", Url = "url",
    }
);

/// Ekspresi tipe, objek dengan tepat satu key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum TypeRef {
    Primitive(Primitive),
    /// Path penuh ke `record`, `enum`, `union`, `alias`, `class`, atau `interface`.
    Ref(String),
    List(Box<TypeRef>),
    Optional(Box<TypeRef>),
    Map(Box<MapType>),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct MapType {
    pub key: TypeRef,
    pub value: TypeRef,
}

impl TypeRef {
    /// Semua path tipe bernama di ekspresi ini, berurutan.
    pub fn refs(&self) -> Vec<&str> {
        let mut out = Vec::new();
        self.collect_refs(&mut out);
        out
    }

    fn collect_refs<'a>(&'a self, out: &mut Vec<&'a str>) {
        match self {
            TypeRef::Primitive(_) => {}
            TypeRef::Ref(r) => out.push(r),
            TypeRef::List(t) | TypeRef::Optional(t) => t.collect_refs(out),
            TypeRef::Map(m) => {
                m.key.collect_refs(out);
                m.value.collect_refs(out);
            }
        }
    }
}
