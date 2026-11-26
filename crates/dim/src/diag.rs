use std::fmt::Write as _;

use crate::i18n::{Lang, Localized};

/// Rentang byte di satu file sumber. `end` eksklusif.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Span {
    pub file: u32,
    pub start: usize,
    pub end: usize,
}

impl Span {
    pub fn new(file: u32, start: usize, end: usize) -> Self {
        Span { file, start, end }
    }

    /// Span dari awal `self` sampai akhir `other`.
    pub fn to(self, other: Span) -> Span {
        Span {
            file: self.file,
            start: self.start,
            end: other.end,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
}

#[derive(Debug, Clone)]
pub struct Diagnostic {
    pub severity: Severity,
    pub code: &'static str,
    /// Pesan dalam bahasa Inggris, bahasa default compiler.
    pub message: String,
    /// Pesan yang sama dalam bahasa Indonesia.
    pub message_id: String,
    pub span: Span,
}

impl Diagnostic {
    pub fn error(code: &'static str, span: Span, message: Localized) -> Self {
        Diagnostic {
            severity: Severity::Error,
            code,
            message: message.en,
            message_id: message.id,
            span,
        }
    }

    pub fn warning(code: &'static str, span: Span, message: Localized) -> Self {
        Diagnostic {
            severity: Severity::Warning,
            code,
            message: message.en,
            message_id: message.id,
            span,
        }
    }

    /// Pesan dalam bahasa yang diminta.
    pub fn message_in(&self, lang: Lang) -> &str {
        lang.pick(&self.message_id, &self.message)
    }

    pub fn is_error(&self) -> bool {
        self.severity == Severity::Error
    }
}

pub struct SourceFile {
    pub name: String,
    pub text: String,
    line_starts: Vec<usize>,
}

impl SourceFile {
    pub fn new(name: impl Into<String>, text: impl Into<String>) -> Self {
        let text = text.into();
        let mut line_starts = vec![0];
        line_starts.extend(text.match_indices('\n').map(|(i, _)| i + 1));
        SourceFile {
            name: name.into(),
            text,
            line_starts,
        }
    }

    /// Baris dan kolom (mulai dari 1, kolom dihitung per karakter) untuk offset byte.
    pub fn line_col(&self, pos: usize) -> (usize, usize) {
        let pos = pos.min(self.text.len());
        let line = match self.line_starts.binary_search(&pos) {
            Ok(i) => i,
            Err(i) => i - 1,
        };
        let col = self.text[self.line_starts[line]..pos].chars().count() + 1;
        (line + 1, col)
    }

    fn line_text(&self, line: usize) -> &str {
        let start = self.line_starts[line - 1];
        let end = self.line_starts.get(line).map_or(self.text.len(), |&e| e);
        self.text[start..end].trim_end_matches(['\n', '\r'])
    }
}

/// Format diagnostik untuk terminal, gaya rustc, dalam bahasa Inggris.
pub fn render(diag: &Diagnostic, file: &SourceFile) -> String {
    render_in(diag, file, Lang::En)
}

/// Seperti [`render`], dalam bahasa yang diminta.
pub fn render_in(diag: &Diagnostic, file: &SourceFile, lang: Lang) -> String {
    let label = match diag.severity {
        Severity::Error => "error",
        Severity::Warning => "warning",
    };
    let (line, col) = file.line_col(diag.span.start);
    let (end_line, end_col) = file.line_col(diag.span.end);
    let text = file.line_text(line);
    let width = if end_line == line {
        end_col.saturating_sub(col).max(1)
    } else {
        1
    };
    let gutter = line.to_string().len();

    let mut out = String::new();
    let _ = writeln!(out, "{label}[{}]: {}", diag.code, diag.message_in(lang));
    let _ = writeln!(out, "{:gutter$}--> {}:{line}:{col}", "", file.name);
    let _ = writeln!(out, "{:gutter$} |", "");
    let _ = writeln!(out, "{line} | {text}");
    let _ = writeln!(out, "{:gutter$} | {:pad$}{}", "", "", "^".repeat(width), pad = col - 1);
    out
}
