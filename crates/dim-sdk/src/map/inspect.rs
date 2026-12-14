//! Isi panel samping dari model: pohon elemen, satu elemen, satu alur, dan relasi di balik satu panah.
//! Posisi di sumber dikembalikan sebagai [`SourceSpan`] (baris dan kolom karakter, mulai dari 1); tampilan
//! yang butuh offset lain (misalnya UTF-16 untuk textarea) mengubahnya sendiri.

use std::collections::HashSet;

use serde::Serialize;

use crate::i18n::Lang;
use crate::map::style::{Appearance, appearance};
use crate::map::text;
use crate::map::tree::{Tree, within};
use crate::model::{
    CodeForm, Element as ModelElement, FlowItem, Model, Protocol, Relation as ModelRelation, SourceSpan, TypeRef,
};

/// Elemen sedalam ini atau lebih dangkal mulai terbuka di pohon: sistem dan container, bukan isinya.
const OPEN_DEPTH: usize = 2;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Row {
    pub id: String,
    pub name: String,
    pub depth: usize,
    /// Keyword elemen: `system`, `container`, `class`, ...
    pub kind: &'static str,
    #[serde(flatten)]
    pub appearance: Appearance,
    pub branch: bool,
    pub open: bool,
    pub external: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Child {
    pub id: String,
    pub name: String,
    pub kind: &'static str,
    #[serde(flatten)]
    pub appearance: Appearance,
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
    #[serde(flatten)]
    pub appearance: Appearance,
    pub external: bool,
    /// Keyword elemen di bahasa dim: `person`, `system`, `container`, `endpoint`, `class`, ...
    pub node: &'static str,
    /// Yang ikut terhapus kalau elemen ini dihapus: elemen di dalamnya dan relasi yang menyentuhnya.
    pub inside: usize,
    pub touching: usize,
    pub kind_label: String,
    /// Teknologi, atau kontrak untuk endpoint dan kode.
    pub tech: String,
    pub description: String,
    pub place: Option<SourceSpan>,
    /// Lokasi implementasi: `path:line` relatif terhadap root-nya.
    pub source: String,
    /// URL repo root lokasi implementasi.
    pub repo: Option<String>,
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
    /// Nomor step (SPEC §12.3), atau nomor cabang untuk judul cabang.
    pub number: String,
    pub depth: usize,
    /// Catatan step, label relasi, atau `op`-nya; untuk judul cabang: jenis blok dan labelnya.
    pub label: String,
    /// "A → B", atau "Di dalam X" kalau kedua ujungnya sama; kosong untuk judul cabang.
    pub route: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FlowInfo {
    pub id: String,
    pub name: String,
    pub description: String,
    pub place: Option<SourceSpan>,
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
    pub place: Option<SourceSpan>,
    pub types: Vec<Crumb>,
}

fn type_links<'a>(tree: &Tree, types: impl Iterator<Item = &'a TypeRef>) -> Vec<Crumb> {
    let mut seen = HashSet::new();
    types
        .flat_map(TypeRef::refs)
        .filter(|id| seen.insert(*id))
        .filter_map(|id| tree.node(id))
        .map(|node| Crumb {
            id: node.id().to_string(),
            name: node.name().to_string(),
        })
        .collect()
}

/// Semua ekspresi tipe di kontrak elemen: field, parameter, hasil, error, body, payload, ...
fn element_types(e: &ModelElement) -> Vec<&TypeRef> {
    let mut out: Vec<&TypeRef> = Vec::new();
    match e {
        ModelElement::Code(c) => match &c.form {
            CodeForm::Function(f) => {
                out.extend(f.params.iter().map(|p| &p.ty));
                out.extend(f.returns.iter().map(|r| &r.ty));
                out.extend(f.throws.iter().map(|t| &t.ty));
            }
            CodeForm::Method(m) => {
                out.extend(m.params.iter().map(|p| &p.ty));
                out.extend(m.returns.iter().map(|r| &r.ty));
                out.extend(m.throws.iter().map(|t| &t.ty));
            }
            CodeForm::Constructor(k) => {
                out.extend(k.params.iter().map(|p| &p.ty));
                out.extend(k.throws.iter().map(|t| &t.ty));
            }
            CodeForm::Class(k) => out.extend(k.fields.iter().map(|f| &f.ty)),
            CodeForm::Record(r) => out.extend(r.fields.iter().map(|f| &f.ty)),
            CodeForm::Enum(x) => out.extend(x.variants.iter().filter_map(|v| v.ty.as_ref())),
            CodeForm::Union(x) => out.extend(x.variants.iter().filter_map(|v| v.ty.as_ref())),
            CodeForm::Alias(a) => out.push(&a.ty),
            CodeForm::Module(_) | CodeForm::Interface(_) => {}
        },
        ModelElement::Endpoint(ep) => match &ep.protocol {
            Protocol::Http(h) => {
                out.extend(h.params.iter().chain(&h.queries).map(|p| &p.ty));
                out.extend(h.headers.iter().chain(&h.cookies).map(|p| &p.ty));
                out.extend(h.body.iter());
                out.extend(h.returns.ty.iter());
                out.extend(h.throws.iter().map(|t| &t.ty));
            }
            Protocol::Grpc(g) => {
                out.extend([&g.request, &g.returns]);
                out.extend(g.throws.iter().map(|t| &t.ty));
            }
            Protocol::Graphql(g) => {
                out.extend(g.params.iter().map(|p| &p.ty));
                out.push(&g.returns);
                out.extend(g.throws.iter().map(|t| &t.ty));
            }
            Protocol::Event(ev) => out.push(&ev.payload),
        },
        _ => {}
    }
    out
}

fn element_span(model: &Model, id: &str) -> Option<SourceSpan> {
    model.spans.as_ref()?.elements.get(id).cloned()
}

fn depth(tree: &Tree, id: &str) -> usize {
    let mut d = 0;
    let mut at = tree.node(id).and_then(|n| n.parent());
    while let Some(p) = at {
        d += 1;
        at = tree.node(p).and_then(|n| n.parent());
    }
    d
}

/// `id`, atau leluhurnya yang sedalam `max`: ujung lain sebuah relasi, disebut di level elemen yang ditanya.
fn at_depth<'a>(tree: &Tree<'a>, id: &'a str, max: usize) -> &'a str {
    let mut at = id;
    while depth(tree, at) > max {
        match tree.node(at).and_then(|n| n.parent()) {
            Some(p) => at = p,
            None => break,
        }
    }
    at
}

fn name_of(tree: &Tree, id: &str) -> String {
    tree.node(id).map_or_else(|| id.to_string(), |n| n.name().to_string())
}

/// Pohon dalam urutan baca. Cabang terbuka sampai `OPEN_DEPTH`; `toggled` membalik itu per id. Dengan
/// `query`, hanya elemen yang nama atau id-nya memuat teks itu yang tampil, bersama leluhurnya, semua terbuka.
pub fn outline(tree: &Tree, toggled: &HashSet<String>, query: &str) -> Vec<Row> {
    let query = query.trim().to_lowercase();
    let mut keep: Option<HashSet<&str>> = None;
    if !query.is_empty() {
        let mut set = HashSet::new();
        for n in &tree.model.elements {
            if n.name().to_lowercase().contains(&query) || n.id().to_lowercase().contains(&query) {
                let mut at = Some(n.id());
                while let Some(x) = at {
                    set.insert(x);
                    at = tree.node(x).and_then(|n| n.parent());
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
                name: n.name().to_string(),
                depth,
                kind: n.keyword(),
                appearance: appearance(tree.model, n),
                branch,
                open,
                external: tree.external(id),
            });
            if open {
                walk(tree, Some(id), depth + 1, toggled, keep, rows);
            }
        }
    }
    walk(tree, None, 0, toggled, &keep, &mut rows);
    rows
}

fn touches(r: &ModelRelation, id: &str) -> bool {
    within(&r.from, id) || within(&r.to, id)
}

pub fn element(tree: &Tree, id: &str, lang: Lang) -> Option<Element> {
    let n = tree.node(id)?;
    let model: &Model = tree.model;
    let mut trail = Vec::new();
    let mut at = n.parent();
    while let Some(p) = at {
        trail.push(Crumb {
            id: p.to_string(),
            name: name_of(tree, p),
        });
        at = tree.node(p).and_then(|n| n.parent());
    }
    trail.reverse();

    let children = tree
        .children(Some(id))
        .iter()
        .filter_map(|&k| tree.node(k))
        .map(|k| Child {
            id: k.id().to_string(),
            name: k.name().to_string(),
            kind: k.keyword(),
            appearance: appearance(model, k),
            summary: text::child_summary(tree, k.id(), lang),
        })
        .collect();

    // Relasi yang melintasi batasnya, sekali per ujung lain dan label.
    let mine = depth(tree, id);
    let mut links: Vec<Link> = Vec::new();
    for r in &model.relations {
        let (a, b) = (within(&r.from, id), within(&r.to, id));
        if a == b {
            continue;
        }
        let other = at_depth(tree, if a { &r.to } else { &r.from }, mine);
        let label = text::relation_label(tree, r, lang).unwrap_or_default();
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
            let touched: Vec<&str> = f
                .all_steps()
                .into_iter()
                .filter(|s| tree.relation(&s.relation).is_some_and(|r| touches(r, id)))
                .map(|s| s.number.as_str())
                .collect();
            let (first, last) = (*touched.first()?, *touched.last()?);
            Some(FlowRef {
                id: f.id.clone(),
                name: f.name.clone(),
                steps: text::step_range(first, last, lang),
            })
        })
        .collect();

    let inside = model
        .elements
        .iter()
        .filter(|x| x.id() != id && within(x.id(), id))
        .count();
    let touching = model.relations.iter().filter(|r| touches(r, id)).count();
    let source = n.base().source.as_ref();
    let external = tree.external(id);
    Some(Element {
        id: n.id().to_string(),
        name: n.name().to_string(),
        appearance: appearance(model, n),
        external,
        node: n.keyword(),
        inside,
        touching,
        kind_label: text::kind_name(n.keyword(), external, lang),
        tech: text::detail(tree, n).unwrap_or_default(),
        description: n.base().description.clone().unwrap_or_default(),
        place: element_span(model, id),
        source: source
            .map(|s| {
                s.line
                    .map_or_else(|| s.path.clone(), |line| format!("{}:{line}", s.path))
            })
            .unwrap_or_default(),
        repo: source.and_then(|s| {
            model
                .config
                .roots
                .iter()
                .find(|r| r.id == s.root)
                .map(|r| r.repo.clone())
        }),
        types: type_links(tree, element_types(n).into_iter()),
        trail,
        children,
        links,
        flows,
    })
}

fn step_rows(tree: &Tree, items: &[FlowItem], depth: usize, lang: Lang, out: &mut Vec<StepRow>) {
    for item in items {
        let (block, number, branches) = match item {
            FlowItem::Step(s) => {
                let r = tree.relation(&s.relation);
                let route = match r {
                    Some(r) if r.from == r.to => text::inside(&name_of(tree, &r.from), lang),
                    Some(r) => format!("{} → {}", name_of(tree, &r.from), name_of(tree, &r.to)),
                    None => String::new(),
                };
                out.push(StepRow {
                    number: s.number.clone(),
                    depth,
                    label: text::step_label(tree, s.note.as_deref(), &s.relation, lang),
                    route,
                });
                continue;
            }
            FlowItem::Opt(o) => ("opt", &o.number, std::slice::from_ref(&o.branch)),
            FlowItem::Alt(b) => ("alt", &b.number, &b.branches[..]),
            FlowItem::Par(b) => ("par", &b.number, &b.branches[..]),
        };
        for b in branches {
            out.push(StepRow {
                number: format!("{number}{}", b.letter),
                depth,
                label: text::branch_title(block, &b.label, lang),
                route: String::new(),
            });
            step_rows(tree, &b.steps, depth + 1, lang, out);
        }
    }
}

/// Semua langkah alur seperti ditulis, dengan cabangnya, tidak digabung per level.
pub fn flow(tree: &Tree, id: &str, lang: Lang) -> Option<FlowInfo> {
    let f = tree.flow(id)?;
    let mut steps = Vec::new();
    step_rows(tree, &f.steps, 0, lang, &mut steps);
    Some(FlowInfo {
        id: f.id.clone(),
        name: f.name.clone(),
        description: f.description.clone().unwrap_or_default(),
        place: tree.model.spans.as_ref().and_then(|s| s.flows.get(id).cloned()),
        steps,
    })
}

/// Relasi di balik satu panah di peta, berdasarkan id-nya.
pub fn relations(tree: &Tree, ids: &[&str], lang: Lang) -> Vec<Relation> {
    ids.iter()
        .filter_map(|id| {
            tree.relation(id).or_else(|| {
                tree.model
                    .environments
                    .iter()
                    .flat_map(|e| &e.relations)
                    .find(|r| r.id == *id)
            })
        })
        .map(|r| Relation {
            id: r.id.clone(),
            from: name_of(tree, &r.from),
            to: name_of(tree, &r.to),
            label: text::relation_label(tree, r, lang).unwrap_or_default(),
            op: r.op.as_str().to_string(),
            tech: text::techs(tree, &r.techs),
            place: tree.model.spans.as_ref().and_then(|s| s.relations.get(&r.id).cloned()),
            types: type_links(tree, r.data.iter().map(|d| &d.ty)),
        })
        .collect()
}
