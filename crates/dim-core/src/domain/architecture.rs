//! Resolve architecture declarations after composition so imports and amendments see the same graph.
use crate::{
    ast::{Prop, Stmt, Value},
    diag::{Diagnostic, Span},
    domain::values::{check_id, err, path},
    i18n::tr,
    model::{ContainerRole, Decision, Group, Model, Op, Rule, Selector, View},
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
    let mut stable = HashSet::new();
    for e in &model.elements {
        if let Some(value) = e.base().meta.as_ref().and_then(|m| m.get("stableId")) {
            let span = symbols.nodes[symbols.software_id(e.id()).expect("compiled element")].span;
            match value.as_str() {
                Some(s) if !s.trim().is_empty() && s.trim() == s => {
                    if !stable.insert(s) {
                        err(
                            diags,
                            "E803",
                            span,
                            tr(
                                format!("duplicate meta.stableId `{s}`"),
                                format!("meta.stableId `{s}` duplikat"),
                            ),
                        );
                    }
                }
                _ => err(
                    diags,
                    "E803",
                    span,
                    tr(
                        "meta.stableId must be a nonempty, trimmed string",
                        "meta.stableId harus berupa string tidak kosong tanpa spasi di ujung",
                    ),
                ),
            }
        }
    }
    let mut seen = HashSet::new();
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
                    if !matches!(d, "system" | "container" | "component" | "code") {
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
                if !matches!(
                    status,
                    "proposed" | "accepted" | "deprecated" | "rejected" | "superseded"
                ) {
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
                    for c in model.cyclic_containers() {
                        self.violation(p.span, id, &message, c);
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
                    for r in &model.relations {
                        if op.is_none_or(|o| o == r.op)
                            && model.matches_selector(&from, &r.from)
                            && model.matches_selector(&to, &r.to)
                            && !except.as_ref().is_some_and(|s| model.matches_selector(s, &r.from))
                        {
                            self.violation(p.span, id, &message, &format!("{} ({} -> {})", r.id, r.from, r.to));
                        }
                    }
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
    fn violation(&mut self, span: Span, id: &str, message: &str, target: &str) {
        err(
            self.diags,
            "E802",
            span,
            tr(
                format!("rule `{id}` violated by {target}: {message}"),
                format!("aturan `{id}` dilanggar oleh {target}: {message}"),
            ),
        );
    }
}

fn valid_date(s: &str) -> bool {
    let d: Vec<_> = s.split('-').collect();
    if d.len() != 3
        || d[0].len() != 4
        || d[1].len() != 2
        || d[2].len() != 2
        || !d.iter().all(|s| s.bytes().all(|b| b.is_ascii_digit()))
    {
        return false;
    }
    let y = d[0].parse::<u32>().unwrap();
    let leap = y.is_multiple_of(4) && (!y.is_multiple_of(100) || y.is_multiple_of(400));
    let max = match d[1] {
        "02" => {
            if leap {
                29
            } else {
                28
            }
        }
        "04" | "06" | "09" | "11" => 30,
        "01" | "03" | "05" | "07" | "08" | "10" | "12" => 31,
        _ => 0,
    };
    y > 0 && (1..=max).contains(&d[2].parse::<u32>().unwrap())
}
