//! Pohon elemen, level zoom, dan lifting relasi serta flow ke level yang sedang tampil.

use std::collections::{HashMap, HashSet};

use crate::model::{DataFlow, Edge, Flow, Model, Node};
use serde::Serialize;

pub struct Tree<'a> {
    pub model: &'a Model,
    nodes: HashMap<&'a str, &'a Node>,
    top: Vec<&'a str>,
    children: HashMap<&'a str, Vec<&'a str>>,
}

/// Level zoom Z1–Z4. Z1 hanya top-level; tiap level membuka satu jenis elemen lagi.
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
        opens: &["system", "container", "component", "code"],
    },
];

/// Panah di peta: satu atau lebih relasi yang jatuh ke pasangan elemen terlihat yang sama.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LiftedEdge {
    pub from: String,
    pub to: String,
    /// Id relasi asal.
    pub sources: Vec<String>,
    pub ops: Vec<String>,
    /// True kalau semua relasi asal struktural (extends, implements, owns, refers).
    pub structural: bool,
    pub labels: Vec<String>,
    pub data: Vec<DataFlow>,
}

/// Satu langkah flow setelah di-lift ke level yang sedang tampil.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FlowStep {
    /// Indeks panah di hasil [`Tree::lift_edges`].
    pub route: usize,
    /// Nomor step asli (mulai dari 1) yang tergabung di langkah ini.
    pub steps: Vec<usize>,
    pub labels: Vec<String>,
}

impl<'a> Tree<'a> {
    pub fn new(model: &'a Model) -> Self {
        let mut nodes = HashMap::new();
        let mut top = Vec::new();
        let mut children: HashMap<&str, Vec<&str>> = HashMap::new();
        for n in &model.nodes {
            nodes.insert(n.id.as_str(), n);
            match n.parent.as_deref() {
                Some(parent) => children.entry(parent).or_default().push(&n.id),
                None => top.push(n.id.as_str()),
            }
        }
        Tree {
            model,
            nodes,
            top,
            children,
        }
    }

    pub fn node(&self, id: &str) -> Option<&'a Node> {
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

    pub fn edge(&self, id: &str) -> Option<&'a Edge> {
        self.model.edges.iter().find(|e| e.id == id)
    }

    pub fn flow(&self, id: &str) -> Option<&'a Flow> {
        self.model.flows.iter().find(|f| f.id == id)
    }

    /// Elemen yang terbuka di level `level` (1–4).
    pub fn expanded_for_level(&self, level: u8) -> HashSet<String> {
        let opens = LEVELS.iter().find(|l| l.level == level).map_or(&[][..], |l| l.opens);
        self.model
            .nodes
            .iter()
            .filter(|n| opens.contains(&n.kind) && self.has_children(&n.id))
            .map(|n| n.id.clone())
            .collect()
    }

    /// Level yang isi terbukanya sama persis dengan `expanded`, kalau ada.
    pub fn level_of(&self, expanded: &HashSet<String>) -> Option<u8> {
        LEVELS
            .iter()
            .map(|l| l.level)
            .find(|&l| &self.expanded_for_level(l) == expanded)
    }

    /// Open an element or close it and forget expansion of its descendants.
    pub fn toggle(&self, expanded: &mut HashSet<String>, id: &str) {
        if expanded.remove(id) {
            expanded.retain(|other| !self.ancestry(other).contains(&id));
        } else if self.has_children(id) {
            expanded.insert(id.to_string());
        }
    }

    fn ancestry<'id>(&self, id: &'id str) -> Vec<&'id str>
    where
        'a: 'id,
    {
        let mut chain = vec![id];
        let mut cur = id;
        while let Some(parent) = self.node(cur).and_then(|n| n.parent.as_deref()) {
            chain.push(parent);
            cur = parent;
        }
        chain.reverse();
        chain
    }

    /// vis(x): leluhur-atau-diri-sendiri x yang berada di frontier (§10.2).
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

    /// Lifting + aggregasi per pasangan berarah (§10.2, §10.3), dalam urutan kemunculan pertama.
    pub fn lift_edges(&self, expanded: &HashSet<String>) -> Vec<LiftedEdge> {
        let mut out: Vec<LiftedEdge> = Vec::new();
        let mut index: HashMap<(&str, &str), usize> = HashMap::new();
        for e in &self.model.edges {
            let from = self.visible(expanded, &e.from);
            let to = self.visible(expanded, &e.to);
            // Rekursi digambar sebagai loop hanya kalau elemennya sendiri terlihat (§10.2).
            let recursion = e.from == e.to && from == e.from;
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
                    labels: Vec::new(),
                    data: Vec::new(),
                });
                out.len() - 1
            });
            let g = &mut out[i];
            g.sources.push(e.id.clone());
            if e.category != "structure" {
                g.structural = false;
            }
            if !g.ops.contains(&e.op) {
                g.ops.push(e.op.clone());
            }
            if let Some(label) = &e.label {
                g.labels.push(label.clone());
            }
            for d in &e.data {
                let entry = match g.data.iter().position(|x| x.dir == d.dir) {
                    Some(p) => &mut g.data[p],
                    None => {
                        g.data.push(DataFlow {
                            dir: d.dir,
                            payload: Vec::new(),
                            refs: Vec::new(),
                        });
                        g.data.last_mut().expect("baru saja diisi")
                    }
                };
                for p in &d.payload {
                    if !entry.payload.contains(p) {
                        entry.payload.push(p.clone());
                    }
                }
                for id in &d.refs {
                    if !entry.refs.contains(id) {
                        entry.refs.push(id.clone());
                    }
                }
            }
        }
        out
    }

    /// Lifting flow (§12): step yang relasinya menjadi internal disembunyikan, dan step
    /// berurutan yang jatuh ke panah yang sama digabung jadi satu langkah.
    pub fn lift_flow(&self, flow: &Flow, lifted: &[LiftedEdge]) -> Vec<FlowStep> {
        // For short flows, scanning costs less than allocating and populating both indexes.
        let indexes = (flow.steps.len() > 8).then(|| {
            let mut routes = HashMap::new();
            for (route, edge) in lifted.iter().enumerate() {
                for source in &edge.sources {
                    routes.entry(source.as_str()).or_insert(route);
                }
            }
            let mut labels = HashMap::with_capacity(self.model.edges.len());
            for edge in &self.model.edges {
                labels.entry(edge.id.as_str()).or_insert(edge.label.as_ref());
            }
            (routes, labels)
        });

        let mut out: Vec<FlowStep> = Vec::new();
        for (i, step) in flow.steps.iter().enumerate() {
            let route = match &indexes {
                Some((routes, _)) => routes.get(step.edge.as_str()).copied(),
                None => lifted.iter().position(|edge| edge.sources.contains(&step.edge)),
            };
            let Some(route) = route else { continue };
            let label = step
                .label
                .as_ref()
                .or_else(|| match &indexes {
                    Some((_, labels)) => labels.get(step.edge.as_str()).copied().flatten(),
                    None => self.edge(&step.edge).and_then(|edge| edge.label.as_ref()),
                })
                .cloned();
            match out.last_mut() {
                Some(last) if last.route == route => {
                    last.steps.push(i + 1);
                    last.labels.extend(label);
                }
                _ => out.push(FlowStep {
                    route,
                    steps: vec![i + 1],
                    labels: label.into_iter().collect(),
                }),
            }
        }
        out
    }
}

/// `id` adalah `root` atau berada di dalamnya.
pub fn within(id: &str, root: &str) -> bool {
    id.strip_prefix(root)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
}
