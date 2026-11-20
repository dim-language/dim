//! Model hasil analisis dan format output JSON (SPEC §9). Analisisnya ada di [`crate::analyze`].

use serde::{Deserialize, Serialize};

use crate::code::CodeDetail;
use crate::diag::{SourceFile, Span};
use crate::http::HttpDefaults;

pub const VERSION: &str = "0.5";

// These deserializers select an existing constant, so their values outlive the JSON buffer.
type StaticName = &'static str;

// ---------------------------------------------------------------------------
// Output (SPEC §9)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct Model {
    #[serde(deserialize_with = "read_version")]
    pub version: StaticName,
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    #[serde(default)]
    pub flows: Vec<Flow>,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct Node {
    pub id: String,
    #[serde(deserialize_with = "read_kind")]
    pub kind: StaticName,
    pub name: String,
    pub parent: Option<String>,
    pub description: Option<String>,
    pub tech: Option<String>,
    #[serde(default = "box_shape")]
    pub shape: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub external: bool,
    #[serde(default)]
    pub ui: bool,
    pub source: Option<SourceLocation>,
    /// `prefix`, `auth`, dan `rate` yang ditulis di elemen ini (SPEC §13.6); `null` untuk endpoint.
    #[serde(rename = "httpDefaults")]
    pub http_defaults: Option<HttpDefaults>,
    /// Detail level kode; selalu ada untuk `kind: "code"`, `null` untuk jenis lain.
    pub code: Option<CodeDetail>,
    #[serde(default)]
    pub span: SpanOut,
}

/// Lokasi implementasi elemen, sebagai file relatif atau URL.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct SourceLocation {
    pub path: Option<String>,
    pub line: Option<u64>,
    pub url: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct Edge {
    pub id: String,
    pub from: String,
    pub to: String,
    pub label: Option<String>,
    pub op: String,
    /// `"interaction"` atau `"structure"` (untuk `extends`, `implements`, `owns`, `refers`).
    #[serde(default = "interaction", deserialize_with = "read_category")]
    pub category: StaticName,
    #[serde(default)]
    pub data: Vec<DataFlow>,
    pub tech: Option<String>,
    pub description: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub span: SpanOut,
}

/// Urutan relasi yang membentuk satu user journey (SPEC §12).
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct Flow {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    pub steps: Vec<Step>,
    #[serde(default)]
    pub span: SpanOut,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct Step {
    /// Id relasi (selalu id eksplisit).
    pub edge: String,
    pub label: Option<String>,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Dir {
    Push,
    Pull,
}

impl Dir {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Dir::Push => "push",
            Dir::Pull => "pull",
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct DataFlow {
    pub dir: Dir,
    pub payload: Vec<String>,
    #[serde(default)]
    pub refs: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SpanOut {
    pub file: String,
    pub line: usize,
    pub col: usize,
    pub end_line: usize,
    pub end_col: usize,
}

fn box_shape() -> String {
    "box".into()
}

fn interaction() -> &'static str {
    "interaction"
}

fn read_category<'de, D: serde::Deserializer<'de>>(input: D) -> Result<&'static str, D::Error> {
    let value = String::deserialize(input)?;
    match value.as_str() {
        "interaction" => Ok("interaction"),
        "structure" => Ok("structure"),
        _ => Err(serde::de::Error::unknown_variant(&value, &["interaction", "structure"])),
    }
}

fn read_version<'de, D: serde::Deserializer<'de>>(input: D) -> Result<&'static str, D::Error> {
    let value = String::deserialize(input)?;
    ["0.1", "0.2", "0.3", "0.4", VERSION]
        .into_iter()
        .find(|&supported| supported == value)
        .ok_or_else(|| serde::de::Error::custom(format!("unsupported dim model version {value}")))
}

fn read_kind<'de, D: serde::Deserializer<'de>>(input: D) -> Result<&'static str, D::Error> {
    let value = String::deserialize(input)?;
    crate::ast::Kind::from_keyword(&value)
        .map(|kind| kind.as_str())
        .ok_or_else(|| serde::de::Error::custom(format!("unknown dim element kind {value}")))
}

pub(crate) fn span_out(files: &[SourceFile], span: Span) -> SpanOut {
    let file = &files[span.file as usize];
    let (line, col) = file.line_col(span.start);
    let (end_line, end_col) = file.line_col(span.end);
    SpanOut {
        file: file.name.clone(),
        line,
        col,
        end_line,
        end_col,
    }
}
