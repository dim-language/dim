//! Lokasi di file sumber (SPEC §16.7).

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::diag::{SourceFile, Span};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Spans {
    /// Per path penuh elemen.
    pub elements: BTreeMap<String, SourceSpan>,
    /// Per id relasi, termasuk relasi infra.
    pub relations: BTreeMap<String, SourceSpan>,
    pub flows: BTreeMap<String, SourceSpan>,
    /// Per id environment, dan per `<environment>.<path>` untuk isinya.
    pub environments: BTreeMap<String, SourceSpan>,
    /// Per `<jenis>.<id>`, mis. `tech.postgres`; style per `style.<selector>.<nilai>`.
    pub config: BTreeMap<String, SourceSpan>,
}

/// Baris dan kolom mulai dari 1; kolom dihitung per karakter.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SourceSpan {
    pub file: String,
    pub line: usize,
    pub col: usize,
    pub end_line: usize,
    pub end_col: usize,
}

pub(crate) fn span_out(files: &[SourceFile], span: Span) -> SourceSpan {
    let file = &files[span.file as usize];
    let (line, col) = file.line_col(span.start);
    let (end_line, end_col) = file.line_col(span.end);
    SourceSpan {
        file: file.name.clone(),
        line,
        col,
        end_line,
        end_col,
    }
}
