//! Alur, langkah, dan cabang (SPEC §12).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Flow {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meta: Option<serde_json::Map<String, serde_json::Value>>,
    pub steps: Vec<FlowItem>,
}

impl Flow {
    /// Semua step, termasuk di dalam cabang, dalam urutan tulis.
    pub fn all_steps(&self) -> Vec<&FlowStep> {
        fn walk<'a>(items: &'a [FlowItem], out: &mut Vec<&'a FlowStep>) {
            for item in items {
                match item {
                    FlowItem::Step(s) => out.push(s),
                    FlowItem::Opt(o) => walk(&o.branch.steps, out),
                    FlowItem::Alt(b) | FlowItem::Par(b) => {
                        for br in &b.branches {
                            walk(&br.steps, out);
                        }
                    }
                }
            }
        }
        let mut out = Vec::new();
        walk(&self.steps, &mut out);
        out
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum FlowItem {
    Step(FlowStep),
    Opt(OptBlock),
    Alt(Branches),
    Par(Branches),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct FlowStep {
    /// Id relasi.
    pub relation: String,
    /// Nomor di model penuh (SPEC §12.3), mis. `"4a.2b.1"`.
    pub number: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OptBlock {
    pub number: String,
    pub branch: Branch,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Branches {
    pub number: String,
    pub branches: Vec<Branch>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Branch {
    pub id: String,
    pub label: String,
    pub letter: String,
    pub steps: Vec<FlowItem>,
}
