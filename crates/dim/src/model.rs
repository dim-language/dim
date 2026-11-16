//! Model hasil analisis dan format output JSON (SPEC §9). Analisisnya ada di [`crate::analyze`].

use serde::Serialize;

use crate::code::CodeDetail;
use crate::diag::{SourceFile, Span};
use crate::http::HttpDefaults;

pub const VERSION: &str = "0.4";

// ---------------------------------------------------------------------------
// Output (SPEC §9)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Model {
    pub version: &'static str,
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    pub flows: Vec<Flow>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Node {
    pub id: String,
    pub kind: &'static str,
    pub name: String,
    pub parent: Option<String>,
    pub description: Option<String>,
    pub tech: Option<String>,
    pub shape: String,
    pub tags: Vec<String>,
    pub external: bool,
    pub ui: bool,
    /// `prefix`, `auth`, dan `rate` yang ditulis di elemen ini (SPEC §13.6); `null` untuk endpoint.
    #[serde(rename = "httpDefaults")]
    pub http_defaults: Option<HttpDefaults>,
    /// Detail level kode; selalu ada untuk `kind: "code"`, `null` untuk jenis lain.
    pub code: Option<CodeDetail>,
    pub span: SpanOut,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Edge {
    pub id: String,
    pub from: String,
    pub to: String,
    pub label: Option<String>,
    pub op: String,
    /// `"interaction"` atau `"structure"` (untuk `extends`, `implements`, `owns`, `refers`).
    pub category: &'static str,
    pub data: Vec<DataFlow>,
    pub tech: Option<String>,
    pub description: Option<String>,
    pub tags: Vec<String>,
    pub span: SpanOut,
}

/// Urutan relasi yang membentuk satu user journey (SPEC §12).
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Flow {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub tags: Vec<String>,
    pub steps: Vec<Step>,
    pub span: SpanOut,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Step {
    /// Id relasi (selalu id eksplisit).
    pub edge: String,
    pub label: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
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

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct DataFlow {
    pub dir: Dir,
    pub payload: Vec<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SpanOut {
    pub file: String,
    pub line: usize,
    pub col: usize,
    pub end_line: usize,
    pub end_col: usize,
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
