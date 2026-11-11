//! Parser dan analyzer untuk bahasa `dim`. Spesifikasi: `apps/docs/src/content/docs/referensi/spesifikasi.md`.

pub mod ast;
pub mod code;
pub mod diag;
pub mod lexer;
pub mod model;
pub mod parser;

use diag::{Diagnostic, SourceFile};
use model::Model;

pub struct Output {
    /// `None` kalau ada minimal satu error.
    pub model: Option<Model>,
    /// Error dan warning, diurutkan berdasarkan posisi di sumber.
    pub diagnostics: Vec<Diagnostic>,
    pub files: Vec<SourceFile>,
}

impl Output {
    pub fn has_errors(&self) -> bool {
        self.diagnostics.iter().any(Diagnostic::is_error)
    }

    /// Semua diagnostik dalam format terminal.
    pub fn render_diagnostics(&self) -> String {
        self.diagnostics
            .iter()
            .map(|d| diag::render(d, &self.files[d.span.file as usize]))
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/// Lex, parse, dan analisis satu file `.dim`. `name` dipakai di `span.file` dan pesan diagnostik.
pub fn compile(name: &str, text: &str) -> Output {
    let files = vec![SourceFile::new(name, text)];
    let mut diagnostics = Vec::new();
    let tokens = lexer::lex(0, &files[0].text, &mut diagnostics);
    let stmts = parser::parse(tokens, &mut diagnostics);
    let model = model::analyze(&stmts, &files, &mut diagnostics);
    diagnostics.sort_by_key(|d| (d.span.file, d.span.start));
    Output {
        model,
        diagnostics,
        files,
    }
}
