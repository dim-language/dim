use super::{ContainerRole, Element, Model, ModelIndex, Op};
use super::{ElementId, within};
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
    #[schemars(extend("enum" = crate::domain::architecture::DEPTHS))]
    pub depth: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Decision {
    pub name: String,
    #[schemars(extend("enum" = crate::domain::architecture::STATUSES))]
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

impl Architecture {
    pub fn is_empty(&self) -> bool {
        self.groups.is_empty() && self.views.is_empty() && self.rules.is_empty() && self.decisions.is_empty()
    }
}

/// An outgoing interaction in a cyclic component. One member per component
/// carries a concrete example so a large cycle is only printed once.
pub struct Cycle<'a> {
    pub relation: &'a str,
    pub example: Vec<&'a str>,
}

impl Model {
    pub(crate) fn container_of(&self, id: &str) -> Option<&super::Container> {
        let mut current = id;
        loop {
            if let Some(Element::Container(c)) = self.element(current) {
                return Some(c);
            }
            current = ElementId(current).parent()?.0;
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

    /// Include ancestors and descendants of the focus and its one-hop dependencies.
    /// Deeper members remain available for edge lifting even when hidden by depth.
    pub fn view_members(&self, id: &str) -> Option<Vec<String>> {
        self.select_view(id, false)
    }

    fn select_view(&self, id: &str, limit_depth: bool) -> Option<Vec<String>> {
        let view = self.architecture.views.get(id)?;
        let focus: HashSet<_> = view.focus.iter().map(String::as_str).collect();
        let mut roots = focus.clone();
        if view.dependencies {
            for r in &self.relations {
                if in_subtree(&focus, &r.from) {
                    roots.insert(&r.to);
                }
            }
        }
        let ancestors: HashSet<_> = roots.iter().flat_map(|id| ElementId(id).lineage()).collect();
        let external: HashSet<_> = self
            .elements
            .iter()
            .filter(|e| view.hide_external && e.external())
            .map(Element::id)
            .collect();
        Some(
            self.elements
                .iter()
                .filter(|e| !limit_depth || view.shows(e))
                .map(Element::id)
                .filter(|id| ancestors.contains(id) || in_subtree(&roots, id))
                .filter(|id| !view.hide_external || !in_subtree(&external, id))
                .map(str::to_owned)
                .collect(),
        )
    }

    /// Paths displayed at the view's maximum depth, in declaration order.
    pub fn view_paths(&self, id: &str) -> Option<Vec<String>> {
        self.select_view(id, true)
    }

    /// Compute strongly connected components of the lifted interaction graph, iteratively.
    pub fn cyclic_containers(&self) -> BTreeSet<&str> {
        self.container_cycles().into_keys().collect()
    }

    /// Each example follows real interactions and repeats its first container at the end.
    pub fn container_cycles(&self) -> BTreeMap<&str, Cycle<'_>> {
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
                edges.entry(a).or_default().push((b, r.id.as_str()));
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
                    stack.extend(edges.get(id).into_iter().flatten().map(|&(n, _)| (n, false)));
                }
            }
        }
        let mut cyclic = BTreeMap::new();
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
                // Pick one outgoing edge per member in declaration order. Starting
                // from the smallest id keeps the witness independent of hash order.
                let members: HashSet<_> = component.iter().copied().collect();
                let mut next = HashMap::new();
                for &id in &component {
                    let &(to, relation) = edges[id].iter().find(|(to, _)| members.contains(to)).unwrap();
                    next.insert(id, to);
                    cyclic.insert(
                        id,
                        Cycle {
                            relation,
                            example: Vec::new(),
                        },
                    );
                }
                let mut current = *component.iter().min().unwrap();
                let mut path = Vec::new();
                let mut positions = HashMap::new();
                loop {
                    if let Some(first) = positions.insert(current, path.len()) {
                        path.push(current);
                        cyclic.get_mut(current).unwrap().example = path.split_off(first);
                        break;
                    }
                    path.push(current);
                    current = next[current];
                }
            }
        }
        cyclic
    }
}

fn in_subtree(roots: &HashSet<&str>, id: &str) -> bool {
    ElementId(id).lineage().any(|p| roots.contains(p))
}

impl View {
    pub fn level(&self) -> u8 {
        match self.depth.as_deref() {
            Some("system") => 1,
            Some("container") => 2,
            Some("component") => 3,
            _ => 4,
        }
    }

    /// Depth limits element kinds, so nested components share a level.
    pub fn shows(&self, element: &Element) -> bool {
        let level = match element {
            Element::Person(_) | Element::System(_) => 1,
            Element::Container(_) => 2,
            Element::Component(_) => 3,
            Element::Endpoint(_) | Element::Code(_) => 4,
        };
        level <= self.level()
    }
}

impl Selector {
    pub(crate) fn matcher<'a>(&'a self, model: &'a Model, index: &'a ModelIndex<'_>) -> impl Fn(&str) -> bool + 'a {
        let group: HashSet<_> = match self {
            Self::Group(id) => model
                .architecture
                .groups
                .get(id)
                .into_iter()
                .flat_map(|g| g.members.iter().map(String::as_str))
                .collect(),
            _ => HashSet::new(),
        };
        move |id| match self {
            Self::Any => true,
            Self::Path(path) => within(id, path),
            Self::Group(_) => in_subtree(&group, id),
            Self::Role(role) => index.container_of(id).is_some_and(|c| c.role == *role),
        }
    }
}
