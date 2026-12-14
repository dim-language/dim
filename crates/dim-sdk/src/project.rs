//! Project results shared by Rust and WASM. Positions are one-based character coordinates.
use crate::diag::{Diagnostic, Severity, SourceFile};
use crate::load::MemLoader;
use crate::model::Model;
use serde::Serialize;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectDiagnostic {
    pub file: String,
    pub severity: &'static str,
    pub code: &'static str,
    pub message: String,
    pub message_id: String,
    pub line: usize,
    pub col: usize,
    pub end_line: usize,
    pub end_col: usize,
}

fn diagnostic(d: Diagnostic, file: &SourceFile) -> ProjectDiagnostic {
    let (line, col) = file.line_col(d.span.start);
    let (end_line, end_col) = file.line_col(d.span.end);
    ProjectDiagnostic {
        file: file.name.clone(),
        severity: match d.severity {
            Severity::Error => "error",
        },
        code: d.code,
        message: d.message,
        message_id: d.message_id,
        line,
        col,
        end_line,
        end_col,
    }
}

#[derive(Debug, Serialize)]
pub struct CompiledProject {
    pub model: Option<Model>,
    pub diagnostics: Vec<ProjectDiagnostic>,
    pub files: Vec<String>,
}

/// Compile an in-memory project, preserving source spans and file load order.
pub fn compile_project(entry: &str, loader: &MemLoader) -> CompiledProject {
    match loader.compile(entry) {
        Ok(out) => CompiledProject {
            model: out.model,
            diagnostics: out
                .diagnostics
                .into_iter()
                .map(|d| {
                    let file = &out.files[d.span.file as usize];
                    diagnostic(d, file)
                })
                .collect(),
            files: out.files.into_iter().map(|file| file.name).collect(),
        },
        Err(error) => CompiledProject {
            model: None,
            diagnostics: vec![diagnostic(error, &SourceFile::new(entry, ""))],
            files: vec![],
        },
    }
}

#[derive(Debug, Serialize)]
pub struct FormattedFile {
    pub text: Option<String>,
    pub diagnostics: Vec<ProjectDiagnostic>,
}

/// Format one file and locate any diagnostics in the original source.
pub fn format_file(name: &str, text: &str) -> FormattedFile {
    match crate::format::format(text) {
        Ok(text) => FormattedFile {
            text: Some(text),
            diagnostics: vec![],
        },
        Err(errors) => {
            let file = SourceFile::new(name, text);
            FormattedFile {
                text: None,
                diagnostics: errors.into_iter().map(|d| diagnostic(d, &file)).collect(),
            }
        }
    }
}
