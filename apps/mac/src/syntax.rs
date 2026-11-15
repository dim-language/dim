//! Tokenizer dim untuk pewarnaan sintaks. Aturannya sama dengan `apps/web-editor/src/editor/language.ts`.
//! Hanya untuk warna; validasi tetap di compiler.

use std::ops::Range;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    Comment,
    String,
    /// Jenis elemen (`system`, `container`, …) dan `flow`.
    Kind,
    /// Nama yang didefinisikan tepat setelah jenis elemen.
    Definition,
    Keyword,
    /// `->` dan `::`.
    Route,
    /// Id relasi di depan `:`.
    Label,
    Attribute,
    Constant,
    Invalid,
}

const KINDS: &[&str] = &["person", "system", "container", "component", "code"];
const KEYWORDS: &[&str] = &["import", "amends", "extend", "remove", "this"];
const ATTRIBUTES: &[&str] = &[
    "description",
    "tech",
    "tags",
    "shape",
    "external",
    "ui",
    "op",
    "data",
    "form",
    "visibility",
    "static",
    "abstract",
    "async",
    "type",
    "param",
    "returns",
    "throws",
    "step",
];
const CONSTANTS: &[&str] = &[
    "use",
    "call",
    "read",
    "write",
    "publish",
    "subscribe",
    "extends",
    "implements",
    "owns",
    "refers",
    "push",
    "pull",
    "box",
    "person",
    "database",
    "queue",
    "browser",
    "mobile",
    "folder",
    "cylinder",
    "module",
    "class",
    "interface",
    "struct",
    "enum",
    "trait",
    "function",
    "method",
    "field",
    "public",
    "private",
    "protected",
    "internal",
];

/// Akhir string yang mulai di `from` (setelah kutip pembuka). Kalau tidak ditutup: akhir baris, atau
/// akhir teks untuk string tiga kutip.
fn string_end(src: &str, from: usize, triple: bool) -> usize {
    let bytes = src.as_bytes();
    let mut i = from;
    while i < bytes.len() {
        if triple && src[i..].starts_with("\"\"\"") {
            return i + 3;
        }
        match bytes[i] {
            b'\\' => i += 1,
            b'"' if !triple => return i + 1,
            b'\n' if !triple => return i,
            _ => {}
        }
        i += 1;
    }
    bytes.len().min(i)
}

/// Rentang byte yang punya warna sendiri, berurutan dan tidak tumpang-tindih. Sisanya berwarna teks biasa.
pub fn highlight(src: &str) -> Vec<(Range<usize>, Class)> {
    let bytes = src.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    // Token sebelumnya jenis elemen atau `flow`: identifier berikutnya adalah nama yang didefinisikan.
    let mut defining = false;
    while i < bytes.len() {
        let rest = &src[i..];
        let c = bytes[i];
        if c == b'\n' {
            // Baris kosong memutus "sedang mendefinisikan".
            if src[..i].ends_with('\n') {
                defining = false;
            }
            i += 1;
        } else if c.is_ascii_whitespace() {
            i += 1;
        } else if rest.starts_with("//") {
            let end = rest.find('\n').map_or(src.len(), |n| i + n);
            out.push((i..end, Class::Comment));
            i = end;
        } else if rest.starts_with("/*") {
            let end = rest.find("*/").map_or(src.len(), |n| i + n + 2);
            out.push((i..end, Class::Comment));
            i = end;
        } else if c == b'"' {
            let triple = rest.starts_with("\"\"\"");
            let end = string_end(src, i + if triple { 3 } else { 1 }, triple);
            out.push((i..end, Class::String));
            defining = false;
            i = end;
        } else if rest.starts_with("->") || rest.starts_with("::") {
            out.push((i..i + 2, Class::Route));
            i += 2;
        } else if matches!(c, b'{' | b'}' | b';' | b'.' | b':') {
            defining = false;
            i += 1;
        } else if c.is_ascii_alphabetic() || c == b'_' {
            let len = rest
                .bytes()
                .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_')
                .count();
            let word = &rest[..len];
            let after = rest[len..].trim_start_matches([' ', '\t']);
            // Identifier yang diikuti `->`, `.`, atau `:` adalah bagian path atau id relasi, bukan atribut.
            let path = after.starts_with("->") || after.starts_with('.') || after.starts_with(':');
            let class = if defining {
                defining = false;
                Some(Class::Definition)
            } else if !path && (KINDS.contains(&word) || word == "flow") {
                defining = true;
                Some(Class::Kind)
            } else if after.starts_with(':') && !after.starts_with("::") {
                Some(Class::Label)
            } else if !path && KEYWORDS.contains(&word) {
                Some(Class::Keyword)
            } else if !path && ATTRIBUTES.contains(&word) {
                Some(Class::Attribute)
            } else if !path && CONSTANTS.contains(&word) {
                Some(Class::Constant)
            } else {
                None
            };
            if let Some(class) = class {
                out.push((i..i + len, class));
            }
            i += len;
        } else {
            let len = rest.chars().next().map_or(1, char::len_utf8);
            out.push((i..i + len, Class::Invalid));
            i += len;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn classes(src: &str) -> Vec<(&str, Class)> {
        highlight(src).into_iter().map(|(r, c)| (&src[r], c)).collect()
    }

    #[test]
    fn element_definition_and_attributes() {
        assert_eq!(
            classes("system shop \"Toko\" {\n  tech \"Rust\"; // catatan\n}"),
            vec![
                ("system", Class::Kind),
                ("shop", Class::Definition),
                ("\"Toko\"", Class::String),
                ("tech", Class::Attribute),
                ("\"Rust\"", Class::String),
                ("// catatan", Class::Comment),
            ]
        );
    }

    #[test]
    fn relation_with_label_and_path() {
        // `system` di dalam path bukan jenis elemen, dan `klik` di depan `:` adalah id relasi.
        assert_eq!(
            classes("klik: a.system -> b::c \"x\";\nop call;"),
            vec![
                ("klik", Class::Label),
                ("->", Class::Route),
                ("::", Class::Route),
                ("\"x\"", Class::String),
                ("op", Class::Attribute),
                ("call", Class::Constant),
            ]
        );
    }

    #[test]
    fn unterminated_strings_and_comments_stop_safely() {
        assert_eq!(
            classes("tech \"abc\nui;"),
            vec![
                ("tech", Class::Attribute),
                ("\"abc", Class::String),
                ("ui", Class::Attribute),
            ]
        );
        assert_eq!(classes("/* buka"), vec![("/* buka", Class::Comment)]);
        assert_eq!(classes("\"\"\"a\nb"), vec![("\"\"\"a\nb", Class::String)]);
        assert_eq!(classes("é"), vec![("é", Class::Invalid)]);
    }
}
