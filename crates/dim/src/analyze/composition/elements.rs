//! Registrasi elemen, properti, dan member saat statement diterapkan.

use crate::analyze::{Analyzer, Node, PropEntry, article, kind_list, repeatable, values};
use crate::ast::{Block, Element, Ident, Kind, Member, Path, Prop, Text};
use crate::diag::Span;
use crate::i18n::tr;

impl Analyzer<'_> {
    fn new_node(&mut self, kind: Kind, id: &Ident, name: Option<Text>, parent: Option<usize>, span: Span) -> usize {
        let env = kind == Kind::Environment || parent.is_some_and(|p| self.nodes[p].env);
        let path = match parent {
            Some(p) => format!("{}.{}", self.nodes[p].path, id.name),
            None => id.name.clone(),
        };
        let idx = self.nodes.len();
        self.nodes.push(Node {
            kind,
            id: id.clone(),
            name,
            parent,
            children: Vec::new(),
            path,
            span,
            props: Vec::new(),
            members: Vec::new(),
            deploy: None,
            omits: Vec::new(),
            env,
            removed: None,
            seq: self.seq,
        });
        match parent {
            Some(p) => self.nodes[p].children.push(idx),
            None if kind == Kind::Environment => self.envs.push(idx),
            None => self.roots.push(idx),
        }
        idx
    }

    /// Anak yang tidak dihapus dengan id tertentu.
    pub(super) fn live_child(&self, parent: Option<usize>, env: bool, name: &str) -> Option<usize> {
        let list = match parent {
            Some(p) => &self.nodes[p].children,
            None if env => &self.envs,
            None => &self.roots,
        };
        list.iter()
            .copied()
            .find(|&i| self.live(i) && self.nodes[i].id.name == name)
    }

    pub(super) fn add_element(&mut self, parent: Option<usize>, e: &Element) {
        let allowed = Kind::parents(e.kind);
        let ok = match parent {
            None => allowed.is_empty(),
            Some(p) => allowed.contains(&self.kind(p)),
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
            self.error("E201", e.kind_span, msg);
        }
        if e.name.is_none() {
            self.error(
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
        let env = parent.is_some_and(|p| self.nodes[p].env);
        if let Some(existing) = self.live_child(parent, env, &e.id.name) {
            let what = if parent.is_none() && self.nodes[existing].span.file != e.span.file {
                let (id, path) = (&e.id.name, &self.nodes[existing].path);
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
            self.error("E202", e.id.span, what);
            return;
        }
        let idx = self.new_node(e.kind, &e.id, e.name.clone(), parent, e.span);
        if let Some(body) = &e.body {
            self.block(idx, &body.stmts, false);
        }
    }

    pub(super) fn add_environment(&mut self, e: &Element) {
        if e.name.is_none() {
            self.error(
                "E203",
                e.id.span,
                tr(
                    format!("environment `{}` must have a name", e.id.name),
                    format!("environment `{}` wajib punya nama", e.id.name),
                ),
            );
        }
        if self.live_child(None, true, &e.id.name).is_some() {
            self.error(
                "E705",
                e.id.span,
                tr(
                    format!("environment `{}` is already declared", e.id.name),
                    format!("environment `{}` sudah dideklarasikan", e.id.name),
                ),
            );
            return;
        }
        let idx = self.new_node(Kind::Environment, &e.id, e.name.clone(), None, e.span);
        if let Some(body) = &e.body {
            self.block(idx, &body.stmts, false);
        }
    }

    pub(super) fn add_deploy(&mut self, owner: usize, id: &Ident, container: &Path, body: Option<&Block>, span: Span) {
        if self.live_child(Some(owner), true, &id.name).is_some() {
            self.error(
                "E202",
                id.span,
                tr(
                    format!("id `{}` is already used by another element in the same block", id.name),
                    format!("id `{}` sudah dipakai elemen lain di blok yang sama", id.name),
                ),
            );
            return;
        }
        let idx = self.new_node(Kind::Deploy, id, None, Some(owner), span);
        self.nodes[idx].deploy = Some(container.clone());
        if let Some(body) = body {
            self.block(idx, &body.stmts, false);
        }
    }

    pub(super) fn add_prop(&mut self, owner: usize, p: &Prop, block: u32, extend: bool) {
        let key = p.key.name.as_str();
        if !repeatable(key)
            && let Some(pos) = self.nodes[owner].props.iter().position(|e| e.prop.key.name == key)
        {
            if self.nodes[owner].props[pos].block == block {
                self.error(
                    "E206",
                    p.key.span,
                    tr(
                        format!("`{key}` is written more than once"),
                        format!("`{key}` ditulis lebih dari sekali"),
                    ),
                );
            } else if extend && self.amends {
                self.nodes[owner].props[pos] = PropEntry { prop: p.clone(), block };
            } else {
                self.error(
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
        self.nodes[owner].props.push(PropEntry { prop: p.clone(), block });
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
            && let Some(pos) = self.nodes[owner]
                .members
                .iter()
                .position(|e| Self::member_key(e).as_ref() == Some(&key))
        {
            if extend && self.amends {
                self.nodes[owner].members[pos] = m.clone();
            } else {
                let shown = key.split_once(':').map_or(key.as_str(), |(_, id)| id).to_string();
                self.error(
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
        self.nodes[owner].members.push(m.clone());
    }
}
