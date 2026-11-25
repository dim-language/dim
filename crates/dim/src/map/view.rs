//! Keadaan peta yang bisa di-zoom dan isinya yang siap digambar.
//!
//! [`MapView`] menyimpan apa yang dipilih pengguna (elemen yang terbuka, alur yang disorot, panah yang
//! disematkan) beserta aturan perubahannya. [`view`] menyusun semua yang digambar untuk keadaan itu:
//! kotak, panah, nomor langkah, daftar relasi, dan langkah alur, dengan teks dalam bahasa yang diminta.
//! Viewer web hanya mengubah hasilnya jadi HTML; aturannya tidak ditulis ulang di sana.

use std::collections::{BTreeSet, HashSet};

use serde::{Deserialize, Serialize};

use crate::i18n::Lang;
use crate::map::projection::{Badge, project_map};
use crate::map::scene::{SceneBox, scene_boxes};
use crate::map::text;
use crate::map::tree::{LiftedItem, Tree};
use crate::map::zoom::ZoomLayout;

/// Pilihan pengguna di peta. Bentuk JSON-nya dipakai bolak-balik oleh viewer web.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct MapView {
    /// Elemen yang sedang terbuka.
    pub expanded: BTreeSet<String>,
    /// Alur yang disorot.
    pub flow: Option<String>,
    /// Indeks panah yang disematkan dari daftar relasi.
    pub pinned: Option<usize>,
}

impl MapView {
    pub fn expanded_set(&self) -> HashSet<String> {
        self.expanded.iter().cloned().collect()
    }

    /// Buka atau tutup elemen sesuai zoom (dengan histeresis dari keadaan sekarang). Panah yang disematkan
    /// dilepas kalau isi peta berubah. Mengembalikan `true` kalau ada yang berubah.
    pub fn at_zoom(&mut self, zoom: &ZoomLayout, tree: &Tree, scale: f32) -> bool {
        let next: BTreeSet<String> = zoom.expanded(tree, scale, &self.expanded_set()).into_iter().collect();
        if next == self.expanded {
            return false;
        }
        self.expanded = next;
        self.pinned = None;
        true
    }

    /// Sorot alur, atau lepas sorotannya kalau alur itu sudah disorot.
    pub fn select_flow(&mut self, id: &str) {
        self.flow = if self.flow.as_deref() == Some(id) {
            None
        } else {
            Some(id.to_string())
        };
        self.pinned = None;
    }

    /// Sematkan panah dari daftar relasi, atau lepas kalau sudah disematkan. Sorotan alur tetap.
    pub fn pin(&mut self, route: usize) {
        self.pinned = if self.pinned == Some(route) { None } else { Some(route) };
    }

    /// Bawa keadaan ke model yang baru dikompilasi: elemen terbuka yang masih punya isi dan alur yang
    /// masih ada tetap; panah yang disematkan dilepas karena nomor panah bisa bergeser.
    pub fn carry(&mut self, tree: &Tree) {
        self.expanded.retain(|id| tree.has_children(id));
        if self.flow.as_deref().is_some_and(|id| tree.flow(id).is_none()) {
            self.flow = None;
        }
        self.pinned = None;
    }
}

/// Kotak di peta beserta teks bantunya.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ViewBox {
    #[serde(flatten)]
    pub scene: SceneBox,
    /// Label tombol untuk memperbesar kotak ini: "Perbesar API".
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ViewEdge {
    /// Path SVG garis; `None` kalau salah satu ujungnya tidak punya kotak.
    pub path: Option<String>,
    pub structural: bool,
    /// Bagian dari alur yang disorot.
    pub in_flow: bool,
    /// Digambar menyala: disematkan, atau bagian dari alur selama tidak ada yang disematkan.
    pub hot: bool,
}

/// Satu baris di daftar relasi, sejajar dengan [`MapViewModel::edges`].
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ViewRoute {
    pub from: String,
    pub to: String,
    /// Rekursif, operasi, data, dan jumlah relasi yang digabung.
    pub meta: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ViewFlow {
    pub id: String,
    pub name: String,
    /// "7 langkah" / "7 steps".
    pub steps: String,
    pub selected: bool,
}

/// Satu baris di daftar langkah alur: langkah, atau judul cabang (`route` kosong).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ViewStep {
    /// Nomor di level ini (SPEC §12.3), mis. `"4a.1"`; untuk judul cabang, nomor blok dan hurufnya (`"4a"`).
    pub number: String,
    /// Kedalaman cabang, 0 untuk jalur utama.
    pub depth: usize,
    /// Indeks panah di [`MapViewModel::edges`]; `None` untuk judul cabang.
    pub route: Option<usize>,
    pub from: String,
    pub to: String,
    /// Untuk langkah: nomor asal atau langkah yang digabung, lalu labelnya. Untuk judul cabang: jenis blok dan
    /// label cabangnya.
    pub meta: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ViewFlowDetail {
    pub title: String,
    pub description: Option<String>,
    pub steps: Vec<ViewStep>,
    /// Catatan untuk langkah yang tidak tampil di level ini.
    pub hidden: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MapViewModel {
    pub width: f32,
    pub height: f32,
    /// Urutan gambar: wilayah dan kartu dulu, lalu tempat dan baris kartu.
    pub boxes: Vec<ViewBox>,
    pub edges: Vec<ViewEdge>,
    pub badges: Vec<Badge>,
    pub routes: Vec<ViewRoute>,
    /// Pesan untuk daftar relasi yang kosong.
    pub empty: Option<String>,
    pub flows: Vec<ViewFlow>,
    pub flow: Option<ViewFlowDetail>,
    /// Kata di antara dua ujung panah untuk pembaca layar ("ke" / "to").
    pub to: String,
}

/// Susun isi peta untuk satu keadaan. Kotak memakai layout penuh dari `zoom`, jadi posisinya tidak
/// bergeser saat elemen dibuka atau ditutup.
pub fn view(tree: &Tree, zoom: &ZoomLayout, state: &MapView, lang: Lang) -> MapViewModel {
    let expanded = state.expanded_set();
    let projected = project_map(tree, zoom.project(tree, &expanded), &expanded, state.flow.as_deref());
    let name = |id: &str| tree.node(id).map_or_else(|| id.to_string(), |n| n.name().to_string());

    let edges = projected
        .routes
        .iter()
        .enumerate()
        .map(|(i, r)| ViewEdge {
            path: r.geometry.map(|g| g.curve.svg_path()),
            structural: r.edge.structural,
            in_flow: r.in_flow,
            hot: state.pinned == Some(i) || (state.pinned.is_none() && r.in_flow),
        })
        .collect();
    let routes: Vec<ViewRoute> = projected
        .routes
        .iter()
        .map(|r| ViewRoute {
            from: name(&r.edge.from),
            to: name(&r.edge.to),
            meta: text::route_meta(tree, &r.edge, lang),
        })
        .collect();

    let selected = state.flow.as_deref().and_then(|id| tree.flow(id));
    let flow = selected.map(|f| ViewFlowDetail {
        title: text::flow_title(&f.name, lang),
        description: f.description.clone(),
        steps: {
            let mut rows = Vec::new();
            flow_rows(tree, &projected.flow, 0, &projected.routes, &name, lang, &mut rows);
            rows
        },
        hidden: (projected.hidden_steps > 0).then(|| text::hidden_steps(projected.hidden_steps, lang)),
    });

    let boxes = scene_boxes(tree, projected.layout.boxes, lang)
        .into_iter()
        .map(|b| ViewBox {
            label: text::zoom_to(&name(&b.rect.id), lang),
            scene: b,
        })
        .collect();

    MapViewModel {
        width: projected.layout.width,
        height: projected.layout.height,
        boxes,
        edges,
        badges: projected.badges,
        empty: routes.is_empty().then(|| text::no_routes(lang).to_string()),
        routes,
        flows: tree
            .model
            .flows
            .iter()
            .map(|f| ViewFlow {
                id: f.id.clone(),
                name: f.name.clone(),
                steps: text::steps(f.all_steps().len(), lang),
                selected: selected.is_some_and(|x| x.id == f.id),
            })
            .collect(),
        flow,
        to: text::to(lang).to_string(),
    }
}

/// Baris daftar langkah untuk satu sequence, dengan judul tiap cabang sebelum isinya.
fn flow_rows(
    tree: &Tree,
    items: &[LiftedItem],
    depth: usize,
    routes: &[crate::map::ProjectedRoute],
    name: &dyn Fn(&str) -> String,
    lang: Lang,
    out: &mut Vec<ViewStep>,
) {
    for item in items {
        let (block, b) = match item {
            LiftedItem::Step(s) => {
                let (first, last) = (&s.parts[0].number, &s.parts[s.parts.len() - 1].number);
                let origin = if s.parts.len() > 1 {
                    Some(text::merged_steps(first, last, lang))
                } else {
                    (*first != s.number).then(|| text::original_step(first, lang))
                };
                let route = &routes[s.route].edge;
                let labels = s
                    .parts
                    .iter()
                    .map(|p| text::step_label(tree, p.note.as_deref(), &p.relation, lang))
                    .filter(|l| !l.is_empty());
                out.push(ViewStep {
                    number: s.number.clone(),
                    depth,
                    route: Some(s.route),
                    from: name(&route.from),
                    to: name(&route.to),
                    meta: origin.into_iter().chain(labels).collect::<Vec<_>>().join(" · "),
                });
                continue;
            }
            LiftedItem::Opt(b) => ("opt", b),
            LiftedItem::Alt(b) => ("alt", b),
            LiftedItem::Par(b) => ("par", b),
        };
        for branch in &b.branches {
            out.push(ViewStep {
                number: format!("{}{}", b.number, branch.letter),
                depth,
                route: None,
                from: String::new(),
                to: String::new(),
                meta: text::branch_title(block, &branch.label, lang),
            });
            flow_rows(tree, &branch.items, depth + 1, routes, name, lang, out);
        }
    }
}
