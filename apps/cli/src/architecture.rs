use dim::model::{AuthScheme, ContainerRole, Element, LintLevel, Model, Protocol};
use std::process::ExitCode;

pub fn view(model: &Model, id: &str) -> Result<Vec<String>, String> {
    model.view_paths(id).ok_or_else(|| format!("unknown view `{id}`"))
}

fn inside(path: &str, root: &str) -> bool {
    root == path || path.strip_prefix(root).is_some_and(|s| s.starts_with('.'))
}

pub fn lint(model: &Model, refs: &[dim::Reference], strict: bool) -> ExitCode {
    let referenced: std::collections::HashSet<_> = refs.iter().map(|r| r.target.as_str()).collect();
    let mut failed = false;
    let mut warn = |code: &str, id: &str, message: &str| {
        let default = if matches!(code, "W007" | "W008") {
            LintLevel::Off
        } else {
            LintLevel::Warn
        };
        let level = model.config.lint.get(code).copied().unwrap_or(default);
        if level == LintLevel::Off {
            return;
        }
        failed |= strict || level == LintLevel::Error;
        let severity = if level == LintLevel::Error { "error" } else { "warning" };
        let location = model
            .spans
            .as_ref()
            .and_then(|s| {
                if code == "W007" {
                    s.flows.get(id)
                } else {
                    s.elements.get(id)
                }
            })
            .map(|s| format!("{}:{}:{}: ", s.file, s.line, s.col))
            .unwrap_or_default();
        eprintln!("{location}{severity}[{code}] {id}: {message}");
    };
    for e in &model.elements {
        if matches!(e.keyword(), "record" | "enum" | "union" | "alias") && !referenced.contains(e.id()) {
            warn("W006", e.id(), "unreferenced data type");
        }
        if matches!(e, Element::Code(_)) && e.base().source.is_none() {
            warn("W008", e.id(), "code element has no source");
        }
        match e {
            Element::Component(_)
                if !model
                    .relations
                    .iter()
                    .any(|r| [r.from.as_str(), r.to.as_str()].iter().any(|p| inside(p, e.id()))) =>
            {
                warn("W001", e.id(), "component has no incoming or outgoing relations")
            }
            Element::Endpoint(ep)
                if !matches!(ep.protocol, Protocol::Event(_))
                    && ep.auth.as_ref().is_none_or(|a| a.scheme == AuthScheme::None) =>
            {
                warn("W004", e.id(), "endpoint has no authentication")
            }
            Element::Container(c) if !e.external() => {
                if c.role == ContainerRole::Service
                    && !model
                        .relations
                        .iter()
                        .any(|r| !r.op.is_structural() && inside(&r.to, e.id()) && !inside(&r.from, e.id()))
                {
                    warn(
                        "W002",
                        e.id(),
                        "service has no incoming interaction from another container or actor",
                    );
                }
                let mut current = Some(e);
                while let Some(node) = current {
                    if node
                        .base()
                        .meta
                        .as_ref()
                        .and_then(|m| m.get("owner"))
                        .and_then(|v| v.as_str())
                        .is_some_and(|s| !s.trim().is_empty())
                    {
                        break;
                    }
                    current = node.parent().and_then(|p| model.element(p));
                }
                if current.is_none() {
                    warn("W005", e.id(), "container has no owner (meta.owner)");
                }
            }
            _ => {}
        }
    }
    for id in model.cyclic_containers() {
        warn("W003", id, "container participates in a dependency cycle");
    }
    for flow in &model.flows {
        if !flow.all_steps().iter().any(|s| {
            model.relation(&s.relation).is_some_and(|r| {
                model
                    .elements
                    .iter()
                    .any(|e| inside(&r.from, e.id()) && (matches!(e, Element::Person(_)) || e.external()))
            })
        }) {
            warn("W007", &flow.id, "flow has no person or external initiator");
        }
    }
    if failed { ExitCode::from(1) } else { ExitCode::SUCCESS }
}
