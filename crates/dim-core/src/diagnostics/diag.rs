pub use super::render::{render, render_in};
pub use super::span::Span;
use crate::i18n::{Lang, Localized};

/// Tingkat diagnostik. dim 0.6 tidak punya peringatan (SPEC §15): setiap pelanggaran adalah error.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Error,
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
    /// For E802 the primary span is the rule and this identifies the offending edge.
    pub violation: Option<Box<RuleViolation>>,
}

#[derive(Debug, Clone)]
pub struct RuleViolation {
    pub rule: String,
    pub relation: String,
    pub location: crate::model::SourceSpan,
    pub cycle: Vec<String>,
}

impl Diagnostic {
    pub fn error(code: &'static str, span: Span, message: Localized) -> Self {
        Diagnostic {
            severity: Severity::Error,
            code,
            message: message.en,
            message_id: message.id,
            span,
            violation: None,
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

    pub(super) fn line_text(&self, line: usize) -> &str {
        let start = self.line_starts[line - 1];
        let end = self.line_starts.get(line).map_or(self.text.len(), |&e| e);
        self.text[start..end].trim_end_matches(['\n', '\r'])
    }
}
