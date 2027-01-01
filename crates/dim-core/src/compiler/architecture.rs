//! Resolve architecture declarations after composition so imports and amendments see the same graph.
use crate::domain::architecture::{DEPTHS, STATUSES, StableIdProblem, Violation, valid_date};
use crate::{
    ast::{Prop, Stmt, Value},
    compiler::lowering::values::{check_id, err, path},
    diag::{Diagnostic, Span},
    i18n::tr,
    model::{ContainerRole, Decision, Group, Model, ModelIndex, Op, Rule, Selector, View},
    resolution::{References, SymbolTable},
};
use std::collections::{BTreeMap, HashSet};

type Result<T> = std::result::Result<T, String>;

pub(crate) fn apply(
    model: &mut Model,
    decls: &[Prop],
    symbols: &SymbolTable,
    refs: &mut References,
    diags: &mut Vec<Diagnostic>,
) {
    for (element, problem) in model.stable_id_problems() {
        let span = symbols.nodes[symbols.software_id(element.id()).expect("compiled element")].span;
        let message = match problem {
            StableIdProblem::Duplicate(value) => tr(
                format!("duplicate meta.stableId `{value}`"),
                format!("meta.stableId `{value}` duplikat"),
            ),
            StableIdProblem::Invalid => tr(
                "meta.stableId must be a nonempty, trimmed string",
                "meta.stableId harus berupa string tidak kosong tanpa spasi di ujung",
            ),
        };
        err(diags, "E803", span, message);
    }
    let mut seen = HashSet::new();
    let mut rules = Vec::new();
    let mut reader = Reader { symbols, refs, diags };
    for p in decls
        .iter()
        .filter(|p| p.key.name == "group")
        .chain(decls.iter().filter(|p| p.key.name != "group"))
    {
        let kind = p.key.name.as_str();
        let Some(id) = p.values.first().and_then(Value::word) else {
            invalid(reader.diags, p.span, kind, "id");
            continue;
        };
        if !check_id(id, p.values[0].span(), reader.diags) {
            continue;
        }
        if !seen.insert((kind, id)) {
            err(
                reader.diags,
                "E801",
                p.span,
                tr(format!("duplicate {kind} `{id}`"), format!("{kind} `{id}` duplikat")),
            );
            continue;
        }
        if let Err(field) = reader.declaration(model, p, id) {
            invalid(reader.diags, p.span, kind, &field);
        } else if kind == "rule" {
            rules.push((id, p.span));
        }
    }
    if !rules.is_empty() {
        let index = ModelIndex::new(model);
        for (id, span) in rules {
            for violation in model.architecture.rules[id].violations(model, &index) {
                let (target, message, relation, cycle) = match violation {
                    Violation::Cycle(container, message, cycle) => {
                        (container.to_owned(), message, cycle.relation, cycle.example)
                    }
                    Violation::Denied(r, message) => (
                        format!("{} ({} -> {})", r.id, r.from, r.to),
                        message,
                        r.id.as_str(),
                        Vec::new(),
                    ),
                };
                let location = &model.spans.as_ref().expect("compiled spans").relations[relation];
                let mut detail = format!(
                    "{target} [{relation} @ {}:{}:{}]",
                    location.file, location.line, location.col
                );
                if !cycle.is_empty() {
                    detail.push_str(&format!(" ({})", cycle.join(" -> ")));
                }
                let mut diagnostic = Diagnostic::error(
                    "E802",
                    span,
                    tr(
                        format!("rule `{id}` violated by {detail}: {message}"),
                        format!("aturan `{id}` dilanggar oleh {detail}: {message}"),
                    ),
                );
                diagnostic.violation = Some(Box::new(crate::diag::RuleViolation {
                    rule: id.into(),
                    relation: relation.into(),
                    location: location.clone(),
                    cycle: cycle.into_iter().map(str::to_owned).collect(),
                }));
                reader.diags.push(diagnostic);
            }
        }
    }
}

fn invalid(diags: &mut Vec<Diagnostic>, span: Span, kind: &str, field: &str) {
    err(
        diags,
        "E801",
        span,
        tr(
            format!("invalid, duplicate or missing `{field}` in {kind}"),
            format!("`{field}` tidak valid, duplikat, atau belum diisi di {kind}"),
        ),
    );
}

struct Fields<'a>(BTreeMap<&'a str, &'a [Value]>);
impl<'a> Fields<'a> {
    fn read(p: &'a Prop, allowed: &[&str]) -> Result<Self> {
        let mut map = BTreeMap::new();
        for s in &p.block.as_ref().ok_or("block")?.stmts {
            let Stmt::Prop(f) = s else {
                return Err("property".into());
            };
            let key = f.key.name.as_str();
            if !allowed.contains(&key) || f.block.is_some() || map.insert(key, f.values.as_slice()).is_some() {
                return Err(key.into());
            }
        }
        Ok(Self(map))
    }
    fn get(&self, k: &str) -> Result<&'a [Value]> {
        self.0.get(k).copied().ok_or_else(|| k.into())
    }
    fn word(&self, k: &str) -> Result<&'a str> {
        if let [v] = self.get(k)?
            && let Some(w) = v.word()
        {
            return Ok(w);
        }
        Err(k.into())
    }
    fn text(&self, k: &str) -> Result<String> {
        if let [Value::Text(t)] = self.get(k)?
            && !t.value.trim().is_empty()
        {
            return Ok(t.value.clone());
        }
        Err(k.into())
    }
    fn flag(&self, k: &str) -> Result<bool> {
        match self.0.get(k) {
            None => Ok(false),
            Some([]) => Ok(true),
            _ => Err(k.into()),
        }
    }
}

struct Reader<'a> {
    symbols: &'a SymbolTable,
    refs: &'a mut References,
    diags: &'a mut Vec<Diagnostic>,
}
impl Reader<'_> {
    fn element(&mut self, v: &Value) -> Result<String> {
        let target = path(v).ok_or("path")?;
        let i = self
            .symbols
            .resolve(self.refs, self.diags, None, target)
            .ok_or("path")?;
        Ok(self.symbols.nodes[i].path.clone())
    }
    fn paths(&mut self, values: &[Value]) -> Result<Vec<String>> {
        if values.is_empty() {
            return Err("path".into());
        }
        values.iter().map(|v| self.element(v)).collect()
    }
    fn selector(&mut self, model: &Model, values: &[Value]) -> Result<Selector> {
        match values {
            [v] if v.word() == Some("any") => Ok(Selector::Any),
            [v] => self.element(v).map(Selector::Path),
            [key, v] if key.word() == Some("role") => v
                .word()
                .and_then(ContainerRole::parse)
                .map(Selector::Role)
                .ok_or("role".into()),
            [key, v] if key.word() == Some("group") => {
                let id = v.word().ok_or("group")?;
                if !model.architecture.groups.contains_key(id) {
                    return Err(format!("group {id}"));
                }
                Ok(Selector::Group(id.into()))
            }
            _ => Err("selector".into()),
        }
    }
    fn declaration(&mut self, model: &mut Model, p: &Prop, id: &str) -> Result<()> {
        let kind = p.key.name.as_str();
        let name = match p.values.as_slice() {
            [_, Value::Text(t)] if !t.value.trim().is_empty() => t.value.clone(),
            [_] if kind == "rule" => id.to_owned(),
            _ => return Err("name".into()),
        };
        match kind {
            "group" => {
                let f = Fields::read(p, &["include"])?;
                let members = self.paths(f.get("include")?)?;
                model.architecture.groups.insert(id.into(), Group { name, members });
            }
            "view" => {
                let f = Fields::read(p, &["focus", "dependencies", "depth", "hideExternal"])?;
                let focus = match f.get("focus")? {
                    [k, v] if k.word() == Some("group") => model
                        .architecture
                        .groups
                        .get(v.word().ok_or("group")?)
                        .ok_or("group")?
                        .members
                        .clone(),
                    paths => self.paths(paths)?,
                };
                let depth = if f.0.contains_key("depth") {
                    let d = f.word("depth")?;
                    if !DEPTHS.contains(&d) {
                        return Err("depth".into());
                    }
                    Some(d.into())
                } else {
                    None
                };
                model.architecture.views.insert(
                    id.into(),
                    View {
                        name,
                        focus,
                        depth,
                        dependencies: f.flag("dependencies")?,
                        hide_external: f.flag("hideExternal")?,
                    },
                );
            }
            "decision" => {
                let f = Fields::read(p, &["status", "date", "context", "consequence", "affects"])?;
                let status = f.word("status")?;
                if !STATUSES.contains(&status) {
                    return Err("status".into());
                }
                let date = f.0.contains_key("date").then(|| f.text("date")).transpose()?;
                if date.as_deref().is_some_and(|d| !valid_date(d)) {
                    return Err("date".into());
                }
                model.architecture.decisions.insert(
                    id.into(),
                    Decision {
                        name,
                        status: status.into(),
                        date,
                        affects: self.paths(f.get("affects")?)?,
                        context: f.text("context")?,
                        consequence: f.text("consequence")?,
                    },
                );
            }
            "rule" => {
                let f = Fields::read(p, &["from", "to", "except", "op", "message", "acyclic"])?;
                let message = if f.0.contains_key("message") {
                    f.text("message")?
                } else {
                    name
                };
                let rule = if f.0.contains_key("acyclic") {
                    if f.word("acyclic")? != "container" || f.0.keys().any(|k| !matches!(*k, "acyclic" | "message")) {
                        return Err("acyclic".into());
                    }
                    Rule::Acyclic { message }
                } else {
                    let from = self.selector(model, f.get("from")?)?;
                    let to = self.selector(model, f.get("to")?)?;
                    let except = f.0.get("except").map(|v| self.selector(model, v)).transpose()?;
                    let op = if f.0.contains_key("op") {
                        Some(Op::parse(f.word("op")?).ok_or("op")?)
                    } else {
                        None
                    };
                    Rule::Deny {
                        from,
                        to,
                        except,
                        op,
                        message,
                    }
                };
                model.architecture.rules.insert(id.into(), rule);
            }
            _ => unreachable!(),
        }
        Ok(())
    }
}
