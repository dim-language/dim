//! dim → what the view draws: the map (boxes, arrows, step numbers), diagnostics, and
//! highlight spans for the code field. Plain Rust; lib.rs turns it into Contract shapes.
//!
//! The map zooms like a street map. Every box is laid out once, with everything open, so a
//! box never moves; the zoom only decides how much is shown. An element opens when its
//! smallest child would be wide enough on screen to read, and closes again a little below
//! that (hysteresis), so a pinch that stops on the line does not flicker.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use dim::diag::Severity;
use dim::load::MemLoader;
use dim::vocab;
use dim_map::{project_map, Tree, ZoomLayout};

pub struct ViewBox {
    pub id: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    /// "place" (closed), "region" (open), "card" (an open code type) or "member" (its row).
    pub kind: &'static str,
    pub name: String,
    pub kind_label: String,
    pub detail: String,
    /// "person", "system", "container", "component", "code" or "database".
    pub icon: &'static str,
    /// Its kind in the language: "person", "system", "container", "component" or "code".
    pub node: &'static str,
    pub depth: f64,
    /// Where it is written: the file, and its UTF-16 range there.
    pub file: String,
    pub start: f64,
    pub end: f64,
    pub line: f64,
    pub description: String,
    /// The line under a closed box's name: its description, else what it holds.
    pub summary: String,
}

pub struct ViewEdge {
    pub id: String,
    /// The boxes it joins, by id and name.
    pub from: String,
    pub to: String,
    pub from_name: String,
    pub to_name: String,
    /// The relations it stands for, by id, one per line.
    pub sources: String,
    pub d: String,
    pub head: String,
    pub in_flow: bool,
    pub structural: bool,
    pub label: String,
    pub step: String,
    pub lx: f64,
    pub ly: f64,
}

pub struct ViewDiag {
    pub severity: &'static str,
    pub code: String,
    pub message: String,
    pub file: String,
    pub line: f64,
    pub col: f64,
    /// UTF-16 offsets in the file's text, for decorations; only meaningful when `file` is the active one.
    pub start: f64,
    pub end: f64,
}

pub struct Span16 {
    pub name: &'static str,
    pub start: f64,
    pub end: f64,
}

/// Where an element sits in the everything-open layout, whether or not it shows at this zoom.
pub struct ViewRect {
    pub reveal_scale: f64,
    pub id: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

pub struct ViewFlow {
    pub id: String,
    pub name: String,
    pub steps: f64,
}

pub struct Compiled {
    pub width: f64,
    pub height: f64,
    pub boxes: Vec<ViewBox>,
    pub edges: Vec<ViewEdge>,
    pub flows: Vec<ViewFlow>,
    pub rects: Vec<ViewRect>,
    /// The deepest kind on screen: "Sistem", "Container", "Komponen" or "Kode".
    pub level_label: String,
    /// What is open at this zoom, kept for the next ask's hysteresis.
    pub open: HashSet<String>,
}

impl Compiled {
    /// A project with no files: no map and nothing to say.
    pub fn empty() -> Compiled {
        Compiled {
            width: 0.0,
            height: 0.0,
            boxes: vec![],
            edges: vec![],
            flows: vec![],
            rects: vec![],
            level_label: String::new(),
            open: HashSet::new(),
        }
    }
}

/// UTF-16 offset of byte `pos` in `text`.
pub fn utf16_at(text: &str, pos: usize) -> f64 {
    let pos = pos.min(text.len());
    text[..text.floor_char_boundary(pos)].encode_utf16().count() as f64
}

/// UTF-16 offset of a 1-based line and character column.
pub(crate) fn utf16_line_col(text: &str, line: usize, col: usize) -> f64 {
    let mut off = 0.0;
    for (i, l) in text.split_inclusive('\n').enumerate() {
        if i + 1 == line {
            return off
                + l.chars()
                    .take(col.saturating_sub(1))
                    .map(|c| c.len_utf16() as f64)
                    .sum::<f64>();
        }
        off += l.encode_utf16().count() as f64;
    }
    off
}

pub(crate) fn icon(kind: &str, shape: &str) -> &'static str {
    if shape == "database" || shape == "cylinder" {
        return "database";
    }
    match kind {
        "person" => "person",
        "system" => "system",
        "container" => "container",
        "component" => "component",
        _ => "code",
    }
}

pub(crate) fn kind_name(kind: &str, form: Option<&str>, external: bool, language: &str) -> String {
    let name = match (kind, language) {
        ("person", "id") => "Orang",
        ("system", "id") => "Sistem",
        ("component", "id") => "Komponen",
        ("person", _) => "Person",
        ("system", _) => "System",
        ("container", _) => "Container",
        ("component", _) => "Component",
        (_, "id") => form.unwrap_or("Kode"),
        _ => form.unwrap_or("Code"),
    };
    match (external, language) {
        (true, "id") => format!("{name} eksternal"),
        (true, _) => format!("External {name}"),
        (false, _) => name.to_string(),
    }
}

pub(crate) fn child_summary(tree: &Tree, id: &str, language: &str) -> String {
    let mut counts = HashMap::new();
    for child in tree.children(Some(id)).iter().filter_map(|id| tree.node(id)) {
        *counts.entry(child.kind).or_insert(0usize) += 1;
    }
    vocab::KINDS
        .iter()
        .filter_map(|kind| {
            let kind = kind.as_str();
            let &count = counts.get(kind)?;
            let label = match (kind, language, count) {
                ("person", "id", _) => "orang",
                ("system", "id", _) => "sistem",
                ("component", "id", _) => "komponen",
                ("container", "id", _) => "container",
                (_, "id", _) => "kode",
                ("person", _, 1) => "person",
                ("person", _, _) => "people",
                ("system", _, 1) => "system",
                ("system", _, _) => "systems",
                ("container", _, 1) => "container",
                ("container", _, _) => "containers",
                ("component", _, 1) => "component",
                ("component", _, _) => "components",
                (_, _, 1) => "code element",
                _ => "code elements",
            };
            Some(format!("{count} {label}"))
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn rank(kind: &str) -> u8 {
    match kind {
        "person" | "system" => 1,
        "container" => 2,
        "component" => 3,
        _ => 4,
    }
}

/// The files the compiler reads starting from `entry`: the entry and everything it imports or amends.
pub fn used_files(entry: &str, files: &HashMap<String, String>) -> Vec<String> {
    if !files.contains_key(entry) {
        return vec![];
    }
    parse(entry, files).files.into_iter().map(|f| f.name).collect()
}

pub fn parse(entry: &str, files: &HashMap<String, String>) -> dim::Output {
    let entry_text = files.get(entry).map_or("", String::as_str);
    dim::compile_with(entry, entry_text, &MemLoader { files: files.clone() })
}

pub fn full_layout(model: &dim::model::Model) -> ZoomLayout {
    ZoomLayout::new(&Tree::new(model))
}

/// Compile the project's `files` from `entry`, and lay the map out for `zoom` (screen pixels per map unit)
/// with `flow` lit. `prev` is what was open at the last ask.
pub fn compile(
    entry: &str,
    files: &HashMap<String, String>,
    zoom: f32,
    flow: &str,
    prev: &HashSet<String>,
) -> Compiled {
    let out = parse(entry, files);
    let Some(model) = &out.model else {
        return Compiled::empty();
    };
    render(&out, &full_layout(model), zoom, flow, prev, "en")
}

pub fn diagnostics(out: &dim::Output) -> Vec<ViewDiag> {
    out.diagnostics
        .iter()
        .map(|d| {
            let file = &out.files[d.span.file as usize];
            let (line, col) = file.line_col(d.span.start);
            ViewDiag {
                severity: match d.severity {
                    Severity::Error => "error",
                    Severity::Warning => "warning",
                },
                code: d.code.to_string(),
                message: d.message.clone(),
                file: file.name.clone(),
                line: line as f64,
                col: col as f64,
                start: utf16_at(&file.text, d.span.start),
                end: utf16_at(&file.text, d.span.end.max(d.span.start + 1)),
            }
        })
        .collect()
}

pub fn render(
    out: &dim::Output,
    camera: &ZoomLayout,
    zoom: f32,
    flow: &str,
    prev: &HashSet<String>,
    language: &str,
) -> Compiled {
    let Some(model) = &out.model else {
        return Compiled::empty();
    };
    let zoom = zoom.clamp(0.02, 16.0);
    let tree = Tree::new(model);
    let open = camera.expanded(&tree, zoom, prev);
    let projection = project_map(&tree, camera.project(&tree, &open), &open, Some(flow));
    let mut boxes = Vec::new();
    let mut deepest = 1;
    for b in &projection.layout.boxes {
        let Some(node) = tree.node(&b.id) else { continue };
        let kind = if b.member.is_some() {
            "member"
        } else if open.contains(&node.id) {
            if b.card {
                "card"
            } else {
                "region"
            }
        } else {
            "place"
        };
        if kind != "member" {
            deepest = deepest.max(rank(node.kind));
        }
        let summary = node
            .description
            .clone()
            .unwrap_or_else(|| child_summary(&tree, &node.id, language));
        let s = &node.span;
        let ftext = out
            .files
            .iter()
            .find(|f| f.name == s.file)
            .map(|f| f.text.as_str())
            .unwrap_or("");
        let code = node.code.as_ref();
        boxes.push(ViewBox {
            id: b.id.clone(),
            x: b.x as f64,
            y: b.y as f64,
            w: b.w as f64,
            h: b.h as f64,
            kind,
            name: node.name.clone(),
            kind_label: kind_name(node.kind, code.and_then(|c| c.form.as_deref()), node.external, language),
            detail: node
                .tech
                .clone()
                .or_else(|| code.and_then(|c| c.ty.clone()))
                .unwrap_or_default(),
            icon: icon(node.kind, &node.shape),
            node: node.kind,
            depth: b.depth as f64,
            file: s.file.clone(),
            start: utf16_line_col(ftext, s.line, s.col),
            end: utf16_line_col(ftext, s.end_line, s.end_col),
            line: s.line as f64,
            description: node.description.clone().unwrap_or_default(),
            summary,
        });
    }

    let badges: HashMap<_, _> = projection.badges.iter().map(|badge| (badge.route, badge)).collect();
    let edges = projection
        .routes
        .iter()
        .enumerate()
        .filter_map(|(i, route)| {
            let e = &route.edge;
            let g = route.geometry?;
            let mut labels: Vec<String> = Vec::new();
            for l in &e.labels {
                if !labels.contains(l) {
                    labels.push(l.clone());
                }
            }
            let badge = badges.get(&i);
            let name = |id: &str| tree.node(id).map(|n| n.name.clone()).unwrap_or_default();
            Some(ViewEdge {
                id: format!("{}>{}", e.from, e.to),
                from: e.from.clone(),
                to: e.to.clone(),
                from_name: name(&e.from),
                to_name: name(&e.to),
                sources: e.sources.join("\n"),
                d: g.curve.svg_path(),
                head: g.curve.svg_head(zoom),
                in_flow: route.in_flow,
                structural: e.structural,
                label: labels.join(" · "),
                step: badge.map(|b| b.text.clone()).unwrap_or_default(),
                lx: badge.map_or(g.mid.x, |b| b.at.x) as f64,
                ly: badge.map_or(g.mid.y, |b| b.at.y) as f64,
            })
        })
        .collect();

    let flows = model
        .flows
        .iter()
        .map(|f| ViewFlow {
            id: f.id.clone(),
            name: f.name.clone(),
            steps: f.steps.len() as f64,
        })
        .collect();

    let full = camera.full();
    let rects = full
        .boxes
        .iter()
        .map(|b| ViewRect {
            reveal_scale: camera.reveal_scale(&tree, &b.id) as f64,
            id: b.id.clone(),
            x: b.x as f64,
            y: b.y as f64,
            w: b.w as f64,
            h: b.h as f64,
        })
        .collect();

    Compiled {
        width: full.width as f64,
        height: full.height as f64,
        boxes,
        edges,
        flows,
        rects,
        level_label: kind_name(
            ["system", "container", "component", "code"][(deepest as usize).clamp(1, 4) - 1],
            None,
            false,
            language,
        ),
        open,
    }
}

/// A word that opens a definition, so the identifier after it is the defined name: an element kind or `flow`.
fn is_definer(word: &str) -> bool {
    dim::ast::Kind::from_keyword(word).is_some() || word == "flow"
}

/// Any other keyword: a statement's (`import`, `extend`, …) or a reserved one (`this`).
fn is_keyword(word: &str) -> bool {
    [vocab::STATEMENT_KEYWORDS, vocab::FUTURE_KEYWORDS]
        .iter()
        .any(|list| list.contains(&word))
}

/// The language's attributes and named values, gathered once from `dim::vocab`.
static ATTRIBUTES: LazyLock<Vec<&'static str>> = LazyLock::new(vocab::attributes);
static VALUES: LazyLock<Vec<&'static str>> = LazyLock::new(vocab::values);

/// An attribute: an element's, a relation's, a flow's, a `code` element's, and an endpoint's and its scope's.
fn is_attribute(word: &str) -> bool {
    ATTRIBUTES.contains(&word)
}

/// A value the language names: a relation's `op`, a data direction, a shape, a code form, a visibility, an
/// HTTP method or an auth scheme (except `none` and `cookie`, which read as plain words).
fn is_constant(word: &str) -> bool {
    VALUES.contains(&word) && word != "none" && word != "cookie"
}

/// Colour runs for the code field, using the same categories as the docs' grammar
/// (`public/apps/docs/src/code/dim.tmLanguage.json`).
pub fn highlight(text: &str) -> Vec<Span16> {
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut u16_at = Vec::with_capacity(chars.len() + 1);
    let mut acc = 0.0;
    for &(_, c) in &chars {
        u16_at.push(acc);
        acc += c.len_utf16() as f64;
    }
    u16_at.push(acc);
    let mut spans = Vec::new();
    let mut push = |name: &'static str, a: usize, b: usize, u: &Vec<f64>| {
        if b > a {
            spans.push(Span16 {
                name,
                start: u[a],
                end: u[b],
            });
        }
    };
    let at = |i: usize| chars.get(i).map(|&(_, c)| c).unwrap_or('\0');
    let rest = |i: usize| -> &str { chars.get(i).map(|&(b, _)| &text[b..]).unwrap_or("") };
    let mut defining = false;
    let mut i = 0;
    while i < chars.len() {
        let c = at(i);
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        if rest(i).starts_with("//") {
            let s = i;
            while i < chars.len() && at(i) != '\n' {
                i += 1;
            }
            push("comment", s, i, &u16_at);
            continue;
        }
        if rest(i).starts_with("/*") {
            let s = i;
            i += 2;
            while i < chars.len() && !rest(i).starts_with("*/") {
                i += 1;
            }
            i = (i + 2).min(chars.len());
            push("comment", s, i, &u16_at);
            continue;
        }
        if rest(i).starts_with("\"\"\"") {
            let s = i;
            i += 3;
            while i < chars.len() && !rest(i).starts_with("\"\"\"") {
                i += 1;
            }
            i = (i + 3).min(chars.len());
            push("string", s, i, &u16_at);
            defining = false;
            continue;
        }
        if c == '"' {
            let s = i;
            i += 1;
            while i < chars.len() && at(i) != '"' && at(i) != '\n' {
                if at(i) == '\\' {
                    i += 1;
                }
                i += 1;
            }
            i = (i + 1).min(chars.len());
            push("string", s, i, &u16_at);
            defining = false;
            continue;
        }
        if rest(i).starts_with("->") || rest(i).starts_with("::") {
            push("route", i, i + 2, &u16_at);
            i += 2;
            continue;
        }
        if c.is_alphanumeric() || c == '_' {
            let s = i;
            while i < chars.len() && (at(i).is_alphanumeric() || at(i) == '_') {
                i += 1;
            }
            let word: String = chars[s..i].iter().map(|&(_, c)| c).collect();
            let after = rest(i).trim_start();
            let path = after.starts_with("->")
                || after.starts_with('.')
                || (after.starts_with(':') && !after.starts_with("::"));
            let prev_dot = s > 0 && at(s - 1) == '.';
            if defining {
                push("def", s, i, &u16_at);
                defining = false;
            } else if !path && !prev_dot && is_definer(&word) {
                push("kind", s, i, &u16_at);
                defining = true;
            } else if after.starts_with(':') && !after.starts_with("::") && !prev_dot {
                push("label", s, i, &u16_at);
            } else if !prev_dot && (word == "this" || (!path && is_keyword(&word))) {
                push("keyword", s, i, &u16_at);
            } else if !path && !prev_dot && is_attribute(&word) {
                push("attr", s, i, &u16_at);
            } else if !path && !prev_dot && (is_constant(&word) || word.chars().all(|c| c.is_ascii_digit())) {
                push("constant", s, i, &u16_at);
            }
            continue;
        }
        i += 1;
    }
    spans
}

/// Where the caret is, for the code field: its line (from 1), and the bracket beside it with the one it
/// pairs with. `pos` is a UTF-16 offset. Brackets inside strings and comments do not count.
pub struct CaretInfo {
    pub line: f64,
    pub brackets: Vec<Span16>,
}

pub fn caret(text: &str, pos: f64) -> CaretInfo {
    let pos = pos.max(0.0) as usize;
    // Every bracket outside strings and comments, by UTF-16 offset.
    let mut found: Vec<(usize, char)> = Vec::new();
    let mut line = 1;
    let chars: Vec<char> = text.chars().collect();
    let mut at = 0; // UTF-16 offset of chars[i]
    let mut i = 0;
    let starts = |i: usize, s: &str| s.chars().enumerate().all(|(k, c)| chars.get(i + k) == Some(&c));
    // Skip `chars[i..]` up to and past `end`, counting lines and UTF-16 units on the way.
    fn skip(chars: &[char], i: &mut usize, at: &mut usize, line: &mut usize, pos: usize, end: &str) {
        let n = end.chars().count();
        while *i < chars.len() {
            if end != "\n" && chars[*i..].iter().take(n).copied().eq(end.chars()) {
                for _ in 0..n {
                    *at += chars[*i].len_utf16();
                    *i += 1;
                }
                return;
            }
            if chars[*i] == '\n' {
                if end == "\n" {
                    return;
                }
                if *at < pos {
                    *line += 1;
                }
            }
            if chars[*i] == '\\' && end == "\"" {
                *at += 1;
                *i += 1;
                if *i >= chars.len() {
                    return;
                }
            }
            *at += chars[*i].len_utf16();
            *i += 1;
        }
    }
    while i < chars.len() {
        let c = chars[i];
        if c == '\n' && at < pos {
            line += 1;
        }
        if starts(i, "//") {
            skip(&chars, &mut i, &mut at, &mut line, pos, "\n");
            continue;
        }
        if starts(i, "/*") {
            at += 2;
            i += 2;
            skip(&chars, &mut i, &mut at, &mut line, pos, "*/");
            continue;
        }
        if starts(i, "\"\"\"") {
            at += 3;
            i += 3;
            skip(&chars, &mut i, &mut at, &mut line, pos, "\"\"\"");
            continue;
        }
        if c == '"' {
            at += 1;
            i += 1;
            skip(&chars, &mut i, &mut at, &mut line, pos, "\"");
            continue;
        }
        if matches!(c, '{' | '}' | '(' | ')' | '[' | ']') {
            found.push((at, c));
        }
        at += c.len_utf16();
        i += 1;
    }
    // The bracket just before the caret, else the one just after it.
    let near = found
        .iter()
        .position(|&(p, _)| p + 1 == pos)
        .or_else(|| found.iter().position(|&(p, _)| p == pos));
    let mut brackets = Vec::new();
    if let Some(k) = near {
        let (p, c) = found[k];
        let (open, close, forward) = match c {
            '{' => ('{', '}', true),
            '(' => ('(', ')', true),
            '[' => ('[', ']', true),
            '}' => ('{', '}', false),
            ')' => ('(', ')', false),
            _ => ('[', ']', false),
        };
        let mut depth = 0i32;
        let others: Box<dyn Iterator<Item = &(usize, char)>> = match forward {
            true => Box::new(found[k + 1..].iter()),
            false => Box::new(found[..k].iter().rev()),
        };
        let mate = others.filter(|(_, x)| *x == open || *x == close).find(|(_, x)| {
            let same = *x == if forward { open } else { close };
            if same {
                depth += 1;
                false
            } else if depth == 0 {
                true
            } else {
                depth -= 1;
                false
            }
        });
        if let Some(&(q, _)) = mate {
            for at in [p, q] {
                brackets.push(Span16 {
                    name: "bracket",
                    start: at as f64,
                    end: (at + 1) as f64,
                });
            }
        }
    }
    CaretInfo {
        line: line as f64,
        brackets,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spans(text: &str) -> Vec<(&'static str, String)> {
        let u: Vec<u16> = text.encode_utf16().collect();
        highlight(text)
            .into_iter()
            .map(|s| {
                (
                    s.name,
                    String::from_utf16(&u[s.start as usize..s.end as usize]).unwrap(),
                )
            })
            .collect()
    }

    #[test]
    fn endpoints_are_coloured() {
        let got = spans("code get \"get()\" { form endpoint; http GET \"/a\"; status 201; auth bearer; }");
        for want in [
            ("attr", "form"),
            ("constant", "endpoint"),
            ("attr", "http"),
            ("constant", "GET"),
            ("attr", "status"),
            ("constant", "201"),
            ("attr", "auth"),
            ("constant", "bearer"),
        ] {
            assert!(got.contains(&(want.0, want.1.to_string())), "{want:?} in {got:?}");
        }
    }

    #[test]
    fn version_source_unset_and_scope_paths_are_coloured() {
        let got = spans(r#"dim "0.5"; extend shop { unset source; this->this.db; }"#);
        for (mark, text) in [
            ("keyword", "dim"),
            ("keyword", "unset"),
            ("attr", "source"),
            ("route", "->"),
        ] {
            assert!(got.contains(&(mark, text.to_string())), "{got:?}");
        }
        assert_eq!(
            got.iter()
                .filter(|(mark, word)| *mark == "keyword" && word == "this")
                .count(),
            2
        );
    }

    #[test]
    fn the_caret_finds_its_line_and_bracket_pair() {
        let text = "system a {\n  container b \"}\" { x; }\n}\n";
        // After the first `{`: its pair is the last `}`; the `}` in the string does not count.
        let c = caret(text, 10.0);
        assert_eq!(c.line, 1.0);
        let at: Vec<f64> = c.brackets.iter().map(|b| b.start).collect();
        assert_eq!(at, [9.0, text.rfind('}').unwrap() as f64]);
        // Before the inner `{` on line 2.
        let inner = text.find("{ x").unwrap();
        let c = caret(text, inner as f64);
        assert_eq!(c.line, 2.0);
        assert_eq!(c.brackets.len(), 2);
        assert_eq!(c.brackets[1].start, text.find("; }").unwrap() as f64 + 2.0);
        // No bracket beside the caret, or one without a pair.
        assert!(caret(text, 3.0).brackets.is_empty());
        assert!(caret("a { b", 3.0).brackets.is_empty());
        assert_eq!(caret("é\n// {\n{", 9.0).line, 3.0);
    }
}
