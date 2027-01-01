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
use dim::i18n::Lang;
use dim::load::MemLoader;
use dim::map::text::{self, child_summary, kind_name};
use dim::map::{project_map_at_zoom, scene_boxes, BoxKind, Tree, ZoomLayout};
use dim::vocab;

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
    /// Its kind's icon in the editor: "person", "system", "container", "component", "endpoint" or "code".
    pub icon: &'static str,
    /// The icon its `style` in `dim.config` gives it (SPEC §5.7), or "".
    pub mark: &'static str,
    /// The background its `style` gives it (SPEC §5.8): "neutral", "accent", "blue", …
    pub tone: &'static str,
    /// Palette key shared by a region and its unstyled leaves.
    pub stripe: &'static str,
    /// External: drawn dashed, whatever its style.
    pub external: bool,
    /// Its keyword in the language: "person", "system", "container", "endpoint", "class", …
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
    pub contents: Vec<String>,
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
    pub message_id: String,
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
    pub environment: String,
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
            environment: String::new(),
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

/// Each visible box needs both ends of its source range in the host's UTF-16 coordinates.
struct SourceLines<'a> {
    lines: Vec<(usize, &'a str)>,
    end: usize,
}

impl<'a> SourceLines<'a> {
    fn new(text: &'a str) -> Self {
        let mut end = 0;
        let lines = text
            .split_inclusive('\n')
            .map(|line| {
                let start = end;
                end += line.encode_utf16().count();
                (start, line)
            })
            .collect();
        Self { lines, end }
    }

    fn offset(&self, line: usize, col: usize) -> f64 {
        let Some(&(start, text)) = line.checked_sub(1).and_then(|i| self.lines.get(i)) else {
            return self.end as f64;
        };
        (start
            + text
                .chars()
                .take(col.saturating_sub(1))
                .map(char::len_utf16)
                .sum::<usize>()) as f64
    }
}

fn rank(keyword: &str) -> u8 {
    match keyword {
        "person" | "system" => 1,
        "container" => 2,
        "component" => 3,
        _ => 4,
    }
}

/// The editor's icon for an element's kind, in the tree, Rincian and a box with no style icon.
pub fn kind_icon(keyword: &str) -> &'static str {
    match keyword {
        "node" => "system",
        "deploy" => "container",
        "infra" => "component",
        "person" => "person",
        "system" => "system",
        "container" => "container",
        "component" => "component",
        "endpoint" => "endpoint",
        _ => "code",
    }
}

/// Where element `id` is written, as the compiler reports it.
pub fn span_of<'a>(model: &'a dim::model::Model, id: &str) -> Option<&'a dim::model::SourceSpan> {
    model.spans.as_ref()?.elements.get(id)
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
    ZoomLayout::with_label_targets(&Tree::new(model), 0.45)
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
                },
                code: d.code.to_string(),
                message: d.message.clone(),
                message_id: d.message_id.clone(),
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
    let lang = Lang::parse(language);
    let open = camera.expanded(&tree, zoom, prev);
    let projection = project_map_at_zoom(&tree, camera.project(&tree, &open), &open, Some(flow), zoom);
    let mut boxes = Vec::new();
    let mut deepest = 1;
    let sources: HashMap<_, _> = out
        .files
        .iter()
        .map(|file| (file.name.as_str(), SourceLines::new(&file.text)))
        .collect();
    // Scene boxes put parents first. Pick a stable colour from the full group id,
    // independent of which siblings are visible or where the camera is.
    let mut groups = HashMap::new();
    for scene in scene_boxes(&tree, projection.layout.boxes, lang) {
        // A field or variant row is not an element: it is written where its card is.
        let owner = scene
            .rect
            .field
            .as_ref()
            .and(scene.rect.member.as_deref())
            .unwrap_or(&scene.rect.id);
        let Some(node) = tree.node(owner) else { continue };
        let kind = match scene.kind {
            BoxKind::Member => "member",
            BoxKind::Card => "card",
            BoxKind::Region => "region",
            BoxKind::Place { .. } => "place",
        };
        if kind != "member" {
            deepest = deepest.max(rank(node.keyword()));
        }
        let description = node.base().description.clone().unwrap_or_default();
        let summary = match &description {
            d if !d.is_empty() => d.clone(),
            _ => child_summary(&tree, node.id(), lang),
        };
        let (file, start, end, line) = match span_of(model, owner) {
            Some(s) => {
                let source = sources.get(s.file.as_str());
                (
                    s.file.clone(),
                    source.map_or(0.0, |f| f.offset(s.line, s.col)),
                    source.map_or(0.0, |f| f.offset(s.end_line, s.end_col)),
                    s.line as f64,
                )
            }
            None => (String::new(), 0.0, 0.0, 0.0),
        };
        let tone = scene.appearance.background.as_str();
        let stripe = if tone != "neutral" {
            tone
        } else if !tree.children(Some(owner)).is_empty() {
            const PALETTE: [&str; 7] = ["blue", "teal", "green", "purple", "pink", "orange", "info"];
            let index = owner.bytes().fold(0usize, |n, b| (n * 31 + b as usize) % PALETTE.len());
            PALETTE[index]
        } else {
            node.parent().and_then(|p| groups.get(p).copied()).unwrap_or("neutral")
        };
        if kind == "region" || kind == "card" {
            groups.insert(node.id(), stripe);
        }
        boxes.push(ViewBox {
            id: scene.rect.id.clone(),
            x: scene.rect.x as f64,
            y: scene.rect.y as f64,
            w: scene.rect.w as f64,
            h: scene.rect.h as f64,
            kind,
            name: scene.text,
            kind_label: scene.kind_label,
            detail: scene.detail.unwrap_or_default(),
            icon: kind_icon(node.keyword()),
            mark: scene.appearance.icon.map_or("", |i| i.as_str()),
            tone,
            stripe,
            external: scene.external,
            node: node.keyword(),
            depth: scene.rect.depth as f64,
            file,
            start,
            end,
            line,
            description,
            summary,
            contents: if kind == "place" && scene.rect.w * zoom >= 104. {
                // Leave space for the title and up to three lines of description.
                let capacity = ((scene.rect.h * zoom - 126.) / 20.).clamp(0., 12.) as usize;
                tree.children(Some(owner))
                    .iter()
                    .filter_map(|id| tree.node(id))
                    .take(capacity)
                    .map(|child| child.name().to_owned())
                    .collect()
            } else {
                Vec::new()
            },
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
            let label = match e.sources.len() {
                1 => text::route_label(&tree, e, lang).unwrap_or_default(),
                n => text::relations(n, lang),
            };
            let badge = badges.get(&i);
            let name = |id: &str| tree.node(id).map(|n| n.name().to_string()).unwrap_or_default();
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
                label,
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
            steps: f.all_steps().len() as f64,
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
        environment: String::new(),
        width: full.width as f64,
        height: full.height as f64,
        boxes,
        edges,
        flows,
        rects,
        level_label: kind_name(
            ["system", "container", "component", "code"][(deepest as usize).clamp(1, 4) - 1],
            false,
            lang,
        ),
        open,
    }
}

/// Use the same canvas and source ranges for projected environment boxes.
pub fn deployment(
    out: &dim::Output,
    map: &dim::map::DeploymentMap<'_>,
    camera: &ZoomLayout,
    zoom: f32,
    prev: &HashSet<String>,
    language: &str,
) -> Compiled {
    let lang = Lang::parse(language);
    let zoom = zoom.clamp(0.02, 16.);
    let open = map.expanded_at_zoom(camera, zoom, prev);
    let projection = map.project_at_zoom(camera, &open, zoom, lang);
    let boxes: Vec<_> = projection
        .boxes
        .into_iter()
        .map(|b| {
            let scene = b.scene;
            let r = scene.rect;
            let node = map.keyword(&r.id).unwrap_or_default();
            let place = super::presentation::place(out, map.place(&r.id));
            let tone = scene.appearance.background.as_str();
            let detail = scene.detail.unwrap_or_default();
            let summary = scene.description.clone().unwrap_or_else(|| detail.clone());
            ViewBox {
                id: r.id,
                x: r.x as f64,
                y: r.y as f64,
                w: r.w as f64,
                h: r.h as f64,
                kind: if r.region { "region" } else { "place" },
                name: scene.text,
                kind_label: scene.kind_label,
                detail,
                icon: kind_icon(node),
                mark: scene.appearance.icon.map_or("", |i| i.as_str()),
                tone,
                stripe: if tone == "neutral" { "blue" } else { tone },
                external: scene.external,
                node,
                depth: r.depth as f64,
                file: place.file,
                start: place.start,
                end: place.end,
                line: place.line,
                description: scene.description.unwrap_or_default(),
                summary,
                contents: vec![],
            }
        })
        .collect();
    let names: HashMap<_, _> = boxes.iter().map(|b| (b.id.as_str(), b.name.as_str())).collect();
    let edges = projection
        .routes
        .into_iter()
        .map(|route| {
            let e = route.edge;
            let g = route.geometry;
            ViewEdge {
                id: format!("{}>{}", e.from, e.to),
                from_name: names[e.from.as_str()].into(),
                to_name: names[e.to.as_str()].into(),
                from: e.from,
                to: e.to,
                sources: e.sources.join("\n"),
                d: route.path,
                head: g.curve.svg_head(zoom),
                in_flow: false,
                structural: e.structural,
                label: route.label,
                step: String::new(),
                lx: g.mid.x as f64,
                ly: g.mid.y as f64,
            }
        })
        .collect();
    let rects = camera
        .full()
        .boxes
        .iter()
        .map(|r| ViewRect {
            reveal_scale: map.reveal_scale(camera, &r.id) as f64,
            id: r.id.clone(),
            x: r.x as f64,
            y: r.y as f64,
            w: r.w as f64,
            h: r.h as f64,
        })
        .collect();
    Compiled {
        environment: map.environment.id.clone(),
        width: projection.width as f64,
        height: projection.height as f64,
        boxes,
        edges,
        flows: vec![],
        rects,
        level_label: kind_name("environment", false, lang),
        open,
    }
}

/// A word that opens a definition, so the identifier after it is the defined name: an element or deployment
/// kind, or `flow`.
fn is_definer(word: &str) -> bool {
    dim::ast::Kind::from_keyword(word).is_some() || word == "flow"
}

/// The words that start the other statements (`import`, `extend`, `deploy`, `tech`, …) and `this`.
static STATEMENTS: LazyLock<Vec<&'static str>> = LazyLock::new(vocab::statement_keywords);

fn is_keyword(word: &str) -> bool {
    word == "this" || STATEMENTS.contains(&word)
}

/// The language's attributes and named values, gathered once from `dim::vocab`.
static ATTRIBUTES: LazyLock<Vec<&'static str>> = LazyLock::new(vocab::attributes);
static VALUES: LazyLock<Vec<&'static str>> = LazyLock::new(vocab::values);
static TYPES: LazyLock<Vec<&'static str>> = LazyLock::new(vocab::types);

/// An attribute: an element's, a relation's, a flow's, a `code` element's, and an endpoint's and its scope's.
fn is_attribute(word: &str) -> bool {
    ATTRIBUTES.contains(&word)
}

/// A value the language names: a relation's `op`, a data direction, a role, a paradigm, a visibility, an HTTP
/// method or an auth scheme (except `none` and `cookie`, which read as plain words), or a primitive type.
fn is_constant(word: &str) -> bool {
    (VALUES.contains(&word) && word != "none" && word != "cookie") || TYPES.contains(&word)
}

/// Whether the word before `after` is a relation's id: `saveOrder: api -> db`. A member's name before its type
/// (`field id: uuid;`) is followed by `:` too, but its statement has no `->`.
fn is_relation_id(after: &str) -> bool {
    let Some(rest) = after.strip_prefix(':').filter(|r| !r.starts_with(':')) else {
        return false;
    };
    let head = rest.split([';', '{', '}']).next().unwrap_or("");
    head.contains("->")
}

/// Colour runs for the code field, using the same categories as the docs' grammar
/// (`apps/docs/src/code/dim.tmLanguage.json`).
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
            } else if !prev_dot && is_relation_id(after) {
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

    #[test]
    fn group_colour_survives_zoom_and_respects_style() {
        let files = HashMap::from([
            (
                "main.dim".into(),
                r#"dim "0.6";
                system shop "Shop" {
                    container db "DB" { role database; }
                    container web "Web" { role app; }
                }"#
                .into(),
            ),
            (
                "dim.config".into(),
                r#"dim "0.6"; style role app { background pink; }"#.into(),
            ),
        ]);
        let stripe = |zoom, id| {
            compile("main.dim", &files, zoom, "", &HashSet::new())
                .boxes
                .into_iter()
                .find(|b| b.id == id)
                .unwrap()
                .stripe
        };
        let group = stripe(0.1, "shop");
        assert_ne!(group, "neutral");
        assert_eq!(stripe(3., "shop"), group);
        assert_eq!(stripe(3., "shop.db"), group);
        assert_eq!(stripe(3., "shop.web"), "pink");
    }

    #[test]
    fn indexed_source_ranges_match_host_offsets() {
        for text in ["", "a", "🥭é\r\n", "\n𐐀x\ny"] {
            let indexed = SourceLines::new(text);
            for line in 0..6 {
                for col in 0..8 {
                    assert_eq!(indexed.offset(line, col), utf16_line_col(text, line, col));
                }
            }
        }
    }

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
        let got = spans("endpoint fetch \"Fetch\" { http get \"/a\"; returns 201 order; auth bearer; }");
        for want in [
            ("kind", "endpoint"),
            ("def", "fetch"),
            ("attr", "http"),
            ("constant", "get"),
            ("attr", "returns"),
            ("constant", "201"),
            ("attr", "auth"),
            ("constant", "bearer"),
        ] {
            assert!(got.contains(&(want.0, want.1.to_string())), "{want:?} in {got:?}");
        }
    }

    #[test]
    fn relation_ids_types_and_flow_words_are_coloured() {
        let got = spans(
            "saveOrder: api -> db { op write; } record order \"Order\" { field id: uuid[]; } flow f \"F\" { step saveOrder; }",
        );
        for want in [("label", "saveOrder"), ("constant", "uuid"), ("keyword", "step")] {
            assert!(got.contains(&(want.0, want.1.to_string())), "{want:?} in {got:?}");
        }
        assert!(
            !got.contains(&("label", "id".to_string())),
            "a member is not a relation id: {got:?}"
        );
    }

    #[test]
    fn version_source_unset_and_scope_paths_are_coloured() {
        let got = spans(r#"dim "0.6"; extend shop { unset source; this->this.db; }"#);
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
