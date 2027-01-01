//! Parser recursive-descent untuk grammar dim v0.6 (SPEC §4). Setiap statement dikenali dari token
//! pertamanya. Setelah error, parser melompat ke `;` atau `}` berikutnya supaya error lain tetap terdeteksi.

use crate::ast::*;
use crate::diag::{Diagnostic, Span};
use crate::i18n::tr;
use crate::lexer::{Tok, Token};

pub fn parse(tokens: Vec<Token>, diags: &mut Vec<Diagnostic>) -> Vec<Stmt> {
    let mut p = Parser { tokens, pos: 0, diags };
    let mut out = Vec::new();
    while !p.at(&Tok::Eof) {
        if p.at(&Tok::RBrace) {
            let span = p.span();
            p.error(span, tr("`}` without a matching `{`", "`}` tanpa pasangan `{`"));
            p.pos += 1;
            continue;
        }
        if let Some(s) = p.stmt(true) {
            out.push(s);
        }
    }
    out
}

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

    fn peek_at(&self, n: usize) -> &Tok {
        &self.tokens[(self.pos + n).min(self.tokens.len() - 1)].tok
    }

    fn span(&self) -> Span {
        self.tokens[self.pos].span
    }

    fn prev_span(&self) -> Span {
        self.tokens[self.pos.saturating_sub(1)].span
    }

    fn at(&self, tok: &Tok) -> bool {
        self.peek() == tok
    }

    fn bump(&mut self) -> Token {
        let t = self.tokens[self.pos].clone();
        if !matches!(t.tok, Tok::Eof) {
            self.pos += 1;
        }
        t
    }

    fn error(&mut self, span: Span, msg: crate::i18n::Localized) {
        self.diags.push(Diagnostic::error("E001", span, msg));
    }

    fn expected(&mut self, what: &str) -> Failed {
        let span = self.span();
        let (found_en, found_id) = self.peek().describe();
        let what_en = english_name(what);
        self.error(
            span,
            tr(
                format!("expected {what_en}, found {found_en}"),
                format!("diharapkan {what}, ditemukan {found_id}"),
            ),
        );
        Failed
    }

    fn expect(&mut self, tok: Tok, what: &str) -> PResult<Span> {
        if *self.peek() == tok {
            Ok(self.bump().span)
        } else {
            Err(self.expected(what))
        }
    }

    /// Lompat ke akhir statement yang rusak: setelah `;`, atau sebelum `}`.
    fn sync(&mut self) {
        let mut depth = 0usize;
        loop {
            match self.peek() {
                Tok::Eof => return,
                Tok::Semi if depth == 0 => {
                    self.pos += 1;
                    return;
                }
                Tok::LBrace => depth += 1,
                Tok::RBrace if depth == 0 => return,
                Tok::RBrace => {
                    depth -= 1;
                    if depth == 0 {
                        self.pos += 1;
                        return;
                    }
                }
                _ => {}
            }
            self.pos += 1;
        }
    }

    fn stmt(&mut self, top: bool) -> Option<Stmt> {
        let start = self.pos;
        match self.stmt_inner(top) {
            Ok(s) => Some(s),
            Err(Failed) => {
                if self.pos == start {
                    self.pos += 1;
                }
                self.sync();
                None
            }
        }
    }

    fn stmt_inner(&mut self, top: bool) -> PResult<Stmt> {
        let word = match self.peek().clone() {
            Tok::ColonColon => return self.relation_without_id(),
            Tok::Ident(w) => w,
            Tok::Semi => {
                let span = self.bump().span;
                self.error(span, tr("extra `;`", "`;` berlebih"));
                return Err(Failed);
            }
            _ => return Err(self.expected("statement")),
        };
        if matches!(self.peek_at(1), Tok::Colon) && !MEMBER_KEYWORDS.contains(&word.as_str()) {
            return self.relation().map(Stmt::Relation);
        }
        if matches!(self.peek_at(1), Tok::Dot | Tok::Arrow) && (word == "this" || !is_reserved(&word)) {
            return self.relation_without_id();
        }
        if let Some(kind) = Kind::from_keyword(&word) {
            return self.element(kind).map(Stmt::Element);
        }
        if top {
            let decl = match word.as_str() {
                "tech" => Some(DeclKind::Tech),
                "tag" => Some(DeclKind::Tag),
                "scope" => Some(DeclKind::Scope),
                "root" => Some(DeclKind::Root),
                "style" => Some(DeclKind::Style),
                _ => None,
            };
            if let Some(kind) = decl {
                return self.decl(kind).map(Stmt::Decl);
            }
        }
        match word.as_str() {
            "dim" | "import" | "amends" => {
                let kw = self.bump().span;
                let text = self.text("string")?;
                let semi = self.semi()?;
                let span = kw.to(semi);
                Ok(match word.as_str() {
                    "dim" => Stmt::Version(text, span),
                    "import" => Stmt::Import(text, span),
                    _ => Stmt::Amends(text, span),
                })
            }
            "extend" => {
                let kw = self.bump().span;
                let target = self.path()?;
                let body = self.block()?;
                Ok(Stmt::Extend {
                    span: kw.to(body.span),
                    target,
                    body,
                })
            }
            "remove" | "omit" => {
                let kw = self.bump().span;
                let target = self.path()?;
                let semi = self.semi()?;
                Ok(if word == "remove" {
                    Stmt::Remove {
                        target,
                        span: kw.to(semi),
                    }
                } else {
                    Stmt::Omit {
                        container: target,
                        span: kw.to(semi),
                    }
                })
            }
            "unset" => {
                let kw = self.bump().span;
                let key = self.any_word("nama properti atau member")?;
                let arg = if self.at(&Tok::Semi) { None } else { Some(self.value()?) };
                let semi = self.semi()?;
                Ok(Stmt::Unset {
                    key,
                    arg,
                    span: kw.to(semi),
                })
            }
            "flow" => {
                let kw = self.bump().span;
                let id = self.ident()?;
                let name = self.opt_text();
                let body = self.block()?;
                Ok(Stmt::Flow {
                    span: kw.to(body.span),
                    id,
                    name,
                    body,
                })
            }
            "step" => {
                let kw = self.bump().span;
                let relation = self.ident()?;
                let note = self.opt_text();
                let semi = self.semi()?;
                Ok(Stmt::Step {
                    relation,
                    note,
                    span: kw.to(semi),
                })
            }
            "opt" | "case" | "lane" => {
                let kw = self.bump().span;
                let id = if matches!(self.peek(), Tok::Ident(_)) {
                    Some(self.ident()?)
                } else {
                    None
                };
                let label = self.opt_text();
                let body = self.block()?;
                let branch = Branch {
                    span: kw.to(body.span),
                    id,
                    label,
                    body,
                };
                Ok(match word.as_str() {
                    "opt" => Stmt::Opt(branch),
                    "case" => Stmt::Case(branch),
                    _ => Stmt::Lane(branch),
                })
            }
            "alt" | "par" => {
                let kw = self.bump().span;
                let body = self.block()?;
                let span = kw.to(body.span);
                Ok(if word == "alt" {
                    Stmt::Alt { body, span }
                } else {
                    Stmt::Par { body, span }
                })
            }
            "deploy" => {
                let kw = self.bump().span;
                let id = self.ident()?;
                let container = self.path()?;
                let (body, end) = self.block_or_semi()?;
                Ok(Stmt::Deploy {
                    id,
                    container,
                    body,
                    span: kw.to(end),
                })
            }
            w if MEMBER_KEYWORDS.contains(&w) => self.member().map(Stmt::Member),
            w if w == "lint" || crate::ast::ARCHITECTURE.contains(&w) || crate::ast::OPTIONS.contains(&w) => {
                self.prop().map(Stmt::Prop)
            }
            w if is_reserved(w) => self.prop().map(Stmt::Prop),
            w => {
                let span = self.span();
                self.diags.push(Diagnostic::error(
                    "E204",
                    span,
                    tr(
                        format!(
                            "`{w}` isn't a known property or statement; a relation is written `<id>: <from> -> <to>`"
                        ),
                        format!(
                            "`{w}` bukan properti atau statement yang dikenal; relasi ditulis `<id>: <dari> -> <ke>`"
                        ),
                    ),
                ));
                Err(Failed)
            }
        }
    }

    fn semi(&mut self) -> PResult<Span> {
        if self.at(&Tok::Semi) {
            let span = self.bump().span;
            if self.at(&Tok::Semi) {
                let extra = self.bump().span;
                self.error(extra, tr("extra `;`", "`;` berlebih"));
            }
            return Ok(span);
        }
        let span = self.prev_span();
        let (found_en, found_id) = self.peek().describe();
        self.error(
            Span::new(span.file, span.end, span.end),
            tr(
                format!("missing `;` before {found_en}"),
                format!("`;` hilang sebelum {found_id}"),
            ),
        );
        Err(Failed)
    }

    fn block(&mut self) -> PResult<Block> {
        let open = self.expect(Tok::LBrace, "`{`")?;
        let mut stmts = Vec::new();
        loop {
            match self.peek() {
                Tok::RBrace => break,
                Tok::Eof => {
                    self.error(
                        open,
                        tr(
                            "unclosed block (no closing `}`)",
                            "blok tidak ditutup (`}` tidak ditemukan)",
                        ),
                    );
                    return Err(Failed);
                }
                _ => {
                    if let Some(s) = self.stmt(false) {
                        stmts.push(s);
                    }
                }
            }
        }
        let close = self.bump().span;
        if self.at(&Tok::Semi) {
            let extra = self.bump().span;
            self.error(extra, tr("extra `;` after `}`", "`;` berlebih setelah `}`"));
        }
        Ok(Block {
            stmts,
            span: open.to(close),
        })
    }

    fn block_or_semi(&mut self) -> PResult<(Option<Block>, Span)> {
        if self.at(&Tok::LBrace) {
            let b = self.block()?;
            let end = b.span;
            Ok((Some(b), end))
        } else {
            let semi = self.semi()?;
            Ok((None, semi))
        }
    }

    fn ident(&mut self) -> PResult<Ident> {
        match self.peek().clone() {
            Tok::Ident(name) => {
                let span = self.bump().span;
                if is_reserved(&name) {
                    self.diags.push(Diagnostic::error(
                        "E003",
                        span,
                        tr(
                            format!("`{name}` is a keyword and can't be used as an id"),
                            format!("`{name}` adalah keyword dan tidak bisa dipakai sebagai id"),
                        ),
                    ));
                } else if !is_camel_case(&name) {
                    self.diags.push(Diagnostic::error(
                        "E005",
                        span,
                        tr(
                            format!("id `{name}` must be camelCase, e.g. `{}`", suggest_camel_case(&name)),
                            format!(
                                "id `{name}` harus ditulis camelCase, mis. `{}`",
                                suggest_camel_case(&name)
                            ),
                        ),
                    ));
                }
                Ok(Ident { name, span })
            }
            _ => Err(self.expected("id")),
        }
    }

    /// Kata apa pun, termasuk keyword (dipakai di `unset` dan nama properti).
    fn any_word(&mut self, what: &str) -> PResult<Ident> {
        match self.peek().clone() {
            Tok::Ident(name) => {
                let span = self.bump().span;
                Ok(Ident { name, span })
            }
            _ => Err(self.expected(what)),
        }
    }

    fn text(&mut self, what: &str) -> PResult<Text> {
        self.opt_text().ok_or_else(|| self.expected(what))
    }

    fn opt_text(&mut self) -> Option<Text> {
        let (value, multiline) = match self.peek().clone() {
            Tok::Str(v) => (v, false),
            Tok::MultiStr(v) => (v, true),
            _ => return None,
        };
        let span = self.bump().span;
        Some(Text { value, span, multiline })
    }

    fn element(&mut self, kind: Kind) -> PResult<Element> {
        let kind_span = self.bump().span;
        let id = self.ident()?;
        let name = self.opt_text();
        let (body, end) = self.block_or_semi()?;
        Ok(Element {
            kind,
            kind_span,
            id,
            name,
            body,
            span: kind_span.to(end),
        })
    }

    fn relation(&mut self) -> PResult<Relation> {
        let id = self.ident()?;
        self.expect(Tok::Colon, "`:`")?;
        let from = self.path()?;
        self.expect(Tok::Arrow, "`->`")?;
        let to = self.path()?;
        let label = self.opt_text();
        let (body, end) = self.block_or_semi()?;
        Ok(Relation {
            span: id.span.to(end),
            id,
            from,
            to,
            label,
            body,
        })
    }

    /// `a -> b { … }` tanpa `<id>:`. Dibaca utuh supaya statement berikutnya tetap terbaca, lalu dilaporkan
    /// sebagai E401. Relasinya dikembalikan dengan id kosong, yang dilewati analyzer.
    fn relation_without_id(&mut self) -> PResult<Stmt> {
        let from = self.path()?;
        self.expect(Tok::Arrow, "`->`")?;
        let to = self.path()?;
        let label = self.opt_text();
        let (body, end) = self.block_or_semi()?;
        let span = from.span.to(end);
        self.diags.push(Diagnostic::error(
            "E401",
            from.span.to(to.span),
            tr(
                "a relation must have an id: write `<id>: <from> -> <to>`",
                "relasi wajib punya id: tulis `<id>: <dari> -> <ke>`",
            ),
        ));
        let id = Ident {
            name: String::new(),
            span: Span::new(span.file, span.start, span.start),
        };
        Ok(Stmt::Relation(Relation {
            id,
            from,
            to,
            label,
            body,
            span,
        }))
    }

    fn decl(&mut self, kind: DeclKind) -> PResult<Decl> {
        let kind_span = self.bump().span;
        let mut head = Vec::new();
        while !matches!(self.peek(), Tok::Semi | Tok::LBrace | Tok::RBrace | Tok::Eof) {
            head.push(self.value()?);
        }
        let (body, end) = self.block_or_semi()?;
        Ok(Decl {
            kind,
            kind_span,
            head,
            body,
            span: kind_span.to(end),
        })
    }

    fn prop(&mut self) -> PResult<Prop> {
        let key = self.any_word("properti")?;
        if let Tok::Json(text) = self.peek().clone() {
            let span = self.bump().span;
            let end = self.semi_after_block(span);
            return Ok(Prop {
                span: key.span.to(end),
                key,
                values: Vec::new(),
                block: None,
                json: Some(Text {
                    value: text,
                    span,
                    multiline: false,
                }),
            });
        }
        let mut values = Vec::new();
        while !matches!(self.peek(), Tok::Semi | Tok::LBrace | Tok::RBrace | Tok::Eof) {
            values.push(self.value()?);
        }
        if self.at(&Tok::LBrace) {
            let block = self.block()?;
            return Ok(Prop {
                span: key.span.to(block.span),
                key,
                values,
                block: Some(block),
                json: None,
            });
        }
        let semi = self.semi()?;
        Ok(Prop {
            span: key.span.to(semi),
            key,
            values,
            block: None,
            json: None,
        })
    }

    /// `meta { … }` berakhir di `}`, tanpa `;`.
    fn semi_after_block(&mut self, end: Span) -> Span {
        if self.at(&Tok::Semi) {
            let extra = self.bump().span;
            self.error(extra, tr("extra `;` after `}`", "`;` berlebih setelah `}`"));
        }
        end
    }

    fn member(&mut self) -> PResult<Member> {
        let key = self.any_word("member")?;
        let mut values = Vec::new();
        while !matches!(
            self.peek(),
            Tok::Semi | Tok::Colon | Tok::LBrace | Tok::RBrace | Tok::Eof
        ) {
            values.push(self.value()?);
        }
        let (ty, note) = if self.at(&Tok::Colon) {
            self.bump();
            let ty = self.type_expr()?;
            (Some(ty), self.opt_text())
        } else {
            (None, None)
        };
        let body = if key.name == "field" && self.at(&Tok::LBrace) {
            Some(self.block()?)
        } else {
            None
        };
        let end = match &body {
            Some(block) => block.span,
            None => self.semi()?,
        };
        Ok(Member {
            span: key.span.to(end),
            body,
            key,
            values,
            ty,
            note,
        })
    }

    fn value(&mut self) -> PResult<Value> {
        match self.peek().clone() {
            Tok::Str(_) | Tok::MultiStr(_) => Ok(Value::Text(self.opt_text().expect("string"))),
            Tok::Int(n) => Ok(Value::Int(n, self.bump().span)),
            Tok::Duration(ms) => Ok(Value::Duration(ms, self.bump().span)),
            Tok::Ident(_) | Tok::ColonColon => Ok(Value::Type(self.type_expr()?)),
            _ => Err(self.expected("nilai")),
        }
    }

    fn type_expr(&mut self) -> PResult<TypeExpr> {
        let mut ty = match self.peek().clone() {
            Tok::Ident(w) if w == "map" && matches!(self.peek_at(1), Tok::Lt) => {
                let start = self.bump().span;
                self.bump();
                let key = self.type_expr()?;
                self.expect(Tok::Comma, "`,`")?;
                let value = self.type_expr()?;
                let end = self.expect(Tok::Gt, "`>`")?;
                TypeExpr::Map {
                    key: Box::new(key),
                    value: Box::new(value),
                    span: start.to(end),
                }
            }
            Tok::Ident(w) if PRIMITIVES.contains(&w.as_str()) && !matches!(self.peek_at(1), Tok::Dot) => {
                let span = self.bump().span;
                TypeExpr::Primitive(Ident { name: w, span })
            }
            _ => TypeExpr::Named(self.path()?),
        };
        loop {
            match self.peek() {
                Tok::LBracket => {
                    self.bump();
                    let end = self.expect(Tok::RBracket, "`]`")?;
                    let span = ty.span().to(end);
                    ty = TypeExpr::List(Box::new(ty), span);
                }
                Tok::Question => {
                    let end = self.bump().span;
                    if matches!(ty, TypeExpr::Optional(..)) {
                        self.error(
                            end,
                            tr("`?` can't follow another `?`", "`?` hanya boleh sekali berturut-turut"),
                        );
                    }
                    let span = ty.span().to(end);
                    ty = TypeExpr::Optional(Box::new(ty), span);
                }
                _ => return Ok(ty),
            }
        }
    }

    fn path(&mut self) -> PResult<Path> {
        let first = self.span();
        let (start, mut segments) = match self.peek().clone() {
            Tok::ColonColon => {
                self.bump();
                (PathStart::Absolute, vec![self.any_word("nama setelah `::`")?])
            }
            Tok::Ident(w) if w == "this" => {
                self.bump();
                (PathStart::This, Vec::new())
            }
            Tok::Ident(_) => (PathStart::Relative, vec![self.any_word("nama")?]),
            _ => return Err(self.expected("path")),
        };
        while self.at(&Tok::Dot) {
            self.bump();
            segments.push(self.any_word("nama setelah `.`")?);
        }
        let end = segments.last().map_or(first, |s| s.span);
        Ok(Path {
            start,
            segments,
            span: first.to(end),
        })
    }
}

/// Nama dalam pesan "diharapkan …" dalam bahasa Inggris.
fn english_name(what: &str) -> String {
    match what {
        "nama properti atau member" => "a property or member name".into(),
        "nama setelah `.`" => "a name after `.`".into(),
        "nama setelah `::`" => "a name after `::`".into(),
        "nama" => "a name".into(),
        "properti" => "a property".into(),
        "nilai" => "a value".into(),
        "member" => "a member".into(),
        "id" => "an id".into(),
        "path" => "a path".into(),
        "statement" => "a statement".into(),
        "string" => "a string".into(),
        other => other.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::lex;

    fn parse_ok(src: &str) -> Vec<Stmt> {
        let mut diags = Vec::new();
        let stmts = parse(lex(0, src, &mut diags), &mut diags);
        assert!(diags.is_empty(), "{diags:?}");
        stmts
    }

    fn codes(src: &str) -> Vec<&'static str> {
        let mut diags = Vec::new();
        parse(lex(0, src, &mut diags), &mut diags);
        diags.iter().map(|d| d.code).collect()
    }

    #[test]
    fn element_relation_and_members() {
        let s = parse_ok(
            r#"dim "0.6";
system shop "Shop" {
  container api "API" { role service; tech kotlin; }
  record order "Order" { field items: item[]?; field total: decimal "Total"; }
  placeOrder: web.checkout -> api.orders.createOrder "Pesan" { op call; data push cart; }
}"#,
        );
        assert_eq!(s.len(), 2);
    }

    #[test]
    fn semicolon_is_required() {
        assert_eq!(codes("system shop \"Shop\" { tech kotlin }"), ["E001"]);
        assert_eq!(codes("person a \"A\";;"), ["E001"]);
        assert_eq!(codes("system a \"A\" {};"), ["E001"]);
    }

    #[test]
    fn ids_must_be_camel_case() {
        assert_eq!(codes("person order_repo \"A\";"), ["E005"]);
        assert_eq!(codes("person system \"A\";"), ["E003"]);
    }

    #[test]
    fn types_and_protocol_lines() {
        parse_ok(r#"endpoint e "E" { http post "/orders/{id}"; param id: uuid; returns 201 map<string, order[]>; }"#);
        parse_ok(r#"endpoint e "E" { event "OrderPlaced" on ::shop.events; payload order; }"#);
        parse_ok(r#"container api "API" { meta { "owner": "x", "n": { "a": [1, 2] } } }"#);
    }

    #[test]
    fn flows_and_deployment() {
        parse_ok(
            r#"flow checkout "Checkout" {
  step a;
  opt coupon "Kupon" { step b; }
  alt { case paid "Lunas" { step c; } case declined "Ditolak" { step d "Tolak"; } }
  par { lane x "X" { step e; } lane y "Y" { step f; } }
}
environment production "Production" {
  node aws "AWS" { deploy api shop.api { replicas 3; } }
  omit shop.reports;
}"#,
        );
    }
}
