//! Penerapan extend, remove, dan unset pada model yang sedang dibangun (SPEC §11).

use crate::analyze::{Analyzer, elements, flows, resolve::Lookup, values};
use crate::ast::{Block, Ident, MEMBER_KEYWORDS, Path, PathStart, Value};
use crate::diag::Span;
use crate::i18n::tr;

impl Analyzer<'_> {
    /// Target `extend` atau `remove`: elemen software, atau elemen deployment kalau segmen pertama adalah id
    /// environment dan tidak ada elemen tingkat atas dengan id itu (SPEC §13.6).
    fn element_target(&mut self, scope: Option<usize>, target: &Path, missing: &'static str) -> Option<usize> {
        let first = target.segments.first().map(|s| s.name.clone());
        let env_first = scope.is_none()
            && target.start != PathStart::This
            && first
                .as_deref()
                .is_some_and(|f| self.live_child(None, true, f).is_some());
        let software_first = scope.is_some()
            || target.start == PathStart::This
            || first
                .as_deref()
                .is_some_and(|f| self.live_child(None, false, f).is_some());
        if env_first && software_first {
            self.error(
                "E607",
                target.span,
                tr(
                    format!(
                        "`{}` matches both an element and an environment; write `::{}` for the element",
                        target.display(),
                        target.display()
                    ),
                    format!(
                        "`{}` cocok dengan elemen dan environment; tulis `::{}` untuk elemen",
                        target.display(),
                        target.display()
                    ),
                ),
            );
            return None;
        }
        let lookup = if env_first {
            self.lookup_env_path(target)
        } else {
            self.lookup(scope, target)
        };
        match lookup {
            Lookup::Found(i) => {
                self.refs.push((target.span, i));
                Some(i)
            }
            Lookup::Removed(_) => {
                self.error(
                    "E208",
                    target.span,
                    tr(
                        format!("`{}` was already removed with `remove`", target.display()),
                        format!("`{}` sudah dihapus dengan `remove`", target.display()),
                    ),
                );
                None
            }
            Lookup::Missing { span, msg } => {
                self.error(missing, span, msg);
                None
            }
            other => {
                self.report_lookup(other);
                None
            }
        }
    }

    pub(super) fn extend(&mut self, scope: Option<usize>, target: &Path, body: &Block) {
        let Some(idx) = self.element_target(scope, target, "E609") else {
            return;
        };
        self.block(idx, &body.stmts, true);
    }

    pub(super) fn remove(&mut self, target: &Path, span: Span) {
        let seq = self.seq;
        // Path satu segmen tanpa `::` bisa berarti elemen, relasi, flow, atau environment (SPEC §11.3).
        if target.start == PathStart::Relative && target.segments.len() == 1 {
            let name = target.segments[0].name.clone();
            let element = self.live_child(None, false, &name);
            let rel = self.rels.iter().position(|r| !r.removed && r.id.name == name);
            let flow = self.flows.iter().position(|f| !f.removed && f.id.name == name);
            let env = self.live_child(None, true, &name);
            let count = [element.is_some(), rel.is_some(), flow.is_some(), env.is_some()]
                .iter()
                .filter(|b| **b)
                .count();
            if count > 1 {
                self.error(
                    "E607",
                    target.span,
                    tr(
                        format!(
                            "`{name}` matches more than one kind of target; write `remove ::{name}` for the element"
                        ),
                        format!(
                            "`{name}` cocok dengan lebih dari satu jenis target; tulis `remove ::{name}` untuk elemen"
                        ),
                    ),
                );
                return;
            }
            if let Some(r) = rel {
                self.rels[r].removed = true;
                self.removed_rels.insert(name);
                return;
            }
            if let Some(f) = flow {
                self.flows[f].removed = true;
                return;
            }
            if let Some(e) = element.or(env) {
                self.mark_removed(e, seq);
                return;
            }
            self.error(
                "E208",
                target.span,
                tr(
                    format!("there's no element, relation, flow, or environment named `{name}`"),
                    format!("tidak ada elemen, relasi, flow, atau environment bernama `{name}`"),
                ),
            );
            return;
        }
        // `<flow>.<cabang>`
        if target.start == PathStart::Relative
            && target.segments.len() == 2
            && let Some(f) = self
                .flows
                .iter()
                .position(|f| !f.removed && f.id.name == target.segments[0].name)
        {
            if self.live_child(None, false, &target.segments[0].name).is_some() {
                self.error(
                    "E607",
                    target.span,
                    tr(
                        format!(
                            "`{}` matches both an element and a flow branch; write `::` for the element",
                            target.display()
                        ),
                        format!(
                            "`{}` cocok dengan elemen dan cabang flow; tulis `::` untuk elemen",
                            target.display()
                        ),
                    ),
                );
                return;
            }
            let branch = target.segments[1].name.clone();
            if !flows::has_branch(&self.flows[f].body, &branch) {
                self.error(
                    "E208",
                    target.segments[1].span,
                    tr(
                        format!("flow `{}` has no branch `{branch}`", target.segments[0].name),
                        format!("flow `{}` tidak punya cabang `{branch}`", target.segments[0].name),
                    ),
                );
                return;
            }
            self.flows[f].removed_branches.push(branch);
            return;
        }
        if target.start == PathStart::This {
            self.error(
                "E210",
                span,
                tr(
                    "`this` can't be used at the top level of a file",
                    "`this` tidak boleh dipakai di tingkat atas file",
                ),
            );
            return;
        }
        if let Some(idx) = self.element_target(None, target, "E208") {
            self.mark_removed(idx, seq);
        }
    }

    fn mark_removed(&mut self, idx: usize, seq: u64) {
        let mut stack = vec![idx];
        while let Some(i) = stack.pop() {
            if self.nodes[i].removed.is_none() {
                self.nodes[i].removed = Some(seq);
            }
            stack.extend(self.nodes[i].children.iter().copied());
        }
    }

    pub(super) fn unset(&mut self, owner: usize, key: &Ident, arg: Option<&Value>, span: Span) {
        let kw = key.name.as_str();
        if MEMBER_KEYWORDS.contains(&kw) {
            let wanted = match arg {
                Some(v) => match (values::word(v), values::text(v)) {
                    (Some((w, _)), _) => Some(format!("{kw}:{w}")),
                    (_, Some(t)) if kw == "header" => Some(format!("header:{}", t.value.to_ascii_lowercase())),
                    (_, Some(t)) => Some(format!("{kw}:{}", t.value)),
                    _ => None,
                },
                None => None,
            };
            let before = self.nodes[owner].members.len();
            self.nodes[owner].members.retain(|m| {
                if m.key.name != kw {
                    return true;
                }
                match &wanted {
                    Some(w) => Self::member_key(m).as_ref() != Some(w),
                    None => Self::member_key(m).is_some_and(|k| k.contains(':')),
                }
            });
            if self.nodes[owner].members.len() == before {
                let what = arg.map_or(String::new(), |v| format!(" {}", value_text(v)));
                self.error(
                    "E608",
                    span,
                    tr(
                        format!("there's no `{kw}{what}` to unset"),
                        format!("tidak ada `{kw}{what}` untuk di-unset"),
                    ),
                );
            }
            return;
        }
        if arg.is_some() {
            self.error(
                "E608",
                span,
                tr(
                    format!("`unset {kw}` takes no value"),
                    format!("`unset {kw}` tidak memakai nilai"),
                ),
            );
            return;
        }
        if !self.nodes[owner].props.iter().any(|p| p.prop.key.name == kw) {
            self.error(
                "E608",
                span,
                tr(
                    format!(
                        "`{kw}` isn't written on `{}`, so it can't be unset",
                        self.nodes[owner].path
                    ),
                    format!(
                        "`{kw}` tidak ditulis di `{}`, jadi tidak bisa di-unset",
                        self.nodes[owner].path
                    ),
                ),
            );
            return;
        }
        if elements::is_required(self.kind(owner), kw) {
            self.error(
                "E608",
                span,
                tr(
                    format!(
                        "`{kw}` is required on a `{}`; write the property again to change its value",
                        self.kind(owner).as_str()
                    ),
                    format!(
                        "`{kw}` wajib di `{}`; tulis ulang propertinya untuk mengubah nilainya",
                        self.kind(owner).as_str()
                    ),
                ),
            );
            return;
        }
        self.nodes[owner].props.retain(|p| p.prop.key.name != kw);
    }
}

fn value_text(v: &Value) -> String {
    match v {
        Value::Text(t) => format!("\"{}\"", t.value),
        Value::Int(n, _) => n.to_string(),
        Value::Duration(ms, _) => format!("{ms}ms"),
        Value::Type(t) => t.word().map_or_else(|| "…".to_string(), str::to_string),
    }
}
