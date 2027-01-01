//! Architecture checks. Severity comes from the project. Exit policy belongs to the host.
use crate::Reference;
use crate::model::{
    AuthScheme, ContainerRole, Element, ElementId, LintLevel, Model, ModelIndex, Protocol, SourceSpan, within,
};
use std::collections::HashSet;

#[derive(Debug)]
pub struct Finding {
    pub code: &'static str,
    pub level: LintLevel,
    pub id: String,
    pub message: &'static str,
    pub location: Option<SourceSpan>,
    pub cycle: Vec<String>,
}

pub fn lint(model: &Model, refs: &[Reference]) -> Vec<Finding> {
    let severity = |code: &str| {
        let default = if matches!(code, "W007" | "W008") {
            LintLevel::Off
        } else {
            LintLevel::Warn
        };
        model.config.lint.get(code).copied().unwrap_or(default)
    };
    let enabled = |code| severity(code) != LintLevel::Off;
    let [component, service, cycles, auth, owner, types, initiator, source] =
        ["W001", "W002", "W003", "W004", "W005", "W006", "W007", "W008"].map(enabled);
    let index = (owner || initiator).then(|| ModelIndex::new(model));
    let referenced: HashSet<_> = if types {
        refs.iter().map(|r| r.target.as_str()).collect()
    } else {
        HashSet::new()
    };
    let mut connected = HashSet::new();
    let mut incoming = HashSet::new();
    if component || service {
        for r in &model.relations {
            if component {
                connected.extend(ElementId(&r.from).lineage());
                connected.extend(ElementId(&r.to).lineage());
            }
            if service && !r.op.is_structural() {
                incoming.extend(ElementId(&r.to).lineage().take_while(|id| !within(&r.from, id)));
            }
        }
    }
    let mut findings = Vec::new();
    let mut warn = |code: &'static str, id: &str, message: &'static str| {
        let location = model.spans.as_ref().and_then(|s| {
            if code == "W007" {
                s.flows.get(id)
            } else {
                s.elements.get(id)
            }
        });
        findings.push(Finding {
            code,
            level: severity(code),
            id: id.to_owned(),
            message,
            location: location.cloned(),
            cycle: Vec::new(),
        });
    };
    for e in &model.elements {
        if types && matches!(e.keyword(), "record" | "enum" | "union" | "alias") && !referenced.contains(e.id()) {
            warn("W006", e.id(), "unreferenced data type");
        }
        if source && matches!(e, Element::Code(_)) && e.base().source.is_none() {
            warn("W008", e.id(), "code element has no source");
        }
        match e {
            Element::Component(_) if component && !connected.contains(e.id()) => {
                warn("W001", e.id(), "component has no incoming or outgoing relations")
            }
            Element::Endpoint(ep)
                if auth
                    && !matches!(ep.protocol, Protocol::Event(_))
                    && ep.auth.as_ref().is_none_or(|a| a.scheme == AuthScheme::None) =>
            {
                warn("W004", e.id(), "endpoint has no authentication")
            }
            Element::Container(c) if !e.external() => {
                if service && c.role == ContainerRole::Service && !incoming.contains(e.id()) {
                    warn(
                        "W002",
                        e.id(),
                        "service has no incoming interaction from another container or actor",
                    );
                }
                let Some(index) = index.as_ref().filter(|_| owner) else {
                    continue;
                };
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
                    current = node.parent().and_then(|p| index.node(p));
                }
                if current.is_none() {
                    warn("W005", e.id(), "container has no owner (meta.owner)");
                }
            }
            _ => {}
        }
    }
    if let Some(index) = index.filter(|_| initiator) {
        for flow in &model.flows {
            if !flow.all_steps().iter().any(|s| {
                index
                    .relation(&s.relation)
                    .is_some_and(|r| matches!(index.node(&r.from), Some(Element::Person(_))) || index.external(&r.from))
            }) {
                warn("W007", &flow.id, "flow has no person or external initiator");
            }
        }
    }
    if cycles {
        for (id, cycle) in model.container_cycles() {
            findings.push(Finding {
                code: "W003",
                id: id.to_owned(),
                message: "container participates in a dependency cycle",
                level: severity("W003"),
                location: model.spans.as_ref().and_then(|s| s.elements.get(id)).cloned(),
                cycle: cycle.example.into_iter().map(str::to_owned).collect(),
            });
        }
    }
    findings
}
