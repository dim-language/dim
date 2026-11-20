use crate::ast::*;
use crate::diag::{Diagnostic, Span};
use crate::lexer::{Tok, Token};
use crate::model::VERSION;

/// Parse token jadi daftar statement top-level. Error dicatat ke `diags`;
/// parser melakukan recovery supaya error berikutnya tetap dilaporkan.
pub fn parse(tokens: Vec<Token>, diags: &mut Vec<Diagnostic>) -> Vec<Stmt> {
    let mut p = Parser { tokens, pos: 0, diags };
    p.items(false)
}

/// Penanda bahwa error sudah dicatat dan pemanggil perlu melakukan recovery.
struct Failed;

type PResult<T> = Result<T, Failed>;

struct Parser<'d> {
    tokens: Vec<Token>,
    pos: usize,
    diags: &'d mut Vec<Diagnostic>,
}

impl Parser<'_> {
    fn peek(&self) -> &Tok {
        &self.tokens[self.pos].tok
    }

    fn peek2(&self) -> &Tok {
        let i = (self.pos + 1).min(self.tokens.len() - 1);
        &self.tokens[i].tok
    }

    fn span(&self) -> Span {
        self.tokens[self.pos].span
    }

    fn prev_span(&self) -> Span {
        self.tokens[self.pos.saturating_sub(1)].span
    }

    fn bump(&mut self) -> Token {
        let t = self.tokens[self.pos].clone();
        if t.tok != Tok::Eof {
            self.pos += 1;
        }
        t
    }

    fn error(&mut self, span: Span, msg: impl Into<String>) {
        self.diags.push(Diagnostic::error("E001", span, msg));
    }

    fn expected(&mut self, what: &str) -> Failed {
        let msg = format!("diharapkan {what}, ketemu {}", self.peek());
        let span = self.span();
        self.error(span, msg);
        Failed
    }

    /// Lewati token sampai batas statement: setelah `;`, sebelum `}` milik blok luar,
    /// atau setelah `}` yang menutup blok yang dibuka selama recovery.
    fn sync(&mut self) {
        let mut depth = 0usize;
        loop {
            match self.peek() {
                Tok::Eof => return,
                Tok::Semi if depth == 0 => {
                    self.bump();
                    return;
                }
                Tok::RBrace if depth == 0 => return,
                Tok::RBrace => {
                    depth -= 1;
                    self.bump();
                    if depth == 0 {
                        return;
                    }
                }
                Tok::LBrace => {
                    depth += 1;
                    self.bump();
                }
                _ if depth == 0 && self.starts_statement() => return,
                _ => {
                    self.bump();
                }
            }
        }
    }

    fn items(&mut self, in_block: bool) -> Vec<Stmt> {
        let mut out = Vec::new();
        let mut seen_statement = false;
        loop {
            while *self.peek() == Tok::Semi {
                self.bump();
            }
            match self.peek() {
                Tok::Eof => break,
                Tok::RBrace if in_block => break,
                Tok::RBrace => {
                    let span = self.span();
                    self.error(span, "`}` tanpa `{` pasangannya");
                    self.bump();
                    continue;
                }
                _ => {}
            }
            match self.stmt() {
                Ok((stmt, has_block)) => {
                    if matches!(stmt, Stmt::Version(_)) && (in_block || seen_statement) {
                        self.diags.push(Diagnostic::error(
                            "E005",
                            stmt.span(),
                            "`dim` hanya boleh sekali dan harus menjadi statement pertama di top-level",
                        ));
                    }
                    seen_statement = true;
                    out.push(stmt);
                    if has_block {
                        continue;
                    }
                    match self.peek() {
                        Tok::Semi => {
                            self.bump();
                        }
                        Tok::RBrace if in_block => {}
                        Tok::Eof => {}
                        _ => {
                            let msg = format!("diharapkan `;` di akhir statement, ketemu {}", self.peek());
                            let span = self.span();
                            self.error(span, msg);
                            self.sync();
                        }
                    }
                }
                Err(Failed) => {
                    seen_statement = true;
                    self.sync();
                }
            }
        }
        out
    }

    /// Mengembalikan statement dan apakah statement itu diakhiri blok.
    fn stmt(&mut self) -> PResult<(Stmt, bool)> {
        match self.peek().clone() {
            Tok::Ident(name) => {
                if *self.peek2() == Tok::Colon {
                    return self.relation();
                }
                if let Some(kind) = Kind::from_keyword(&name) {
                    return self.element(kind);
                }
                match name.as_str() {
                    "dim" => return Ok((self.version_decl(), false)),
                    "import" | "amends" => return self.file_ref(name == "amends"),
                    "extend" => return self.extend(),
                    "remove" => return self.remove(),
                    "unset" => return self.unset(),
                    "flow" => return self.flow(),
                    "this" => return self.relation(),
                    _ => {}
                }
                if FUTURE_KEYWORDS.contains(&name.as_str()) {
                    let span = self.span();
                    self.error(span, format!("`{name}` dicadangkan untuk versi berikutnya"));
                    return Err(Failed);
                }
                match self.peek2() {
                    Tok::Dot | Tok::Arrow => self.relation(),
                    _ => Ok((Stmt::Attribute(self.attribute()), false)),
                }
            }
            Tok::ColonColon => self.relation(),
            _ => Err(self.expected("statement (elemen, relasi, atau atribut)")),
        }
    }

    fn ident(&mut self, what: &str) -> PResult<Ident> {
        match self.peek().clone() {
            Tok::Ident(name) => {
                let span = self.bump().span;
                Ok(Ident { name, span })
            }
            _ => Err(self.expected(what)),
        }
    }

    /// Ident yang dipakai sebagai nama (id elemen / id relasi) tidak boleh keyword reserved.
    fn check_not_reserved(&mut self, id: &Ident) {
        if is_reserved(&id.name) {
            self.diags.push(Diagnostic::error(
                "E003",
                id.span,
                format!(
                    "`{}` adalah keyword reserved dan tidak boleh dipakai sebagai id",
                    id.name
                ),
            ));
        }
    }

    fn opt_str(&mut self) -> Option<StrLit> {
        if let Tok::Str(value) = self.peek().clone() {
            let span = self.bump().span;
            Some(StrLit { value, span })
        } else {
            None
        }
    }

    fn element(&mut self, kind: Kind) -> PResult<(Stmt, bool)> {
        let start = self.bump().span;
        let id = self.ident(&format!("id untuk `{}`", kind.as_str()))?;
        self.check_not_reserved(&id);
        let name = self.opt_str();
        let (body, has_block) = if *self.peek() == Tok::LBrace {
            (self.block(), true)
        } else {
            (Vec::new(), false)
        };
        let span = start.to(self.prev_span());
        Ok((
            Stmt::Element(Element {
                kind,
                id,
                name,
                body,
                span,
            }),
            has_block,
        ))
    }

    fn relation(&mut self) -> PResult<(Stmt, bool)> {
        let start = self.span();
        let id = if matches!(self.peek(), Tok::Ident(_)) && *self.peek2() == Tok::Colon {
            let id = self.ident("id relasi")?;
            self.bump(); // :
            self.check_not_reserved(&id);
            Some(id)
        } else {
            None
        };
        let from = self.path()?;
        if *self.peek() != Tok::Arrow {
            return Err(self.expected("`->`"));
        }
        self.bump();
        let to = self.path()?;
        let label = self.opt_str();
        let (body, has_block) = if *self.peek() == Tok::LBrace {
            (self.block(), true)
        } else {
            (Vec::new(), false)
        };
        let span = start.to(self.prev_span());
        Ok((
            Stmt::Relation(Relation {
                id,
                from,
                to,
                label,
                body,
                span,
            }),
            has_block,
        ))
    }

    fn file_ref(&mut self, amends: bool) -> PResult<(Stmt, bool)> {
        let start = self.bump().span;
        let Some(path) = self.opt_str() else {
            return Err(self.expected("path file dalam string, mis. `\"systems/shop.dim\"`"));
        };
        let r = FileRef {
            span: start.to(path.span),
            path,
        };
        Ok((if amends { Stmt::Amends(r) } else { Stmt::Import(r) }, false))
    }

    fn version_decl(&mut self) -> Stmt {
        let start = self.bump().span;
        let value_span = self.span();
        let version = self.opt_str();
        let supported = parse_version(VERSION).expect("VERSION must have the MAJOR.MINOR format");
        if version
            .as_ref()
            .and_then(|v| parse_version(&v.value))
            .is_none_or(|v| v > supported)
        {
            self.diags.push(Diagnostic::error(
                "E006",
                value_span,
                format!(
                    "`dim` butuh versi dalam bentuk \"MAJOR.MINOR\"; versi tertinggi yang didukung adalah {VERSION}"
                ),
            ));
        }
        if version.is_none() {
            while !self.starts_statement() && !matches!(self.peek(), Tok::Semi | Tok::RBrace | Tok::Eof) {
                self.bump();
            }
        }
        Stmt::Version(VersionDecl {
            span: start.to(self.prev_span()),
            version,
        })
    }

    fn extend(&mut self) -> PResult<(Stmt, bool)> {
        let start = self.bump().span;
        let target = self.path()?;
        if *self.peek() != Tok::LBrace {
            return Err(self.expected("`{` setelah path `extend`"));
        }
        let body = self.block();
        let span = start.to(self.prev_span());
        Ok((Stmt::Extend(Extend { target, body, span }), true))
    }

    fn remove(&mut self) -> PResult<(Stmt, bool)> {
        let start = self.bump().span;
        let target = self.path()?;
        let span = start.to(self.prev_span());
        Ok((Stmt::Remove(Remove { target, span }), false))
    }

    fn unset(&mut self) -> PResult<(Stmt, bool)> {
        let start = self.bump().span;
        let key = self.ident("nama atribut yang akan dihapus")?;
        let values = self.values(&key.name, true);
        let span = start.to(self.prev_span());
        Ok((Stmt::Unset(Attribute { key, values, span }), false))
    }

    fn flow(&mut self) -> PResult<(Stmt, bool)> {
        let start = self.bump().span;
        let id = self.ident("id untuk `flow`")?;
        self.check_not_reserved(&id);
        let name = self.opt_str();
        if *self.peek() != Tok::LBrace {
            return Err(self.expected("`{` berisi `step`"));
        }
        let body = self.block();
        let span = start.to(self.prev_span());
        Ok((Stmt::Flow(Flow { id, name, body, span }), true))
    }

    fn path(&mut self) -> PResult<Path> {
        let start = self.span();
        let absolute = if *self.peek() == Tok::ColonColon {
            self.bump();
            true
        } else {
            false
        };
        let mut segments = vec![self.ident("nama elemen di path")?];
        while *self.peek() == Tok::Dot {
            self.bump();
            segments.push(self.ident("nama elemen setelah `.`")?);
        }
        let span = start.to(self.prev_span());
        Ok(Path {
            absolute,
            segments,
            span,
        })
    }

    fn attribute(&mut self) -> Attribute {
        let tok = self.bump();
        let Tok::Ident(name) = tok.tok else {
            unreachable!("attribute() dipanggil tanpa ident")
        };
        let key = Ident { name, span: tok.span };
        let values = self.values(&key.name, false);
        let span = key.span.to(self.prev_span());
        Attribute { key, values, span }
    }

    fn starts_statement(&self) -> bool {
        match self.peek() {
            Tok::ColonColon => true,
            Tok::Ident(name) => match (name.as_str(), self.peek2()) {
                (_, Tok::Dot | Tok::Arrow | Tok::Colon) => true,
                ("dim" | "import" | "amends", Tok::Str(_)) => true,
                ("extend" | "remove", Tok::Ident(_) | Tok::ColonColon) => true,
                ("flow" | "unset", Tok::Ident(_)) => true,
                (_, Tok::Ident(id)) => Kind::from_keyword(name).is_some() && !is_reserved(id),
                _ => false,
            },
            _ => false,
        }
    }

    fn values(&mut self, key: &str, unset: bool) -> Vec<Value> {
        let mut values = Vec::new();
        loop {
            // Some reserved words also work as contextual values, for example `shape person`.
            // A path or explicit relation ID cannot be an attribute value.
            let first_ident = !unset
                && values.is_empty()
                && matches!(self.peek(), Tok::Ident(_))
                && !matches!(self.peek2(), Tok::Dot | Tok::Arrow | Tok::Colon)
                && matches!(
                    key,
                    "shape" | "form" | "visibility" | "op" | "param" | "auth" | "rate" | "http" | "sets" | "step"
                );
            if !first_ident && self.starts_statement() {
                break;
            }
            match self.peek().clone() {
                Tok::Str(value) => {
                    let span = self.bump().span;
                    values.push(Value::Str(StrLit { value, span }));
                }
                Tok::Ident(name) => {
                    let span = self.bump().span;
                    values.push(Value::Ident(Ident { name, span }));
                }
                Tok::Int(value) => {
                    let span = self.bump().span;
                    values.push(Value::Int(IntLit { value, span }));
                }
                _ => break,
            }
        }
        values
    }

    fn block(&mut self) -> Vec<Stmt> {
        let open = self.bump().span; // {
        let body = self.items(true);
        if *self.peek() == Tok::RBrace {
            self.bump();
        } else {
            self.error(open, "blok tidak ditutup (`}` tidak ditemukan)");
        }
        body
    }
}

fn parse_version(value: &str) -> Option<(u32, u32)> {
    fn part(digits: &str) -> Option<u32> {
        if digits.is_empty()
            || (digits.starts_with('0') && digits.len() > 1)
            || !digits.bytes().all(|b| b.is_ascii_digit())
        {
            return None;
        }
        digits.parse().ok()
    }
    let (major, minor) = value.split_once('.')?;
    Some((part(major)?, part(minor)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::lex;

    fn parse_src(src: &str) -> (Vec<Stmt>, Vec<Diagnostic>) {
        let mut diags = Vec::new();
        let tokens = lex(0, src, &mut diags);
        let stmts = parse(tokens, &mut diags);
        (stmts, diags)
    }

    fn ok(src: &str) -> Vec<Stmt> {
        let (stmts, diags) = parse_src(src);
        assert!(diags.is_empty(), "diagnostik tak terduga: {diags:?}");
        stmts
    }

    fn codes(src: &str) -> Vec<&'static str> {
        parse_src(src).1.iter().map(|d| d.code).collect()
    }

    #[test]
    fn element_with_name_and_block() {
        let s = ok(r#"system shop "Online Shop" { container api; }"#);
        let Stmt::Element(e) = &s[0] else { panic!() };
        assert_eq!(e.kind, Kind::System);
        assert_eq!(e.id.name, "shop");
        assert_eq!(e.name.as_ref().unwrap().value, "Online Shop");
        assert_eq!(e.body.len(), 1);
    }

    #[test]
    fn last_semicolon_optional() {
        ok("container a { tech \"x\" }");
        ok("container a { op call; tech \"x\" }");
        ok("person a");
        ok("person a;;;");
        ok("system a {};");
    }

    #[test]
    fn missing_semicolon_between_statements() {
        let (stmts, diagnostics) = parse_src(r#"person a person b; system shop { description "Shop" container api }"#);
        assert_eq!(diagnostics.iter().map(|d| d.code).collect::<Vec<_>>(), ["E001", "E001"]);
        assert_eq!(stmts.len(), 3);
        let Stmt::Element(shop) = &stmts[2] else { panic!() };
        assert!(matches!(&shop.body[..], [Stmt::Attribute(_), Stmt::Element(api)] if api.id.name == "api"));
    }

    #[test]
    fn newline_is_not_a_separator() {
        // tech "x" ui dibaca sebagai satu atribut dengan dua nilai.
        let s = ok("container a {\n tech \"x\"\n ui\n}");
        let Stmt::Element(e) = &s[0] else { panic!() };
        let Stmt::Attribute(a) = &e.body[0] else { panic!() };
        assert_eq!(a.key.name, "tech");
        assert_eq!(a.values.len(), 2);
    }

    #[test]
    fn statement_disambiguation() {
        let s = ok("tech \"x\"; tech -> db; tech.a -> b; r1: a -> b; ::a -> b");
        assert!(matches!(s[0], Stmt::Attribute(_)));
        assert!(s[1..].iter().all(|s| matches!(s, Stmt::Relation(_))));
    }

    #[test]
    fn relation_parts() {
        let s = ok(r#"c1: a.b -> ::x.y "label" { op read }"#);
        let Stmt::Relation(r) = &s[0] else { panic!() };
        assert_eq!(r.id.as_ref().unwrap().name, "c1");
        assert_eq!(r.from.display(), "a.b");
        assert!(r.to.absolute);
        assert_eq!(r.to.display(), "::x.y");
        assert_eq!(r.label.as_ref().unwrap().value, "label");
        assert_eq!(r.body.len(), 1);
    }

    #[test]
    fn reserved_keyword_as_id() {
        assert_eq!(codes("container flow;"), vec!["E003"]);
        assert_eq!(codes("system shop { container system; }"), vec!["E003"]);
        assert_eq!(codes("this: a -> b;"), vec!["E003"]);
        assert_eq!(codes("dim: a -> b; unset: a -> b;"), vec!["E003", "E003"]);
        assert_eq!(
            codes("person dim; person this; person unset;"),
            vec!["E003", "E003", "E003"]
        );
    }

    #[test]
    fn this_without_relation_is_invalid() {
        assert_eq!(codes("this; person a;"), vec!["E001"]);
    }

    #[test]
    fn composition_statements() {
        let s = ok(r#"amends "base.dim"; import "a/b.dim"; extend shop.api { tech "Go" } remove ::shop.old;"#);
        assert!(matches!(&s[0], Stmt::Amends(f) if f.path.value == "base.dim"));
        assert!(matches!(&s[1], Stmt::Import(f) if f.path.value == "a/b.dim"));
        let Stmt::Extend(x) = &s[2] else { panic!() };
        assert_eq!(x.target.display(), "shop.api");
        assert_eq!(x.body.len(), 1);
        assert!(matches!(&s[3], Stmt::Remove(r) if r.target.display() == "::shop.old"));
    }

    #[test]
    fn flow_statement() {
        let s = ok(r#"flow checkout "Checkout" { step a; step b "label" }"#);
        let Stmt::Flow(f) = &s[0] else { panic!() };
        assert_eq!(f.id.name, "checkout");
        assert_eq!(f.body.len(), 2);
    }

    #[test]
    fn composition_syntax_errors() {
        assert_eq!(codes("import shop;"), vec!["E001"]);
        assert_eq!(codes("extend shop;"), vec!["E001"]);
        assert_eq!(codes("flow f;"), vec!["E001"]);
        assert_eq!(codes("flow import { }"), vec!["E003"]);
    }

    #[test]
    fn recovers_after_error() {
        let (s, d) = parse_src("person a -> ; person b; system c { container -; container d; }");
        // 1: `->` setelah `person a`, 2: `-` sendirian (lexer), 3: `container` tanpa id.
        assert_eq!(d.iter().filter(|d| d.code == "E001").count(), 3);
        assert_eq!(s.len(), 3);
    }

    #[test]
    fn unclosed_block() {
        assert_eq!(codes("system a { container b;"), vec!["E001"]);
    }

    #[test]
    fn stray_close_brace() {
        assert_eq!(codes("person a; }"), vec!["E001"]);
    }

    #[test]
    fn element_span_covers_block() {
        let src = "system a {\n}";
        let s = ok(src);
        assert_eq!(s[0].span().start, 0);
        assert_eq!(s[0].span().end, src.len());
    }
}
