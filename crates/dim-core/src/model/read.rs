//! Model dari luar compiler: dibaca sebagai JSON 0.6 (SPEC §16), lalu diperiksa supaya peta tidak
//! menerima pohon yang rusak (id ganda, induk yang tidak ada, siklus, atau relasi ke elemen yang tidak ada).

use std::collections::{HashMap, HashSet};

use super::{Model, VERSION};

impl Model {
    /// Baca JSON dan periksa versi, hierarki elemen, ujung relasi, dan rujukan langkah flow.
    pub fn from_json(json: &str) -> Result<Self, String> {
        let model: Model = serde_json::from_str(json).map_err(|e| e.to_string())?;
        if model.version != VERSION {
            return Err(format!(
                "Model version {} is not supported; expected {VERSION}",
                model.version
            ));
        }
        let elements = &model.elements;
        let parents: HashMap<_, _> = elements.iter().map(|e| (e.id(), e.parent())).collect();
        if parents.len() != elements.len() {
            return Err("Model contains duplicate element IDs".to_string());
        }
        let mut checked = HashSet::new();
        let mut visiting = HashSet::new();
        for e in elements {
            let mut current = Some(e.id());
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
        for r in &model.relations {
            if !parents.contains_key(r.from.as_str()) || !parents.contains_key(r.to.as_str()) {
                return Err(format!("Unknown end for relation {}", r.id));
            }
        }
        let relations: HashSet<&str> = model.relations.iter().map(|r| r.id.as_str()).collect();
        for f in &model.flows {
            if let Some(step) = f
                .all_steps()
                .into_iter()
                .find(|s| !relations.contains(s.relation.as_str()))
            {
                return Err(format!("Unknown relation {} in flow {}", step.relation, f.id));
            }
        }
        Ok(model)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::load::MemLoader;
    use serde_json::json;

    #[test]
    fn models_round_trip_with_endpoints_and_spans() {
        let files = [
            (
                "dim.config".to_string(),
                "dim \"0.6\";\ntech rust \"Rust\";\n".to_string(),
            ),
            (
                "shop.dim".to_string(),
                r#"dim "0.6";
system shop "Shop" {
  container api "API" {
    role service;
    paradigm procedural;
    tech rust;
    component orders "Orders" {
      description "Orders.";
      record order "Order" { description "An order."; field id: uuid; }
      endpoint create "Create" {
        description "Creates an order.";
        http post "/orders";
        body order;
        returns 201 order;
      }
    }
  }
}
"#
                .to_string(),
            ),
        ];
        let loader = MemLoader::new(files);
        let out = loader.compile("shop.dim").unwrap();
        let model = out
            .model
            .as_ref()
            .unwrap_or_else(|| panic!("{}", out.render_diagnostics()));
        assert_eq!(Model::from_json(&model.to_json(true)).unwrap(), *model);
        assert_eq!(Model::from_json(&model.to_json(false)).unwrap().spans, None);
    }

    #[test]
    fn broken_trees_and_old_models_are_refused() {
        let element =
            |id: &str, parent: Option<&str>| json!({ "kind": "system", "id": id, "parent": parent, "name": id });
        let model = |elements: Vec<serde_json::Value>, relations: Vec<serde_json::Value>| {
            json!({
                "version": "0.6",
                "config": { "techs": [], "tags": [], "scopes": [], "roots": [], "styles": [] },
                "elements": elements,
                "relations": relations,
                "flows": [],
                "environments": [],
            })
            .to_string()
        };
        Model::from_json(&model(vec![element("a", None)], vec![])).unwrap();
        let dup = Model::from_json(&model(vec![element("a", None), element("a", None)], vec![]));
        assert_eq!(dup.unwrap_err(), "Model contains duplicate element IDs");
        let cycle = Model::from_json(&model(vec![element("a", Some("b")), element("b", Some("a"))], vec![]));
        assert!(cycle.unwrap_err().contains("cycle"));
        let rel = json!({ "id": "r", "from": "a", "to": "x", "op": "use", "category": "interaction" });
        assert_eq!(
            Model::from_json(&model(vec![element("a", None)], vec![rel])).unwrap_err(),
            "Unknown end for relation r"
        );
        let old = json!({ "version": "0.5", "nodes": [], "edges": [] }).to_string();
        assert!(Model::from_json(&old).is_err());
    }
}
