//! Bentuk kanonik teks dim (SPEC §17). Formatter mengubah spasi, baris baru, indentasi, dan urutan statement di
//! dalam blok, tapi tidak pernah mengubah id, nama, prosa, nilai, path, atau komentar.

use std::ops::Range;

use crate::ast::{Block, Kind, Member, Path, Prop, Stmt, Text, TypeExpr, Value};
use crate::diag::Diagnostic;
use crate::lexer::{Token, lex};
use crate::parser::parse;

/// Panjang baris maksimum untuk blok satu baris (SPEC §17.1 aturan 5).
const MAX_LINE: usize = 100;

/// Format satu file (`.dim` atau `dim.config`) tanpa memuat file lain. Teks dengan error lexing atau parsing
/// tidak diformat; error-nya dikembalikan.
pub fn format(source: &str) -> Result<String, Vec<Diagnostic>> {
    let (f, stmts) = Formatter::parse(source)?;
    let lines = f.list(&stmts, Ctx::Top, 0, source.len(), 0);
    let mut out = lines.join("\n");
    while out.ends_with('\n') {
        out.pop();
    }
    out.push('\n');
    Ok(out)
}

/// Format hanya statement yang tersentuh edit. `ranges` merujuk ke teks setelah edit; range kosong menandai
/// penghapusan. Statement lain dibiarkan apa adanya, byte demi byte. Statement di dalam blok satu baris
/// diformat bersama bloknya, supaya keputusan satu baris atau banyak baris dihitung ulang.
pub fn format_touched(source: &str, ranges: &[Range<usize>]) -> Result<String, Vec<Diagnostic>> {
    let (f, stmts) = Formatter::parse(source)?;
    let mut picked: Vec<(Range<usize>, usize, &Stmt)> = Vec::new();
    for r in ranges {
        if let Some((stmt, depth)) = f.touched(&stmts, r, 0, None) {
            let span = stmt.span();
            if !picked.iter().any(|(p, ..)| p.start == span.start && p.end == span.end) {
                picked.push((span.start..span.end, depth, stmt));
            }
        }
    }
    // Statement yang ada di dalam statement terpilih lain sudah ikut diformat.
    let outer: Vec<(Range<usize>, usize, &Stmt)> = picked
        .iter()
        .filter(|(r, ..)| {
            !picked
                .iter()
                .any(|(o, ..)| o != r && o.start <= r.start && r.end <= o.end)
        })
        .cloned()
        .collect();
    let mut sorted = outer;
    sorted.sort_by_key(|(r, ..)| std::cmp::Reverse(r.start));
    let mut out = source.to_string();
    for (range, depth, stmt) in sorted {
        let ctx = if depth == 0 { Ctx::Top } else { Ctx::Element };
        let lines = f.stmt(stmt, ctx, depth);
        let text = lines.join("\n");
        // Statement yang mulai di awal barisnya diberi indentasi lengkap; yang berbagi baris tidak.
        let line_start = out[..range.start].rfind('\n').map_or(0, |n| n + 1);
        if out[line_start..range.start].trim().is_empty() {
            out.replace_range(line_start..range.end, &text);
        } else {
            let text = text.strip_prefix(&indent(depth)).unwrap_or(&text).to_string();
            out.replace_range(range, &text);
        }
    }
    Ok(out)
}

/// Konteks blok, menentukan urutan statement di dalamnya.
#[derive(Clone, Copy, PartialEq)]
enum Ctx {
    Top,
    Element,
    Relation,
    Flow,
    /// Isi `opt`, `case`, `lane`, `alt`, `par`: tidak pernah diurutkan ulang.
    Sequence,
    Source,
}

/// Urutan properti di setiap blok (SPEC §17.2).
const PROP_ORDER: &[&str] = &[
    "description",
    "role",
    "http",
    "grpc",
    "graphql",
    "event",
    "paradigm",
    "handler",
    "prefix",
    "auth",
    "rate",
    "request",
    "stream",
    "payload",
    "async",
    "pure",
    "effects",
    "visibility",
    "static",
    "abstract",
    "type",
    "replicas",
    "version",
    "url",
    "repo",
    "branch",
    "icon",
    "background",
    "root",
    "path",
    "line",
    "tech",
    "tags",
    "external",
    "source",
    "meta",
];

const MEMBER_ORDER: &[&str] = &[
    "field", "variant", "param", "query", "header", "cookie", "body", "returns", "throws", "sets",
];

const RELATION_ORDER: &[&str] = &["op", "data", "tech", "description", "tags", "meta"];

fn position(list: &[&str], key: &str) -> u32 {
    list.iter().position(|k| *k == key).map_or(999, |i| i as u32)
}

fn indent(depth: usize) -> String {
    "  ".repeat(depth)
}

#[derive(Clone, PartialEq)]
enum Line {
    Blank,
    Comment(String),
}

struct Entry<'a> {
    stmt: &'a Stmt,
    /// Kunci urutan: (grup, sub-urutan, kunci teks untuk `import`).
    key: (u32, u32, String),
    /// Grup untuk aturan baris kosong wajib (SPEC §17.1 aturan 8).
    blank_group: u32,
    leading: Vec<Line>,
    trailing: Option<String>,
}

struct Formatter<'a> {
    src: &'a str,
    /// Rentang byte setiap komentar.
    comments: Vec<Range<usize>>,
}

impl<'a> Formatter<'a> {
    fn parse(source: &'a str) -> Result<(Self, Vec<Stmt>), Vec<Diagnostic>> {
        let mut diags = Vec::new();
        let tokens = lex(0, source, &mut diags);
        let comments = comment_ranges(source, &tokens);
        let stmts = parse(tokens, &mut diags);
        if diags.iter().any(Diagnostic::is_error) {
            return Err(diags);
        }
        Ok((Formatter { src: source, comments }, stmts))
    }

    fn has_comment(&self, range: Range<usize>) -> bool {
        self.comments
            .iter()
            .any(|c| c.start >= range.start && c.start < range.end)
    }

    fn slice(&self, span: crate::diag::Span) -> &str {
        &self.src[span.start..span.end]
    }

    /// Statement terdalam yang tersentuh `r`, naik ke blok satu baris yang memuatnya.
    fn touched<'s>(
        &self,
        stmts: &'s [Stmt],
        r: &Range<usize>,
        depth: usize,
        parent: Option<(&'s Stmt, usize)>,
    ) -> Option<(&'s Stmt, usize)> {
        for s in stmts {
            let span = s.span();
            let hit = if r.is_empty() {
                span.start < r.start && r.start < span.end
            } else {
                span.start < r.end && r.start < span.end
            };
            if !hit {
                continue;
            }
            let inside = span.start <= r.start && r.end <= span.end;
            if inside
                && let Some(block) = s.block()
                && let Some(inner) = self.touched(&block.stmts, r, depth + 1, Some((s, depth)))
            {
                return Some(inner);
            }
            // Di dalam blok satu baris, atau melewati batas statement ini: format bloknya.
            if let Some((p, pd)) = parent
                && (!inside || !self.src[p.span().start..p.span().end].contains('\n'))
            {
                return Some((p, pd));
            }
            return Some((s, depth));
        }
        None
    }

    // -----------------------------------------------------------------------
    // Daftar statement
    // -----------------------------------------------------------------------

    /// Isi blok (atau file) antara `start` dan `end`, berurutan kanonik.
    fn list(&self, stmts: &[Stmt], ctx: Ctx, start: usize, end: usize, depth: usize) -> Vec<String> {
        let (mut entries, dangling) = self.entries(stmts, ctx, start, end);
        if ctx != Ctx::Sequence {
            entries.sort_by(|a, b| a.key.cmp(&b.key));
        }
        let pad = indent(depth);
        let mut out: Vec<String> = Vec::new();
        let mut prev: Option<(u32, bool)> = None;
        for e in &entries {
            let multi = self.is_multiline_block(e.stmt, ctx, depth);
            let mut lead: &[Line] = &e.leading;
            let author_blank = lead.first() == Some(&Line::Blank);
            while lead.first() == Some(&Line::Blank) {
                lead = &lead[1..];
            }
            if let Some((group, prev_multi)) = prev
                && (author_blank || group != e.blank_group || prev_multi || multi)
            {
                out.push(String::new());
            }
            for line in lead {
                match line {
                    Line::Blank => {
                        if out.last().is_some_and(|l| !l.is_empty()) {
                            out.push(String::new());
                        }
                    }
                    Line::Comment(c) => out.push(format!("{pad}{c}")),
                }
            }
            let mut lines = self.stmt(e.stmt, ctx, depth);
            if let (Some(t), Some(last)) = (&e.trailing, lines.last_mut()) {
                last.push(' ');
                last.push_str(t);
            }
            out.extend(lines);
            prev = Some((e.blank_group, multi));
        }
        let mut dangling: &[Line] = &dangling;
        while dangling.last() == Some(&Line::Blank) {
            dangling = &dangling[..dangling.len() - 1];
        }
        if dangling.iter().any(|l| matches!(l, Line::Comment(_))) {
            for (i, line) in dangling.iter().enumerate() {
                match line {
                    Line::Blank if i == 0 && out.is_empty() => {}
                    Line::Blank => {
                        if out.last().is_some_and(|l| !l.is_empty()) {
                            out.push(String::new());
                        }
                    }
                    Line::Comment(c) => out.push(format!("{pad}{c}")),
                }
            }
        }
        out
    }

    fn entries<'s>(&self, stmts: &'s [Stmt], ctx: Ctx, start: usize, end: usize) -> (Vec<Entry<'s>>, Vec<Line>) {
        let mut entries: Vec<Entry> = Vec::new();
        let mut prev_end = start;
        for s in stmts {
            let (trailing, leading) = self.gap(prev_end, s.span().start, !entries.is_empty());
            if let (Some(t), Some(last)) = (trailing, entries.last_mut()) {
                last.trailing = Some(t);
            }
            let (key, blank_group) = sort_key(s, ctx);
            entries.push(Entry {
                stmt: s,
                key,
                blank_group,
                leading,
                trailing: None,
            });
            prev_end = s.span().end;
        }
        let (trailing, dangling) = self.gap(prev_end, end, !entries.is_empty());
        if let (Some(t), Some(last)) = (trailing, entries.last_mut()) {
            last.trailing = Some(t);
        }
        (entries, dangling)
    }

    /// Komentar di celah antara dua statement: komentar di baris yang sama dengan statement sebelumnya menjadi
    /// komentar ekor, sisanya milik statement berikutnya.
    fn gap(&self, from: usize, to: usize, after_stmt: bool) -> (Option<String>, Vec<Line>) {
        let text = &self.src[from..to];
        let mut trailing: Vec<String> = Vec::new();
        let mut lines: Vec<Line> = Vec::new();
        let mut newlines = 0usize;
        let mut seen_newline = false;
        let mut i = 0;
        let bytes = text.as_bytes();
        while i < bytes.len() {
            if bytes[i] == b'\n' {
                newlines += 1;
                seen_newline = true;
                i += 1;
            } else if text[i..].starts_with("//") {
                let len = text[i..].find('\n').unwrap_or(text.len() - i);
                let c = text[i..i + len].trim_end().to_string();
                self.push_comment(&mut trailing, &mut lines, c, after_stmt && !seen_newline, newlines);
                newlines = 0;
                i += len;
            } else if text[i..].starts_with("/*") {
                let len = text[i..].find("*/").map_or(text.len() - i, |e| e + 2);
                let c = text[i..i + len].to_string();
                self.push_comment(&mut trailing, &mut lines, c, after_stmt && !seen_newline, newlines);
                newlines = 0;
                i += len;
            } else {
                i += 1;
            }
        }
        if newlines >= 2 {
            lines.push(Line::Blank);
        }
        let trailing = (!trailing.is_empty()).then(|| trailing.join(" "));
        (trailing, lines)
    }

    fn push_comment(
        &self,
        trailing: &mut Vec<String>,
        lines: &mut Vec<Line>,
        c: String,
        same_line: bool,
        newlines: usize,
    ) {
        if same_line {
            trailing.push(c);
            return;
        }
        if newlines >= 2 {
            lines.push(Line::Blank);
        }
        lines.push(Line::Comment(c));
    }

    /// Elemen, relasi, atau `extend` yang ditulis dengan blok banyak baris (SPEC §17.1 aturan 8).
    fn is_multiline_block(&self, s: &Stmt, ctx: Ctx, depth: usize) -> bool {
        matches!(
            s,
            Stmt::Element(_) | Stmt::Relation(_) | Stmt::Extend { .. } | Stmt::Deploy { .. }
        ) && self.stmt(s, ctx, depth).len() > 1
    }

    // -----------------------------------------------------------------------
    // Satu statement
    // -----------------------------------------------------------------------

    /// Baris statement, sudah berindentasi.
    fn stmt(&self, s: &Stmt, _ctx: Ctx, depth: usize) -> Vec<String> {
        let pad = indent(depth);
        let head = self.head(s);
        match s {
            Stmt::Prop(p) if p.json.is_some() => self.meta(p, depth),
            Stmt::Prop(p)
                if p.values
                    .iter()
                    .any(|v| matches!(v, Value::Text(Text { multiline: true, .. }))) =>
            {
                self.multiline_prop(p, depth)
            }
            _ => match block_of(s) {
                Some((block, inner_ctx, always)) => self.with_block(s, &head, block, inner_ctx, always, depth),
                None => vec![format!("{pad}{head};")],
            },
        }
    }

    fn with_block(&self, s: &Stmt, head: &str, block: &Block, ctx: Ctx, always: bool, depth: usize) -> Vec<String> {
        let pad = indent(depth);
        if block.stmts.is_empty() && !self.has_comment(block.span.start..block.span.end) {
            return vec![if always || matches!(s, Stmt::Prop(_)) {
                format!("{pad}{head} {{}}")
            } else {
                format!("{pad}{head};")
            }];
        }
        if let Some(line) = self.inline(head, block, ctx, depth) {
            return vec![line];
        }
        let mut out = vec![format!("{pad}{head} {{")];
        out.extend(self.list(&block.stmts, ctx, block.span.start + 1, block.span.end - 1, depth + 1));
        out.push(format!("{pad}}}"));
        out
    }

    /// Blok satu baris (SPEC §17.1 aturan 5), kalau semua syaratnya terpenuhi.
    fn inline(&self, head: &str, block: &Block, ctx: Ctx, depth: usize) -> Option<String> {
        if block.stmts.len() > 3 || self.has_comment(block.span.start..block.span.end) {
            return None;
        }
        let mut ordered: Vec<(&Stmt, (u32, u32, String))> =
            block.stmts.iter().map(|s| (s, sort_key(s, ctx).0)).collect();
        if ctx != Ctx::Sequence {
            ordered.sort_by(|a, b| a.1.cmp(&b.1));
        }
        let mut parts = Vec::new();
        for (s, _) in ordered {
            match s {
                Stmt::Prop(p) if p.json.is_some() => return None,
                Stmt::Prop(p)
                    if p.values
                        .iter()
                        .any(|v| matches!(v, Value::Text(Text { multiline: true, .. }))) =>
                {
                    return None;
                }
                Stmt::Prop(_) | Stmt::Member(_) | Stmt::Step { .. } => {}
                _ => return None,
            }
            let lines = self.stmt(s, ctx, 0);
            if lines.len() != 1 {
                return None;
            }
            parts.push(lines.into_iter().next()?);
        }
        let line = format!("{}{head} {{ {} }}", indent(depth), parts.join(" "));
        (line.chars().count() <= MAX_LINE).then_some(line)
    }

    fn head(&self, s: &Stmt) -> String {
        let head_end = match s.block() {
            Some(b) => b.span.start,
            None => s.span().end,
        };
        if self.has_comment(s.span().start..head_end) {
            // Komentar di tengah kepala statement tidak dipindah; kepalanya ditulis apa adanya.
            let raw = self.src[s.span().start..head_end].trim_end();
            return raw.trim_end_matches(';').trim_end().to_string();
        }
        match s {
            Stmt::Version(t, _) => format!("dim {}", self.text(t)),
            Stmt::Import(t, _) => format!("import {}", self.text(t)),
            Stmt::Amends(t, _) => format!("amends {}", self.text(t)),
            Stmt::Element(e) => {
                let mut h = format!("{} {}", e.kind.as_str(), e.id.name);
                if let Some(n) = &e.name {
                    h.push(' ');
                    h.push_str(&self.text(n));
                }
                h
            }
            Stmt::Relation(r) => {
                let mut h = format!("{}: {} -> {}", r.id.name, path(&r.from), path(&r.to));
                if let Some(l) = &r.label {
                    h.push(' ');
                    h.push_str(&self.text(l));
                }
                h
            }
            Stmt::Prop(p) => self.words(&p.key.name, &p.values),
            Stmt::Member(m) => self.member(m),
            Stmt::Decl(d) => self.words(d.kind.as_str(), &d.head),
            Stmt::Extend { target, .. } => format!("extend {}", path(target)),
            Stmt::Remove { target, .. } => format!("remove {}", path(target)),
            Stmt::Unset { key, arg, .. } => match arg {
                Some(v) => format!("unset {} {}", key.name, self.value(v)),
                None => format!("unset {}", key.name),
            },
            Stmt::Flow { id, name, .. } => {
                let mut h = format!("flow {}", id.name);
                if let Some(n) = name {
                    h.push(' ');
                    h.push_str(&self.text(n));
                }
                h
            }
            Stmt::Step { relation, note, .. } => match note {
                Some(n) => format!("step {} {}", relation.name, self.text(n)),
                None => format!("step {}", relation.name),
            },
            Stmt::Opt(b) | Stmt::Case(b) | Stmt::Lane(b) => {
                let kw = match s {
                    Stmt::Opt(_) => "opt",
                    Stmt::Case(_) => "case",
                    _ => "lane",
                };
                let mut h = kw.to_string();
                if let Some(id) = &b.id {
                    h.push(' ');
                    h.push_str(&id.name);
                }
                if let Some(l) = &b.label {
                    h.push(' ');
                    h.push_str(&self.text(l));
                }
                h
            }
            Stmt::Alt { .. } => "alt".into(),
            Stmt::Par { .. } => "par".into(),
            Stmt::Deploy { id, container, .. } => format!("deploy {} {}", id.name, path(container)),
            Stmt::Omit { container, .. } => format!("omit {}", path(container)),
        }
    }

    fn words(&self, first: &str, values: &[Value]) -> String {
        let mut h = first.to_string();
        for v in values {
            h.push(' ');
            h.push_str(&self.value(v));
        }
        h
    }

    fn member(&self, m: &Member) -> String {
        let mut h = self.words(&m.key.name, &m.values);
        if let Some(t) = &m.ty {
            h.push_str(": ");
            h.push_str(&type_expr(t));
        }
        if let Some(n) = &m.note {
            h.push(' ');
            h.push_str(&self.text(n));
        }
        h
    }

    fn value(&self, v: &Value) -> String {
        match v {
            Value::Text(t) => self.text(t),
            Value::Int(_, s) | Value::Duration(_, s) => self.slice(*s).to_string(),
            Value::Type(t) => type_expr(t),
        }
    }

    /// String biasa ditulis persis seperti sumbernya, termasuk escape.
    fn text(&self, t: &Text) -> String {
        self.slice(t.span).to_string()
    }

    /// `description """…""";` (SPEC §17.1 aturan 10).
    fn multiline_prop(&self, p: &Prop, depth: usize) -> Vec<String> {
        let pad = indent(depth);
        let inner = indent(depth + 1);
        let mut first = p.key.name.clone();
        let mut out = Vec::new();
        for v in &p.values {
            match v {
                Value::Text(t) if t.multiline => {
                    first.push_str(" \"\"\"");
                    out.push(format!("{pad}{first}"));
                    for line in multiline_content(self.slice(t.span)) {
                        out.push(if line.is_empty() {
                            String::new()
                        } else {
                            format!("{inner}{line}")
                        });
                    }
                    first = format!("{inner}\"\"\"");
                }
                other => {
                    first.push(' ');
                    first.push_str(&self.value(other));
                }
            }
        }
        out.push(format!("{first};"));
        if out.len() == 1 {
            out[0] = format!("{pad}{}", out[0]);
        }
        out
    }

    /// `meta { … }`: JSON dengan indentasi dua spasi, key sesuai urutan tulis (SPEC §17.1 aturan 11).
    fn meta(&self, p: &Prop, depth: usize) -> Vec<String> {
        let pad = indent(depth);
        let json = p.json.as_ref().expect("meta");
        let pretty = serde_json::from_str::<serde_json::Value>(&json.value)
            .ok()
            .and_then(|v| serde_json::to_string_pretty(&v).ok())
            .unwrap_or_else(|| json.value.clone());
        if pretty == "{}" {
            return vec![format!("{pad}meta {{}}")];
        }
        pretty
            .lines()
            .enumerate()
            .map(|(i, l)| {
                if i == 0 {
                    format!("{pad}meta {l}")
                } else {
                    format!("{pad}{l}")
                }
            })
            .collect()
    }
}

/// Baris isi string multi-baris, tanpa indentasi `"""` penutup. Escape tidak diubah.
fn multiline_content(raw: &str) -> Vec<String> {
    let lines: Vec<&str> = raw.lines().collect();
    if lines.len() < 2 {
        return Vec::new();
    }
    let last = lines[lines.len() - 1];
    let closing_indent = &last[..last.len() - last.trim_start_matches([' ', '\t']).len()];
    lines[1..lines.len() - 1]
        .iter()
        .map(|l| {
            let l = l.trim_end_matches('\r');
            if l.trim().is_empty() {
                String::new()
            } else {
                l.strip_prefix(closing_indent)
                    .unwrap_or(l.trim_start())
                    .trim_end()
                    .to_string()
            }
        })
        .collect()
}

/// Blok statement: blok, konteks isinya, dan apakah blok selalu ditulis (`extend`, `flow`, `environment`,
/// cabang flow).
fn block_of(s: &Stmt) -> Option<(&Block, Ctx, bool)> {
    match s {
        Stmt::Element(e) => e.body.as_ref().map(|b| (b, Ctx::Element, e.kind == Kind::Environment)),
        Stmt::Relation(r) => r.body.as_ref().map(|b| (b, Ctx::Relation, false)),
        Stmt::Prop(p) => p.block.as_ref().map(|b| (b, Ctx::Source, false)),
        Stmt::Decl(d) => d.body.as_ref().map(|b| (b, Ctx::Element, false)),
        Stmt::Extend { body, .. } => Some((body, Ctx::Element, true)),
        Stmt::Flow { body, .. } => Some((body, Ctx::Flow, true)),
        Stmt::Opt(b) | Stmt::Case(b) | Stmt::Lane(b) => Some((&b.body, Ctx::Sequence, true)),
        Stmt::Alt { body, .. } | Stmt::Par { body, .. } => Some((body, Ctx::Sequence, true)),
        Stmt::Deploy { body, .. } => body.as_ref().map(|b| (b, Ctx::Element, false)),
        _ => None,
    }
}

/// Kunci urutan dan grup baris kosong (SPEC §17.2).
fn sort_key(s: &Stmt, ctx: Ctx) -> ((u32, u32, String), u32) {
    let none = String::new;
    match ctx {
        Ctx::Sequence => ((0, 0, none()), 0),
        Ctx::Relation => match s {
            Stmt::Prop(p) => ((0, position(RELATION_ORDER, &p.key.name), none()), 0),
            _ => ((1, 0, none()), 0),
        },
        Ctx::Source => match s {
            Stmt::Prop(p) => ((0, position(PROP_ORDER, &p.key.name), none()), 0),
            _ => ((1, 0, none()), 0),
        },
        Ctx::Flow => match s {
            Stmt::Prop(p) => ((0, position(PROP_ORDER, &p.key.name), none()), 0),
            _ => ((1, 0, none()), 0),
        },
        Ctx::Element => match s {
            Stmt::Prop(p) => ((0, position(PROP_ORDER, &p.key.name), none()), 0),
            Stmt::Unset { .. } => ((0, 1000, none()), 0),
            Stmt::Member(m) => ((1, position(MEMBER_ORDER, &m.key.name), none()), 0),
            // `deploy` mengikuti properti tanpa baris kosong, seperti di `apps/docs/examples/shop`.
            Stmt::Deploy { .. } => ((1, 100, none()), 0),
            Stmt::Element(_) => ((2, 0, none()), 1),
            Stmt::Omit { .. } => ((3, 0, none()), 2),
            Stmt::Extend { .. } => ((4, 0, none()), 3),
            Stmt::Relation(_) => ((5, 0, none()), 4),
            _ => ((6, 0, none()), 5),
        },
        Ctx::Top => {
            let (g, sub, text) = match s {
                Stmt::Version(..) => (0, 0, none()),
                Stmt::Amends(..) => (0, 1, none()),
                Stmt::Import(t, _) => (1, 0, t.value.clone()),
                Stmt::Decl(d) => match d.kind {
                    crate::ast::DeclKind::Tech => (2, 0, none()),
                    crate::ast::DeclKind::Tag => (3, 0, none()),
                    crate::ast::DeclKind::Scope => (4, 0, none()),
                    crate::ast::DeclKind::Root => (5, 0, none()),
                    crate::ast::DeclKind::Style => {
                        let sel = d.head.first().and_then(|v| v.word()).unwrap_or("");
                        (6, position(&["kind", "role", "tag"], sel), none())
                    }
                },
                Stmt::Element(e) => match e.kind {
                    Kind::Person => (7, 0, none()),
                    Kind::System => (8, 0, none()),
                    Kind::Environment => (12, 0, none()),
                    _ => (8, 1, none()),
                },
                Stmt::Extend { .. } => (9, 0, none()),
                Stmt::Relation(_) => (10, 0, none()),
                Stmt::Flow { .. } => (11, 0, none()),
                Stmt::Remove { .. } => (13, 0, none()),
                _ => (14, 0, none()),
            };
            ((g, sub, text), g)
        }
    }
}

fn path(p: &Path) -> String {
    p.display()
}

fn type_expr(t: &TypeExpr) -> String {
    match t {
        TypeExpr::Primitive(i) => i.name.clone(),
        TypeExpr::Named(p) => path(p),
        TypeExpr::List(inner, _) => format!("{}[]", type_expr(inner)),
        TypeExpr::Optional(inner, _) => format!("{}?", type_expr(inner)),
        TypeExpr::Map { key, value, .. } => format!("map<{}, {}>", type_expr(key), type_expr(value)),
    }
}

/// Rentang komentar: semua `//` dan `/* */` di celah antar-token.
fn comment_ranges(src: &str, tokens: &[Token]) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let mut prev = 0;
    for t in tokens {
        let gap = &src[prev..t.span.start.max(prev)];
        let mut i = 0;
        while i < gap.len() {
            if gap[i..].starts_with("//") {
                let len = gap[i..].find('\n').unwrap_or(gap.len() - i);
                out.push(prev + i..prev + i + len);
                i += len;
            } else if gap[i..].starts_with("/*") {
                let len = gap[i..].find("*/").map_or(gap.len() - i, |e| e + 2);
                out.push(prev + i..prev + i + len);
                i += len;
            } else {
                i += gap[i..].chars().next().map_or(1, char::len_utf8);
            }
        }
        prev = prev.max(t.span.end);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(source: &str, expected: &str) {
        let got = format(source).unwrap();
        assert_eq!(got, expected, "\n--- got ---\n{got}\n--- want ---\n{expected}");
        assert_eq!(format(&got).unwrap(), got, "format tidak idempoten");
    }

    #[test]
    fn spec_example() {
        check(
            r#"dim "0.6";
system shop "Online Shop"{
  container db "Orders DB" { tags pci ; role database; tech postgres;}
  saveOrder:api.orders->db { data push api.orders.order; op write; }
  container api "API" {
    tech kotlin;
    component orders "Orders" { description "Stores orders."; }
    role service;
  }
}
"#,
            r#"dim "0.6";

system shop "Online Shop" {
  container db "Orders DB" { role database; tech postgres; tags pci; }

  container api "API" {
    role service;
    tech kotlin;

    component orders "Orders" { description "Stores orders."; }
  }

  saveOrder: api.orders -> db { op write; data push api.orders.order; }
}
"#,
        );
    }

    #[test]
    fn comments_move_with_their_statement() {
        check(
            "dim \"0.6\";\n\nsystem s \"S\" {\n  // relasi\n  r: a -> b { op use; } // ekor\n  // anak\n  container a \"A\" { role app; }\n  /* akhir */\n}\n",
            "dim \"0.6\";\n\nsystem s \"S\" {\n  // anak\n  container a \"A\" { role app; }\n\n  // relasi\n  r: a -> b { op use; } // ekor\n  /* akhir */\n}\n",
        );
    }

    #[test]
    fn multiline_prose_and_meta() {
        check(
            "dim \"0.6\";\nsystem s \"S\" {\nmeta {\"owner\":\"x\",\"slo\":{\"a\":99.9}}\n  description \"\"\"\n      Satu.\n\n        Dua.\n      \"\"\";\n}\n",
            "dim \"0.6\";\n\nsystem s \"S\" {\n  description \"\"\"\n    Satu.\n\n      Dua.\n    \"\"\";\n  meta {\n    \"owner\": \"x\",\n    \"slo\": {\n      \"a\": 99.9\n    }\n  }\n}\n",
        );
    }

    #[test]
    fn empty_element_blocks_are_dropped() {
        check(
            "dim \"0.6\";\nperson p \"P\" {}\nextend p {}\n",
            "dim \"0.6\";\n\nperson p \"P\";\n\nextend p {}\n",
        );
    }

    #[test]
    fn imports_are_sorted_and_header_kept_together() {
        check(
            "dim \"0.6\";\namends \"a.dim\";\nimport \"z.dim\";\nimport \"b.dim\";\nremove x;\nperson p \"P\";\n",
            "dim \"0.6\";\namends \"a.dim\";\n\nimport \"b.dim\";\nimport \"z.dim\";\n\nperson p \"P\";\n\nremove x;\n",
        );
    }

    #[test]
    fn long_inline_blocks_break() {
        let src = "dim \"0.6\";\n\nsystem s \"S\" {\n  r: aVeryLongElementName.withAChild -> anotherVeryLongElementName.withAnotherChild { op call; tech https; }\n}\n";
        let got = format(src).unwrap();
        assert!(got.contains("{\n    op call;\n    tech https;\n  }"), "{got}");
    }

    #[test]
    #[allow(clippy::single_range_in_vec_init)]
    fn touched_statements_leave_siblings_alone() {
        let src = "dim \"0.6\";\n\nsystem s \"S\" {\n  container   a  \"A\" { role app; }\n  container b \"B\" {tech x;role service;}\n}\n";
        let at = src.find("container b").unwrap();
        let got = format_touched(src, &[at..at + 5]).unwrap();
        assert_eq!(
            got,
            "dim \"0.6\";\n\nsystem s \"S\" {\n  container   a  \"A\" { role app; }\n  container b \"B\" { role service; tech x; }\n}\n"
        );
    }
}
