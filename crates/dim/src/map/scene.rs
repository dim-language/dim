//! Peta siap gambar untuk satu keadaan tampilan: kotak dengan teksnya, panah, nomor langkah
//! flow, dan isi daftar panah serta alur.

use std::collections::HashSet;

use crate::model::{Dir, Node};
use serde::Serialize;

use crate::map::geometry::Geometry;
use crate::map::layout::{MapBox, layout};
use crate::map::projection::{Badge, project_map};
use crate::map::tree::{LiftedEdge, Tree};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum BoxKind {
    /// Elemen tertutup. `opens`: punya isi, jadi bisa dibuka.
    Place { opens: bool },
    /// Elemen terbuka yang membungkus anaknya.
    Region,
    /// Tipe kode terbuka, digambar sebagai kartu class diagram.
    Card,
    /// Baris field atau method di dalam kartu.
    Member,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SceneBox {
    pub rect: MapBox,
    pub kind: BoxKind,
    /// Nama elemen; untuk baris kartu: signature gaya UML.
    pub text: String,
    /// Jenis elemen (`container`, `class`, ...), ditambah keterangan eksternal.
    pub kind_label: String,
    /// Teknologi atau ringkasan kontrak.
    pub detail: Option<String>,
    /// Simbol visibilitas UML untuk baris kartu (`+`, `−`, `#`, `~`).
    pub visibility: Option<&'static str>,
    pub member_title: Option<String>,
    pub is_static: bool,
    pub is_abstract: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SceneEdge {
    /// `None` kalau salah satu ujungnya tidak punya kotak.
    pub geometry: Option<Geometry>,
    pub structural: bool,
    /// Bagian dari flow yang sedang dipilih.
    pub in_flow: bool,
    pub from: String,
    pub to: String,
    /// Operasi, data, dan jumlah relasi yang tergabung.
    pub meta: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FlowItem {
    pub id: String,
    pub name: String,
    pub steps: usize,
    pub selected: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FlowStepItem {
    /// Indeks panah di [`Scene::edges`].
    pub route: usize,
    pub meta: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FlowDetail {
    pub description: Option<String>,
    pub steps: Vec<FlowStepItem>,
    /// Step yang tidak tampil karena relasinya berada di dalam satu elemen di level ini.
    pub hidden: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Scene {
    pub width: f32,
    pub height: f32,
    /// Urutan gambar: wilayah dan kartu dulu, lalu tempat dan baris kartu.
    pub boxes: Vec<SceneBox>,
    pub edges: Vec<SceneEdge>,
    pub badges: Vec<Badge>,
    pub flows: Vec<FlowItem>,
    pub flow: Option<FlowDetail>,
}

/// Ringkasan kontrak di kotak kode yang tertutup: `(id: OrderId) → Option<Order>`.
fn signature(n: &Node) -> Option<String> {
    let c = n.code.as_ref()?;
    if c.form.as_deref() == Some("field") {
        return c.ty.clone();
    }
    if c.params.is_empty() && c.returns.is_none() {
        return None;
    }
    let params = format!("({})", params(n));
    Some(match &c.returns {
        Some(r) => format!("{params} → {}", r.ty),
        None => params,
    })
}

fn params(n: &Node) -> String {
    let list = n.code.iter().flat_map(|c| &c.params);
    list.map(|p| format!("{}: {}", p.name, p.ty))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Baris di kartu class diagram, notasi UML: `save(order: &Order): Result<()>`.
fn member_line(n: &Node) -> String {
    let name = n.name.strip_suffix("()").unwrap_or(&n.name);
    let Some(c) = &n.code else { return name.to_string() };
    if c.form.as_deref() == Some("field") {
        return match &c.ty {
            Some(ty) => format!("{name}: {ty}"),
            None => name.to_string(),
        };
    }
    let returns = c.returns.as_ref().map(|r| format!(": {}", r.ty)).unwrap_or_default();
    format!("{name}({}){returns}", params(n))
}

fn visibility(n: &Node) -> Option<&'static str> {
    match n.code.as_ref()?.visibility.as_deref()? {
        "public" => Some("+"),
        "private" => Some("−"),
        "protected" => Some("#"),
        "internal" => Some("~"),
        _ => None,
    }
}

fn member_title(n: &Node, text: &str) -> String {
    let mut parts = vec![text.to_owned()];
    if let Some(code) = &n.code {
        let flags = [
            ("async", code.is_async),
            ("static", code.is_static),
            ("abstract", code.is_abstract),
        ]
        .into_iter()
        .filter_map(|(name, active)| active.then_some(name))
        .collect::<Vec<_>>();
        if !flags.is_empty() {
            parts.push(flags.join(", "));
        }
        if !code.throws.is_empty() {
            let types = code.throws.iter().map(|t| t.ty.as_str()).collect::<Vec<_>>();
            parts.push(format!("throws {}", types.join(", ")));
        }
    }
    parts.extend(n.description.iter().filter(|s| !s.is_empty()).cloned());
    parts.join("\n")
}

fn data_text(e: &LiftedEdge) -> String {
    let part = |dir: Dir, verb: &str| {
        let d = e.data.iter().find(|d| d.dir == dir)?;
        let what = if d.payload.is_empty() {
            "data".to_string()
        } else {
            d.payload.join(", ")
        };
        Some(format!("{verb} {what}"))
    };
    [part(Dir::Push, "kirim"), part(Dir::Pull, "ambil")]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ")
}

fn scene_box(tree: &Tree, rect: MapBox) -> Option<SceneBox> {
    let n = tree.node(&rect.id)?;
    let code = n.code.as_ref();
    let form = code.and_then(|c| c.form.as_deref());
    let kind_label = format!(
        "{}{}",
        form.unwrap_or(n.kind),
        if n.external { " · eksternal" } else { "" }
    );
    let (kind, text, detail) = if rect.member.is_some() {
        (BoxKind::Member, member_line(n), None)
    } else if rect.card {
        // Parameter konstruktor ditulis seperti signature, di bawah nama tipe.
        let ctor = code
            .is_some_and(|c| !c.params.is_empty())
            .then(|| signature(n))
            .flatten();
        (BoxKind::Card, n.name.clone(), ctor)
    } else if rect.region {
        (BoxKind::Region, n.name.clone(), None)
    } else {
        let opens = tree.has_children(&rect.id);
        (
            BoxKind::Place { opens },
            n.name.clone(),
            n.tech.clone().or_else(|| signature(n)),
        )
    };
    Some(SceneBox {
        rect,
        kind,
        member_title: (kind == BoxKind::Member).then(|| member_title(n, &text)),
        text,
        kind_label,
        detail,
        visibility: visibility(n),
        is_static: code.is_some_and(|c| c.is_static),
        is_abstract: code.is_some_and(|c| c.is_abstract),
    })
}

/// Peta menggambar wilayah dan kartu dahulu, lalu tempat dan baris kartu.
pub fn scene_boxes(tree: &Tree, boxes: Vec<MapBox>) -> Vec<SceneBox> {
    let mut boxes: Vec<SceneBox> = boxes.into_iter().filter_map(|b| scene_box(tree, b)).collect();
    boxes.sort_by_key(|b| (!matches!(b.kind, BoxKind::Region | BoxKind::Card), b.rect.depth));
    boxes
}

/// Susun peta untuk elemen yang sedang terbuka dan flow yang dipilih (kalau ada).
pub fn scene(tree: &Tree, expanded: &HashSet<String>, flow: Option<&str>) -> Scene {
    let projected = project_map(tree, layout(tree, expanded), expanded, flow);
    let flow = flow.and_then(|id| tree.flow(id));
    let name = |id: &str| tree.node(id).map_or_else(|| id.to_string(), |n| n.name.clone());
    let edges: Vec<SceneEdge> = projected
        .routes
        .iter()
        .map(|route| {
            let e = &route.edge;
            let relations = (e.sources.len() > 1).then(|| format!("{} relasi", e.sources.len()));
            let recursive = (e.from == e.to).then(|| "rekursif".to_string());
            let meta = [recursive, Some(e.ops.join(", ")), Some(data_text(e)), relations];
            SceneEdge {
                geometry: route.geometry,
                structural: e.structural,
                in_flow: route.in_flow,
                from: name(&e.from),
                to: name(&e.to),
                meta: meta
                    .into_iter()
                    .flatten()
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join(" · "),
            }
        })
        .collect();

    let detail = flow.map(|f| FlowDetail {
        description: f.description.clone(),
        hidden: projected.hidden_steps,
        steps: projected
            .flow_steps
            .iter()
            .map(|s| {
                let (first, last) = (s.steps[0], s.steps[s.steps.len() - 1]);
                let merged = if s.steps.len() > 1 {
                    format!("step {first}–{last} digabung")
                } else {
                    format!("step {first}")
                };
                let meta = std::iter::once(merged).chain(s.labels.iter().cloned());
                FlowStepItem {
                    route: s.route,
                    meta: meta.collect::<Vec<_>>().join(" · "),
                }
            })
            .collect(),
    });

    Scene {
        width: projected.layout.width,
        height: projected.layout.height,
        boxes: scene_boxes(tree, projected.layout.boxes),
        edges,
        badges: projected.badges,
        flows: tree
            .model
            .flows
            .iter()
            .map(|f| FlowItem {
                id: f.id.clone(),
                name: f.name.clone(),
                steps: f.steps.len(),
                selected: flow.is_some_and(|x| x.id == f.id),
            })
            .collect(),
        flow: detail,
    }
}
