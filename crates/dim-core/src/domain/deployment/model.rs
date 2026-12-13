//! Environment dan elemen deployment (SPEC §13).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::model::Relation;

word_enum!(
    /// Peran infra (SPEC §13.3).
    InfraRole { LoadBalancer = "loadBalancer", Cdn = "cdn", Dns = "dns", Firewall = "firewall", ApiGateway = "apiGateway" }
);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Environment {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meta: Option<serde_json::Map<String, serde_json::Value>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub elements: Vec<DeploymentElement>,
    /// Relasi infra (SPEC §13.5); `from` dan `to` adalah path di dalam environment.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub relations: Vec<Relation>,
    /// Path penuh container yang di-`omit`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub omitted: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum DeploymentElement {
    Node(DeployNode),
    Infra(Infra),
    Deploy(Deploy),
}

impl DeploymentElement {
    pub fn id(&self) -> &str {
        match self {
            DeploymentElement::Node(n) => &n.id,
            DeploymentElement::Infra(n) => &n.id,
            DeploymentElement::Deploy(n) => &n.id,
        }
    }

    pub fn parent(&self) -> Option<&str> {
        match self {
            DeploymentElement::Node(n) => n.parent.as_deref(),
            DeploymentElement::Infra(n) => Some(&n.parent),
            DeploymentElement::Deploy(n) => Some(&n.parent),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct DeployNode {
    /// Path di dalam environment, mis. `"aws.cluster"`.
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub techs: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meta: Option<serde_json::Map<String, serde_json::Value>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Infra {
    pub id: String,
    pub parent: String,
    pub name: String,
    pub role: InfraRole,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub techs: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meta: Option<serde_json::Map<String, serde_json::Value>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Deploy {
    pub id: String,
    pub parent: String,
    /// Path penuh container.
    pub container: String,
    pub replicas: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meta: Option<serde_json::Map<String, serde_json::Value>>,
}
