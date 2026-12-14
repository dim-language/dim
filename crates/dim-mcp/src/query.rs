use dim::model::{Element, Model, Op};
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet, VecDeque};

// A trailing '?' denotes an optional string. Discovery and validation share the same definitions.
const TOOLS: &[(&str, &str, &[&str])] = &[
    (
        "dim_search",
        "List elements by full ID, name or keyword substring. Omit query for the inventory.",
        &["query?"],
    ),
    (
        "dim_inspect",
        "Look up an element, relation, flow, environment, group, view, rule or decision by exact ID.",
        &["id"],
    ),
    (
        "dim_dependencies",
        "Direct outgoing relations and endpoint handlers of an element and its descendants.",
        &["id"],
    ),
    (
        "dim_callers",
        "Incoming call relations to an element or its descendants.",
        &["id"],
    ),
    (
        "dim_writers",
        "Incoming write relations to an element or its descendants.",
        &["id"],
    ),
    (
        "dim_impact",
        "Transitive dependents and affected flows of an element and its descendants via reverse relations and handlers.",
        &["id"],
    ),
    (
        "dim_path",
        "Shortest directed path between exact element IDs via relations and endpoint handlers.",
        &["from", "to"],
    ),
    (
        "dim_flows",
        "List flows, optionally filtered by a relation ID or an element ID including descendants. Inspect a flow ID for branches.",
        &["id?"],
    ),
];

pub fn tools() -> Vec<Value> {
    TOOLS
        .iter()
        .map(|(name, description, fields)| {
            let mut properties = json!({});
            let mut required = Vec::new();
            for field in *fields {
                let key = field.trim_end_matches('?');
                properties[key] = json!({"type":"string","minLength":1});
                if !field.ends_with('?') {
                    required.push(key);
                }
            }
            json!({"name":name,"description":description,
            "annotations":{"readOnlyHint":true,"openWorldHint":false},
            "inputSchema":{"type":"object","properties":properties,"required":required,"additionalProperties":false}})
        })
        .collect()
}

pub fn validate(name: &str, args: &Map<String, Value>) -> Result<(), String> {
    let Some((_, _, fields)) = TOOLS.iter().find(|t| t.0 == name) else {
        return Err(format!("Unknown tool: {name}"));
    };
    for key in args.keys() {
        if !fields.iter().any(|f| f.trim_end_matches('?') == key) {
            return Err(format!("Unexpected argument: {key}"));
        }
    }
    for field in *fields {
        let key = field.trim_end_matches('?');
        if field.ends_with('?') && !args.contains_key(key) {
            continue;
        }
        if args.get(key).and_then(Value::as_str).is_none_or(str::is_empty) {
            return Err(format!("Expected nonempty string: {key}"));
        }
    }
    Ok(())
}

fn inspect(m: &Model, id: &str) -> Result<Value, String> {
    let spans = m.spans.as_ref();
    let mut matches = Vec::new();
    if let Some(element) = m.element(id) {
        let children: Vec<_> = m
            .elements
            .iter()
            .filter(|e| e.parent() == Some(id))
            .map(Element::id)
            .collect();
        let decisions: Vec<_> = m
            .architecture
            .decisions
            .iter()
            .filter(|(_, d)| d.affects.iter().any(|path| path == id))
            .map(|(id, _)| id)
            .collect();
        matches.push(json!({"element":element,"decisions":decisions,"children":children,"span":spans.and_then(|s|s.elements.get(id))}));
    }
    if let Some(r) = m.relation(id) {
        matches.push(json!({"relation":r,"span":spans.and_then(|s|s.relations.get(id))}));
    }
    if let Some(f) = m.flow(id) {
        matches.push(json!({"flow":f,"span":spans.and_then(|s|s.flows.get(id))}));
    }
    if let Some(env) = m.environment(id) {
        matches.push(json!({"environment":env,"span":spans.and_then(|s|s.environments.get(id))}));
    }
    let a = &m.architecture;
    if let Some(d) = a.decisions.get(id) {
        matches.push(json!({"decision":d}));
    }
    if let Some(g) = a.groups.get(id) {
        matches.push(json!({"group":g}));
    }
    if let Some(v) = a.views.get(id) {
        matches.push(json!({"view":v,"paths":m.view_paths(id)}));
    }
    if let Some(r) = a.rules.get(id) {
        matches.push(json!({"rule":r}));
    }
    if matches.is_empty() {
        return Err(format!("Unknown ID: {id}"));
    }
    Ok(json!({"matches":matches}))
}

#[derive(Clone, Copy)]
struct Edge<'a> {
    from: &'a str,
    to: &'a str,
    op: &'a str,
    relation: Option<&'a str>,
}

impl Edge<'_> {
    fn json(self) -> Value {
        json!({"from":self.from,"to":self.to,"op":self.op,"relation":self.relation})
    }
}

fn edges(m: &Model) -> impl Iterator<Item = Edge<'_>> {
    let relations = m.relations.iter().map(|r| Edge {
        from: &r.from,
        to: &r.to,
        op: r.op.as_str(),
        relation: Some(&r.id),
    });
    let handlers = m.elements.iter().filter_map(|e| {
        let Element::Endpoint(endpoint) = e else { return None };
        Some(Edge {
            from: e.id(),
            to: endpoint.handler.as_deref()?,
            op: "handler",
            relation: None,
        })
    });
    relations.chain(handlers)
}

fn flows(m: &Model, selected: Option<&HashSet<&str>>) -> Vec<Value> {
    m.flows
        .iter()
        .filter(|f| selected.is_none_or(|ids| f.all_steps().iter().any(|s| ids.contains(s.relation.as_str()))))
        .map(|f| json!({"id":f.id,"name":f.name}))
        .collect()
}

fn traverse<'a>(m: &'a Model, roots: Vec<&'a str>, destination: Option<&str>) -> Value {
    // Path follows outgoing edges. Impact walks the same graph in reverse.
    let mut graph: HashMap<_, Vec<_>> = HashMap::new();
    for edge in edges(m) {
        graph
            .entry(if destination.is_some() { edge.from } else { edge.to })
            .or_default()
            .push(edge);
    }
    let mut seen: HashSet<_> = roots.iter().copied().collect();
    let mut queue: VecDeque<_> = roots.into_iter().map(|id| (id, 0usize)).collect();
    let mut previous: HashMap<&str, Edge> = HashMap::new();
    let mut dependents = Vec::new();
    while let Some((mut id, depth)) = queue.pop_front() {
        if destination == Some(id) {
            let mut path = Vec::new();
            while let Some(edge) = previous.get(id) {
                path.push(edge.json());
                id = edge.from;
            }
            path.reverse();
            return json!({"found":true,"path":path});
        }
        for edge in graph.get(id).into_iter().flatten() {
            let next = if destination.is_some() { edge.to } else { edge.from };
            if seen.insert(next) {
                queue.push_back((next, depth + 1));
                if destination.is_some() {
                    previous.insert(next, *edge);
                } else {
                    dependents.push(json!({"id":next,"depth":depth+1,"via":edge.json()}));
                }
            }
        }
    }
    if destination.is_some() {
        return json!({"found":false,"path":[]});
    }
    let affected = m
        .relations
        .iter()
        .filter(|r| seen.contains(r.to.as_str()) || seen.contains(r.from.as_str()))
        .map(|r| r.id.as_str())
        .collect();
    json!({"dependents":dependents,"flows":flows(m,Some(&affected))})
}

fn within(element: &str, root: &str) -> bool {
    element == root || element.strip_prefix(root).is_some_and(|rest| rest.starts_with('.'))
}

pub fn run(m: &Model, name: &str, args: &Value) -> Result<Value, String> {
    let id = args["id"].as_str().unwrap_or_default();
    match name {
        "dim_search" => {
            let query = args["query"].as_str().unwrap_or_default().to_lowercase();
            let elements: Vec<_> = m
                .elements
                .iter()
                .filter(|e| {
                    [e.id(), e.name(), e.keyword()]
                        .iter()
                        .any(|s| s.to_lowercase().contains(&query))
                })
                .map(|e| json!({"id":e.id(),"name":e.name(),"kind":e.keyword()}))
                .collect();
            let environments: Vec<_> = m
                .environments
                .iter()
                .filter(|e| e.id.to_lowercase().contains(&query) || e.name.to_lowercase().contains(&query))
                .map(|e| &e.id)
                .collect();
            return Ok(json!({"elements":elements,"environments":environments}));
        }
        "dim_inspect" => return inspect(m, id),
        "dim_path" => {
            let from = args["from"].as_str().unwrap();
            let to = args["to"].as_str().unwrap();
            for key in [from, to] {
                if m.element(key).is_none() {
                    return Err(format!("Unknown element: {key}"));
                }
            }
            return Ok(traverse(m, vec![from], Some(to)));
        }
        "dim_flows" if id.is_empty() => return Ok(json!({"flows":flows(m,None)})),
        "dim_flows" if m.relation(id).is_some() || m.element(id).is_some() => {
            let selected = m
                .relations
                .iter()
                .filter(|r| r.id == id || within(&r.from, id) || within(&r.to, id))
                .map(|r| r.id.as_str())
                .collect();
            return Ok(json!({"flows":flows(m,Some(&selected))}));
        }
        _ => {}
    }
    if m.element(id).is_none() {
        return Err(format!("Unknown element: {id}"));
    }
    if name == "dim_impact" {
        let roots = m.elements.iter().map(Element::id).filter(|e| within(e, id)).collect();
        return Ok(traverse(m, roots, None));
    }
    let links: Vec<_> = edges(m)
        .filter(|e| match name {
            "dim_dependencies" => within(e.from, id),
            "dim_callers" => within(e.to, id) && e.op == Op::Call.as_str(),
            "dim_writers" => within(e.to, id) && e.op == Op::Write.as_str(),
            _ => false,
        })
        .map(Edge::json)
        .collect();
    Ok(json!({"edges":links}))
}
