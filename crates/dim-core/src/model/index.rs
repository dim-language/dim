//! Borrowed lookup tables for repeated queries on a compiled model.
use super::{Container, Element, ElementId, Model, Relation};
use std::collections::HashMap;
use std::sync::OnceLock;

pub struct ModelIndex<'a> {
    nodes: HashMap<&'a str, &'a Element>,
    owners: OnceLock<HashMap<&'a str, &'a Container>>,
    top: Vec<&'a str>,
    children: HashMap<&'a str, Vec<&'a str>>,
    relations: HashMap<&'a str, &'a Relation>,
}

impl<'a> ModelIndex<'a> {
    pub fn new(model: &'a Model) -> Self {
        Self::with_visibility(model, |_| true)
    }

    /// Limit the child lists while retaining deep nodes for lifting relations.
    pub fn with_visibility(model: &'a Model, visible: impl Fn(&Element) -> bool) -> Self {
        let mut nodes = HashMap::new();
        let mut top = Vec::new();
        let mut children: HashMap<&str, Vec<&str>> = HashMap::new();
        for e in &model.elements {
            nodes.insert(e.id(), e);
            if !visible(e) {
                continue;
            }
            match e.parent() {
                Some(parent) => children.entry(parent).or_default().push(e.id()),
                None => top.push(e.id()),
            }
        }
        let relations = model.relations.iter().map(|r| (r.id.as_str(), r)).collect();
        Self {
            nodes,
            owners: OnceLock::new(),
            top,
            children,
            relations,
        }
    }

    pub fn node(&self, id: &str) -> Option<&'a Element> {
        self.nodes.get(id).copied()
    }

    /// Cache ownership for repeated selector checks, independent of declaration order.
    pub fn container_of(&self, id: &str) -> Option<&'a Container> {
        self.owners
            .get_or_init(|| {
                self.nodes
                    .keys()
                    .filter_map(|&path| {
                        ElementId(path).lineage().find_map(|id| match self.node(id) {
                            Some(Element::Container(c)) => Some((path, c)),
                            _ => None,
                        })
                    })
                    .collect()
            })
            .get(id)
            .copied()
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
}
