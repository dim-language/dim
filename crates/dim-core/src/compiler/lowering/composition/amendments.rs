//! Penerapan extend, remove, dan unset pada model yang sedang dibangun (SPEC §11).

use super::Composer;
use crate::ast::{Block, Ident, MEMBER_KEYWORDS, Path, PathStart, Value};
use crate::compiler::lowering::values::err;
use crate::compiler::lowering::{element, flow, values};
use crate::diag::Span;
use crate::i18n::tr;
use crate::resolution::Lookup;

enum Dependent {
    Relation(usize),
    Deploy(usize),
    Omit(usize, usize),
}

pub(super) struct Dependencies {
    by_target: Vec<Vec<Dependent>>,
    shadowed: bool,
}

impl Dependencies {
    fn new(symbols: &crate::resolution::SymbolTable, rels: &[crate::compiler::lowering::relation::Rel]) -> Self {
        let mut by_target: Vec<Vec<Dependent>> = (0..symbols.nodes.len()).map(|_| Vec::new()).collect();
        let mut shadowed = false;
        for (r, rel) in rels.iter().enumerate().filter(|(_, rel)| !rel.removed) {
            if let Some(scope) = rel.scope {
                by_target[scope].push(Dependent::Relation(r));
            }
            for path in [&rel.from, &rel.to] {
                match symbols.lookup(rel.scope, path) {
                    Lookup::Found(i) => by_target[i].push(Dependent::Relation(r)),
                    Lookup::Shadowed { .. } => shadowed = true,
                    _ => {}
                }
            }
        }
        for &env in &symbols.envs {
            if !symbols.live(env) {
                continue;
            }
            for d in symbols.descendants(env) {
                if let Some(path) = &symbols.nodes[d].deploy
                    && let Lookup::Found(c) = symbols.lookup(None, path)
                {
                    by_target[c].push(Dependent::Deploy(d));
                }
            }
            for (pos, omit) in symbols.nodes[env].omits.iter().enumerate() {
                if !omit.removed
                    && let Lookup::Found(c) = symbols.lookup(None, &omit.path)
                {
                    by_target[c].push(Dependent::Omit(env, pos));
                }
            }
        }
        Self { by_target, shadowed }
    }
}

impl Composer<'_> {
    /// Target `extend` atau `remove`: elemen software, atau elemen deployment kalau segmen pertama adalah id
    /// environment dan tidak ada elemen tingkat atas dengan id itu (SPEC §13.6).
    fn element_target(&mut self, scope: Option<usize>, target: &Path, missing: &'static str) -> Option<usize> {
        let first = target.segments.first().map(|s| s.name.clone());
        let env_first = scope.is_none()
            && target.start == PathStart::Relative
            && first
                .as_deref()
                .is_some_and(|f| self.symbols.live_child(None, true, f).is_some());
        let software_first = scope.is_some()
            || target.start == PathStart::This
            || first
                .as_deref()
                .is_some_and(|f| self.symbols.live_child(None, false, f).is_some());
        if env_first && software_first {
            err(
                self.diags,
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
            self.symbols.lookup_env_path(target)
        } else {
            self.symbols.lookup(scope, target)
        };
        match lookup {
            Lookup::Found(i) => {
                self.refs.record(target.span, i);
                Some(i)
            }
            Lookup::Removed(_) => {
                err(
                    self.diags,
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
                err(self.diags, missing, span, msg);
                None
            }
            other => {
                self.symbols.report_lookup(other, self.diags);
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
        // Path satu segmen tanpa `::` bisa berarti elemen, relasi, flow, atau environment (SPEC §11.3).
        if target.start == PathStart::Relative && target.segments.len() == 1 {
            let name = target.segments[0].name.clone();
            let element = self.symbols.live_child(None, false, &name);
            let rel = self.rels.iter().position(|r| !r.removed && r.id.name == name);
            let flow = self.flows.iter().position(|f| !f.removed && f.id.name == name);
            let env = self.symbols.live_child(None, true, &name);
            let count = [element.is_some(), rel.is_some(), flow.is_some(), env.is_some()]
                .iter()
                .filter(|b| **b)
                .count();
            if count > 1 {
                err(
                    self.diags,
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
                self.remove_element(e);
                return;
            }
            err(
                self.diags,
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
            if self.symbols.live_child(None, false, &target.segments[0].name).is_some() {
                err(
                    self.diags,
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
            if !flow::has_branch(&self.flows[f].body, &branch) {
                err(
                    self.diags,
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
            err(
                self.diags,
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
            self.remove_element(idx);
        }
    }

    /// Indeks hanya dibangun untuk `remove` elemen, sekali per rangkaian penghapusan.
    /// Yang dihapus tetap diproses saat itu juga agar `remove` berikutnya melihat hasilnya.
    fn remove_element(&mut self, idx: usize) {
        let dependencies = self
            .dependencies
            .get_or_insert_with(|| Dependencies::new(&self.symbols, &self.rels));
        let mut pending = self.symbols.descendants(idx);
        pending.push(idx);
        while let Some(i) = pending.pop() {
            if !self.symbols.live(i) {
                continue;
            }
            self.symbols.mark_removed(i);
            for dependent in dependencies.by_target[i].drain(..) {
                match dependent {
                    Dependent::Deploy(d) => pending.push(d),
                    Dependent::Omit(env, pos) => self.symbols.nodes[env].omits[pos].removed = true,
                    Dependent::Relation(r) if !self.rels[r].removed => {
                        self.rels[r].removed = true;
                        self.removed_rels.insert(self.rels[r].id.name.clone());
                    }
                    Dependent::Relation(_) => {}
                }
            }
        }
        // Menghapus bayangan di scope luar bisa membuat path ambigu menjadi unik.
        if dependencies.shadowed {
            self.dependencies = None;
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
            let before = self.symbols.nodes[owner].members.len();
            self.symbols.nodes[owner].members.retain(|m| {
                if m.key.name != kw {
                    return true;
                }
                match &wanted {
                    Some(w) => Self::member_key(m).as_ref() != Some(w),
                    None => Self::member_key(m).is_some_and(|k| k.contains(':')),
                }
            });
            if self.symbols.nodes[owner].members.len() == before {
                let what = arg.map_or(String::new(), |v| format!(" {}", value_text(v)));
                err(
                    self.diags,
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
            err(
                self.diags,
                "E608",
                span,
                tr(
                    format!("`unset {kw}` takes no value"),
                    format!("`unset {kw}` tidak memakai nilai"),
                ),
            );
            return;
        }
        if !self.symbols.nodes[owner].props.iter().any(|p| p.prop.key.name == kw) {
            err(
                self.diags,
                "E608",
                span,
                tr(
                    format!(
                        "`{kw}` isn't written on `{}`, so it can't be unset",
                        self.symbols.nodes[owner].path
                    ),
                    format!(
                        "`{kw}` tidak ditulis di `{}`, jadi tidak bisa di-unset",
                        self.symbols.nodes[owner].path
                    ),
                ),
            );
            return;
        }
        if element::is_required(self.symbols.kind(owner), kw) {
            err(
                self.diags,
                "E608",
                span,
                tr(
                    format!(
                        "`{kw}` is required on a `{}`; write the property again to change its value",
                        self.symbols.kind(owner).as_str()
                    ),
                    format!(
                        "`{kw}` wajib di `{}`; tulis ulang propertinya untuk mengubah nilainya",
                        self.symbols.kind(owner).as_str()
                    ),
                ),
            );
            return;
        }
        self.symbols.nodes[owner].props.retain(|p| p.prop.key.name != kw);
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
