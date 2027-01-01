//! Konfigurasi proyek (SPEC §5).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
word_enum!(LintLevel { Off="off", Warn="warn", Error="error" });
pub const LINT_CODES: &[&str] = &["W001", "W002", "W003", "W004", "W005", "W006", "W007", "W008"];

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Config {
    pub techs: Vec<Tech>,
    pub tags: Vec<Tag>,
    pub scopes: Vec<Scope>,
    pub roots: Vec<Root>,
    pub styles: Vec<Style>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub lint: std::collections::BTreeMap<String, LintLevel>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Tech {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Tag {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Scope {
    pub id: String,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Root {
    pub id: String,
    pub repo: String,
    pub branch: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Style {
    pub selector: StyleSelector,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<Icon>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<Background>,
}

/// `{ "kind": "container" }`, `{ "role": "database" }`, atau `{ "tag": "pci" }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum StyleSelector {
    Kind(String),
    Role(String),
    Tag(String),
}

word_enum!(
    /// Ikon dari set tertutup (SPEC §5.7).
    Icon {
        User = "user", Users = "users", Browser = "browser", Mobile = "mobile", Desktop = "desktop",
        Server = "server", Api = "api", Database = "database", Queue = "queue", Storage = "storage",
        Cache = "cache", Cloud = "cloud", Lock = "lock", Key = "key", Mail = "mail", Payment = "payment",
        Cart = "cart", Search = "search", Chart = "chart", File = "file", Folder = "folder", Gear = "gear",
        Bell = "bell", Globe = "globe",
    }
);

word_enum!(
    /// Token palet latar (SPEC §5.8).
    Background {
        Neutral = "neutral", Accent = "accent", Info = "info", Success = "success", Warning = "warning",
        Danger = "danger", Blue = "blue", Green = "green", Purple = "purple", Orange = "orange", Pink = "pink",
        Teal = "teal",
    }
);
