//! Bentuk kanonik teks dim (spesifikasi §14).

use std::ops::Range;

use crate::ast::Stmt;
use crate::diag::Diagnostic;
use crate::lexer::{Tok, Token, lex};
use crate::parser::parse;

/// Format satu file tanpa memuat file lain. Kesalahan lexing dan parsing dilaporkan
/// dengan posisi di sumber asli.
pub fn format(source: &str) -> Result<String, Vec<Diagnostic>> {
    let (printer, statements) = Printer::parse(source)?;
    let mut out = printer.list(&statements, 0..source.len(), 0);
    out.push('\n');
    Ok(out)
}

/// Canonicalize a header, leaf statement, or inline block touched by an edit.
/// Ranges refer to the text after the edit. An empty range marks a deletion.
/// Unrelated statements in multiline blocks are kept byte for byte.
pub fn format_touched(source: &str, ranges: &[Range<usize>]) -> Result<String, Vec<Diagnostic>> {
    let (printer, statements) = Printer::parse(source)?;
    if !ranges.is_empty() && source.trim().is_empty() {
        return Ok("\n".to_string());
    }
    let mut edits = Vec::new();
    printer.touched(&statements, ranges, 0, &mut edits);
    let mut out = source.to_string();
    let mut following_start = source.len() + 1;
    for edit in edits.into_iter().rev() {
        let (range, replacement) = printer.replace_statement(edit, following_start);
        following_start = range.start;
        out.replace_range(range, &replacement);
    }
    Ok(out)
}

struct Printer<'a> {
    source: &'a str,
    tokens: Vec<Token>,
}

struct Block<'a> {
    open: usize,
    close: usize,
    body: &'a [Stmt],
    required: bool,
}

struct Edit {
    range: Range<usize>,
    replacement: String,
    complete: bool,
    depth: usize,
}

impl<'a> Printer<'a> {
    fn parse(source: &'a str) -> Result<(Self, Vec<Stmt>), Vec<Diagnostic>> {
        let mut diagnostics = Vec::new();
        let unmarked = source.strip_prefix('\u{feff}').unwrap_or(source);
        let offset = source.len() - unmarked.len();
        let mut tokens = lex(0, unmarked, &mut diagnostics);
        for span in tokens
            .iter_mut()
            .map(|t| &mut t.span)
            .chain(diagnostics.iter_mut().map(|d| &mut d.span))
        {
            span.start += offset;
            span.end += offset;
        }
        let statements = parse(tokens.clone(), &mut diagnostics);
        if diagnostics.iter().any(Diagnostic::is_error) {
            return Err(diagnostics);
        }
        Ok((Self { source, tokens }, statements))
    }

    fn tokens(&self, range: Range<usize>) -> &[Token] {
        let start = self.tokens.partition_point(|t| t.span.start < range.start);
        let end = self.tokens.partition_point(|t| t.span.start < range.end);
        &self.tokens[start..end]
    }

    fn block<'s>(&self, statement: &'s Stmt) -> Option<Block<'s>> {
        let (body, required) = match statement {
            Stmt::Element(e) => (&e.body, false),
            Stmt::Relation(r) => (&r.body, false),
            Stmt::Extend(e) => (&e.body, true),
            Stmt::Flow(f) => (&f.body, true),
            _ => return None,
        };
        let span = statement.span();
        let tokens = self.tokens(span.start..span.end);
        Some(Block {
            open: tokens.iter().find(|t| t.tok == Tok::LBrace)?.span.start,
            close: tokens.last()?.span.start,
            body,
            required,
        })
    }

    fn list(&self, statements: &[Stmt], bounds: Range<usize>, depth: usize) -> String {
        let mut out = String::new();
        let mut cursor = bounds.start;
        for statement in statements {
            let start = statement.span().start;
            self.gap(&mut out, cursor..start, depth, true);
            indent(&mut out, depth);
            out.push_str(&self.statement(statement, depth));
            cursor = statement.span().end;
        }
        self.gap(&mut out, cursor..bounds.end, depth, false);
        if out.ends_with('\n') {
            out.pop();
        }
        out
    }

    fn gap(&self, out: &mut String, range: Range<usize>, depth: usize, more: bool) {
        let mut rest = &self.source[range];
        let mut line = !out.is_empty();
        for (before, comment) in comments(rest) {
            if line && !before.contains('\n') {
                out.push(' ');
            } else {
                break_line(out, before.contains('\n') && has_empty_line(before));
                indent(out, depth);
            }
            write_comment(out, comment);
            rest = before_suffix(rest, before, comment);
            line = true;
        }
        if line {
            break_line(out, more && has_empty_line(rest));
        }
    }

    fn statement(&self, statement: &Stmt, depth: usize) -> String {
        let span = statement.span();
        let block = self.block(statement);
        let end = block.as_ref().map_or(span.end, |b| b.open);
        let mut head = self.head(span.start..end, depth);
        let Some(block) = block else {
            head.push(';');
            return head;
        };
        let interior = &self.source[block.open + 1..block.close];
        let original_inline = !interior.contains('\n') && !head.contains('\n');
        let has_comments = (original_inline || block.body.is_empty()) && self.has_comments(block.open + 1..block.close);
        if block.body.is_empty() && !has_comments && !block.required {
            let last = self.tokens(span.start..end).last().unwrap().span.end;
            head = self.head(span.start..last, depth);
            head.push(';');
            let trail = &self.source[last..end];
            if comments(trail).next().is_some() {
                self.gap(&mut head, last..end, depth, false);
                head.pop();
            }
            return head;
        }
        self.before_open(&mut head, depth);
        if original_inline && !has_comments {
            let head_width = depth * 2 + head.chars().count() + self.trailing_comment_width(span.end);
            if block.body.is_empty() {
                if head_width + 2 <= 100 {
                    head.push_str("{}");
                    return head;
                }
            } else if block.body.iter().all(|s| matches!(s, Stmt::Attribute(_))) {
                let items = block
                    .body
                    .iter()
                    .map(|s| {
                        let span = s.span();
                        self.head(span.start..span.end, depth + 1)
                    })
                    .collect::<Vec<_>>()
                    .join("; ");
                if head_width + 4 + items.chars().count() <= 100 {
                    head.push_str("{ ");
                    head.push_str(&items);
                    head.push_str(" }");
                    return head;
                }
            }
        }
        head.push_str("{\n");
        let body = self.list(block.body, block.open + 1..block.close, depth + 1);
        if !body.is_empty() {
            head.push_str(&body);
            head.push('\n');
        }
        indent(&mut head, depth);
        head.push('}');
        head
    }

    fn before_open(&self, head: &mut String, depth: usize) {
        if head.ends_with('\n') {
            indent(head, depth);
        } else {
            head.push(' ');
        }
    }

    fn trailing_comment_width(&self, start: usize) -> usize {
        let first = self.tokens.partition_point(|t| t.span.start < start);
        let end = self.tokens[first..]
            .iter()
            .find(|t| t.tok != Tok::Semi)
            .map_or(self.source.len(), |t| t.span.start);
        let mut width = 0;
        for (before, comment) in comments(&self.source[start..end]) {
            if before.contains('\n') {
                break;
            }
            let first_line = comment.split('\n').next().unwrap_or_default();
            width += 1 + first_line.trim_end_matches('\r').chars().count();
            if first_line.len() != comment.len() {
                break;
            }
        }
        width
    }

    fn has_comments(&self, range: Range<usize>) -> bool {
        let mut start = range.start;
        for token in self.tokens(range.clone()) {
            if comments(&self.source[start..token.span.start]).next().is_some() {
                return true;
            }
            start = token.span.end;
        }
        comments(&self.source[start..range.end]).next().is_some()
    }

    fn head(&self, range: Range<usize>, depth: usize) -> String {
        let mut out = String::new();
        let mut previous = None;
        let mut start = range.start;
        for token in self.tokens(range.clone()) {
            if self.head_comments(&mut out, start..token.span.start, depth) {
                indent(&mut out, depth);
            } else if previous.is_some_and(|prev| space_between(prev, &token.tok))
                || (!out.is_empty() && out.ends_with("*/"))
            {
                out.push(' ');
            }
            let text = &self.source[token.span.start..token.span.end];
            if text.starts_with("\"\"\"") {
                multiline(&mut out, text, depth + 1);
            } else {
                out.push_str(text);
            }
            previous = Some(&token.tok);
            start = token.span.end;
        }
        if start < range.end {
            self.head_comments(&mut out, start..range.end, depth);
        }
        out
    }

    fn head_comments(&self, out: &mut String, range: Range<usize>, depth: usize) -> bool {
        let mut rest = &self.source[range];
        let mut commented = false;
        for (before, comment) in comments(rest) {
            if before.contains('\n') || out.ends_with('\n') {
                break_line(out, has_empty_line(before));
                indent(out, depth);
            } else {
                out.push(' ');
            }
            write_comment(out, comment);
            rest = before_suffix(rest, before, comment);
            if comment.starts_with("//") {
                out.push('\n');
            }
            commented = true;
        }
        if commented && rest.contains('\n') {
            break_line(out, has_empty_line(rest));
        }
        out.ends_with('\n')
    }

    fn touched(&self, statements: &[Stmt], ranges: &[Range<usize>], depth: usize, edits: &mut Vec<Edit>) {
        for statement in statements {
            let span = statement.span();
            let block = self.block(statement);
            let changes = touched_ranges(ranges, span.start..span.end).or_else(|| {
                (block.is_none() && ranges.iter().any(|r| r.is_empty() && r.start == span.end)).then(Vec::new)
            });
            let Some(changes) = changes else {
                continue;
            };
            match block {
                Some(block)
                    if self.source[block.open..block.close].contains('\n')
                        && (!block.body.is_empty()
                            || block.required
                            || self.has_comments(block.open + 1..block.close))
                        && !changes.iter().any(|r| r.start <= span.start && r.end >= span.end) =>
                {
                    if touched_ranges(&changes, span.start..block.open + 1).is_some() {
                        let mut head = self.head(span.start..block.open, depth);
                        self.before_open(&mut head, depth);
                        head.push('{');
                        edits.push(Edit {
                            range: span.start..block.open + 1,
                            replacement: head,
                            complete: false,
                            depth,
                        });
                    }
                    self.touched(block.body, &changes, depth + 1, edits);
                }
                _ => edits.push(Edit {
                    range: span.start..span.end,
                    replacement: self.statement(statement, depth),
                    complete: true,
                    depth,
                }),
            }
        }
    }

    fn replace_statement(&self, edit: Edit, following_start: usize) -> (Range<usize>, String) {
        let Edit {
            mut range,
            replacement,
            complete,
            depth,
        } = edit;
        let before = &self.source[..range.start];
        let line_start = before.rfind('\n').map_or(0, |n| n + 1);
        let prefix = &before[line_start..];
        let whitespace = prefix.trim_end_matches([' ', '\t']);
        range.start -= prefix.len() - whitespace.len();
        let mut lead = String::new();
        if !whitespace.is_empty() {
            lead.push('\n');
        }
        indent(&mut lead, depth);
        lead.push_str(&replacement);
        let mut with = lead;

        if complete {
            let first = self.tokens.partition_point(|t| t.span.start < range.end);
            for token in self.tokens[first..].iter().take_while(|t| t.tok == Tok::Semi) {
                if token.span.end > following_start || self.source[range.end..token.span.start].contains('/') {
                    break;
                }
                range.end = token.span.end;
            }
        }
        let after = &self.source[range.end..];
        let inline = after.trim_start_matches([' ', '\t', ';']);
        range.end += after.len() - inline.len();
        if range.end >= following_start {
            range.end = following_start;
        } else if complete {
            if inline.starts_with("//") || inline.starts_with("/*") {
                with.push(' ');
            } else if !inline.is_empty() && !inline.starts_with(['\r', '\n']) {
                let next_is_close = inline.starts_with('}');
                with.push('\n');
                indent(&mut with, depth.saturating_sub(usize::from(next_is_close)));
            } else if inline.is_empty() {
                with.push('\n');
            } else if inline.starts_with("\r\n") {
                range.end += 1;
            }
        } else if !inline.starts_with(['\r', '\n']) {
            with.push('\n');
            indent(&mut with, depth + usize::from(!inline.starts_with('}')));
        } else if inline.starts_with("\r\n") {
            range.end += 1;
        }
        (range, with)
    }
}

fn touched_ranges(ranges: &[Range<usize>], extent: Range<usize>) -> Option<Vec<Range<usize>>> {
    let hits = ranges
        .iter()
        .filter(|r| {
            if r.is_empty() {
                extent.start < r.start && r.start < extent.end
            } else {
                r.start < extent.end && extent.start < r.end
            }
        })
        .cloned()
        .collect::<Vec<_>>();
    (!hits.is_empty()).then_some(hits)
}

fn indent(out: &mut String, depth: usize) {
    for _ in 0..depth {
        out.push_str("  ");
    }
}

fn break_line(out: &mut String, blank: bool) {
    if out.is_empty() {
        return;
    }
    if !out.ends_with('\n') {
        out.push('\n');
    }
    if blank && !out.ends_with("\n\n") {
        out.push('\n');
    }
}

fn has_empty_line(text: &str) -> bool {
    let mut lines = text.split('\n').skip(1).peekable();
    while let Some(line) = lines.next() {
        if lines.peek().is_some() && line.trim_matches([' ', '\t', '\r', ';']).is_empty() {
            return true;
        }
    }
    false
}

// Trivia between lexer tokens contains only whitespace, comments, and, in list
// gaps, discarded semicolons. Do not scan the interior of a string token.
fn comments(mut gap: &str) -> impl Iterator<Item = (&str, &str)> {
    std::iter::from_fn(move || {
        let i = gap.find('/')?;
        let start = &gap[i..];
        let len = if start.starts_with("//") {
            start.find('\n').unwrap_or(start.len())
        } else {
            start.strip_prefix("/*")?.find("*/")? + 4
        };
        let comment = &start[..len];
        let before = &gap[..i];
        gap = &start[len..];
        Some((before, comment))
    })
}

fn write_comment(out: &mut String, comment: &str) {
    out.push_str(&comment.trim_end_matches('\r').replace("\r\n", "\n"));
}

fn before_suffix<'a>(rest: &'a str, before: &str, comment: &str) -> &'a str {
    &rest[before.len() + comment.len()..]
}

fn space_between(previous: &Tok, next: &Tok) -> bool {
    !matches!(previous, Tok::Dot | Tok::ColonColon) && !matches!(next, Tok::Dot | Tok::Colon)
}

fn multiline(out: &mut String, text: &str, depth: usize) {
    let (opening, rest) = text.split_once('\n').unwrap();
    let closing = rest.rsplit('\n').next().unwrap();
    let margin = &closing[..closing.len() - 3];
    out.push_str(opening.trim_end_matches('\r'));
    out.push('\n');
    if let Some((content, _)) = rest.rsplit_once('\n') {
        for line in content.split('\n') {
            let line = line.trim_end_matches('\r');
            if !line.trim().is_empty() {
                indent(out, depth);
                out.push_str(line.strip_prefix(margin).unwrap_or(line));
            }
            out.push('\n');
        }
    }
    indent(out, depth);
    out.push_str("\"\"\"");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(source: &str, expected: &str) {
        let formatted = format(source).unwrap();
        assert_eq!(formatted, expected);
        assert_eq!(format(&formatted).unwrap(), formatted);
    }

    #[test]
    fn spec_example() {
        check(
            "system shop \"Online Shop\"{\n\tcontainer api \"API\" { tech \"Rust/axum\"; component orders \"Orders\" {} }\n\n\n  container db \"Postgres\" { tech \"PostgreSQL\" ; shape database ; }\n  api->db \"SELECT\"{op read;data \"Order\";};\n}",
            "system shop \"Online Shop\" {\n  container api \"API\" {\n    tech \"Rust/axum\";\n    component orders \"Orders\";\n  }\n\n  container db \"Postgres\" { tech \"PostgreSQL\"; shape database }\n  api -> db \"SELECT\" { op read; data \"Order\" }\n}\n",
        );
    }

    #[test]
    fn comments_and_multiline_values() {
        let source = "\u{feff}\r\n// header\r\n\r\ncontainer x {\r\n\r\n\tdescription \"\"\"\r\n\t\tα\r\n\r\n\t\t  β\r\n\t\t\"\"\"; // close\r\n/* block\r\n text */\r\n   tech /* inline */ \"a//b\"\r\n\r\n};\r\n";
        let expected = "// header\n\ncontainer x {\n  description \"\"\"\n    α\n\n      β\n    \"\"\"; // close\n  /* block\n text */\n  tech /* inline */ \"a//b\";\n}\n";
        check(source, expected);
        let strings = |s: &str| {
            lex(0, s, &mut Vec::new())
                .into_iter()
                .filter_map(|t| match t.tok {
                    Tok::Str(s) => Some(s),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(strings(source), strings(expected));
    }

    #[test]
    fn required_empty_blocks_and_long_inline_blocks() {
        let description = "x".repeat(90);
        check(
            &format!("extend a {{ ; }}; flow route {{\n\n}}; a : ::x . y->z {{description \"{description}\"}};"),
            &format!("extend a {{}}\nflow route {{\n}}\na: ::x.y -> z {{\n  description \"{description}\";\n}}\n"),
        );
    }

    #[test]
    fn touched_statements_leave_siblings_byte_for_byte() {
        let source = "system s {\n\tcontainer first;\n\tcontainer  target {  description \"edited\"; ;}\n  container last   ;\n}";
        let at = source.find("edited").unwrap();
        assert_eq!(
            format_touched(source, std::slice::from_ref(&(at..at + "edited".len()))).unwrap(),
            "system s {\n\tcontainer first;\n  container target { description \"edited\" }\n  container last   ;\n}",
        );
    }

    #[test]
    fn adjacent_touched_statements_do_not_overlap() {
        let source = "person alice ;  person bob  ;";
        let a = source.find("alice").unwrap();
        let b = source.find("bob").unwrap();
        assert_eq!(
            format_touched(source, &[a..a + 5, b..b + 3]).unwrap(),
            "person alice;\nperson bob;\n",
        );
    }
}
