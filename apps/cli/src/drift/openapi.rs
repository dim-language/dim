//! Compare only facts present in the local OpenAPI document.
mod schema;
use dim::model::{AuthScheme, Endpoint, Http, Model, SetsTarget, TypeRef};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

// Limit reference chains, including cycles. Never load another file or a URL.
fn resolve<'a>(doc: &'a Value, mut node: &'a Value) -> Option<&'a Value> {
    for _ in 0..32 {
        let Some(reference) = node.get("$ref") else {
            return Some(node);
        };
        let pointer = reference.as_str()?.strip_prefix('#')?;
        if !pointer.starts_with('/') || pointer.contains('%') {
            return None;
        }
        node = doc.pointer(pointer)?;
    }
    None
}

struct Check<'a> {
    doc: &'a Value,
    model: &'a Model,
    problems: Vec<String>,
    remaining: usize,
    request: bool,
}

impl Check<'_> {
    fn unknown(&mut self, label: &str) {
        self.problems.push(format!("unknown: schema of {label}"));
    }

    fn payload(&mut self, label: &str, expected: &[&TypeRef], payload: &Value, required: bool) {
        let Some(content) = payload["content"].as_object().filter(|c| !c.is_empty()) else {
            self.problems.push(format!("missing {label} body"));
            return;
        };
        if expected.is_empty() {
            self.problems.push(format!("unexpected {label} body"));
            return;
        }
        let mut found = false;
        for (media, body) in content {
            let mime = media.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
            if mime == "application/json"
                || mime.ends_with("+json")
                || mime == "text/plain"
                || mime == "application/octet-stream"
            {
                found = true;
                self.schema(label, expected, &body["schema"], required, 0);
            }
        }
        if !found {
            self.unknown(&format!("{label} media type"));
        }
    }

    fn responses(&mut self, endpoint: &Endpoint, http: &Http, responses: &Value) {
        let mut expected: BTreeMap<u16, Vec<&TypeRef>> = BTreeMap::new();
        expected.insert(http.returns.status, http.returns.ty.iter().collect());
        for throws in &http.throws {
            expected.entry(throws.status).or_default().push(&throws.ty);
        }
        for (&status, types) in &expected {
            let response = responses
                .get(status.to_string())
                .or_else(|| responses.get(format!("{}XX", status / 100)))
                .or_else(|| responses.get("default"));
            let label = format!("response {status}");
            let Some(raw) = response else {
                self.problems.push(format!("missing {label}"));
                continue;
            };
            let Some(response) = resolve(self.doc, raw).filter(|r| r.is_object()) else {
                self.unknown(&label);
                continue;
            };
            if !types.is_empty() || response["content"].as_object().is_some_and(|c| !c.is_empty()) {
                self.payload(&label, types, response, true);
            }
            if status == http.returns.status {
                for set in &http.sets {
                    let cookie = set.target == SetsTarget::Cookie;
                    let name = if cookie { "Set-Cookie" } else { &set.name };
                    let header = response["headers"]
                        .as_object()
                        .and_then(|h| h.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)));
                    match header {
                        None => self.problems.push(format!("missing {label} header {name}")),
                        Some((_, value)) => match resolve(self.doc, value) {
                            None => self.unknown(&format!("{label} header {name}")),
                            Some(h) if cookie => {
                                if h["schema"]["const"]
                                    .as_str()
                                    .and_then(|v| v.split_once('='))
                                    .is_some_and(|(n, _)| n != set.name)
                                {
                                    self.problems.push(format!("missing {label} cookie {}", set.name));
                                } else if !h["schema"]["const"]
                                    .as_str()
                                    .is_some_and(|v| v.starts_with(&format!("{}=", set.name)))
                                {
                                    self.unknown(&format!("{label} cookie {}", set.name));
                                }
                            }
                            _ => {}
                        },
                    }
                }
            }
        }
        if let Some(statuses) = responses.as_object() {
            for key in statuses.keys() {
                let Ok(status) = key.parse::<u16>() else { continue };
                if expected.contains_key(&status)
                    || status == 401 && endpoint.auth.as_ref().is_some_and(|a| a.scheme != AuthScheme::None)
                    || status == 429 && !endpoint.rates.is_empty()
                {
                    continue;
                }
                self.problems.push(format!("unexpected response {status}"));
            }
        }
    }

    fn security(&mut self, endpoint: &Endpoint, op: &Value) {
        let security = op.get("security").or_else(|| self.doc.get("security"));
        let expected = endpoint.auth.as_ref().map_or(AuthScheme::None, |a| a.scheme);
        let scopes: BTreeSet<_> = endpoint
            .auth
            .iter()
            .flat_map(|a| &a.scopes)
            .filter_map(|id| {
                self.model
                    .config
                    .scopes
                    .iter()
                    .find(|s| s.id == *id)
                    .map(|s| s.value.as_str())
            })
            .collect();
        let requirements = match security {
            None => &[][..],
            Some(Value::Array(items)) => items.as_slice(),
            _ => return self.unknown("security requirements"),
        };
        if requirements.is_empty() {
            if expected != AuthScheme::None {
                self.problems
                    .push(format!("missing {} authentication", expected.as_str()));
            }
            return;
        }
        let mut uncertain = false;
        for requirement in requirements {
            let Some(entries) = requirement.as_object() else {
                uncertain = true;
                continue;
            };
            if entries.is_empty() {
                if expected == AuthScheme::None {
                    return;
                }
                self.problems.push("unexpected anonymous access".into());
                return;
            }
            if entries.len() != 1 {
                uncertain = true;
                continue;
            }
            let (name, grants) = entries.iter().next().unwrap();
            let Some(def) = resolve(self.doc, &self.doc["components"]["securitySchemes"][name]) else {
                uncertain = true;
                continue;
            };
            let scheme = match def["type"].as_str() {
                Some("http") if def["scheme"].as_str().is_some_and(|s| s.eq_ignore_ascii_case("basic")) => {
                    AuthScheme::Basic
                }
                Some("http") if def["scheme"].as_str().is_some_and(|s| s.eq_ignore_ascii_case("bearer")) => {
                    AuthScheme::Bearer
                }
                Some("apiKey") if def["in"] == "cookie" => AuthScheme::Cookie,
                Some("apiKey") if def["in"] == "header" || def["in"] == "query" => AuthScheme::ApiKey,
                Some("oauth2" | "openIdConnect") => AuthScheme::Bearer,
                _ => {
                    uncertain = true;
                    continue;
                }
            };
            if scheme != expected {
                continue;
            }
            let Some(grants) = grants.as_array() else {
                uncertain = true;
                continue;
            };
            if grants.is_empty() && !scopes.is_empty() && def["type"] != "oauth2" && def["type"] != "openIdConnect" {
                uncertain = true;
                continue;
            }
            let Some(grants) = grants.iter().map(Value::as_str).collect::<Option<BTreeSet<_>>>() else {
                uncertain = true;
                continue;
            };
            if grants == scopes {
                if expected != AuthScheme::None
                    && requirements.iter().any(|r| r.as_object().is_some_and(|o| o.is_empty()))
                {
                    self.problems.push("unexpected anonymous access".into());
                }
                return;
            }
        }
        if uncertain {
            self.unknown("authentication or scopes");
        } else {
            self.problems.push(format!(
                "incompatible authentication or scopes: expected {}",
                expected.as_str()
            ));
        }
    }
}

pub(super) fn contract(doc: &Value, model: &Model, endpoint: &Endpoint, http: &Http, item: &Value) -> Vec<String> {
    let method = http.method.as_str();
    let Some(item) = resolve(doc, item) else {
        return vec!["unknown: referenced path item".into()];
    };
    let op = &item[method];
    if !op.is_object() {
        return vec![format!("missing {method} {}", http.full_path)];
    }
    let mut check = Check {
        doc,
        model,
        problems: vec![],
        remaining: 4096,
        request: false,
    };
    check.security(endpoint, op);
    check.responses(endpoint, http, &op["responses"]);
    check.request = true;
    match (resolve(doc, &op["requestBody"]), &http.body) {
        (None, _) => check.unknown("request body"),
        (Some(Value::Null), Some(_)) => check.problems.push("missing request body".into()),
        (Some(payload), Some(ty)) => check.payload("request body", &[ty], payload, payload["required"] == true),
        (Some(payload), None) if payload["required"] == true => {
            check.problems.push("unexpected required request body".into())
        }
        _ => {}
    }
    // Operation parameters override path parameters with the same (in, name).
    let mut params = BTreeMap::new();
    let mut incomplete = false;
    let key = |kind: &str, name: &str| {
        (
            kind.to_owned(),
            if kind == "header" {
                name.to_ascii_lowercase()
            } else {
                name.to_owned()
            },
        )
    };
    for scope in [item, op] {
        let Some(raw_params) = scope.get("parameters") else {
            continue;
        };
        let Some(raw_params) = raw_params.as_array() else {
            incomplete = true;
            params.clear();
            continue;
        };
        // An unresolved operation parameter may override a path parameter.
        // Do not diagnose a mismatch on the inherited declaration alone.
        if raw_params
            .iter()
            .any(|raw| resolve(doc, raw).is_none_or(|p| !p["in"].is_string() || !p["name"].is_string()))
        {
            incomplete = true;
            params.clear();
        }
        for raw in raw_params {
            let Some(p) = resolve(doc, raw) else {
                incomplete = true;
                continue;
            };
            let (Some(kind), Some(name)) = (p["in"].as_str(), p["name"].as_str()) else {
                incomplete = true;
                continue;
            };
            params.insert(key(kind, name), p);
        }
    }
    if incomplete {
        check.problems.push("unknown: unresolved parameter declaration".into());
    }
    let modeled = http
        .params
        .iter()
        .map(|p| ("path", &p.id, &p.ty))
        .chain(http.queries.iter().map(|p| ("query", &p.id, &p.ty)))
        .chain(http.headers.iter().map(|p| ("header", &p.name, &p.ty)))
        .chain(http.cookies.iter().map(|p| ("cookie", &p.name, &p.ty)));
    for (kind, name, ty) in modeled {
        let label = format!("{kind} parameter {name}");
        if let Some(p) = params.remove(&key(kind, name)) {
            let required = p["required"] == true;
            if kind == "path" && !required {
                check.problems.push(format!("path parameter {name} must be required"));
            }
            if p.get("content").is_some() {
                check.payload(&label, &[ty], p, required);
            } else {
                check.schema(&label, &[ty], &p["schema"], required, 0);
            }
        } else if !incomplete {
            check.problems.push(format!("missing {label}"));
        }
    }
    for ((kind, name), p) in params {
        if p["required"] == true {
            check
                .problems
                .push(format!("unexpected required {kind} parameter {name}"));
        }
    }
    check.problems
}
