//! Pohon elemen, level zoom, dan lifting relasi serta flow ke level yang sedang tampil (SPEC §14, §12.4).

use std::collections::{HashMap, HashSet};

use serde::Serialize;

use crate::model::{Branch, Category, CodeForm, Dir, Element, Flow, FlowItem, Model, Op, Relation, TypeRef};

pub struct Tree<'a> {
    pub model: &'a Model,
    nodes: HashMap<&'a str, &'a Element>,
    top: Vec<&'a str>,
    children: HashMap<&'a str, Vec<&'a str>>,
    relations: HashMap<&'a str, &'a Relation>,
}

/// Level zoom Z1–Z4. Z1 hanya top-level; tiap level membuka jenis elemen berikutnya.
pub struct Level {
    pub level: u8,
    opens: &'static [&'static str],
}

pub const LEVELS: [Level; 4] = [
    Level { level: 1, opens: &[] },
    Level {
        level: 2,
        opens: &["system"],
    },
    Level {
        level: 3,
        opens: &["system", "container"],
    },
    Level {
        level: 4,
        opens: &[
            "system",
            "container",
            "component",
            "module",
            "class",
            "interface",
            "record",
            "enum",
            "union",
        ],
    },
];

/// Panah di peta: satu atau lebih relasi yang jatuh ke pasangan elemen terlihat yang sama (SPEC §14.3).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LiftedEdge {
    pub from: String,
    pub to: String,
    /// Id relasi asal.
    pub sources: Vec<String>,
    /// `op` unik dari relasi asal, dalam urutan kemunculan pertama.
    pub ops: Vec<Op>,
    /// True kalau semua relasi asal struktural; digambar putus-putus.
    pub structural: bool,
    /// Label yang ditulis pada relasinya, kalau panah ini satu relasi yang tidak di-lift. Label turunan
    /// (SPEC §9.6) bergantung bahasa: [`crate::map::text::route_label`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// Paling banyak satu entri `push` dan satu `pull`.
    pub data: Vec<LiftedData>,
}

/// Data satu arah di sebuah panah, gabungan dari semua relasi asalnya.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LiftedData {
    pub dir: Dir,
    /// Tipe unik, dalam urutan kemunculan pertama.
    pub types: Vec<TypeRef>,
}

/// Satu langkah flow setelah di-lift ke level yang sedang tampil.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LiftedStep {
    /// Indeks panah di hasil [`Tree::lift_edges`].
    pub route: usize,
    /// Nomor di level ini (SPEC §12.3), mis. `"4a.1"`.
    pub number: String,
    /// Step asli yang tergabung di langkah ini, berurutan.
    pub parts: Vec<StepPart>,
}

/// Satu step asli di dalam [`LiftedStep`].
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StepPart {
    /// Nomor di model lengkap.
    pub number: String,
    pub relation: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LiftedBranch {
    pub id: String,
    pub label: String,
    /// Huruf di level ini; `opt` selalu `a`.
    pub letter: String,
    pub items: Vec<LiftedItem>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LiftedBlock {
    pub number: String,
    pub branches: Vec<LiftedBranch>,
}

/// Isi flow di satu level. Cabang yang semua langkahnya tersembunyi tidak ikut; blok `alt`/`par` yang tinggal
/// satu cabang tetap ditampilkan sebagai cabang (SPEC §12.4).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum LiftedItem {
    Step(LiftedStep),
    Opt(LiftedBlock),
    Alt(LiftedBlock),
    Par(LiftedBlock),
}

/// Satu baris data di kartu tipe: field class atau record, atau varian enum atau union.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Member<'a> {
    pub name: &'a str,
    pub ty: Option<&'a TypeRef>,
    pub description: Option<&'a str>,
    pub variant: bool,
}

impl<'a> Tree<'a> {
    pub fn new(model: &'a Model) -> Self {
        let mut nodes = HashMap::new();
        let mut top = Vec::new();
        let mut children: HashMap<&str, Vec<&str>> = HashMap::new();
        for e in &model.elements {
            nodes.insert(e.id(), e);
            match e.parent() {
                Some(parent) => children.entry(parent).or_default().push(e.id()),
                None => top.push(e.id()),
            }
        }
        let relations = model.relations.iter().map(|r| (r.id.as_str(), r)).collect();
        Tree {
            model,
            nodes,
            top,
            children,
            relations,
        }
    }

    pub fn node(&self, id: &str) -> Option<&'a Element> {
        self.nodes.get(id).copied()
    }

    /// Anak langsung, dalam urutan deklarasi. `None` untuk elemen top-level.
    pub fn children(&self, id: Option<&str>) -> &[&'a str] {
        match id {
            Some(id) => self.children.get(id).map_or(&[], Vec::as_slice),
            None => &self.top,
        }
    }

    pub fn has_children(&self, id: &str) -> bool {
        !self.children(Some(id)).is_empty()
    }

    /// Field atau varian elemen tipe, dalam urutan tulis.
    pub fn members(&self, id: &str) -> Vec<Member<'a>> {
        let Some(Element::Code(code)) = self.node(id) else {
            return Vec::new();
        };
        let field = |f: &'a crate::model::Field| Member {
            name: &f.id,
            ty: Some(&f.ty),
            description: f.description.as_deref(),
            variant: false,
        };
        let variant = |v: &'a crate::model::Variant| Member {
            name: &v.id,
            ty: v.ty.as_ref(),
            description: v.description.as_deref(),
            variant: true,
        };
        match &code.form {
            CodeForm::Class(c) => c.fields.iter().map(field).collect(),
            CodeForm::Record(r) => r.fields.iter().map(field).collect(),
            CodeForm::Enum(e) => e.variants.iter().map(variant).collect(),
            CodeForm::Union(u) => u.variants.iter().map(variant).collect(),
            _ => Vec::new(),
        }
    }

    /// Elemen ini bisa dibuka: punya anak, atau punya field/varian yang digambar sebagai baris kartu.
    pub fn opens(&self, id: &str) -> bool {
        self.has_children(id) || !self.members(id).is_empty()
    }

    /// Elemen ini atau salah satu leluhurnya `external`.
    pub fn external(&self, id: &str) -> bool {
        let mut at = self.node(id);
        while let Some(e) = at {
            if e.external() {
                return true;
            }
            at = e.parent().and_then(|p| self.node(p));
        }
        false
    }

    pub fn relation(&self, id: &str) -> Option<&'a Relation> {
        self.relations.get(id).copied()
    }

    pub fn flow(&self, id: &str) -> Option<&'a Flow> {
        self.model.flow(id)
    }

    /// Elemen yang terbuka di level `level` (1–4).
    pub fn expanded_for_level(&self, level: u8) -> HashSet<String> {
        let opens = LEVELS.iter().find(|l| l.level == level).map_or(&[][..], |l| l.opens);
        self.model
            .elements
            .iter()
            .filter(|e| opens.contains(&e.keyword()) && self.opens(e.id()))
            .map(|e| e.id().to_string())
            .collect()
    }

    /// Level yang isi terbukanya sama persis dengan `expanded`, kalau ada.
    pub fn level_of(&self, expanded: &HashSet<String>) -> Option<u8> {
        LEVELS
            .iter()
            .map(|l| l.level)
            .find(|&l| &self.expanded_for_level(l) == expanded)
    }

    /// Buka elemen, atau tutup dan lupakan elemen terbuka di dalamnya.
    pub fn toggle(&self, expanded: &mut HashSet<String>, id: &str) {
        if expanded.remove(id) {
            expanded.retain(|other| !self.ancestry(other).contains(&id));
        } else if self.opens(id) {
            expanded.insert(id.to_string());
        }
    }

    fn ancestry<'id>(&self, id: &'id str) -> Vec<&'id str>
    where
        'a: 'id,
    {
        let mut chain = vec![id];
        let mut cur = id;
        while let Some(parent) = self.node(cur).and_then(Element::parent) {
            chain.push(parent);
            cur = parent;
        }
        chain.reverse();
        chain
    }

    /// vis(x): leluhur-atau-diri-sendiri x yang berada di frontier (SPEC §14.2).
    pub fn visible<'id>(&self, expanded: &HashSet<String>, id: &'id str) -> &'id str
    where
        'a: 'id,
    {
        for step in self.ancestry(id) {
            if !expanded.contains(step) || !self.has_children(step) {
                return step;
            }
        }
        id
    }

    /// Lifting + aggregasi per pasangan berarah (SPEC §14.2, §14.3), dalam urutan kemunculan pertama.
    pub fn lift_edges(&self, expanded: &HashSet<String>) -> Vec<LiftedEdge> {
        let mut out: Vec<LiftedEdge> = Vec::new();
        let mut index: HashMap<(&str, &str), usize> = HashMap::new();
        for r in &self.model.relations {
            let from = self.visible(expanded, &r.from);
            let to = self.visible(expanded, &r.to);
            // Rekursi digambar sebagai loop hanya kalau elemennya sendiri terlihat.
            let recursion = r.from == r.to && from == r.from;
            if from == to && !recursion {
                continue;
            }
            let i = *index.entry((from, to)).or_insert_with(|| {
                out.push(LiftedEdge {
                    from: from.to_string(),
                    to: to.to_string(),
                    sources: Vec::new(),
                    ops: Vec::new(),
                    structural: true,
                    label: None,
                    data: Vec::new(),
                });
                out.len() - 1
            });
            let g = &mut out[i];
            // Deployment expands one declaration into adjacent placement pairs.
            // A closed node can lift several of them back onto the same arrow.
            if g.sources.last() == Some(&r.id) {
                continue;
            }
            g.label = if g.sources.is_empty() && r.from == from && r.to == to {
                r.label.clone()
            } else {
                None
            };
            g.sources.push(r.id.clone());
            if r.category != Category::Structure {
                g.structural = false;
            }
            if !g.ops.contains(&r.op) {
                g.ops.push(r.op);
            }
            for d in &r.data {
                let entry = match g.data.iter().position(|x| x.dir == d.dir) {
                    Some(p) => &mut g.data[p],
                    None => {
                        g.data.push(LiftedData {
                            dir: d.dir,
                            types: Vec::new(),
                        });
                        g.data.last_mut().expect("baru saja diisi")
                    }
                };
                if !entry.types.contains(&d.ty) {
                    entry.types.push(d.ty.clone());
                }
            }
        }
        out
    }

    /// Lifting flow (SPEC §12.4), per sequence: step yang relasinya menjadi internal disembunyikan, step
    /// berurutan yang jatuh ke panah yang sama digabung, cabang kosong hilang, lalu semuanya dinomori ulang.
    pub fn lift_flow(&self, flow: &Flow, lifted: &[LiftedEdge]) -> Vec<LiftedItem> {
        let mut routes = HashMap::new();
        for (route, edge) in lifted.iter().enumerate() {
            for source in &edge.sources {
                routes.entry(source.as_str()).or_insert(route);
            }
        }
        let mut items = self.lift_sequence(&flow.steps, &routes);
        renumber(&mut items, "");
        items
    }

    fn lift_sequence(&self, items: &[FlowItem], routes: &HashMap<&str, usize>) -> Vec<LiftedItem> {
        let mut out: Vec<LiftedItem> = Vec::new();
        for item in items {
            match item {
                FlowItem::Step(s) => {
                    let Some(&route) = routes.get(s.relation.as_str()) else {
                        continue;
                    };
                    let part = StepPart {
                        number: s.number.clone(),
                        relation: s.relation.clone(),
                        note: s.note.clone(),
                    };
                    match out.last_mut() {
                        Some(LiftedItem::Step(last)) if last.route == route => last.parts.push(part),
                        _ => out.push(LiftedItem::Step(LiftedStep {
                            route,
                            number: String::new(),
                            parts: vec![part],
                        })),
                    }
                }
                FlowItem::Opt(o) => {
                    let branches = self.lift_branches(std::slice::from_ref(&o.branch), routes);
                    if !branches.is_empty() {
                        out.push(LiftedItem::Opt(LiftedBlock {
                            number: String::new(),
                            branches,
                        }));
                    }
                }
                FlowItem::Alt(b) | FlowItem::Par(b) => {
                    let branches = self.lift_branches(&b.branches, routes);
                    if branches.is_empty() {
                        continue;
                    }
                    let block = LiftedBlock {
                        number: String::new(),
                        branches,
                    };
                    out.push(match item {
                        FlowItem::Alt(_) => LiftedItem::Alt(block),
                        _ => LiftedItem::Par(block),
                    });
                }
            }
        }
        out
    }

    fn lift_branches(&self, branches: &[Branch], routes: &HashMap<&str, usize>) -> Vec<LiftedBranch> {
        branches
            .iter()
            .filter_map(|b| {
                let items = self.lift_sequence(&b.steps, routes);
                (!items.is_empty()).then(|| LiftedBranch {
                    id: b.id.clone(),
                    label: b.label.clone(),
                    letter: String::new(),
                    items,
                })
            })
            .collect()
    }
}

/// Nomori ulang satu sequence (SPEC §12.3): `prefix` kosong untuk jalur utama, `"4a."` untuk isi cabang.
fn renumber(items: &mut [LiftedItem], prefix: &str) {
    for (i, item) in items.iter_mut().enumerate() {
        let number = format!("{prefix}{}", i + 1);
        match item {
            LiftedItem::Step(s) => s.number = number,
            LiftedItem::Opt(b) | LiftedItem::Alt(b) | LiftedItem::Par(b) => {
                for (k, branch) in b.branches.iter_mut().enumerate() {
                    branch.letter = letter(k);
                    renumber(&mut branch.items, &format!("{number}{}.", branch.letter));
                }
                b.number = number;
            }
        }
    }
}

/// Huruf cabang ke-`k`: `a`, `b`, …, `z`, `aa`, `ab`, ….
pub fn letter(k: usize) -> String {
    let mut k = k;
    let mut out = Vec::new();
    loop {
        out.push((b'a' + (k % 26) as u8) as char);
        if k < 26 {
            break;
        }
        k = k / 26 - 1;
    }
    out.iter().rev().collect()
}

/// Semua langkah di hasil [`Tree::lift_flow`], termasuk di dalam cabang, dalam urutan baca.
pub fn lifted_steps(items: &[LiftedItem]) -> Vec<&LiftedStep> {
    fn walk<'a>(items: &'a [LiftedItem], out: &mut Vec<&'a LiftedStep>) {
        for item in items {
            match item {
                LiftedItem::Step(s) => out.push(s),
                LiftedItem::Opt(b) | LiftedItem::Alt(b) | LiftedItem::Par(b) => {
                    for branch in &b.branches {
                        walk(&branch.items, out);
                    }
                }
            }
        }
    }
    let mut out = Vec::new();
    walk(items, &mut out);
    out
}

/// `id` adalah `root` atau berada di dalamnya.
pub fn within(id: &str, root: &str) -> bool {
    id.strip_prefix(root)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
}
