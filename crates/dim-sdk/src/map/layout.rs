//! Layout peta: elemen tertutup = "tempat" (kotak solid), elemen terbuka = "wilayah"
//! (batas putus-putus) yang membungkus anaknya. Arah susunan berganti per kedalaman.
//! Tipe kode yang terbuka (class, interface, ...) menjadi kartu dengan baris field dan method.

use std::collections::HashSet;

use serde::Serialize;

use crate::map::tree::Tree;

/// Tipe yang digambar sebagai kartu class diagram saat dibuka.
const CARD_KINDS: &[&str] = &["class", "interface", "record", "enum", "union"];

// Ukuran layout mengikuti grid 8px.
const PLACE_W: f32 = 168.0;
const PLACE_H: f32 = 64.0;
const GAP: f32 = 24.0;
const TOP_GAP: f32 = 40.0;
const PAD: f32 = 16.0;
/// Tinggi kepala wilayah (nama dan jenis), di atas isinya.
pub const HEADER: f32 = 48.0;

// Kartu tipe: kepala (nama, jenis, parameter konstruktor), lalu baris field dan method.
const CARD_W: f32 = 304.0;
/// Tinggi kepala kartu tipe.
pub const CARD_HEAD: f32 = 64.0;
const ROW: f32 = 24.0;
const CARD_FOOT: f32 = 8.0;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MapBox {
    pub id: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    /// Elemen terbuka yang membungkus anaknya.
    pub region: bool,
    pub depth: u32,
    /// Tipe kode yang terbuka, digambar sebagai kartu class diagram.
    pub card: bool,
    /// Untuk baris di dalam kartu: id kartunya.
    pub member: Option<String>,
    /// Untuk baris field atau varian (bukan elemen): namanya. Id baris itu `<kartu>#<nama>`.
    pub field: Option<String>,
    /// Baris method pertama setelah field: diberi garis pemisah.
    pub divider: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Layout {
    pub width: f32,
    pub height: f32,
    pub boxes: Vec<MapBox>,
}

#[derive(Clone, Copy, PartialEq)]
enum Dir {
    Row,
    Column,
}

impl Dir {
    fn flip(self) -> Dir {
        match self {
            Dir::Row => Dir::Column,
            Dir::Column => Dir::Row,
        }
    }
}

struct Ctx<'t, 'a> {
    tree: &'t Tree<'a>,
    expanded: &'t HashSet<String>,
}

impl<'a> Ctx<'_, 'a> {
    fn is_card(&self, id: &str) -> bool {
        let Some(n) = self.tree.node(id) else { return false };
        let kids = self.tree.children(Some(id));
        CARD_KINDS.contains(&n.keyword())
            && self.expanded.contains(id)
            && self.tree.opens(id)
            && kids.iter().all(|k| !self.tree.has_children(k))
    }

    fn rows(&self, id: &str) -> usize {
        self.tree.members(id).len() + self.tree.children(Some(id)).len()
    }

    fn is_region(&self, id: &str) -> bool {
        self.expanded.contains(id) && self.tree.has_children(id)
    }

    fn measure(&self, id: &str, dir: Dir) -> (f32, f32) {
        let kids = self.tree.children(Some(id));
        if self.is_card(id) {
            return (CARD_W, CARD_HEAD + self.rows(id) as f32 * ROW + CARD_FOOT);
        }
        if !self.is_region(id) {
            return (PLACE_W, PLACE_H);
        }
        let inner: Vec<(f32, f32)> = kids.iter().map(|c| self.measure(c, dir.flip())).collect();
        let (w, h) = stack(&inner, dir, GAP);
        (w + PAD * 2.0, h + PAD * 2.0 + HEADER)
    }

    fn place(&self, id: &'a str, x: f32, y: f32, dir: Dir, depth: u32, out: &mut Vec<MapBox>) {
        let (w, h) = self.measure(id, dir);
        let plain = |id: &str, y: f32, h: f32, depth: u32| MapBox {
            id: id.to_string(),
            x,
            y,
            w,
            h,
            region: false,
            depth,
            card: false,
            member: None,
            field: None,
            divider: false,
        };
        let kids = self.tree.children(Some(id));
        if self.is_card(id) {
            out.push(MapBox {
                card: true,
                ..plain(id, y, h, depth)
            });
            // Field atau varian lebih dulu, lalu method dan isi lain, seperti class diagram.
            let members = self.tree.members(id);
            let mut ry = y + CARD_HEAD;
            for m in &members {
                out.push(MapBox {
                    member: Some(id.to_string()),
                    field: Some(m.name.to_string()),
                    ..plain(&format!("{id}#{}", m.name), ry, ROW, depth + 1)
                });
                ry += ROW;
            }
            for (i, k) in kids.iter().enumerate() {
                out.push(MapBox {
                    member: Some(id.to_string()),
                    divider: !members.is_empty() && i == 0,
                    ..plain(k, ry, ROW, depth + 1)
                });
                ry += ROW;
            }
            return;
        }
        let region = self.is_region(id);
        out.push(MapBox {
            region,
            ..plain(id, y, h, depth)
        });
        if !region {
            return;
        }
        let child_dir = dir.flip();
        let mut cx = x + PAD;
        let mut cy = y + PAD + HEADER;
        for c in kids {
            let (cw, ch) = self.measure(c, child_dir);
            self.place(c, cx, cy, child_dir, depth + 1, out);
            if dir == Dir::Row {
                cx += cw + GAP;
            } else {
                cy += ch + GAP;
            }
        }
    }
}

fn stack(sizes: &[(f32, f32)], dir: Dir, gap: f32) -> (f32, f32) {
    let gaps = gap * sizes.len().saturating_sub(1) as f32;
    let sum = |f: fn(&(f32, f32)) -> f32| sizes.iter().map(f).sum::<f32>();
    let max = |f: fn(&(f32, f32)) -> f32| sizes.iter().map(f).fold(0.0, f32::max);
    match dir {
        Dir::Row => (sum(|s| s.0) + gaps, max(|s| s.1)),
        Dir::Column => (max(|s| s.0), sum(|s| s.1) + gaps),
    }
}

pub fn layout(tree: &Tree, expanded: &HashSet<String>) -> Layout {
    let ctx = Ctx { tree, expanded };
    let mut boxes = Vec::new();
    let mut x = 0.0;
    let mut height: f32 = 0.0;
    // Seperti konvensi C4: orang di kiri, sistem sendiri di tengah, sistem eksternal di kanan.
    // Urutan deklarasi tidak bisa diandalkan karena file yang di-import selalu dibaca lebih dulu.
    let rank = |id: &str| match tree.node(id) {
        Some(n) if n.kind() == "person" => 0,
        Some(_) if tree.external(id) => 2,
        _ => 1,
    };
    let mut top = tree.children(None).to_vec();
    top.sort_by_key(|id| rank(id));
    for id in top {
        // Top-level berjajar; isi wilayah top-level disusun ke bawah.
        let (w, h) = ctx.measure(id, Dir::Column);
        ctx.place(id, x, 0.0, Dir::Column, 0, &mut boxes);
        x += w + TOP_GAP;
        height = height.max(h);
    }
    Layout {
        width: PLACE_W.max(x - TOP_GAP),
        height,
        boxes,
    }
}
