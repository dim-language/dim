use super::{ContainerRole, Element, Model, Op};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Architecture {
    pub groups: BTreeMap<String, Group>,
    pub views: BTreeMap<String, View>,
    pub decisions: BTreeMap<String, Decision>,
    pub rules: BTreeMap<String, Rule>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Group {
    pub name: String,
    pub members: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct View {
    pub name: String,
    pub focus: Vec<String>,
    pub dependencies: bool,
    pub hide_external: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub depth: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Decision {
    pub name: String,
    pub status: String,
    pub affects: Vec<String>,
    pub context: String,
    pub consequence: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum Selector {
    Any,
    Role(ContainerRole),
    Group(String),
    Path(String),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Rule {
    Deny {
        from: Selector,
        to: Selector,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        except: Option<Selector>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        op: Option<Op>,
        message: String,
    },
    Acyclic {
        message: String,
    },
}

fn within(id: &str, root: &str) -> bool {
    id == root || id.strip_prefix(root).is_some_and(|s| s.starts_with('.'))
}

impl Architecture {
    pub fn is_empty(&self) -> bool {
        self.groups.is_empty() && self.views.is_empty() && self.rules.is_empty() && self.decisions.is_empty()
    }
}

impl Model {
    fn container_of(&self, id: &str) -> Option<&super::Container> {
        let mut current = id;
        loop {
            if let Some(Element::Container(c)) = self.element(current) {
                return Some(c);
            }
            current = current.rsplit_once('.')?.0;
        }
    }

    pub fn matches_selector(&self, selector: &Selector, id: &str) -> bool {
        match selector {
            Selector::Any => true,
            Selector::Path(path) => within(id, path),
            Selector::Group(group) => self
                .architecture
                .groups
                .get(group)
                .is_some_and(|g| g.members.iter().any(|p| within(id, p))),
            Selector::Role(role) => self.container_of(id).is_some_and(|c| c.role == *role),
        }
    }

    /// Project a view without orphaning descendants. Dependencies are one hop from the original focus.
    pub fn view_paths(&self, id: &str) -> Option<Vec<String>> {
        let view = self.architecture.views.get(id)?;
        let selected = |id: &str| view.focus.iter().any(|p| within(id, p));
        let mut roots = view.focus.clone();
        if view.dependencies {
            for r in &self.relations {
                if selected(&r.from) && !selected(&r.to) {
                    roots.push(r.to.clone());
                }
            }
        }
        let level = |kind: &str| match kind {
            "person" | "system" => 0,
            "container" => 1,
            "component" => 2,
            _ => 3,
        };
        let mut paths = Vec::new();
        for e in &self.elements {
            if !roots.iter().any(|p| within(e.id(), p) || within(p, e.id())) {
                continue;
            }
            if view.depth.as_deref().is_some_and(|d| level(e.kind()) > level(d)) {
                continue;
            }
            if view.hide_external && self.elements.iter().any(|a| a.external() && within(e.id(), a.id())) {
                continue;
            }
            paths.push(e.id().to_owned());
        }
        Some(paths)
    }

    /// Compute strongly connected components of the lifted interaction graph, iteratively.
    pub fn cyclic_containers(&self) -> BTreeSet<&str> {
        let containers: HashSet<_> = self
            .elements
            .iter()
            .filter(|e| matches!(e, Element::Container(_)))
            .map(Element::id)
            .collect();
        let owner = |id: &str| {
            let mut path = id;
            loop {
                if let Some(c) = containers.get(path) {
                    break Some(*c);
                }
                path = path.rsplit_once('.')?.0;
            }
        };
        let mut edges = HashMap::<_, Vec<_>>::new();
        let mut reverse = HashMap::<_, Vec<_>>::new();
        for r in &self.relations {
            if !r.op.is_structural()
                && let (Some(a), Some(b)) = (owner(&r.from), owner(&r.to))
                && a != b
            {
                edges.entry(a).or_default().push(b);
                reverse.entry(b).or_default().push(a);
            }
        }
        let mut seen = HashSet::new();
        let mut order = Vec::new();
        for &start in &containers {
            let mut stack = vec![(start, false)];
            while let Some((id, done)) = stack.pop() {
                if done {
                    order.push(id);
                } else if seen.insert(id) {
                    stack.push((id, true));
                    stack.extend(edges.get(id).into_iter().flatten().map(|&n| (n, false)));
                }
            }
        }
        let mut cyclic = BTreeSet::new();
        seen.clear();
        for start in order.into_iter().rev() {
            let mut stack = vec![start];
            let mut component = Vec::new();
            while let Some(id) = stack.pop() {
                if seen.insert(id) {
                    component.push(id);
                    stack.extend(reverse.get(id).into_iter().flatten().copied());
                }
            }
            if component.len() > 1 {
                cyclic.extend(component);
            }
        }
        cyclic
    }
}
