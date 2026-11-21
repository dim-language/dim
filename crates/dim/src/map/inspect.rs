//! Isi panel samping dari model: pohon elemen, satu elemen, satu alur, dan relasi di balik satu panah.
//! Posisi di sumber dikembalikan sebagai [`SpanOut`] (baris dan kolom karakter, mulai dari 1); tampilan
//! yang butuh offset lain (misalnya UTF-16 untuk textarea) mengubahnya sendiri.

use std::collections::HashSet;

use serde::Serialize;

use crate::code::CodeDetail;
use crate::i18n::Lang;
use crate::map::text;
use crate::map::tree::{Tree, within};
use crate::model::{Edge, Model, SpanOut};

/// Elemen sedalam ini atau lebih dangkal mulai terbuka di pohon: sistem dan container, bukan isinya.
const OPEN_DEPTH: usize = 2;

/// Nama ikon untuk satu elemen: "person", "system", "container", "component", "database" atau "code".
pub fn icon(kind: &str, shape: &str) -> &'static str {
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

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Row {
    pub id: String,
    pub name: String,
    pub depth: usize,
    pub icon: &'static str,
    pub branch: bool,
    pub open: bool,
    pub external: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Child {
    pub id: String,
    pub name: String,
    pub icon: &'static str,
    pub summary: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Link {
    pub id: String,
    pub name: String,
    pub label: String,
    pub incoming: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FlowRef {
    pub id: String,
    pub name: String,
    /// Langkah yang menyentuh elemen ini: "langkah 2–5" / "steps 2–5".
    pub steps: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Crumb {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Element {
    pub id: String,
    pub name: String,
    pub icon: &'static str,
    /// Jenisnya di bahasa dim: "person", "system", "container", "component" atau "code".
    pub node: &'static str,
    /// Yang ikut terhapus kalau elemen ini dihapus: elemen di dalamnya dan relasi yang menyentuhnya.
    pub inside: usize,
    pub touching: usize,
    pub kind_label: String,
    pub tech: String,
    pub description: String,
    pub place: SpanOut,
    pub source: String,
    pub types: Vec<Crumb>,
    /// Leluhurnya, dari yang terluar.
    pub trail: Vec<Crumb>,
    pub children: Vec<Child>,
    pub links: Vec<Link>,
    pub flows: Vec<FlowRef>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StepRow {
    pub n: usize,
    pub label: String,
    /// "A → B", atau "Di dalam X" kalau kedua ujungnya sama.
    pub route: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FlowInfo {
    pub id: String,
    pub name: String,
    pub description: String,
    pub place: SpanOut,
    pub steps: Vec<StepRow>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Relation {
    /// Id relasi: yang ditulis (`charge:`) atau buatan compiler (`a->b#0`).
    pub id: String,
    pub from: String,
    pub to: String,
    pub label: String,
    pub op: String,
    pub tech: String,
    pub place: SpanOut,
    pub types: Vec<Crumb>,
}

fn type_links<'a>(tree: &Tree, refs: impl Iterator<Item = &'a String>) -> Vec<Crumb> {
    let mut seen = HashSet::new();
    refs.filter(|id| seen.insert(id.as_str()))
        .filter_map(|id| tree.node(id))
        .map(|node| Crumb {
            id: node.id.clone(),
            name: node.name.clone(),
        })
        .collect()
}

fn code_types(tree: &Tree, code: &CodeDetail) -> Vec<Crumb> {
    let mut refs = code.type_refs.iter().collect::<Vec<_>>();
    refs.extend(code.params.iter().flat_map(|param| &param.refs));
    refs.extend(code.returns.iter().chain(&code.throws).flat_map(|ty| &ty.refs));
    if let Some(http) = &code.http {
        refs.extend(http.body.iter().flat_map(|ty| &ty.refs));
        refs.extend(
            http.query
                .iter()
                .chain(&http.headers)
                .chain(&http.cookies)
                .flat_map(|ty| &ty.refs),
        );
    }
    type_links(tree, refs.into_iter())
}

fn depth(tree: &Tree, id: &str) -> usize {
    let mut d = 0;
    let mut at = tree.node(id).and_then(|n| n.parent.as_deref());
    while let Some(p) = at {
        d += 1;
        at = tree.node(p).and_then(|n| n.parent.as_deref());
    }
    d
}

/// `id`, atau leluhurnya yang sedalam `max`: ujung lain sebuah relasi, disebut di level elemen yang ditanya.
fn at_depth<'a>(tree: &Tree<'a>, id: &'a str, max: usize) -> &'a str {
    let mut at = id;
    while depth(tree, at) > max {
        match tree.node(at).and_then(|n| n.parent.as_deref()) {
            Some(p) => at = p,
            None => break,
        }
    }
    at
}

fn name_of(tree: &Tree, id: &str) -> String {
    tree.node(id).map(|n| n.name.clone()).unwrap_or_else(|| id.to_string())
}

/// Pohon dalam urutan baca. Cabang terbuka sampai `OPEN_DEPTH`; `toggled` membalik itu per id. Dengan
/// `query`, hanya elemen yang nama atau id-nya memuat teks itu yang tampil, bersama leluhurnya, semua terbuka.
pub fn outline(tree: &Tree, toggled: &HashSet<String>, query: &str) -> Vec<Row> {
    let query = query.trim().to_lowercase();
    let mut keep: Option<HashSet<&str>> = None;
    if !query.is_empty() {
        let mut set = HashSet::new();
        for n in &tree.model.nodes {
            if n.name.to_lowercase().contains(&query) || n.id.to_lowercase().contains(&query) {
                let mut at = Some(n.id.as_str());
                while let Some(x) = at {
                    set.insert(x);
                    at = tree.node(x).and_then(|n| n.parent.as_deref());
                }
            }
        }
        keep = Some(set);
    }
    let mut rows = Vec::new();
    fn walk<'a>(
        tree: &Tree<'a>,
        parent: Option<&'a str>,
        depth: usize,
        toggled: &HashSet<String>,
        keep: &Option<HashSet<&str>>,
        rows: &mut Vec<Row>,
    ) {
        for &id in tree.children(parent) {
            if keep.as_ref().is_some_and(|k| !k.contains(id)) {
                continue;
            }
            let Some(n) = tree.node(id) else { continue };
            let branch = tree.has_children(id);
            let open = branch && (keep.is_some() || ((depth < OPEN_DEPTH) != toggled.contains(id)));
            rows.push(Row {
                id: id.to_string(),
                name: n.name.clone(),
                depth,
                icon: icon(n.kind, &n.shape),
                branch,
                open,
                external: n.external,
            });
            if open {
                walk(tree, Some(id), depth + 1, toggled, keep, rows);
            }
        }
    }
    walk(tree, None, 0, toggled, &keep, &mut rows);
    rows
}

/// Label langkah itu sendiri, kalau tidak ada label relasinya, kalau tidak ada operasinya.
pub fn step_label(label: &Option<String>, edge: Option<&Edge>) -> String {
    label
        .clone()
        .or_else(|| edge.and_then(|e| e.label.clone()))
        .or_else(|| edge.map(|e| e.op.clone()))
        .unwrap_or_default()
}

pub fn element(tree: &Tree, id: &str, lang: Lang) -> Option<Element> {
    let n = tree.node(id)?;
    let model: &Model = tree.model;
    let mut trail = Vec::new();
    let mut at = n.parent.as_deref();
    while let Some(p) = at {
        trail.push(Crumb {
            id: p.to_string(),
            name: name_of(tree, p),
        });
        at = tree.node(p).and_then(|n| n.parent.as_deref());
    }
    trail.reverse();

    let children = tree
        .children(Some(id))
        .iter()
        .filter_map(|&k| tree.node(k))
        .map(|k| Child {
            id: k.id.clone(),
            name: k.name.clone(),
            icon: icon(k.kind, &k.shape),
            summary: text::child_summary(tree, &k.id, lang),
        })
        .collect();

    // Relasi yang melintasi batasnya, sekali per ujung lain dan label.
    let mine = depth(tree, id);
    let mut links: Vec<Link> = Vec::new();
    for e in &model.edges {
        let (a, b) = (within(&e.from, id), within(&e.to, id));
        if a == b {
            continue;
        }
        let other = at_depth(tree, if a { &e.to } else { &e.from }, mine);
        let label = e.label.clone().unwrap_or_default();
        if links
            .iter()
            .any(|l| l.id == other && l.label == label && l.incoming == b)
        {
            continue;
        }
        links.push(Link {
            id: other.to_string(),
            name: name_of(tree, other),
            label,
            incoming: b,
        });
    }
    links.sort_by_key(|l| !l.incoming);

    let flows = model
        .flows
        .iter()
        .filter_map(|f| {
            let touched: Vec<usize> = f
                .steps
                .iter()
                .enumerate()
                .filter(|(_, s)| {
                    tree.edge(&s.edge)
                        .is_some_and(|e| within(&e.from, id) || within(&e.to, id))
                })
                .map(|(i, _)| i + 1)
                .collect();
            let (first, last) = (*touched.first()?, *touched.last()?);
            Some(FlowRef {
                id: f.id.clone(),
                name: f.name.clone(),
                steps: text::step_range(first, last, lang),
            })
        })
        .collect();

    let inside = model.nodes.iter().filter(|x| x.id != id && within(&x.id, id)).count();
    let touching = model
        .edges
        .iter()
        .filter(|e| within(&e.from, id) || within(&e.to, id))
        .count();
    Some(Element {
        id: n.id.clone(),
        name: n.name.clone(),
        icon: icon(n.kind, &n.shape),
        node: n.kind,
        inside,
        touching,
        kind_label: text::kind_name(
            n.kind,
            n.code.as_ref().and_then(|c| c.form.as_deref()),
            n.external,
            lang,
        ),
        tech: n
            .tech
            .clone()
            .or_else(|| n.code.as_ref().and_then(|c| c.ty.clone()))
            .unwrap_or_default(),
        description: n.description.clone().unwrap_or_default(),
        place: n.span.clone(),
        source: n
            .source
            .as_ref()
            .map(|s| {
                if let Some(url) = &s.url {
                    return url.clone();
                }
                let path = s.path.as_deref().unwrap_or_default();
                s.line.map_or_else(|| path.to_owned(), |line| format!("{path}:{line}"))
            })
            .unwrap_or_default(),
        types: n.code.as_ref().map(|code| code_types(tree, code)).unwrap_or_default(),
        trail,
        children,
        links,
        flows,
    })
}

/// Semua langkah alur seperti ditulis, tidak digabung per level.
pub fn flow(tree: &Tree, id: &str, lang: Lang) -> Option<FlowInfo> {
    let f = tree.flow(id)?;
    let steps = f
        .steps
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let e = tree.edge(&s.edge);
            let route = match e {
                Some(e) if e.from == e.to => text::inside(&name_of(tree, &e.from), lang),
                Some(e) => format!("{} → {}", name_of(tree, &e.from), name_of(tree, &e.to)),
                None => String::new(),
            };
            StepRow {
                n: i + 1,
                label: step_label(&s.label, e),
                route,
            }
        })
        .collect();
    Some(FlowInfo {
        id: f.id.clone(),
        name: f.name.clone(),
        description: f.description.clone().unwrap_or_default(),
        place: f.span.clone(),
        steps,
    })
}

/// Relasi di balik satu panah di peta, berdasarkan id-nya.
pub fn relations(tree: &Tree, ids: &[&str]) -> Vec<Relation> {
    ids.iter()
        .filter_map(|id| tree.edge(id))
        .map(|e| Relation {
            id: e.id.clone(),
            from: name_of(tree, &e.from),
            to: name_of(tree, &e.to),
            label: e.label.clone().unwrap_or_default(),
            op: e.op.clone(),
            tech: e.tech.clone().unwrap_or_default(),
            place: e.span.clone(),
            types: type_links(tree, e.data.iter().flat_map(|d| &d.refs)),
        })
        .collect()
}
