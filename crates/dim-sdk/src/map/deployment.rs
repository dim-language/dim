//! Deployment maps (§14.5). Node paths are local to one environment. Outside
//! software elements use absolute paths (`::shop.gateway`) to avoid collisions.
use super::{
    BoxKind, Layout, LiftedEdge, SceneBox, Tree, ZoomLayout, geometry, inspect, layout, style, text, tree::EdgeGroups,
};
use crate::i18n::Lang;
use crate::model::{DeploymentElement, Element, ElementId, Environment, Model};
use serde::Serialize;
use std::collections::{HashMap, HashSet};

/// An environment with indexed placements. Construct once and project different open nodes.
pub struct DeploymentMap<'a> {
    pub environment: &'a Environment,
    software: Tree<'a>,
    elements: HashMap<&'a str, &'a DeploymentElement>,
    children: HashMap<&'a str, Vec<&'a str>>,
    roots: Vec<&'a str>,
    placements: HashMap<&'a str, Vec<&'a str>>,
    outside: HashMap<&'a str, String>,
    omitted: HashSet<&'a str>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeploymentProjection {
    pub width: f32,
    pub height: f32,
    pub max_depth: usize,
    pub boxes: Vec<DeploymentBox>,
    pub routes: Vec<DeploymentRoute>,
}

#[derive(Debug, Serialize)]
pub struct DeploymentBox {
    #[serde(flatten)]
    pub scene: SceneBox,
    /// Container path for a placement or an omitted container.
    pub container: Option<String>,
    pub replicas: Option<u32>,
    pub omitted: bool,
}

#[derive(Debug, Serialize)]
pub struct DeploymentRoute {
    /// Software source IDs are unchanged. Infra source IDs start with `infra:`.
    pub edge: LiftedEdge,
    pub path: String,
    pub meta: String,
    #[serde(skip)]
    pub geometry: super::Geometry,
    #[serde(skip)]
    pub label: String,
}

impl layout::Hierarchy for DeploymentMap<'_> {
    fn kids(&self, id: &str) -> &[&str] {
        self.children.get(id).map_or(&[], Vec::as_slice)
    }
}

impl<'a> DeploymentMap<'a> {
    pub fn new(model: &'a Model, environment: &str) -> Option<Self> {
        let environment = model.environment(environment)?;
        let mut map = Self {
            environment,
            software: Tree::new(model),
            elements: HashMap::new(),
            children: HashMap::new(),
            roots: Vec::new(),
            placements: HashMap::new(),
            outside: HashMap::new(),
            omitted: environment.omitted.iter().map(String::as_str).collect(),
        };
        for e in &environment.elements {
            // Models supplied as JSON can have invalid placement paths or parents.
            if e.id().starts_with("::")
                || ElementId(e.id()).parent().map(|p| p.0) != e.parent()
                || map.elements.insert(e.id(), e).is_some()
            {
                return None;
            }
            if let Some(parent) = e.parent() {
                map.children.entry(parent).or_default().push(e.id());
            } else {
                map.roots.push(e.id());
            }
            if let DeploymentElement::Deploy(d) = e {
                map.placements.entry(&d.container).or_default().push(&d.id);
            }
        }
        if map
            .children
            .keys()
            .any(|parent| !matches!(map.elements.get(parent), Some(DeploymentElement::Node(_))))
            || environment
                .relations
                .iter()
                .any(|r| !map.elements.contains_key(r.from.as_str()) || !map.elements.contains_key(r.to.as_str()))
        {
            return None;
        }
        let endpoints: HashSet<_> = model
            .relations
            .iter()
            .flat_map(|r| [r.from.as_str(), r.to.as_str()])
            .collect();
        for e in &model.elements {
            let outside = match e {
                Element::Container(_) => e.external() || map.omitted.contains(e.id()),
                Element::Person(_) => true,
                Element::System(_) => {
                    endpoints.contains(e.id()) || (e.external() && !map.software.has_children(e.id()))
                }
                _ => false,
            };
            if outside {
                map.outside.insert(e.id(), format!("::{}", e.id()));
            }
        }
        Some(map)
    }

    /// Depth zero closes all top-level nodes. The maximum exposes every placement.
    pub fn max_depth(&self) -> usize {
        self.elements
            .keys()
            .map(|id| id.matches('.').count())
            .max()
            .unwrap_or(0)
    }

    pub fn expanded_for_depth(&self, depth: usize) -> HashSet<String> {
        self.children
            .keys()
            .filter(|id| id.matches('.').count() < depth)
            .map(|id| id.to_string())
            .collect()
    }

    fn visible<'b>(&self, expanded: &HashSet<String>, id: &'b str) -> &'b str {
        ElementId(id)
            .lineage()
            .skip(1)
            .filter(|p| !expanded.contains(*p))
            .last()
            .unwrap_or(id)
    }

    fn targets(&self, expanded: &HashSet<String>, id: &str) -> Vec<&str> {
        let owner = self.software.container_of(id).map_or(id, |c| c.base.id.as_str());
        if self.omitted.contains(owner) {
            return Vec::new();
        }
        if let Some(outside) = self.outside.get(owner) {
            return vec![outside.as_str()];
        }
        // Several placements can collapse to one closed node. Keep the source ID once per pair.
        let mut seen = HashSet::new();
        self.placements
            .get(owner)
            .into_iter()
            .flatten()
            .map(|path| self.visible(expanded, path))
            .filter(|path| seen.insert(*path))
            .collect()
    }

    /// Cross-product of deployments for each interaction, followed by infra relations.
    pub fn lift_edges(&self, expanded: &HashSet<String>) -> Vec<LiftedEdge> {
        let mut groups = EdgeGroups::default();
        for r in &self.software.model.relations {
            let destinations = self.targets(expanded, &r.to);
            for from in self.targets(expanded, &r.from) {
                for &to in &destinations {
                    if from != to {
                        groups.add(from, to, &r.id, r);
                    }
                }
            }
        }
        for r in &self.environment.relations {
            let from = self.visible(expanded, &r.from);
            let to = self.visible(expanded, &r.to);
            if from != to {
                groups.add(from, to, &format!("infra:{}", r.id), r);
            }
        }
        groups.edges
    }

    /// Project any set of open node paths. A closed ancestor hides all its descendants.
    pub fn project(&self, expanded: &HashSet<String>, lang: Lang) -> DeploymentProjection {
        self.draw(self.layout(expanded, 40.), expanded, lang, None)
    }

    /// A fixed full layout for native cameras. Changing the zoom never moves boxes.
    pub fn zoom_layout(&self, initial_scale: f32) -> ZoomLayout {
        let scale = initial_scale.clamp(0.1, 1.);
        let gap = (24. / scale / 8.).ceil() * 8.;
        let full = self.layout(&self.expanded_for_depth(self.max_depth()), gap);
        ZoomLayout::with_targets(full, |id| self.elements.get(id).and_then(|e| e.parent()))
    }

    pub fn expanded_at_zoom(&self, camera: &ZoomLayout, zoom: f32, prev: &HashSet<String>) -> HashSet<String> {
        camera.expand(self, &self.roots, zoom, prev)
    }

    pub fn reveal_scale(&self, camera: &ZoomLayout, id: &str) -> f32 {
        if id.starts_with("::") {
            return 0.;
        }
        ElementId(id)
            .lineage()
            .skip(1)
            .map(|p| camera.opening_scale(p))
            .fold(0., f32::max)
    }

    /// Use a camera created by this environment's `zoom_layout`.
    pub fn project_at_zoom(
        &self,
        camera: &ZoomLayout,
        expanded: &HashSet<String>,
        zoom: f32,
        lang: Lang,
    ) -> DeploymentProjection {
        let full = camera.full();
        let boxes = full
            .boxes
            .iter()
            .filter(|r| r.id.starts_with("::") || self.visible(expanded, &r.id) == r.id)
            .map(|rect| {
                let mut r = rect.clone();
                r.region &= expanded.contains(&r.id);
                r
            })
            .collect();
        self.draw(
            Layout {
                width: full.width,
                height: full.height,
                boxes,
            },
            expanded,
            lang,
            Some(zoom),
        )
    }

    fn layout(&self, expanded: &HashSet<String>, gap: f32) -> Layout {
        let outside = |person| {
            self.software
                .model
                .elements
                .iter()
                .filter(move |e| matches!(e, Element::Person(_)) == person)
                .filter_map(|e| self.outside.get(e.id()).map(String::as_str))
        };
        let top = outside(true)
            .chain(self.roots.iter().copied())
            .chain(outside(false))
            .collect();
        layout::arrange(self, top, expanded, gap)
    }

    fn draw(&self, layout: Layout, expanded: &HashSet<String>, lang: Lang, zoom: Option<f32>) -> DeploymentProjection {
        let mut labels = Vec::new();
        let by_id: HashMap<_, _> = layout.boxes.iter().map(|b| (b.id.as_str(), b)).collect();
        let obstacles: Vec<_> = layout.boxes.iter().filter(|b| !b.region).collect();
        let mut ports = HashMap::<String, Vec<super::Pt>>::new();
        let routes = self
            .lift_edges(expanded)
            .into_iter()
            .map(|edge| {
                let occupied: Vec<_> = [&edge.from, &edge.to]
                    .into_iter()
                    .filter_map(|id| ports.get(id))
                    .flatten()
                    .copied()
                    .collect();
                let mut geometry = geometry::with_ports(
                    by_id[edge.from.as_str()],
                    by_id[edge.to.as_str()],
                    &obstacles,
                    &occupied,
                );
                let curve = geometry.curve;
                ports.entry(edge.from.clone()).or_default().push(curve.start());
                ports.entry(edge.to.clone()).or_default().push(curve.end());
                let path = curve.svg_path();
                let ops = edge.ops.iter().map(|op| op.as_str()).collect::<Vec<_>>().join(", ");
                let data = text::data_text(&self.software, &edge, lang);
                let meta = [edge.label.as_deref().unwrap_or_default(), &ops, &data]
                    .into_iter()
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join(" · ");
                let label = if edge.sources.len() > 1 {
                    text::relations(edge.sources.len(), lang)
                } else {
                    edge.label
                        .clone()
                        .unwrap_or_else(|| text::op_word(edge.ops[0], lang).to_owned())
                };
                if let Some(scale) = zoom {
                    let unit = 1. / scale.clamp(0.02, 16.);
                    let chars = if scale < 1. && edge.sources.len() > 1 {
                        2
                    } else {
                        label.chars().count()
                    };
                    let width = (16. + 7. * chars as f32) * unit;
                    geometry.mid = super::projection::label_anchor(geometry, width, &layout.boxes, &labels, unit);
                    labels.push((geometry.mid, width));
                }
                DeploymentRoute {
                    edge,
                    path,
                    meta,
                    geometry,
                    label,
                }
            })
            .collect();
        DeploymentProjection {
            width: layout.width,
            height: layout.height,
            max_depth: self.max_depth(),
            routes,
            boxes: layout
                .boxes
                .into_iter()
                .map(|rect| self.scene_box(rect, lang))
                .collect(),
        }
    }

    fn scene_box(&self, rect: super::MapBox, lang: Lang) -> DeploymentBox {
        let Details {
            text,
            kind_label,
            description,
            detail,
            appearance,
            external,
            container,
            replicas,
            omitted,
        } = self.details(&rect.id, lang);
        let kind = if rect.region {
            BoxKind::Region
        } else {
            BoxKind::Place {
                opens: self.children.contains_key(rect.id.as_str()),
            }
        };
        let scene = SceneBox {
            rect,
            kind,
            text,
            kind_label,
            appearance,
            external,
            description,
            detail: (!detail.is_empty()).then_some(detail),
            visibility: None,
            visibility_name: None,
            member_title: None,
            is_static: false,
            is_abstract: false,
        };
        DeploymentBox {
            scene,
            container,
            replicas,
            omitted,
        }
    }

    fn details(&self, id: &str, lang: Lang) -> Details {
        let model = self.software.model;
        let mut container = None;
        let mut replicas = None;
        let mut omitted = false;
        let mut external = false;
        let (text, kind_label, description, detail, appearance) = if let Some(id) = id.strip_prefix("::") {
            let e = self.software.node(id).expect("indexed outside element");
            external = e.external();
            omitted = self.omitted.contains(id);
            if matches!(e, Element::Container(_)) {
                container = Some(id.to_owned());
            }
            let label = if omitted {
                lang.pick("Tidak ditempatkan", "Omitted").into()
            } else {
                text::kind_name(e.keyword(), external, lang)
            };
            (
                e.name().to_owned(),
                label,
                e.base().description.clone(),
                id.to_owned(),
                style::appearance(model, e),
            )
        } else {
            match self.elements[id] {
                DeploymentElement::Node(n) => (
                    n.name.clone(),
                    text::kind_name("node", false, lang),
                    n.description.clone(),
                    text::techs(&self.software, &n.techs),
                    style::appearance_of(model, "node", None, &n.tags),
                ),
                DeploymentElement::Infra(i) => (
                    i.name.clone(),
                    format!("Infra · {}", i.role.as_str()),
                    i.description.clone(),
                    text::techs(&self.software, &i.techs),
                    style::appearance_of(model, "infra", Some(i.role.as_str()), &i.tags),
                ),
                DeploymentElement::Deploy(d) => {
                    container = Some(d.container.clone());
                    replicas = Some(d.replicas);
                    let name = d.id.rsplit('.').next().unwrap_or(&d.id);
                    (
                        name.to_owned(),
                        format!("Deploy × {}", d.replicas),
                        d.description.clone(),
                        d.container.clone(),
                        style::appearance_of(model, "deploy", None, &d.tags),
                    )
                }
            }
        };
        Details {
            text,
            kind_label,
            description,
            detail,
            appearance,
            external,
            container,
            replicas,
            omitted,
        }
    }

    pub fn keyword(&self, id: &str) -> Option<&'static str> {
        if let Some(id) = id.strip_prefix("::") {
            return self.software.node(id).map(Element::keyword);
        }
        Some(match self.elements.get(id)? {
            DeploymentElement::Node(_) => "node",
            DeploymentElement::Infra(_) => "infra",
            DeploymentElement::Deploy(_) => "deploy",
        })
    }

    pub fn place(&self, id: &str) -> Option<&'a crate::model::SourceSpan> {
        let spans = self.software.model.spans.as_ref()?;
        match id.strip_prefix("::") {
            Some(id) => spans.elements.get(id),
            None => spans.environments.get(&format!("{}.{}", self.environment.id, id)),
        }
    }

    /// All deployment nodes and placements, with search retaining the ancestor chain.
    pub fn outline(&self, toggled: &HashSet<String>, query: &str, lang: Lang) -> Vec<inspect::Row> {
        let query = query.trim().to_lowercase();
        let mut rows = Vec::new();
        let outside = self
            .software
            .model
            .elements
            .iter()
            .filter_map(|e| self.outside.get(e.id()).map(String::as_str));
        let mut stack: Vec<_> = self.roots.iter().copied().chain(outside).collect();
        stack.reverse();
        let mut keep = HashSet::new();
        while let Some(id) = stack.pop() {
            let d = self.details(id, lang);
            let depth = if id.starts_with("::") {
                0
            } else {
                id.matches('.').count()
            };
            let branch = self.children.contains_key(id);
            let open = branch && (!query.is_empty() || ((depth < 2) != toggled.contains(id)));
            if open {
                stack.extend(self.children[id].iter().rev().copied());
            }
            if !query.is_empty()
                && [id, &d.text, &d.detail]
                    .iter()
                    .any(|s| s.to_lowercase().contains(&query))
            {
                keep.extend(ElementId(id).lineage());
            }
            rows.push(inspect::Row {
                id: id.into(),
                name: d.text,
                depth,
                kind: self.keyword(id).unwrap(),
                appearance: d.appearance,
                branch,
                open,
                external: d.external,
            });
        }
        if !query.is_empty() {
            rows.retain(|r| keep.contains(r.id.as_str()));
        }
        rows
    }

    pub fn inspect(&self, id: &str, lang: Lang) -> Option<inspect::Element> {
        let node = self.keyword(id)?;
        let d = self.details(id, lang);
        let children = self
            .children
            .get(id)
            .into_iter()
            .flatten()
            .map(|&path| {
                let child = self.details(path, lang);
                inspect::Child {
                    id: path.into(),
                    name: child.text,
                    kind: self.keyword(path).unwrap(),
                    appearance: child.appearance,
                    summary: child.detail,
                }
            })
            .collect::<Vec<_>>();
        let mut expanded = self.expanded_for_depth(self.max_depth());
        expanded.remove(id);
        let links = self
            .lift_edges(&expanded)
            .into_iter()
            .filter(|e| e.from == id || e.to == id)
            .map(|e| {
                let incoming = e.to == id;
                let other = if incoming { &e.from } else { &e.to };
                inspect::Link {
                    id: other.clone(),
                    name: self.details(other, lang).text,
                    label: e
                        .ops
                        .iter()
                        .map(|&o| text::op_word(o, lang))
                        .collect::<Vec<_>>()
                        .join(", "),
                    incoming,
                }
            })
            .collect::<Vec<_>>();
        Some(inspect::Element {
            id: id.to_owned(),
            name: d.text,
            appearance: d.appearance,
            external: d.external,
            node,
            inside: children.len(),
            touching: links.len(),
            kind_label: d.kind_label,
            tech: d.detail,
            description: d.description.unwrap_or_default(),
            place: self.place(id).cloned(),
            source: String::new(),
            repo: None,
            types: vec![],
            trail: vec![],
            children,
            links,
            flows: vec![],
        })
    }

    pub fn relations(&self, ids: &[&str], lang: Lang) -> Vec<inspect::Relation> {
        ids.iter()
            .filter_map(|&id| {
                let Some(raw) = id.strip_prefix("infra:") else {
                    let mut row = inspect::relations(&self.software, &[id], lang).pop()?;
                    row.types.clear();
                    return Some(row);
                };
                let relation = self.environment.relations.iter().find(|r| r.id == raw)?;
                Some(inspect::Relation {
                    id: id.to_owned(),
                    from: relation.from.clone(),
                    to: relation.to.clone(),
                    label: relation.label.clone().unwrap_or_default(),
                    op: relation.op.as_str().to_owned(),
                    tech: text::techs(&self.software, &relation.techs),
                    place: self
                        .software
                        .model
                        .spans
                        .as_ref()
                        .and_then(|s| s.relations.get(raw).cloned()),
                    types: vec![],
                })
            })
            .collect()
    }
}

struct Details {
    text: String,
    kind_label: String,
    description: Option<String>,
    detail: String,
    appearance: style::Appearance,
    external: bool,
    container: Option<String>,
    replicas: Option<u32>,
    omitted: bool,
}
