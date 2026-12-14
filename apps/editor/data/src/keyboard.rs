//! Prepare range replacements in the field's UTF-16 coordinates.
use super::{place, shapes::KeyEdit, view};
use std::sync::LazyLock;

fn byte(text: &str, mut units: usize) -> usize {
    for (i, c) in text.char_indices() {
        if units < c.len_utf16() {
            return i;
        }
        units -= c.len_utf16();
    }
    text.len()
}

fn len(s: &str) -> usize {
    s.encode_utf16().count()
}

fn edit(key: &str, start: usize, end: usize, replacement: String, anchor: usize, head: usize) -> KeyEdit {
    KeyEdit {
        shortcut: key.into(),
        replacement,
        start: start as f64,
        end: end as f64,
        anchor: anchor as f64,
        head: head as f64,
    }
}

fn indent(s: &str) -> &str {
    &s[..s.len() - s.trim_start_matches([' ', '\t']).len()]
}

fn lines(key: &str, block: &str, offset: usize, a: usize, b: usize) -> KeyEdit {
    let uncomment = block
        .split('\n')
        .all(|s| s.trim().is_empty() || s.trim_start().starts_with("//"))
        && !block.trim().is_empty();
    let mut result = String::new();
    let mut pos = offset;
    let (mut anchor, mut head) = (a, b);
    for line in block.split('\n') {
        if pos != offset {
            result.push('\n');
        }
        let ws = indent(line);
        let body = &line[ws.len()..];
        let (at, remove, insert) = match key {
            "Tab" => (0, 0, "  "),
            "outdent" => (0, if ws.starts_with("  ") { 2 } else { ws.len().min(1) }, ""),
            _ if body.is_empty() && block.contains('\n') => (0, 0, ""),
            _ if uncomment => (ws.len(), if body.starts_with("// ") { 3 } else { 2 }, ""),
            _ => (ws.len(), 0, "// "),
        };
        let shift = |p: usize| {
            if p >= pos + at {
                p + insert.len() - remove.min(p - pos - at)
            } else {
                p
            }
        };
        anchor = shift(anchor);
        head = shift(head);
        result.push_str(&line[..at]);
        result.push_str(insert);
        result.push_str(&line[at + remove..]);
        pos += len(line) + 1 + insert.len() - remove;
    }
    edit(key, offset, offset + len(block), result, anchor, head)
}

static WORDS: LazyLock<Vec<&str>> = LazyLock::new(|| {
    use dim::vocab::*;
    [kinds(), statement_keywords(), attributes(), types(), values()].concat()
});

pub(super) fn edits(file: &str, text: &str, a: usize, b: usize, out: Option<&dim::Output>) -> Vec<KeyEdit> {
    let (i, j) = (byte(text, a), byte(text, b));
    if i > j || b < a || b > len(text) {
        return vec![];
    }
    let (before, selected, after) = (&text[..i], &text[i..j], &text[j..]);
    let line = before.rsplit('\n').next().unwrap();
    let start = i - line.len();
    let end = if selected.ends_with('\n') {
        j - 1
    } else {
        j + after.find('\n').unwrap_or(after.len())
    };
    let block = &text[start..end];
    let offset = a - len(line);
    let mut keys = vec![
        lines("outdent", block, offset, a, b),
        lines("comment", block, offset, a, b),
    ];
    keys.push(if a == b {
        edit("Tab", a, b, "  ".into(), a + 2, a + 2)
    } else {
        lines("Tab", block, offset, a, b)
    });
    let ws = indent(line);
    // Keep typing inside labels and line comments literal, including escaped quotes.
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    let mut comment = false;
    while let Some(c) = chars.next() {
        match c {
            '\\' if quoted => {
                chars.next();
            }
            '"' => quoted = !quoted,
            '/' if !quoted && chars.peek() == Some(&'/') => {
                comment = true;
                break;
            }
            _ => {}
        }
    }
    let literal = quoted || comment;
    let open = !literal && line.trim_end().ends_with('{');
    if open || !ws.is_empty() {
        let mut newline = format!("\n{ws}{}", if open { "  " } else { "" });
        let caret = a + newline.len();
        if open && after.starts_with('}') {
            newline.push('\n');
            newline.push_str(ws);
        }
        keys.push(edit("Enter", a, b, newline, caret, caret));
    }
    for (left, right) in [("{", "}"), ("(", ")"), ("[", "]"), ("\"", "\"")] {
        if a == b && literal && !(quoted && right == "\"" && after.starts_with(right) && !line.ends_with('\\')) {
            continue;
        }
        if a == b && after.starts_with(right) {
            keys.push(edit(right, a, b, String::new(), a + 1, a + 1));
            if before.ends_with(left) {
                keys.push(edit("Backspace", a - 1, b + 1, String::new(), a - 1, a - 1));
            }
            if left == right {
                continue;
            }
        }
        if a != b
            || after
                .chars()
                .next()
                .is_none_or(|c| c.is_whitespace() || "}]);,".contains(c))
        {
            keys.push(edit(left, a, b, format!("{left}{selected}{right}"), a + 1, b + 1));
        }
    }
    let word = |c: char| c.is_alphanumeric() || c == '_' || c == '.';
    let prefix = line.rsplit(|c| !word(c)).next().unwrap();
    if !literal && a == b && prefix.len() >= 2 && !after.starts_with(word) {
        let ids = out
            .and_then(|o| o.model.as_ref())
            .into_iter()
            .flat_map(|m| m.elements.iter().map(|e| e.id()));
        let mut matches = WORDS.iter().copied().chain(ids).filter(|s| s.starts_with(prefix));
        if let Some(first) = matches.next() {
            let common = matches.fold(first, |s, t| {
                &s[..s
                    .chars()
                    .zip(t.chars())
                    .take_while(|(x, y)| x == y)
                    .map(|(c, _)| c.len_utf8())
                    .sum()]
            });
            let suffix = &common[prefix.len()..];
            if !suffix.is_empty() {
                keys.push(edit("complete", a, b, suffix.into(), a + len(suffix), a + len(suffix)));
            }
        }
    }
    if let Some(out) = out.filter(|o| o.model.is_some()) {
        if let Some(r) = out.references.iter().find(|r| {
            let f = &out.files[r.span.file as usize];
            r.span.start <= i && i <= r.span.end && f.name == file && f.text == text
        }) {
            let p = place(out, view::span_of(out.model.as_ref().unwrap(), &r.target));
            if !p.file.is_empty() {
                keys.push(edit("F12", p.start as usize, p.end as usize, p.file, 0, 0));
            }
        }
    }
    keys
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply(text: &str, a: usize, b: usize, key: &str) -> (String, usize, usize) {
        let e = edits("", text, a, b, None)
            .into_iter()
            .find(|e| e.shortcut == key)
            .unwrap();
        let mut result = text.to_owned();
        result.replace_range(byte(text, e.start as usize)..byte(text, e.end as usize), &e.replacement);
        (result, e.anchor as usize, e.head as usize)
    }

    #[test]
    fn multiline_excludes_next_line_and_round_trips() {
        let text = "😀\na\nb\nc";
        for (key, back, expected) in [
            ("Tab", "outdent", "😀\n  a\n  b\nc"),
            ("comment", "comment", "😀\n// a\n// b\nc"),
        ] {
            let (s, a, b) = apply(text, 3, 7, key);
            assert_eq!(s, expected);
            assert_eq!(apply(&s, a, b, back), (text.into(), 3, 7));
        }
    }

    #[test]
    fn pairs_and_indent() {
        assert_eq!(apply("  {}", 3, 3, "Enter"), ("  {\n    \n  }".into(), 8, 8));
        assert_eq!(apply("😀", 0, 2, "("), ("(😀)".into(), 1, 3));
        assert_eq!(apply("{}", 1, 1, "}"), ("{}".into(), 2, 2));
        assert_eq!(apply("{}", 1, 1, "Backspace"), ("".into(), 0, 0));
        assert_eq!(apply("descr", 5, 5, "complete"), ("description".into(), 11, 11));
    }

    #[test]
    fn labels_and_comments_are_literal() {
        for text in ["// note ", "description \"label "] {
            assert!(
                !edits("", text, len(text), len(text), None)
                    .iter()
                    .any(|e| matches!(e.shortcut.as_str(), "{" | "\""))
            );
        }
        assert_eq!(apply("\"hi\"", 3, 3, "\""), ("\"hi\"".into(), 4, 4));
    }

    #[test]
    fn definition_in_import() {
        let files = super::super::example_texts();
        let out = view::parse("main.dim", &files);
        let text = &files["main.dim"];
        let pos = len(text.split_once("shop.web.checkout.button").unwrap().0) + 2;
        let jump = edits("main.dim", text, pos, pos, Some(&out))
            .into_iter()
            .find(|e| e.shortcut == "F12")
            .unwrap();
        assert_eq!(jump.replacement, "shop.dim");
        assert!(jump.end > jump.start);
    }
}
