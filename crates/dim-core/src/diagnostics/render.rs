use super::{
    diag::{Diagnostic, Severity, SourceFile},
    i18n::Lang,
};
use std::fmt::Write as _;

/// Format diagnostik untuk terminal, gaya rustc, dalam bahasa Inggris.
pub fn render(diag: &Diagnostic, file: &SourceFile) -> String {
    render_in(diag, file, Lang::En)
}

/// Seperti [`render`], dalam bahasa yang diminta.
pub fn render_in(diag: &Diagnostic, file: &SourceFile, lang: Lang) -> String {
    let label = match diag.severity {
        Severity::Error => "error",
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
