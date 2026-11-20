use std::collections::{HashMap, HashSet};

use dim::model::Model;

pub(super) fn read_model(json: &str) -> Result<Model, String> {
    let model: Model = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let nodes = &model.nodes;
    let parents: HashMap<_, _> = nodes.iter().map(|n| (n.id.as_str(), n.parent.as_deref())).collect();
    if parents.len() != nodes.len() {
        return Err("Model contains duplicate element IDs".to_string());
    }
    let mut checked = HashSet::new();
    let mut visiting = HashSet::new();
    for n in nodes {
        let mut current = Some(n.id.as_str());
        while let Some(id) = current {
            if checked.contains(id) {
                break;
            }
            if !visiting.insert(id) {
                return Err(format!("Model contains a parent cycle at {id}"));
            }
            current = *parents.get(id).ok_or_else(|| format!("Unknown parent: {id}"))?;
        }
        checked.extend(visiting.drain());
    }
    for edge in &model.edges {
        if !parents.contains_key(edge.from.as_str()) || !parents.contains_key(edge.to.as_str()) {
            return Err(format!("Unknown endpoint for relation {}", edge.id));
        }
    }
    Ok(model)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn models_round_trip_with_source_code_and_http_details() {
        let source = r#"system shop { container api { component orders {
            code order "Order" { form struct; source "src/order.rs:8" }
            code create { form endpoint; http POST "/orders"; body "Order"; returns "Order" }
        } } }"#;
        let out = dim::compile("shop.dim", source);
        let model = out
            .model
            .as_ref()
            .unwrap_or_else(|| panic!("{}", out.render_diagnostics()));
        assert_eq!(read_model(&serde_json::to_string(model).unwrap()).unwrap(), *model);
    }

    #[test]
    fn v04_data_defaults_to_empty_type_links() {
        let json = json!({
            "version":"0.4",
            "nodes":[{"id":"shop","kind":"system","name":"Shop","parent":null}],
            "edges":[{"id":"r","from":"shop","to":"shop","op":"call","data":[{"dir":"push","payload":["Order"]}]}]
        });
        let model = read_model(&json.to_string()).unwrap();
        assert_eq!(model.version, "0.4");
        assert!(model.nodes[0].source.is_none());
        assert!(model.edges[0].data[0].refs.is_empty());
    }
}
