//! Registrasi elemen, properti, dan member saat statement diterapkan.

use super::Composer;
use crate::ast::{Block, Element, Ident, Kind, Member, Path, Prop};
use crate::diag::Span;
use crate::domain::values::err;
use crate::domain::{article, kind_list, repeatable, values};
use crate::i18n::tr;
use crate::resolution::PropEntry;

impl Composer<'_> {
    pub(super) fn add_element(&mut self, parent: Option<usize>, e: &Element) {
        let allowed = Kind::parents(e.kind);
        let ok = match parent {
            None => allowed.is_empty(),
            Some(p) => allowed.contains(&self.symbols.kind(p)),
        };
        if !ok {
            let kind = e.kind.as_str();
            let msg = if allowed.is_empty() {
                tr(
                    format!("{} `{kind}` is only allowed at the top level of a file", article(kind)),
                    format!("`{kind}` hanya boleh di tingkat atas file"),
                )
            } else {
                let list = kind_list(allowed);
                tr(
                    format!("{} `{kind}` is only allowed inside {list}", article(kind)),
                    format!("`{kind}` hanya boleh di dalam {list}"),
                )
            };
            err(self.diags, "E201", e.kind_span, msg);
        }
        if e.name.is_none() {
            err(
                self.diags,
                "E203",
                e.id.span,
                tr(
                    format!(
                        "element `{}` must have a name: `{} {} \"<name>\"`",
                        e.id.name,
                        e.kind.as_str(),
                        e.id.name
                    ),
                    format!(
                        "elemen `{}` wajib punya nama: `{} {} \"<nama>\"`",
                        e.id.name,
                        e.kind.as_str(),
                        e.id.name
                    ),
                ),
            );
        }
        let env = parent.is_some_and(|p| self.symbols.nodes[p].env);
        if let Some(existing) = self.symbols.live_child(parent, env, &e.id.name) {
            let what = if parent.is_none() && self.symbols.nodes[existing].span.file != e.span.file {
                let (id, path) = (&e.id.name, &self.symbols.nodes[existing].path);
                tr(
                    format!("`{id}` is already declared in another file; use `extend {path}` to add to it"),
                    format!("`{id}` sudah dideklarasikan di file lain; pakai `extend {path}` untuk menambah isinya"),
                )
            } else {
                tr(
                    format!(
                        "id `{}` is already used by another element in the same block",
                        e.id.name
                    ),
                    format!("id `{}` sudah dipakai elemen lain di blok yang sama", e.id.name),
                )
            };
            err(self.diags, "E202", e.id.span, what);
            return;
        }
        let idx = self
            .symbols
            .insert(self.seq, e.kind, &e.id, e.name.clone(), parent, e.span);
        if let Some(body) = &e.body {
            self.block(idx, &body.stmts, false);
        }
    }

    pub(super) fn add_environment(&mut self, e: &Element) {
        if e.name.is_none() {
            err(
                self.diags,
                "E203",
                e.id.span,
                tr(
                    format!("environment `{}` must have a name", e.id.name),
                    format!("environment `{}` wajib punya nama", e.id.name),
                ),
            );
        }
        if self.symbols.live_child(None, true, &e.id.name).is_some() {
            err(
                self.diags,
                "E705",
                e.id.span,
                tr(
                    format!("environment `{}` is already declared", e.id.name),
                    format!("environment `{}` sudah dideklarasikan", e.id.name),
                ),
            );
            return;
        }
        let idx = self
            .symbols
            .insert(self.seq, Kind::Environment, &e.id, e.name.clone(), None, e.span);
        if let Some(body) = &e.body {
            self.block(idx, &body.stmts, false);
        }
    }

    pub(super) fn add_deploy(&mut self, owner: usize, id: &Ident, container: &Path, body: Option<&Block>, span: Span) {
        if self.symbols.live_child(Some(owner), true, &id.name).is_some() {
            err(
                self.diags,
                "E202",
                id.span,
                tr(
                    format!("id `{}` is already used by another element in the same block", id.name),
                    format!("id `{}` sudah dipakai elemen lain di blok yang sama", id.name),
                ),
            );
            return;
        }
        let idx = self.symbols.insert(self.seq, Kind::Deploy, id, None, Some(owner), span);
        self.symbols.nodes[idx].deploy = Some(container.clone());
        if let Some(body) = body {
            self.block(idx, &body.stmts, false);
        }
    }

    pub(super) fn add_prop(&mut self, owner: usize, p: &Prop, block: u32, extend: bool) {
        let key = p.key.name.as_str();
        if !repeatable(key)
            && let Some(pos) = self.symbols.nodes[owner]
                .props
                .iter()
                .position(|e| e.prop.key.name == key)
        {
            if self.symbols.nodes[owner].props[pos].block == block {
                err(
                    self.diags,
                    "E206",
                    p.key.span,
                    tr(
                        format!("`{key}` is written more than once"),
                        format!("`{key}` ditulis lebih dari sekali"),
                    ),
                );
            } else if extend && self.amends {
                self.symbols.nodes[owner].props[pos] = PropEntry { prop: p.clone(), block };
            } else {
                err(
                    self.diags,
                    "E605",
                    p.key.span,
                    tr(
                        format!(
                            "`{key}` is already set; in an ordinary file, `extend` only fills in properties \
                             that aren't set yet (change it in an `amends` file)"
                        ),
                        format!(
                            "`{key}` sudah diisi; `extend` di file biasa hanya mengisi properti yang belum ada \
                             (ubah lewat file `amends`)"
                        ),
                    ),
                );
            }
            return;
        }
        self.symbols.nodes[owner]
            .props
            .push(PropEntry { prop: p.clone(), block });
    }

    /// Identitas member untuk E303: kind diikuti id atau nama. `None` untuk member yang boleh berulang.
    pub(crate) fn member_key(m: &Member) -> Option<String> {
        let kw = m.key.name.as_str();
        let first = m.values.first();
        match kw {
            "field" | "variant" | "param" | "query" => first.and_then(values::word).map(|(w, _)| format!("{kw}:{w}")),
            "header" => first
                .and_then(values::text)
                .map(|t| format!("header:{}", t.value.to_ascii_lowercase())),
            "cookie" => first.and_then(values::text).map(|t| format!("cookie:{}", t.value)),
            "returns" | "body" => Some(kw.to_string()),
            _ => None,
        }
    }

    pub(super) fn add_member(&mut self, owner: usize, m: &Member, extend: bool) {
        if let Some(key) = Self::member_key(m)
            && let Some(pos) = self.symbols.nodes[owner]
                .members
                .iter()
                .position(|e| Self::member_key(e).as_ref() == Some(&key))
        {
            if extend && self.amends {
                self.symbols.nodes[owner].members[pos] = m.clone();
            } else {
                let shown = key.split_once(':').map_or(key.as_str(), |(_, id)| id).to_string();
                err(
                    self.diags,
                    "E303",
                    m.span,
                    tr(
                        format!("`{} {shown}` already exists on this element", m.key.name),
                        format!("`{} {shown}` sudah ada di elemen ini", m.key.name),
                    ),
                );
            }
            return;
        }
        self.symbols.nodes[owner].members.push(m.clone());
    }
}
