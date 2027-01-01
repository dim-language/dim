//! Elemen arsitektur dan properti bersama (SPEC §6, §16.2).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::model::{Auth, Code, Endpoint, Rate, is_false};

word_enum!(
    /// Peran container (SPEC §6.5).
    ContainerRole { App = "app", Service = "service", Database = "database", Queue = "queue", Storage = "storage", Cache = "cache" }
);

word_enum!(
    /// Paradigma (SPEC §6.6).
    Paradigm { Procedural = "procedural", Functional = "functional", Oop = "oop" }
);

/// Field yang dimiliki setiap elemen.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Base {
    /// Path penuh.
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<Source>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verify: Option<Verification>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meta: Option<serde_json::Map<String, serde_json::Value>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Verification {
    /// Lean file relative to the entry directory. Never opened by the compiler.
    pub lean: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Source {
    /// Root yang berlaku, sudah diwarisi dari leluhur.
    pub root: String,
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
}

// Ukuran varian berbeda jauh (endpoint dan kode lebih besar), tapi model ini dibaca utuh dan jarang dipindah.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Element {
    Person(Person),
    System(System),
    Container(Container),
    Component(Component),
    Endpoint(Endpoint),
    Code(Code),
}

impl Element {
    pub fn base(&self) -> &Base {
        match self {
            Element::Person(e) => &e.base,
            Element::System(e) => &e.base,
            Element::Container(e) => &e.base,
            Element::Component(e) => &e.base,
            Element::Endpoint(e) => &e.base,
            Element::Code(e) => &e.base,
        }
    }

    pub fn id(&self) -> &str {
        &self.base().id
    }

    pub fn parent(&self) -> Option<&str> {
        self.base().parent.as_deref()
    }

    pub fn name(&self) -> &str {
        &self.base().name
    }

    /// `person`, `system`, `container`, `component`, `endpoint`, atau `code`.
    pub fn kind(&self) -> &'static str {
        match self {
            Element::Person(_) => "person",
            Element::System(_) => "system",
            Element::Container(_) => "container",
            Element::Component(_) => "component",
            Element::Endpoint(_) => "endpoint",
            Element::Code(_) => "code",
        }
    }

    /// Keyword yang menulis elemen ini: sama dengan [`Element::kind`], kecuali elemen kode yang memakai
    /// bentuknya (`class`, `function`, ...).
    pub fn keyword(&self) -> &'static str {
        match self {
            Element::Code(c) => c.form.as_str(),
            _ => self.kind(),
        }
    }

    pub fn external(&self) -> bool {
        match self {
            Element::System(s) => s.external,
            Element::Container(c) => c.external,
            _ => false,
        }
    }

    /// Teknologi yang ditulis pada elemen (id dari `dim.config`).
    pub fn techs(&self) -> &[String] {
        match self {
            Element::Container(c) => &c.techs,
            Element::Component(c) => &c.techs,
            _ => &[],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Person {
    #[serde(flatten)]
    pub base: Base,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct System {
    #[serde(flatten)]
    pub base: Base,
    #[serde(default, skip_serializing_if = "is_false")]
    pub external: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Container {
    #[serde(flatten)]
    pub base: Base,
    pub role: ContainerRole,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub paradigms: Vec<Paradigm>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub techs: Vec<String>,
    /// Benar kalau ditulis `external` atau berada di sistem eksternal.
    #[serde(default, skip_serializing_if = "is_false")]
    pub external: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prefix: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auth: Option<Auth>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rates: Vec<Rate>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Component {
    #[serde(flatten)]
    pub base: Base,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub paradigms: Vec<Paradigm>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub techs: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prefix: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auth: Option<Auth>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rates: Vec<Rate>,
}
