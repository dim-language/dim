//! dim → what the view draws: the map (boxes, arrows, step numbers), diagnostics, and
//! highlight spans for the code field. Plain Rust; lib.rs turns it into Contract shapes.
//!
//! The map zooms like a street map. Every box is laid out once, with everything open, so a
//! box never moves; the zoom only decides how much is shown. An element opens when its
//! smallest child would be wide enough on screen to read, and closes again a little below
//! that (hysteresis), so a pinch that stops on the line does not flicker.

use std::collections::{HashMap, HashSet};

use dim::diag::Severity;
use dim::load::MemLoader;
use dim_map::geometry::{geometry, Curve};
use dim_map::layout::{layout, MapBox};
use dim_map::Tree;

/// An element opens when each of its children gets this much screen area (px²) and its smallest
/// child is at least `MIN_CHILD` px wide on screen; it closes again at `HOLD` of both (hysteresis).
const AREA_PER_CHILD: f32 = 22_400.0;
const MIN_CHILD: f32 = 72.0;
const HOLD: f32 = 0.85;
/// A member row counts as this many times its height wide: a class opens when its rows are ~24 px tall.
const ROW_AS_WIDTH: f32 = 3.0;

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
    pub ok: bool,
    pub width: f64,
    pub height: f64,
    pub boxes: Vec<ViewBox>,
    pub edges: Vec<ViewEdge>,
    pub diags: Vec<ViewDiag>,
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
            ok: true,
            width: 0.0,
            height: 0.0,
            boxes: vec![],
            edges: vec![],
            diags: vec![],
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

pub(crate) fn kind_name(kind: &str, form: Option<&str>, external: bool) -> String {
    let name = match kind {
        "person" => "Orang",
        "system" => "Sistem",
        "container" => "Container",
        "component" => "Komponen",
        _ => form.unwrap_or("kode"),
    };
    format!("{name}{}", if external { " eksternal" } else { "" })
}

fn rank(kind: &str) -> u8 {
    match kind {
        "person" | "system" => 1,
        "container" => 2,
        "component" => 3,
        _ => 4,
    }
}

fn n(v: f32) -> String {
    let r = (v * 10.0).round() / 10.0;
    if r.fract() == 0.0 {
        format!("{}", r as i64)
    } else {
        format!("{r}")
    }
}

fn path_of(c: &Curve) -> String {
    match *c {
        Curve::Line(p, q) => format!("M{} {} L{} {}", n(p.x), n(p.y), n(q.x), n(q.y)),
        Curve::Quad(p, k, q) => format!("M{} {} Q{} {} {} {}", n(p.x), n(p.y), n(k.x), n(k.y), n(q.x), n(q.y)),
        Curve::Cubic(p, a, b, q) => format!(
            "M{} {} C{} {} {} {} {} {}",
            n(p.x),
            n(p.y),
            n(a.x),
            n(a.y),
            n(b.x),
            n(b.y),
            n(q.x),
            n(q.y)
        ),
    }
}

/// The arrowhead, sized in screen pixels: `scale` is map units per screen pixel.
fn head_of(c: &Curve, scale: f32) -> String {
    let q = c.end();
    let (dx, dy) = c.end_direction();
    let (len, half) = (8.0 * scale, 4.0 * scale);
    let (bx, by) = (q.x - dx * len, q.y - dy * len);
    let (px, py) = (-dy * half, dx * half);
    format!(
        "M{} {} L{} {} L{} {} Z",
        n(q.x),
        n(q.y),
        n(bx + px),
        n(by + py),
        n(bx - px),
        n(by - py)
    )
}

/// Open `id` when its children get enough room on screen at `zoom`, then decide its children.
fn decide<'a>(
    tree: &Tree<'a>,
    id: &'a str,
    by_id: &HashMap<&str, &MapBox>,
    zoom: f32,
    prev: &HashSet<String>,
    open: &mut HashSet<String>,
) {
    if !tree.has_children(id) {
        return;
    }
    let (Some(me), kids) = (by_id.get(id), tree.children(Some(id))) else {
        return;
    };
    let smallest = kids
        .iter()
        .filter_map(|k| by_id.get(k))
        .map(|b| if b.member.is_some() { b.h * ROW_AS_WIDTH } else { b.w })
        .fold(f32::MAX, f32::min);
    if smallest == f32::MAX {
        return;
    }
    let hold = if prev.contains(id) { HOLD } else { 1.0 };
    let area = me.w * me.h * zoom * zoom / kids.len() as f32;
    if area >= AREA_PER_CHILD * hold && smallest * zoom >= MIN_CHILD * hold {
        open.insert(id.to_string());
        for k in kids {
            decide(tree, k, by_id, zoom, prev, open);
        }
    }
}

/// The files the compiler reads starting from `entry`: the entry and everything it imports or amends.
pub fn used_files(entry: &str, files: &HashMap<String, String>) -> Vec<String> {
    let Some(entry_text) = files.get(entry) else {
        return vec![];
    };
    let out = dim::compile_with(entry, entry_text, &MemLoader { files: files.clone() });
    out.files.iter().map(|f| f.name.clone()).collect()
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
    let entry_text = files.get(entry).cloned().unwrap_or_default();
    let out = dim::compile_with(entry, &entry_text, &MemLoader { files: files.clone() });
    let zoom = zoom.clamp(0.02, 16.0);

    let diags = out
        .diagnostics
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
        .collect();

    let Some(model) = out.model else {
        return Compiled {
            ok: false,
            width: 0.0,
            height: 0.0,
            boxes: vec![],
            edges: vec![],
            diags,
            flows: vec![],
            rects: vec![],
            level_label: String::new(),
            open: prev.clone(),
        };
    };
    let tree = Tree::new(&model);

    // One layout, everything open: the map's fixed geography.
    let all = tree.expanded_for_level(4);
    let full = layout(&tree, &all);
    let by_id: HashMap<&str, &MapBox> = full.boxes.iter().map(|b| (b.id.as_str(), b)).collect();

    let mut open = HashSet::new();
    for top in tree.children(None) {
        decide(&tree, top, &by_id, zoom, prev, &mut open);
    }

    // What shows at this zoom: every box whose ancestors are all open.
    let mut boxes = Vec::new();
    let mut deepest = 1;
    let mut shown: Vec<&MapBox> = Vec::new();
    for b in &full.boxes {
        let Some(node) = tree.node(&b.id) else { continue };
        if tree.visible(&open, node.id.as_str()) != node.id.as_str() {
            continue;
        }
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
        if kind == "place" || kind == "member" {
            shown.push(b);
        }
        let kids = tree.children(Some(node.id.as_str()));
        let summary = node.description.clone().unwrap_or_else(|| {
            if kids.is_empty() {
                String::new()
            } else {
                let kind = tree
                    .node(kids[0])
                    .map(|k| kind_name(k.kind, None, false))
                    .unwrap_or_default();
                format!("{} {}", kids.len(), kind.to_lowercase())
            }
        });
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
            kind_label: kind_name(node.kind, code.and_then(|c| c.form.as_deref()), node.external),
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

    // Arrows between what shows: the relations lifted to it, routed around the closed boxes.
    let lifted = tree.lift_edges(&open);
    let steps: HashMap<usize, Vec<usize>> = match (!flow.is_empty()).then(|| tree.flow(flow)).flatten() {
        Some(f) => {
            let mut m: HashMap<usize, Vec<usize>> = HashMap::new();
            for (i, s) in tree.lift_flow(f, &lifted).iter().enumerate() {
                m.entry(s.route).or_default().push(i + 1);
            }
            m
        }
        None => HashMap::new(),
    };
    let scale = 1.0 / zoom;
    let edges = lifted
        .iter()
        .enumerate()
        .filter_map(|(i, e)| {
            let (a, b) = (by_id.get(e.from.as_str())?, by_id.get(e.to.as_str())?);
            let g = geometry(a, b, &shown);
            let mut labels: Vec<String> = Vec::new();
            for l in &e.labels {
                if !labels.contains(l) {
                    labels.push(l.clone());
                }
            }
            let step = steps.get(&i);
            let name = |id: &str| tree.node(id).map(|n| n.name.clone()).unwrap_or_default();
            Some(ViewEdge {
                id: format!("{}>{}", e.from, e.to),
                from: e.from.clone(),
                to: e.to.clone(),
                from_name: name(&e.from),
                to_name: name(&e.to),
                sources: e.sources.join("\n"),
                d: path_of(&g.curve),
                head: head_of(&g.curve, scale),
                in_flow: step.is_some(),
                structural: e.structural,
                label: labels.join(" · "),
                step: step
                    .map(|v| v.iter().map(usize::to_string).collect::<Vec<_>>().join(","))
                    .unwrap_or_default(),
                lx: g.mid.x as f64,
                ly: g.mid.y as f64,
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

    let rects = full
        .boxes
        .iter()
        .filter(|b| b.member.is_none())
        .map(|b| ViewRect {
            id: b.id.clone(),
            x: b.x as f64,
            y: b.y as f64,
            w: b.w as f64,
            h: b.h as f64,
        })
        .collect();

    Compiled {
        ok: true,
        width: full.width as f64,
        height: full.height as f64,
        boxes,
        edges,
        diags,
        flows,
        rects,
        level_label: ["Sistem", "Container", "Komponen", "Kode"][(deepest as usize).clamp(1, 4) - 1].to_string(),
        open,
    }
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

/// Colour runs for the code field, the same categories as the web editor's CodeMirror mode.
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
            while i < chars.len() && (at(i).is_alphanumeric() || at(i) == '_' || at(i) == '-') {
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
            } else if !path && !prev_dot && (KINDS.contains(&word.as_str()) || word == "flow") {
                push("kind", s, i, &u16_at);
                defining = true;
            } else if after.starts_with(':') && !after.starts_with("::") && !prev_dot {
                push("label", s, i, &u16_at);
            } else if !path && !prev_dot && KEYWORDS.contains(&word.as_str()) {
                push("keyword", s, i, &u16_at);
            } else if !path && !prev_dot && ATTRIBUTES.contains(&word.as_str()) {
                push("attr", s, i, &u16_at);
            } else if !path && !prev_dot && CONSTANTS.contains(&word.as_str()) {
                push("constant", s, i, &u16_at);
            }
            continue;
        }
        i += 1;
    }
    spans
}
