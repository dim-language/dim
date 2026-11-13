//! Peta siap gambar untuk satu keadaan tampilan: kotak dengan teksnya, panah, nomor langkah
//! flow, dan isi daftar panah serta alur. Padanan `render.ts`, tanpa HTML.

use std::collections::{HashMap, HashSet};

use dim::model::{Dir, Node};

use crate::geometry::{Geometry, Pt, geometry};
use crate::layout::{MapBox, layout};
use crate::tree::{LiftedEdge, Tree};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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

#[derive(Debug, Clone, PartialEq)]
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

/// Nomor langkah flow di tengah panahnya.
#[derive(Debug, Clone, PartialEq)]
pub struct Badge {
    pub at: Pt,
    pub width: f32,
    pub text: String,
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
        text,
        kind_label,
        detail,
        visibility: visibility(n),
        is_static: code.is_some_and(|c| c.is_static),
        is_abstract: code.is_some_and(|c| c.is_abstract),
    })
}

/// Susun peta untuk elemen yang sedang terbuka dan flow yang dipilih (kalau ada).
pub fn scene(tree: &Tree, expanded: &HashSet<String>, flow: Option<&str>) -> Scene {
    let lay = layout(tree, expanded);
    let by_id: HashMap<&str, &MapBox> = lay.boxes.iter().map(|b| (b.id.as_str(), b)).collect();
    let lifted = tree.lift_edges(expanded);
    let flow = flow.and_then(|id| tree.flow(id));
    let flow_steps = flow.map(|f| tree.lift_flow(f, &lifted)).unwrap_or_default();

    // Hanya kotak solid yang dihindari; garis memang boleh melintasi batas wilayah.
    let obstacles: Vec<&MapBox> = lay
        .boxes
        .iter()
        .filter(|b| !b.region && !b.card && b.member.is_none())
        .collect();
    let name = |id: &str| tree.node(id).map_or_else(|| id.to_string(), |n| n.name.clone());
    let edges: Vec<SceneEdge> = lifted
        .iter()
        .enumerate()
        .map(|(i, e)| {
            let ends = by_id.get(e.from.as_str()).zip(by_id.get(e.to.as_str()));
            let relations = (e.sources.len() > 1).then(|| format!("{} relasi", e.sources.len()));
            let recursive = (e.from == e.to).then(|| "rekursif".to_string());
            let meta = [recursive, Some(e.ops.join(", ")), Some(data_text(e)), relations];
            SceneEdge {
                geometry: ends.map(|(a, b)| geometry(a, b, &obstacles)),
                structural: e.structural,
                in_flow: flow_steps.iter().any(|s| s.route == i),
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

    // Nomor langkah flow di tengah panahnya. Satu panah bisa memuat beberapa langkah.
    let mut numbers: Vec<(usize, Vec<usize>)> = Vec::new();
    for (i, s) in flow_steps.iter().enumerate() {
        match numbers.iter_mut().find(|(route, _)| *route == s.route) {
            Some((_, list)) => list.push(i + 1),
            None => numbers.push((s.route, vec![i + 1])),
        }
    }
    let mut badges: Vec<Badge> = Vec::new();
    for (route, list) in numbers {
        let Some(g) = edges[route].geometry else { continue };
        let text = list.iter().map(usize::to_string).collect::<Vec<_>>().join(",");
        let width = 12.0 + text.len() as f32 * 7.0;
        // Geser ke bawah kalau menumpuk penanda lain, supaya kedua nomor tetap terbaca.
        let mut at = g.mid;
        while badges
            .iter()
            .any(|p| (p.at.x - at.x).abs() < (p.width + width) / 2.0 + 2.0 && (p.at.y - at.y).abs() < 22.0)
        {
            at.y += 22.0;
        }
        badges.push(Badge { at, width, text });
    }

    let detail = flow.map(|f| FlowDetail {
        description: f.description.clone(),
        hidden: f.steps.len() - flow_steps.iter().map(|s| s.steps.len()).sum::<usize>(),
        steps: flow_steps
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

    // Wilayah dan kartu di bawah; tempat dan baris kartu di atasnya.
    let mut boxes: Vec<SceneBox> = lay.boxes.into_iter().filter_map(|b| scene_box(tree, b)).collect();
    boxes.sort_by_key(|b| (!matches!(b.kind, BoxKind::Region | BoxKind::Card), b.rect.depth));

    Scene {
        width: lay.width,
        height: lay.height,
        boxes,
        edges,
        badges,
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
