//! Semantic, source-location independent changes between compiled models.
use crate::model::{Model, Style, StyleSelector};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

type Records = BTreeMap<String, Value>;

fn records(model: Model) -> Result<(Records, BTreeMap<String, String>), String> {
    let mut rows = Records::new();
    let mut stable = BTreeMap::new();
    for element in model.elements {
        let key = format!("element {}", element.id());
        if let Some(id) = element.stable_id().filter(|id| !id.is_empty())
            && let Some(other) = stable.insert(id.to_owned(), key.clone())
        {
            return Err(format!("duplicate meta.stableId {id:?} on {other} and {key}"));
        }
        rows.insert(key, serde_json::json!(element));
    }
    for (id, group) in model.architecture.groups {
        rows.insert(format!("group {id}"), serde_json::json!(group));
    }
    for (id, view) in model.architecture.views {
        rows.insert(format!("view {id}"), serde_json::json!(view));
    }
    for (id, decision) in model.architecture.decisions {
        rows.insert(format!("decision {id}"), serde_json::json!(decision));
    }
    for (id, rule) in model.architecture.rules {
        rows.insert(format!("rule {id}"), serde_json::json!(rule));
    }
    for relation in model.relations {
        rows.insert(format!("relation {}", relation.id), serde_json::json!(relation));
    }
    for flow in model.flows {
        rows.insert(format!("flow {}", flow.id), serde_json::json!(flow));
    }
    for mut env in model.environments {
        for item in env.elements.drain(..) {
            rows.insert(format!("deployment {}/{}", env.id, item.id()), serde_json::json!(item));
        }
        for relation in env.relations.drain(..) {
            rows.insert(
                format!("infra relation {}/{}", env.id, relation.id),
                serde_json::json!(relation),
            );
        }
        rows.insert(format!("environment {}", env.id), serde_json::json!(env));
    }
    let config = model.config;
    for (code, level) in config.lint {
        rows.insert(format!("lint {code}"), serde_json::json!({"level":level}));
    }
    for tech in config.techs {
        rows.insert(format!("tech {}", tech.id), serde_json::json!(tech));
    }
    for tag in config.tags {
        rows.insert(format!("tag {}", tag.id), serde_json::json!(tag));
    }
    for root in config.roots {
        rows.insert(format!("root {}", root.id), serde_json::json!(root));
    }
    for scope in config.scopes {
        rows.insert(format!("scope {}", scope.id), serde_json::json!(scope));
    }
    for style in config.styles {
        rows.insert(
            format!("style {}", serde_json::json!(style.selector)),
            serde_json::json!(style),
        );
    }
    Ok((rows, stable))
}

#[derive(Debug, PartialEq)]
pub enum Change {
    Added(String),
    Removed(String),
    Moved {
        from: String,
        to: String,
    },
    Field {
        key: String,
        field: String,
        before: Option<Value>,
        after: Option<Value>,
    },
}

/// Only compare declarations that can compete for the same property in both versions.
fn tag_order(model: &Model, sets: fn(&Style) -> bool) -> Vec<&str> {
    let styled: BTreeSet<_> = model
        .config
        .styles
        .iter()
        .filter(|s| sets(s))
        .filter_map(|s| {
            if let StyleSelector::Tag(id) = &s.selector {
                Some(id.as_str())
            } else {
                None
            }
        })
        .collect();
    model
        .config
        .tags
        .iter()
        .map(|t| t.id.as_str())
        .filter(|id| styled.contains(id))
        .collect()
}

fn order_change(before: &Model, after: &Model, field: &str, sets: fn(&Style) -> bool) -> Option<Change> {
    let mut a = tag_order(before, sets);
    let mut b = tag_order(after, sets);
    let old: BTreeSet<_> = a.iter().copied().collect();
    let new: BTreeSet<_> = b.iter().copied().collect();
    a.retain(|id| new.contains(id));
    b.retain(|id| old.contains(id));
    (a != b).then(|| Change::Field {
        key: "tag order".into(),
        field: field.into(),
        before: Some(serde_json::json!(a)),
        after: Some(serde_json::json!(b)),
    })
}

/// Stable IDs pair moves before comparing the remaining paths.
pub fn compare(before: Model, after: Model) -> Result<Vec<Change>, String> {
    let order = [
        order_change(&before, &after, "background", |s| s.background.is_some()),
        order_change(&before, &after, "icon", |s| s.icon.is_some()),
    ];
    let (mut old, old_ids) = records(before)?;
    let (mut new, new_ids) = records(after)?;
    let mut lines = Vec::new();
    // Pair moves first, including swaps and moves where the old path is reused.
    for (id, from) in old_ids {
        if let Some(to) = new_ids.get(&id)
            && from != *to
        {
            let a = old.remove(&from).unwrap();
            let b = new.remove(to).unwrap();
            lines.push(Change::Moved {
                from,
                to: b["id"].as_str().unwrap().to_owned(),
            });
            changes(&mut lines, to, &a, &b);
        }
    }
    for key in old.keys().chain(new.keys()).collect::<BTreeSet<_>>() {
        match (old.get(key), new.get(key)) {
            (Some(a), Some(b)) => changes(&mut lines, key, a, b),
            (Some(_), None) => lines.push(Change::Removed(key.clone())),
            (None, Some(_)) => lines.push(Change::Added(key.clone())),
            _ => unreachable!(),
        }
    }
    lines.extend(order.into_iter().flatten());
    Ok(lines)
}

fn changes(lines: &mut Vec<Change>, key: &str, a: &Value, b: &Value) {
    let fields = a.as_object().unwrap().keys().chain(b.as_object().unwrap().keys());
    for field in fields.collect::<BTreeSet<_>>() {
        if field != "id" && a.get(field) != b.get(field) {
            lines.push(Change::Field {
                key: key.into(),
                field: field.clone(),
                before: a.get(field).cloned(),
                after: b.get(field).cloned(),
            });
        }
    }
}

/// Compare compiled projects and retain declaration locations for CI annotations.
/// Keep the display keys private to this adapter, including the two-word infra namespace.
pub fn compare_located(mut before: Model, mut after: Model) -> Result<Vec<Value>, String> {
    use serde_json::json;
    let old = before.spans.take().unwrap_or_default();
    let new = after.spans.take().unwrap_or_default();
    let changes = compare(before, after)?;
    let mut moved = BTreeMap::new();
    let mut output = Vec::with_capacity(changes.len());
    for change in changes {
        let (key, mut item) = match change {
            Change::Added(key) => (key, json!({"kind":"added"})),
            Change::Removed(key) => (key, json!({"kind":"removed"})),
            Change::Moved { from, to } => {
                let id = from.trim_start_matches("element ");
                moved.insert(to.clone(), id.to_owned());
                (format!("element {to}"), json!({"kind":"moved","previousId":id}))
            }
            Change::Field {
                key,
                field,
                before,
                after,
            } => {
                let mut item = json!({"kind":"field","field":field});
                if let Some(v) = before {
                    item["before"] = v;
                }
                if let Some(v) = after {
                    item["after"] = v;
                }
                (key, item)
            }
        };
        let (kind, id) = match key.as_str() {
            "tag order" => ("tagOrder", "order"),
            key if key.starts_with("infra relation ") => ("infraRelation", &key["infra relation ".len()..]),
            key => key.split_once(' ').expect("typed record key"),
        };
        item["entity"] = json!(kind);
        item["id"] = json!(id);
        if item["kind"] != "added" {
            let previous = if kind == "element" && item["kind"] != "removed" {
                moved.get(id).map_or(id, String::as_str)
            } else {
                id
            };
            item["beforeLocation"] = json!(location(&old, kind, previous));
        }
        if item["kind"] != "removed" {
            item["afterLocation"] = json!(location(&new, kind, id));
        }
        output.push(item);
    }
    Ok(output)
}

fn location<'a>(spans: &'a crate::model::Spans, kind: &str, id: &str) -> Option<&'a crate::model::SourceSpan> {
    match kind {
        "element" => spans.elements.get(id),
        "relation" => spans.relations.get(id),
        "infraRelation" => spans.relations.get(id.split_once('/')?.1),
        "flow" => spans.flows.get(id),
        "environment" => spans.environments.get(id),
        "deployment" => spans.environments.get(&id.replace('/', ".")),
        "style" => {
            let selector = serde_json::from_str::<Value>(id).ok()?;
            let (field, value) = selector.as_object()?.iter().next()?;
            spans.config.get(&format!("style.{field}.{}", value.as_str()?))
        }
        _ => spans.config.get(&format!("{kind}.{id}")),
    }
}
