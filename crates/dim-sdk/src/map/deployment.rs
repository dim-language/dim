//! Deployment projection (§14.5). Only the map adapter sees the synthetic
//! hierarchy. Editing and inspection continue to use the original model.
use std::collections::HashMap;

use super::Tree;
use crate::model::{Base, DeploymentElement, Element, Model, Spans, System};

pub struct DeploymentMap {
    /// Layout input, not a source model. Relation IDs refer to original declarations.
    pub model: Model,
    pub kinds: HashMap<String, &'static str>,
}

impl DeploymentMap {
    pub fn new(source: &Model, environment: &str) -> Option<Self> {
        let env = source.environment(environment)?;
        let tree = Tree::new(source);
        let mut model = Model {
            version: source.version.clone(),
            config: source.config.clone(),
            architecture: Default::default(),
            elements: vec![],
            relations: vec![],
            flows: vec![],
            environments: vec![],
            spans: source.spans.as_ref().map(|s| Spans {
                relations: s.relations.clone(),
                ..Spans::default()
            }),
        };
        // Environment and software identifiers have independent namespaces.
        let key = |id: &str| format!("@environment.{}.{id}", env.id);
        let mut kinds = HashMap::new();
        let mut targets: HashMap<&str, Vec<String>> = HashMap::new();
        for item in &env.elements {
            let id = key(item.id());
            let (kind, name, description) = match item {
                DeploymentElement::Node(n) => ("node", n.name.clone(), n.description.clone()),
                DeploymentElement::Infra(i) => (
                    "infra",
                    i.name.clone(),
                    i.description.clone().or_else(|| Some(i.role.as_str().into())),
                ),
                DeploymentElement::Deploy(d) => {
                    targets.entry(&d.container).or_default().push(id.clone());
                    let container = tree.node(&d.container)?;
                    (
                        "deploy",
                        format!("{} ×{}", container.name(), d.replicas),
                        d.description.clone().or_else(|| Some(d.container.clone())),
                    )
                }
            };
            if let (Some(spans), Some(original)) = (&mut model.spans, &source.spans)
                && let Some(span) = original.environments.get(&format!("{}.{}", env.id, item.id()))
            {
                spans.elements.insert(id.clone(), span.clone());
            }
            kinds.insert(id.clone(), kind);
            // A system is the map's general-purpose expandable region.
            model.elements.push(Element::System(System {
                base: Base {
                    id,
                    parent: item.parent().map(key),
                    name,
                    description,
                    tags: vec![],
                    source: None,
                    meta: None,
                },
                external: false,
            }));
        }
        // Keep people, external containers and systems addressed directly outside
        // the node tree. An omitted container has no target, including for descendants.
        let mut outside = std::collections::HashSet::new();
        let owner = |id: &str| {
            let mut e = tree.node(id)?;
            while !matches!(e, Element::Person(_) | Element::System(_) | Element::Container(_)) {
                e = tree.node(e.parent()?)?;
            }
            Some(e.id())
        };
        for r in &source.relations {
            for id in [&r.from, &r.to] {
                if let Some(id) = owner(id) {
                    outside.insert(id);
                }
            }
        }
        for e in &source.elements {
            let element = match e {
                Element::Person(_) => e.clone(),
                Element::System(s) if outside.contains(e.id()) || (s.external && !tree.has_children(e.id())) => {
                    e.clone()
                }
                Element::Container(c) if tree.external(e.id()) => {
                    let mut c = c.clone();
                    c.base.parent = None;
                    c.external = true;
                    Element::Container(c)
                }
                _ => continue,
            };
            if let (Some(spans), Some(original)) = (&mut model.spans, &source.spans)
                && let Some(span) = original.elements.get(e.id())
            {
                spans.elements.insert(e.id().into(), span.clone());
            }
            targets.insert(e.id(), vec![e.id().into()]);
            model.elements.push(element);
        }
        for relation in &source.relations {
            let (Some(from), Some(to)) = (targets.get(owner(&relation.from)?), targets.get(owner(&relation.to)?))
            else {
                continue;
            };
            for a in from {
                for b in to {
                    if a == b && relation.from != relation.to {
                        continue;
                    }
                    let mut r = relation.clone();
                    r.from = a.clone();
                    r.to = b.clone();
                    model.relations.push(r);
                }
            }
        }
        for relation in &env.relations {
            let mut r = relation.clone();
            r.from = key(&r.from);
            r.to = key(&r.to);
            model.relations.push(r);
        }
        Some(Self { model, kinds })
    }
}
