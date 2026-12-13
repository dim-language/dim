use std::fmt;

use crate::diag::{Diagnostic, Span};
use crate::i18n::tr;

#[derive(Debug, Clone, PartialEq)]
pub enum Tok {
    Ident(String),
    Str(String),
    /// String multi-baris `"""…"""` (SPEC §3.7).
    MultiStr(String),
    /// Bilangan bulat (SPEC §3.8), mis. status HTTP.
    Int(u32),
    /// Durasi (SPEC §3.8), dalam milidetik, mis. `1m`.
    Duration(u64),
    /// Isi blok `meta { … }` (SPEC §6.8), teks JSON mentah termasuk kurung kurawalnya.
    Json(String),
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    Question,
    Lt,
    Gt,
    Comma,
    Arrow,
    Dot,
    ColonColon,
    Colon,
    Semi,
    Eof,
}

impl fmt::Display for Tok {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Tok::Ident(name) => write!(f, "`{name}`"),
            Tok::Str(_) | Tok::MultiStr(_) => write!(f, "string"),
            Tok::Int(n) => write!(f, "bilangan `{n}`"),
            Tok::Duration(_) => write!(f, "durasi"),
            Tok::Json(_) => write!(f, "objek JSON"),
            Tok::LBrace => write!(f, "`{{`"),
            Tok::RBrace => write!(f, "`}}`"),
            Tok::LBracket => write!(f, "`[`"),
            Tok::RBracket => write!(f, "`]`"),
            Tok::Question => write!(f, "`?`"),
            Tok::Lt => write!(f, "`<`"),
            Tok::Gt => write!(f, "`>`"),
            Tok::Comma => write!(f, "`,`"),
            Tok::Arrow => write!(f, "`->`"),
            Tok::Dot => write!(f, "`.`"),
            Tok::ColonColon => write!(f, "`::`"),
            Tok::Colon => write!(f, "`:`"),
            Tok::Semi => write!(f, "`;`"),
            Tok::Eof => write!(f, "akhir file"),
        }
    }
}

impl Tok {
    /// Nama token untuk pesan diagnostik: Inggris lalu Indonesia.
    pub fn describe(&self) -> (String, String) {
        let both = |s: String| (s.clone(), s);
        match self {
            Tok::Int(n) => (format!("the number `{n}`"), format!("bilangan `{n}`")),
            Tok::Duration(_) => ("a duration".into(), "durasi".into()),
            Tok::Json(_) => ("a JSON object".into(), "objek JSON".into()),
            Tok::Str(_) | Tok::MultiStr(_) => ("a string".into(), "string".into()),
            Tok::Eof => ("the end of the file".into(), "akhir file".into()),
            other => both(other.to_string()),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Token {
    pub tok: Tok,
    pub span: Span,
}

/// Memecah sumber jadi token. Selalu diakhiri `Tok::Eof`.
/// Kesalahan dicatat ke `diags`, lalu lexer lanjut supaya error berikutnya tetap terdeteksi.
pub fn lex(file: u32, src: &str, diags: &mut Vec<Diagnostic>) -> Vec<Token> {
    let mut lx = Lexer {
        file,
        src,
        pos: 0,
        diags,
        tokens: Vec::new(),
    };
    lx.run();
    lx.tokens
}

struct Lexer<'a, 'd> {
    file: u32,
    src: &'a str,
    pos: usize,
    diags: &'d mut Vec<Diagnostic>,
    tokens: Vec<Token>,
}

impl Lexer<'_, '_> {
    fn peek(&self) -> Option<char> {
        self.src[self.pos..].chars().next()
    }

    fn peek_at(&self, n: usize) -> Option<char> {
        self.src[self.pos..].chars().nth(n)
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.pos += c.len_utf8();
        Some(c)
    }

    fn span(&self, start: usize) -> Span {
        Span::new(self.file, start, self.pos)
    }

    fn push(&mut self, tok: Tok, start: usize) {
        let span = self.span(start);
        self.tokens.push(Token { tok, span });
    }

    fn error(&mut self, code: &'static str, span: Span, msg: crate::i18n::Localized) {
        self.diags.push(Diagnostic::error(code, span, msg));
    }

    fn run(&mut self) {
        while let Some(c) = self.peek() {
            let start = self.pos;
            match c {
                ' ' | '\t' | '\n' | '\r' => {
                    self.bump();
                }
                '/' if self.peek_at(1) == Some('/') => self.line_comment(),
                '/' if self.peek_at(1) == Some('*') => self.block_comment(),
                '{' => self.single(Tok::LBrace),
                '}' => self.single(Tok::RBrace),
                '.' => self.single(Tok::Dot),
                ';' => self.single(Tok::Semi),
                '[' => self.single(Tok::LBracket),
                ']' => self.single(Tok::RBracket),
                '?' => self.single(Tok::Question),
                '<' => self.single(Tok::Lt),
                '>' => self.single(Tok::Gt),
                ',' => self.single(Tok::Comma),
                ':' => {
                    self.bump();
                    if self.peek() == Some(':') {
                        self.bump();
                        self.push(Tok::ColonColon, start);
                    } else {
                        self.push(Tok::Colon, start);
                    }
                }
                '-' => {
                    self.bump();
                    if self.peek() == Some('>') {
                        self.bump();
                        self.push(Tok::Arrow, start);
                    } else {
                        let span = self.span(start);
                        self.error(
                            "E001",
                            span,
                            tr(
                                "`-` must be followed by `>` (did you mean `->`?)",
                                "`-` harus diikuti `>` (maksudnya `->`?)",
                            ),
                        );
                    }
                }
                '"' => self.string(),
                c if c.is_ascii_alphabetic() || c == '_' => self.ident(),
                c if c.is_ascii_digit() => self.int(),
                c => {
                    self.bump();
                    let span = self.span(start);
                    self.error(
                        "E001",
                        span,
                        tr(
                            format!("unknown character `{c}`"),
                            format!("karakter tidak dikenal `{c}`"),
                        ),
                    );
                }
            }
        }
        let end = self.src.len();
        self.tokens.push(Token {
            tok: Tok::Eof,
            span: Span::new(self.file, end, end),
        });
    }

    fn single(&mut self, tok: Tok) {
        let start = self.pos;
        self.bump();
        self.push(tok, start);
    }

    fn line_comment(&mut self) {
        while let Some(c) = self.peek() {
            if c == '\n' {
                break;
            }
            self.bump();
        }
    }

    fn block_comment(&mut self) {
        let start = self.pos;
        self.pos += 2;
        match self.src[self.pos..].find("*/") {
            Some(i) => self.pos += i + 2,
            None => {
                self.pos = self.src.len();
                let span = Span::new(self.file, start, start + 2);
                self.error(
                    "E001",
                    span,
                    tr(
                        "unterminated block comment (no closing `*/`)",
                        "komentar blok tidak ditutup (`*/` tidak ditemukan)",
                    ),
                );
            }
        }
    }

    fn ident(&mut self) {
        let start = self.pos;
        while let Some(c) = self.peek() {
            if c.is_ascii_alphanumeric() || c == '_' {
                self.bump();
            } else {
                break;
            }
        }
        let name = self.src[start..self.pos].to_string();
        let meta = name == "meta";
        self.push(Tok::Ident(name), start);
        if meta {
            self.json();
        }
    }

    /// Setelah `meta`, objek JSON dibaca utuh sebagai satu token (SPEC §6.8). Kurung kurawal di dalam string
    /// JSON tidak dihitung. Isinya divalidasi parser dengan aturan JSON.
    fn json(&mut self) {
        let rest = &self.src[self.pos..];
        let skip = rest.len() - rest.trim_start().len();
        if !rest[skip..].starts_with('{') {
            return;
        }
        self.pos += skip;
        let start = self.pos;
        let (mut depth, mut in_str, mut escaped) = (0usize, false, false);
        while let Some(c) = self.bump() {
            if in_str {
                match c {
                    _ if escaped => escaped = false,
                    '\\' => escaped = true,
                    '"' => in_str = false,
                    _ => {}
                }
                continue;
            }
            match c {
                '"' => in_str = true,
                '{' | '[' => depth += 1,
                '}' | ']' => {
                    depth -= 1;
                    if depth == 0 {
                        let text = self.src[start..self.pos].to_string();
                        self.push(Tok::Json(text), start);
                        return;
                    }
                }
                _ => {}
            }
        }
        let span = Span::new(self.file, start, start + 1);
        self.error(
            "E009",
            span,
            tr("unterminated `meta` object", "objek `meta` tidak ditutup"),
        );
    }

    /// `INT` atau `DURATION` (SPEC §3.8). Nol di depan, atau huruf lain setelah angka, dibaca utuh lalu
    /// dilaporkan sebagai E008, supaya pesannya menunjuk seluruh nilai, bukan hanya hurufnya.
    fn int(&mut self) {
        let start = self.pos;
        while self.peek().is_some_and(|c| c.is_ascii_digit()) {
            self.bump();
        }
        let digits_end = self.pos;
        while self.peek().is_some_and(|c| c.is_ascii_alphanumeric() || c == '_') {
            self.bump();
        }
        let span = self.span(start);
        let text = self.src[start..self.pos].to_string();
        let digits = &self.src[start..digits_end];
        if digits.len() > 1 && digits.starts_with('0') {
            self.error(
                "E008",
                span,
                tr(
                    format!("the number `{text}` can't start with a zero"),
                    format!("bilangan `{text}` tidak boleh diawali nol"),
                ),
            );
        }
        let unit = &self.src[digits_end..self.pos];
        let scale = match unit {
            "" => None,
            "ms" => Some(1),
            "s" => Some(1_000),
            "m" => Some(60_000),
            "h" => Some(3_600_000),
            "d" => Some(86_400_000),
            _ => {
                self.error(
                    "E008",
                    span,
                    tr(
                        format!(
                            "`{text}` isn't a number or a duration; duration units are `ms`, `s`, `m`, `h`, or `d`"
                        ),
                        format!(
                            "`{text}` bukan bilangan atau durasi; satuan durasi adalah `ms`, `s`, `m`, `h`, atau `d`"
                        ),
                    ),
                );
                None
            }
        };
        match (digits.parse::<u64>(), scale) {
            (Ok(v), Some(scale)) => self.push(Tok::Duration(v.saturating_mul(scale)), start),
            (Ok(v), None) if v <= u64::from(u32::MAX) => self.push(Tok::Int(v as u32), start),
            _ => {
                self.error(
                    "E008",
                    span,
                    tr(
                        format!("the number `{text}` is too large"),
                        format!("bilangan `{text}` terlalu besar"),
                    ),
                );
                self.push(Tok::Int(0), start);
            }
        }
    }

    fn string(&mut self) {
        if self.src[self.pos..].starts_with("\"\"\"") {
            self.multiline_string();
        } else {
            self.plain_string();
        }
    }

    fn plain_string(&mut self) {
        let start = self.pos;
        self.bump(); // "
        let mut out = String::new();
        loop {
            match self.peek() {
                None | Some('\n') | Some('\r') => {
                    let span = self.span(start);
                    self.error(
                        "E002",
                        span,
                        tr(
                            "unterminated string before the end of the line",
                            "string tidak ditutup sebelum akhir baris",
                        ),
                    );
                    break;
                }
                Some('"') => {
                    self.bump();
                    break;
                }
                Some('\\') => {
                    let esc_start = self.pos;
                    self.bump();
                    match self.peek() {
                        None | Some('\n') | Some('\r') => continue,
                        Some(c) => {
                            self.bump();
                            match escape(c) {
                                Some(e) => out.push(e),
                                None => {
                                    let span = self.span(esc_start);
                                    self.error(
                                        "E002",
                                        span,
                                        tr(
                                            format!("unknown escape `\\{c}`"),
                                            format!("escape tidak dikenal `\\{c}`"),
                                        ),
                                    );
                                    out.push(c);
                                }
                            }
                        }
                    }
                }
                Some(c) => {
                    self.bump();
                    out.push(c);
                }
            }
        }
        if out.trim().is_empty() {
            let span = self.span(start);
            self.error(
                "E002",
                span,
                tr(
                    "a string can't be empty or only spaces",
                    "string tidak boleh kosong atau hanya berisi spasi",
                ),
            );
        }
        self.push(Tok::Str(out), start);
    }

    fn multiline_string(&mut self) {
        let start = self.pos;
        self.pos += 3;

        // `"""` pembuka harus langsung diikuti baris baru.
        let rest = &self.src[self.pos..];
        if rest.starts_with("\r\n") {
            self.pos += 2;
        } else if rest.starts_with('\n') {
            self.pos += 1;
        } else {
            let span = Span::new(self.file, start, start + 3);
            self.error(
                "E002",
                span,
                tr(
                    "an opening `\"\"\"` must be followed directly by a line break",
                    "`\"\"\"` pembuka harus langsung diikuti baris baru",
                ),
            );
            let skip = rest.find('\n').map_or(rest.len(), |i| i + 1);
            self.pos += skip;
        }

        // Kumpulkan baris sampai ketemu baris yang isinya hanya indentasi + `"""`.
        let mut lines: Vec<(usize, &str)> = Vec::new();
        let indent;
        loop {
            if self.pos >= self.src.len() {
                let span = Span::new(self.file, start, start + 3);
                self.error(
                    "E002",
                    span,
                    tr(
                        "unterminated multiline string (no closing `\"\"\"`)",
                        "string multi-baris tidak ditutup (`\"\"\"` penutup tidak ditemukan)",
                    ),
                );
                self.push(Tok::MultiStr(String::new()), start);
                return;
            }
            let line_start = self.pos;
            let line_end = self.src[line_start..]
                .find('\n')
                .map_or(self.src.len(), |i| line_start + i);
            let line = self.src[line_start..line_end].trim_end_matches('\r');
            let trimmed = line.trim_start_matches([' ', '\t']);
            if trimmed.starts_with("\"\"\"") {
                indent = &line[..line.len() - trimmed.len()];
                self.pos = line_start + indent.len() + 3;
                break;
            }
            lines.push((line_start, line));
            self.pos = (line_end + 1).min(self.src.len());
            if line_end == self.src.len() {
                self.pos = self.src.len();
            }
        }

        let mut raw = Vec::with_capacity(lines.len());
        for (line_start, line) in lines {
            if line.trim().is_empty() {
                raw.push(String::new());
            } else if let Some(stripped) = line.strip_prefix(indent) {
                raw.push(stripped.to_string());
            } else {
                let span = Span::new(self.file, line_start, line_start + line.len());
                self.error(
                    "E004",
                    span,
                    tr(
                        "this line's indentation doesn't match the indentation of the closing `\"\"\"`",
                        "indentasi baris ini tidak sama dengan indentasi `\"\"\"` penutup",
                    ),
                );
                raw.push(line.trim_start().to_string());
            }
        }
        let joined = raw.join("\n");
        let span = self.span(start);
        let value = self.unescape(&joined, span);
        if value.trim().is_empty() {
            self.error(
                "E002",
                span,
                tr(
                    "a string can't be empty or only spaces",
                    "string tidak boleh kosong atau hanya berisi spasi",
                ),
            );
        }
        self.push(Tok::MultiStr(value), start);
    }

    fn unescape(&mut self, s: &str, span: Span) -> String {
        let mut out = String::with_capacity(s.len());
        let mut chars = s.chars();
        while let Some(c) = chars.next() {
            if c != '\\' {
                out.push(c);
                continue;
            }
            match chars.next() {
                Some(n) => match escape(n) {
                    Some(e) => out.push(e),
                    None => {
                        self.error(
                            "E002",
                            span,
                            tr(
                                format!("unknown escape `\\{n}`"),
                                format!("escape tidak dikenal `\\{n}`"),
                            ),
                        );
                        out.push(n);
                    }
                },
                None => out.push('\\'),
            }
        }
        out
    }
}

fn escape(c: char) -> Option<char> {
    match c {
        '"' => Some('"'),
        '\\' => Some('\\'),
        'n' => Some('\n'),
        't' => Some('\t'),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn toks(src: &str) -> (Vec<Tok>, Vec<Diagnostic>) {
        let mut diags = Vec::new();
        let tokens = lex(0, src, &mut diags);
        (tokens.into_iter().map(|t| t.tok).collect(), diags)
    }

    fn ident(s: &str) -> Tok {
        Tok::Ident(s.to_string())
    }

    #[test]
    fn symbols_and_idents() {
        let (t, d) = toks("a.b -> ::c : ; { }");
        assert!(d.is_empty());
        assert_eq!(
            t,
            vec![
                ident("a"),
                Tok::Dot,
                ident("b"),
                Tok::Arrow,
                Tok::ColonColon,
                ident("c"),
                Tok::Colon,
                Tok::Semi,
                Tok::LBrace,
                Tok::RBrace,
                Tok::Eof
            ]
        );
    }

    #[test]
    fn colon_maximal_munch() {
        let (t, _) = toks("a:::b");
        assert_eq!(t, vec![ident("a"), Tok::ColonColon, Tok::Colon, ident("b"), Tok::Eof]);
    }

    #[test]
    fn comments_are_skipped() {
        let (t, d) = toks("a // komentar\n/* blok\n lintas baris */ b");
        assert!(d.is_empty());
        assert_eq!(t, vec![ident("a"), ident("b"), Tok::Eof]);
    }

    #[test]
    fn unterminated_block_comment() {
        let (_, d) = toks("a /* tidak ditutup");
        assert_eq!(d[0].code, "E001");
    }

    #[test]
    fn plain_string_escapes() {
        let (t, d) = toks(r#""a \"b\" \\ \n \t""#);
        assert!(d.is_empty());
        assert_eq!(t[0], Tok::Str("a \"b\" \\ \n \t".into()));
    }

    #[test]
    fn unknown_escape() {
        let (_, d) = toks(r#""a \q""#);
        assert_eq!(d[0].code, "E002");
    }

    #[test]
    fn unterminated_string() {
        let (_, d) = toks("\"abc\nx");
        assert_eq!(d[0].code, "E002");
    }

    #[test]
    fn unicode_in_string() {
        let (t, d) = toks("\"Belanja → online ✓\"");
        assert!(d.is_empty());
        assert_eq!(t[0], Tok::Str("Belanja → online ✓".into()));
    }

    #[test]
    fn lone_dash_is_error() {
        let (_, d) = toks("a - b");
        assert_eq!(d[0].code, "E001");
    }

    #[test]
    fn unknown_char_is_error() {
        let (_, d) = toks("a @ b");
        assert_eq!(d[0].code, "E001");
    }

    #[test]
    fn multiline_string_strips_closing_indent() {
        let src = "x \"\"\"\n    Backend utama.\n\n      Menjorok \"kutip\".\n    \"\"\";";
        let (t, d) = toks(src);
        assert!(d.is_empty(), "{d:?}");
        assert_eq!(
            t,
            vec![
                ident("x"),
                Tok::MultiStr("Backend utama.\n\n  Menjorok \"kutip\".".into()),
                Tok::Semi,
                Tok::Eof
            ]
        );
    }

    #[test]
    fn multiline_string_crlf() {
        let (t, d) = toks("\"\"\"\r\n  a\r\n  b\r\n  \"\"\"");
        assert!(d.is_empty(), "{d:?}");
        assert_eq!(t[0], Tok::MultiStr("a\nb".into()));
    }

    #[test]
    fn multiline_string_bad_indent() {
        let (_, d) = toks("\"\"\"\n    a\n  b\n    \"\"\"");
        assert_eq!(d[0].code, "E004");
    }

    #[test]
    fn multiline_string_must_start_with_newline() {
        let (_, d) = toks("\"\"\" a\n  \"\"\"");
        assert_eq!(d[0].code, "E002");
    }

    #[test]
    fn multiline_string_unterminated() {
        let (_, d) = toks("\"\"\"\n  a\n");
        assert_eq!(d[0].code, "E002");
    }

    #[test]
    fn integers() {
        let (t, d) = toks("status 201; x 0");
        assert!(d.is_empty(), "{d:?}");
        assert_eq!(
            t,
            vec![
                ident("status"),
                Tok::Int(201),
                Tok::Semi,
                ident("x"),
                Tok::Int(0),
                Tok::Eof
            ]
        );
    }

    #[test]
    fn durations() {
        let (t, d) = toks("rate ip 60 per 1m; x 500ms 7d");
        assert!(d.is_empty(), "{d:?}");
        assert_eq!(t[4], Tok::Duration(60_000));
        assert_eq!(t[7], Tok::Duration(500));
        assert_eq!(t[8], Tok::Duration(7 * 86_400_000));
    }

    #[test]
    fn integer_followed_by_letters_is_error() {
        let (_, d) = toks("rate ip 60x");
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].code, "E008");
    }

    #[test]
    fn leading_zero_is_error() {
        let (_, d) = toks("line 007");
        assert_eq!(d[0].code, "E008");
    }

    #[test]
    fn integer_too_large_is_error() {
        let (_, d) = toks("status 99999999999");
        assert_eq!(d[0].code, "E008");
    }

    #[test]
    fn empty_prose_is_error() {
        let (t, d) = toks("\"\" a \"  \"");
        assert_eq!(d.iter().map(|d| d.code).collect::<Vec<_>>(), ["E002", "E002"]);
        assert_eq!(t[0], Tok::Str(String::new()));
    }
}
