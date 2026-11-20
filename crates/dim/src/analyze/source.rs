use super::Analyzer;
use crate::ast::Attribute;
use crate::load::{join_path, relative_to_main};
use crate::model::SourceLocation;

impl Analyzer<'_, '_> {
    pub(super) fn source_attr(&mut self, a: &Attribute) -> Option<SourceLocation> {
        let raw = self.one_string(a)?;
        if raw.split_once("://").is_some_and(|(scheme, _)| is_scheme(scheme)) {
            return Some(SourceLocation {
                path: None,
                line: None,
                url: Some(raw),
            });
        }
        let span = a.values[0].span();
        let (path, line) = match raw.split_once(':') {
            Some((path, line)) if line.bytes().all(|b| b.is_ascii_digit()) => {
                match line.parse::<u64>().ok().filter(|&n| n > 0) {
                    Some(line) => (path, Some(line)),
                    None => return self.invalid_source(span),
                }
            }
            Some(_) => return self.invalid_source(span),
            None => (raw.as_str(), None),
        };
        if path.is_empty() || path.starts_with('/') || path.contains('\\') {
            return self.invalid_source(span);
        }
        let declaring_file = &self.files[span.file as usize].name;
        let path = join_path(declaring_file, path);
        Some(SourceLocation {
            path: Some(relative_to_main(&self.files[0].name, &path)),
            line,
            url: None,
        })
    }

    fn invalid_source(&mut self, span: crate::diag::Span) -> Option<SourceLocation> {
        self.error(
            "E039",
            span,
            "`source` butuh URL atau path relatif dengan pemisah `/` dan akhiran `:<baris>` opsional (baris ≥ 1)",
        );
        None
    }
}

fn is_scheme(scheme: &str) -> bool {
    let mut chars = scheme.bytes();
    chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, b'+' | b'-' | b'.'))
}
