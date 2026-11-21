//! What the side panels say about the model: the element tree (Struktur), one element, one flow, and the
//! relations behind one arrow on the map. Plain Rust over the compiler's output; lib.rs turns it into shapes.

use std::collections::HashSet;

use dim::code::CodeDetail;
use dim::model::{Edge, Model, SpanOut};
use dim::Output;
use dim::map::Tree;

use crate::view::{child_summary, icon, kind_name, utf16_line_col};

/// Elements this deep or shallower start open in the tree: systems and containers, not their contents.
const OPEN_DEPTH: usize = 2;

/// Where something is written: its file, its line, and its UTF-16 range in that file's text.
#[derive(Default)]
pub struct Place {
    pub file: String,
    pub line: f64,
    pub start: f64,
    pub end: f64,
}

pub struct Row {
    pub id: String,
    pub name: String,
    pub depth: f64,
    pub icon: &'static str,
    pub branch: bool,
    pub open: bool,
    pub external: bool,
}

pub struct Child {
    pub id: String,
    pub name: String,
    pub icon: &'static str,
    pub summary: String,
}

pub struct Link {
    pub id: String,
    pub name: String,
    pub label: String,
    pub incoming: bool,
}

pub struct FlowRef {
    pub id: String,
    pub name: String,
    pub steps: String,
}

pub struct Crumb {
    pub id: String,
    pub name: String,
}

pub struct Element {
    pub id: String,
    pub name: String,
    pub icon: &'static str,
    /// Its kind in the language: "person", "system", "container", "component" or "code".
    pub node: &'static str,
    /// What goes with it when it is deleted: the elements inside it and the relations that touch it.
    pub inside: f64,
    pub touching: f64,
    pub kind_label: String,
    pub tech: String,
    pub description: String,
    pub place: Place,
    pub source: String,
    pub types: Vec<Crumb>,
    /// Its ancestors, outermost first.
    pub trail: Vec<Crumb>,
    pub children: Vec<Child>,
    pub links: Vec<Link>,
    pub flows: Vec<FlowRef>,
}

pub struct StepRow {
    pub n: f64,
    pub label: String,
    pub route: String,
}

pub struct FlowInfo {
    pub id: String,
    pub name: String,
    pub description: String,
    pub place: Place,
    pub steps: Vec<StepRow>,
}

pub struct Relation {
    /// The relation's id: written (`charge:`) or the compiler's (`a->b#0`).
    pub id: String,
    pub from: String,
    pub to: String,
    pub label: String,
    pub op: String,
    pub tech: String,
    pub place: Place,
    pub types: Vec<Crumb>,
}

fn type_links<'a>(tree: &Tree, refs: impl Iterator<Item = &'a String>) -> Vec<Crumb> {
    let mut seen = HashSet::new();
    refs.filter(|id| seen.insert(id.as_str()))
        .filter_map(|id| tree.node(id))
        .map(|node| Crumb {
            id: node.id.clone(),
            name: node.name.clone(),
        })
        .collect()
}

fn code_types(tree: &Tree, code: &CodeDetail) -> Vec<Crumb> {
    let mut refs = code.type_refs.iter().collect::<Vec<_>>();
    refs.extend(code.params.iter().flat_map(|param| &param.refs));
    refs.extend(code.returns.iter().chain(&code.throws).flat_map(|ty| &ty.refs));
    if let Some(http) = &code.http {
        refs.extend(http.body.iter().flat_map(|ty| &ty.refs));
        refs.extend(
            http.query
                .iter()
                .chain(&http.headers)
                .chain(&http.cookies)
                .flat_map(|ty| &ty.refs),
        );
    }
    type_links(tree, refs.into_iter())
}

fn place(out: &Output, s: &SpanOut) -> Place {
    let text = out
        .files
        .iter()
        .find(|f| f.name == s.file)
        .map(|f| f.text.as_str())
        .unwrap_or("");
    Place {
        file: s.file.clone(),
        line: s.line as f64,
        start: utf16_line_col(text, s.line, s.col),
        end: utf16_line_col(text, s.end_line, s.end_col),
    }
}

fn depth(tree: &Tree, id: &str) -> usize {
    let mut d = 0;
    let mut at = tree.node(id).and_then(|n| n.parent.as_deref());
    while let Some(p) = at {
        d += 1;
        at = tree.node(p).and_then(|n| n.parent.as_deref());
    }
    d
}

/// Whether `id` is `root` or inside it.
fn inside(tree: &Tree, id: &str, root: &str) -> bool {
    let mut at = Some(id);
    while let Some(x) = at {
        if x == root {
            return true;
        }
        at = tree.node(x).and_then(|n| n.parent.as_deref());
    }
    false
}

/// `id`, or its ancestor at `max` deep: the other end of a relation, said at the level of the element asked about.
fn at_depth<'a>(tree: &Tree<'a>, id: &'a str, max: usize) -> &'a str {
    let mut at = id;
    while depth(tree, at) > max {
        match tree.node(at).and_then(|n| n.parent.as_deref()) {
            Some(p) => at = p,
            None => break,
        }
    }
    at
}

fn name_of(tree: &Tree, id: &str) -> String {
    tree.node(id).map(|n| n.name.clone()).unwrap_or_else(|| id.to_string())
}

/// The tree in reading order. A branch is open by default down to `OPEN_DEPTH`; `toggled` flips that per id.
/// With a `query`, only the elements whose name or id holds it are listed, with their ancestors, all open.
pub fn outline(tree: &Tree, toggled: &HashSet<String>, query: &str) -> Vec<Row> {
    let query = query.trim().to_lowercase();
    let mut keep: Option<HashSet<&str>> = None;
    if !query.is_empty() {
        let mut set = HashSet::new();
        for n in &tree.model.nodes {
            if n.name.to_lowercase().contains(&query) || n.id.to_lowercase().contains(&query) {
                let mut at = Some(n.id.as_str());
                while let Some(x) = at {
                    set.insert(x);
                    at = tree.node(x).and_then(|n| n.parent.as_deref());
                }
            }
        }
        keep = Some(set);
    }
    let mut rows = Vec::new();
    fn walk<'a>(
        tree: &Tree<'a>,
        parent: Option<&'a str>,
        depth: usize,
        toggled: &HashSet<String>,
        keep: &Option<HashSet<&str>>,
        rows: &mut Vec<Row>,
    ) {
        for &id in tree.children(parent) {
            if keep.as_ref().is_some_and(|k| !k.contains(id)) {
                continue;
            }
            let Some(n) = tree.node(id) else { continue };
            let branch = tree.has_children(id);
            let open = branch && (keep.is_some() || ((depth < OPEN_DEPTH) != toggled.contains(id)));
            rows.push(Row {
                id: id.to_string(),
                name: n.name.clone(),
                depth: depth as f64,
                icon: icon(n.kind, &n.shape),
                branch,
                open,
                external: n.external,
            });
            if open {
                walk(tree, Some(id), depth + 1, toggled, keep, rows);
            }
        }
    }
    walk(tree, None, 0, toggled, &keep, &mut rows);
    rows
}

/// A step's own label, else its relation's, else what the relation does.
fn step_label(label: &Option<String>, edge: Option<&Edge>) -> String {
    label
        .clone()
        .or_else(|| edge.and_then(|e| e.label.clone()))
        .or_else(|| edge.map(|e| e.op.clone()))
        .unwrap_or_default()
}

pub fn element(out: &Output, tree: &Tree, id: &str, language: &str) -> Option<Element> {
    let n = tree.node(id)?;
    let model: &Model = tree.model;
    let mut trail = Vec::new();
    let mut at = n.parent.as_deref();
    while let Some(p) = at {
        trail.push(Crumb {
            id: p.to_string(),
            name: name_of(tree, p),
        });
        at = tree.node(p).and_then(|n| n.parent.as_deref());
    }
    trail.reverse();

    let children = tree
        .children(Some(id))
        .iter()
        .filter_map(|&k| tree.node(k))
        .map(|k| Child {
            id: k.id.clone(),
            name: k.name.clone(),
            icon: icon(k.kind, &k.shape),
            summary: child_summary(tree, &k.id, language),
        })
        .collect();

    // The relations that cross its edge, each said once per other end and label.
    let mine = depth(tree, id);
    let mut links: Vec<Link> = Vec::new();
    for e in &model.edges {
        let (a, b) = (inside(tree, &e.from, id), inside(tree, &e.to, id));
        if a == b {
            continue;
        }
        let other = at_depth(tree, if a { &e.to } else { &e.from }, mine);
        let label = e.label.clone().unwrap_or_default();
        if links
            .iter()
            .any(|l| l.id == other && l.label == label && l.incoming == b)
        {
            continue;
        }
        links.push(Link {
            id: other.to_string(),
            name: name_of(tree, other),
            label,
            incoming: b,
        });
    }
    links.sort_by_key(|l| !l.incoming);

    let flows = model
        .flows
        .iter()
        .filter_map(|f| {
            let touched: Vec<usize> = f
                .steps
                .iter()
                .enumerate()
                .filter(|(_, s)| {
                    tree.edge(&s.edge)
                        .is_some_and(|e| inside(tree, &e.from, id) || inside(tree, &e.to, id))
                })
                .map(|(i, _)| i + 1)
                .collect();
            let (first, last) = (*touched.first()?, *touched.last()?);
            Some(FlowRef {
                id: f.id.clone(),
                name: f.name.clone(),
                steps: match (first == last, language) {
                    (true, "id") => format!("langkah {first}"),
                    (false, "id") => format!("langkah {first}–{last}"),
                    (true, _) => format!("step {first}"),
                    (false, _) => format!("steps {first}–{last}"),
                },
            })
        })
        .collect();

    let inside = model
        .nodes
        .iter()
        .filter(|x| x.id != id && dim::edit::within(&x.id, id))
        .count();
    let touching = model
        .edges
        .iter()
        .filter(|e| dim::edit::within(&e.from, id) || dim::edit::within(&e.to, id))
        .count();
    Some(Element {
        id: n.id.clone(),
        name: n.name.clone(),
        icon: icon(n.kind, &n.shape),
        node: n.kind,
        inside: inside as f64,
        touching: touching as f64,
        kind_label: kind_name(
            n.kind,
            n.code.as_ref().and_then(|c| c.form.as_deref()),
            n.external,
            language,
        ),
        tech: n
            .tech
            .clone()
            .or_else(|| n.code.as_ref().and_then(|c| c.ty.clone()))
            .unwrap_or_default(),
        description: n.description.clone().unwrap_or_default(),
        place: place(out, &n.span),
        source: n
            .source
            .as_ref()
            .map(|s| {
                if let Some(url) = &s.url {
                    return url.clone();
                }
                let path = s.path.as_deref().unwrap_or_default();
                s.line.map_or_else(|| path.to_owned(), |line| format!("{path}:{line}"))
            })
            .unwrap_or_default(),
        types: n.code.as_ref().map(|code| code_types(tree, code)).unwrap_or_default(),
        trail,
        children,
        links,
        flows,
    })
}

pub fn flow(out: &Output, tree: &Tree, id: &str, language: &str) -> Option<FlowInfo> {
    let f = tree.flow(id)?;
    let steps = f
        .steps
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let e = tree.edge(&s.edge);
            let route = match e {
                Some(e) if e.from == e.to => {
                    let inside = if language == "id" { "Di dalam" } else { "Inside" };
                    format!("{inside} {}", name_of(tree, &e.from))
                }
                Some(e) => format!("{} → {}", name_of(tree, &e.from), name_of(tree, &e.to)),
                None => String::new(),
            };
            StepRow {
                n: (i + 1) as f64,
                label: step_label(&s.label, e),
                route,
            }
        })
        .collect();
    Some(FlowInfo {
        id: f.id.clone(),
        name: f.name.clone(),
        description: f.description.clone().unwrap_or_default(),
        place: place(out, &f.span),
        steps,
    })
}

/// The relations an arrow on the map stands for, by their ids.
pub fn relations(out: &Output, tree: &Tree, ids: &[&str]) -> Vec<Relation> {
    ids.iter()
        .filter_map(|id| tree.edge(id))
        .map(|e| Relation {
            id: e.id.clone(),
            from: name_of(tree, &e.from),
            to: name_of(tree, &e.to),
            label: e.label.clone().unwrap_or_default(),
            op: e.op.clone(),
            tech: e.tech.clone().unwrap_or_default(),
            place: place(out, &e.span),
            types: type_links(tree, e.data.iter().flat_map(|d| &d.refs)),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::Project;
    use dim::load::MemLoader;

    fn shop() -> Output {
        let files = Project::example().texts();
        dim::compile_with("main.dim", &files["main.dim"], &MemLoader { files: files.clone() })
    }

    #[test]
    fn the_tree_opens_systems_and_containers_first() {
        let out = shop();
        let tree = Tree::new(out.model.as_ref().unwrap());
        let rows = outline(&tree, &HashSet::new(), "");
        let names: Vec<(&str, f64)> = rows.iter().map(|r| (r.name.as_str(), r.depth)).collect();
        assert!(names.contains(&("Customer", 0.0)));
        assert!(names.contains(&("API", 1.0)));
        // A component shows, closed; its code does not.
        let checkout = rows
            .iter()
            .find(|r| r.id == "shop.api.checkout")
            .expect("component row");
        assert!(checkout.branch && !checkout.open);
        assert!(!rows.iter().any(|r| r.id.starts_with("shop.api.checkout.")));

        let opened = outline(&tree, &HashSet::from(["shop.api.checkout".to_string()]), "");
        assert!(opened.iter().any(|r| r.id.starts_with("shop.api.checkout.")));
        let closed = outline(&tree, &HashSet::from(["shop".to_string()]), "");
        assert!(!closed.iter().any(|r| r.id.starts_with("shop.")));
    }

    #[test]
    fn mixed_children_and_source_are_reported_from_the_model() {
        let out = dim::compile(
            "main.dim",
            r#"system shop { container api { component orders {
            source "src/orders.rs:42"; code save; component store;
        } } }"#,
        );
        let tree = Tree::new(out.model.as_ref().unwrap());
        let orders = "shop.api.orders";
        assert_eq!(child_summary(&tree, orders, "id"), "1 komponen, 1 kode");
        assert_eq!(child_summary(&tree, orders, "en"), "1 component, 1 code element");
        assert_eq!(child_summary(&tree, "shop.api", "en"), "1 component");
        assert_eq!(child_summary(&tree, "shop.api.orders.save", "en"), "");
        assert_eq!(element(&out, &tree, orders, "en").unwrap().source, "src/orders.rs:42");
    }

    #[test]
    fn the_order_type_is_reachable_from_the_write_and_the_repository() {
        let out = shop();
        let tree = Tree::new(out.model.as_ref().unwrap());
        let write = relations(&out, &tree, &["insert_order"]);
        let lookup = element(&out, &tree, "shop.api.orders.repo.find", "en").unwrap();
        for refs in [&write[0].types, &lookup.types] {
            let order = refs.iter().find(|ty| ty.name == "Order").unwrap();
            assert_eq!(order.id, "shop.api.orders.order");
        }
    }

    #[test]
    fn a_search_keeps_the_matches_and_their_ancestors() {
        let out = shop();
        let tree = Tree::new(out.model.as_ref().unwrap());
        let rows = outline(&tree, &HashSet::new(), "postgres");
        let ids: Vec<&str> = rows.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids, ["shop", "shop.db"]);
        assert!(outline(&tree, &HashSet::new(), "tidak ada").is_empty());
    }

    #[test]
    fn an_element_lists_what_crosses_its_edge() {
        let out = shop();
        let tree = Tree::new(out.model.as_ref().unwrap());
        let api = element(&out, &tree, "shop.api", "id").expect("api");
        assert_eq!(api.name, "API");
        assert_eq!(
            api.trail.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(),
            ["Online Shop"]
        );
        assert_eq!(api.place.file, "shop.dim");
        assert!(api.children.iter().any(|c| c.id == "shop.api.checkout"));
        // Web App calls in; Postgres and the gateway are called out to, each said at the container level.
        assert!(api.links.iter().any(|l| l.incoming && l.id == "shop.web"));
        assert!(api.links.iter().any(|l| !l.incoming && l.id == "shop.db"));
        assert!(api.links.iter().any(|l| !l.incoming && l.id == "payment.gateway"));
        assert!(api.links.iter().all(|l| !l.id.starts_with("shop.api")));
        let checkout = api.flows.iter().find(|f| f.id == "checkout").expect("flow");
        assert!(checkout.steps.starts_with("langkah 2"));
    }

    #[test]
    fn a_flow_lists_its_steps_and_an_arrow_its_relations() {
        let out = shop();
        let tree = Tree::new(out.model.as_ref().unwrap());
        let f = flow(&out, &tree, "checkout", "id").expect("flow");
        assert_eq!(f.steps.len(), 7);
        assert_eq!(f.steps[0].label, "Klik bayar");
        assert_eq!(f.steps[0].route, "Customer → CheckoutButton.onClick()");
        assert_eq!(f.steps[3].label, "Tagih dulu");
        assert_eq!(f.place.file, "main.dim");

        let r = relations(&out, &tree, &["charge_gateway", "nope"]);
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].label, "POST /charges");
        assert_eq!(r[0].tech, "HTTPS");
        assert_eq!(r[0].place.file, "main.dim");
    }
}
