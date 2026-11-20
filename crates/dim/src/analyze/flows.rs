//! Pass 3: flow dan step (SPEC §12).

use std::collections::HashSet;

use super::{Analyzer, EdgeData, FlowData, FlowEntry};
use crate::ast::{Stmt, Value};
use crate::model::Step;
use crate::vocab;

impl Analyzer<'_, '_> {
    pub(super) fn flows(&mut self, edges: &[EdgeData]) -> Vec<FlowData> {
        let live: HashSet<&str> = edges.iter().filter(|e| e.explicit).map(|e| e.id.as_str()).collect();
        let mut seen_ids = HashSet::new();
        let mut out = Vec::new();
        let flows = std::mem::take(&mut self.flows);

        for &FlowEntry { flow, seq } in &flows {
            if self.id_removed(&flow.id.name, seq) {
                continue;
            }
            if !seen_ids.insert(flow.id.name.clone()) {
                self.error(
                    "E051",
                    flow.id.span,
                    format!("id flow `{}` sudah dipakai", flow.id.name),
                );
                continue;
            }
            let mut f = FlowData {
                id: flow.id.name.clone(),
                name: flow
                    .name
                    .as_ref()
                    .map_or_else(|| flow.id.name.clone(), |n| n.value.clone()),
                description: None,
                tags: Vec::new(),
                steps: Vec::new(),
                span: flow.span,
            };
            let mut seen_attrs = HashSet::new();
            for stmt in &flow.body {
                if matches!(stmt, Stmt::Version(_) | Stmt::Unset(_)) {
                    continue;
                }
                let Stmt::Attribute(a) = stmt else {
                    self.error("E034", stmt.span(), "blok `flow` hanya berisi `step` dan atribut");
                    continue;
                };
                let key = a.key.name.as_str();
                if !vocab::FLOW_ATTRS.contains(&key) {
                    let known = vocab::FLOW_ATTRS.join(", ");
                    self.error(
                        "E030",
                        a.key.span,
                        format!("atribut `{key}` tidak dikenal di `flow` (yang dikenal: {known})"),
                    );
                    continue;
                }
                if key != "step" && !seen_attrs.insert(key) {
                    self.error("E033", a.key.span, format!("atribut `{key}` ditulis lebih dari sekali"));
                    continue;
                }
                match key {
                    "description" => f.description = self.one_string(a),
                    "tags" => f.tags = self.strings(a).unwrap_or_default(),
                    _ => {
                        let (edge, label) = match a.values.as_slice() {
                            [Value::Ident(i)] => (i, None),
                            [Value::Ident(i), Value::Str(l)] => (i, Some(l.value.clone())),
                            _ => {
                                self.error("E032", a.span, "`step` ditulis `step <id-relasi> [\"<keterangan>\"]`");
                                continue;
                            }
                        };
                        if live.contains(edge.name.as_str()) {
                            f.steps.push(Step {
                                edge: edge.name.clone(),
                                label,
                            });
                        } else if self.id_removed(&edge.name, seq) {
                            self.warning(
                                "W030",
                                edge.span,
                                format!("step `{}` dibuang karena relasinya dihapus", edge.name),
                            );
                        } else {
                            self.error(
                                "E050",
                                edge.span,
                                format!(
                                    "tidak ada relasi dengan id `{}`; step hanya bisa merujuk relasi yang punya id eksplisit (`{}: a -> b`)",
                                    edge.name, edge.name
                                ),
                            );
                        }
                    }
                }
            }
            if f.steps.is_empty() {
                self.warning("W031", flow.id.span, format!("flow `{}` tidak punya step", f.id));
            }
            out.push(f);
        }
        out
    }
}
