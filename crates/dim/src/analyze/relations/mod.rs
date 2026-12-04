//! Relasi (SPEC §9, §7.5, §13.5): id, `op`, ujung, dan arah data.

mod ends;

use crate::i18n::tr;
use std::collections::HashMap;

use super::endpoint::endpoint_data;
use super::resolve::Lookup;
use super::values::{meta, one_text, one_word, word};
use super::{Analyzer, Rel, repeatable};
use crate::ast::{Kind, Path, Prop, Stmt, TypeExpr, Value};
use crate::model::{DataFlow, Dir, Endpoint, Op, Relation};
use serde_json::{Map, Value as Json};

/// Relasi yang lolos resolusi ujungnya.
pub(crate) struct RelInfo {
    /// Indeks di `Analyzer::rels`.
    pub rel: usize,
    pub from: usize,
    pub to: usize,
    pub op: Op,
    pub data: Vec<(Dir, TypeExpr)>,
    pub techs: Vec<String>,
    pub description: Option<String>,
    pub tags: Vec<String>,
    pub meta: Option<Map<String, Json>>,
}

enum End {
    Ok(usize),
    /// Ujungnya dihapus `remove` yang ditulis setelah relasi ini, jadi relasinya ikut hilang.
    Dropped,
    Failed,
}

impl Analyzer<'_> {
    pub(super) fn add_relation(&mut self, scope: Option<usize>, r: &crate::ast::Relation) {
        if r.id.name.is_empty() {
            return;
        }
        let mut props = Vec::new();
        if let Some(body) = &r.body {
            for stmt in &body.stmts {
                match stmt {
                    Stmt::Prop(p) => props.push(p.clone()),
                    other => self.error(
                        "E204",
                        other.span(),
                        tr(
                            "a relation block holds only properties",
                            "blok relasi hanya berisi properti",
                        ),
                    ),
                }
            }
        }
        let env = scope.is_some_and(|s| self.nodes[s].env);
        self.rels.push(Rel {
            id: r.id.clone(),
            from: r.from.clone(),
            to: r.to.clone(),
            label: r.label.clone(),
            props,
            scope,
            env,
            removed: false,
            seq: self.seq,
            span: r.span,
        });
    }

    fn rel_end(&mut self, r: usize, path: &Path) -> End {
        let scope = self.rels[r].scope;
        match self.lookup(scope, path) {
            Lookup::Found(i) => {
                self.refs.push((path.span, i));
                End::Ok(i)
            }
            Lookup::Removed(i) => {
                if self.nodes[i].removed.is_some_and(|at| self.rels[r].seq < at) {
                    End::Dropped
                } else {
                    let msg = tr(
                        format!("`{}` was already removed with `remove`", self.nodes[i].path),
                        format!("`{}` sudah dihapus dengan `remove`", self.nodes[i].path),
                    );
                    self.error("E208", path.span, msg);
                    End::Failed
                }
            }
            other => {
                self.report_lookup(other);
                End::Failed
            }
        }
    }

    pub(crate) fn check_relations(&mut self) -> Vec<RelInfo> {
        let mut out = Vec::new();
        let mut seen: HashMap<String, usize> = HashMap::new();
        for r in 0..self.rels.len() {
            if self.rels[r].removed {
                continue;
            }
            let id = self.rels[r].id.clone();
            if seen.contains_key(&id.name) {
                self.error(
                    "E401",
                    id.span,
                    tr(
                        format!(
                            "relation id `{}` is already used; relation ids are unique across the model",
                            id.name
                        ),
                        format!("id relasi `{}` sudah dipakai; id relasi unik di seluruh model", id.name),
                    ),
                );
                continue;
            }
            let (from_path, to_path) = (self.rels[r].from.clone(), self.rels[r].to.clone());
            let (from, to) = (self.rel_end(r, &from_path), self.rel_end(r, &to_path));
            if matches!(from, End::Dropped) || matches!(to, End::Dropped) {
                self.rels[r].removed = true;
                self.removed_rels.insert(id.name.clone());
                continue;
            }
            seen.insert(id.name.clone(), r);
            let Some(info) = self.rel_props(r) else { continue };
            let (End::Ok(from), End::Ok(to)) = (from, to) else {
                continue;
            };
            let Some(op) = info.0 else { continue };
            let rel = RelInfo {
                rel: r,
                from,
                to,
                op,
                data: info.1,
                techs: info.2,
                description: info.3,
                tags: info.4,
                meta: info.5,
            };
            let ok = if self.rels[r].env {
                self.check_infra_relation(&rel)
            } else {
                self.check_ends(&rel)
            };
            if ok {
                out.push(rel);
            }
        }
        out
    }

    #[allow(clippy::type_complexity)]
    fn rel_props(
        &mut self,
        r: usize,
    ) -> Option<(
        Option<Op>,
        Vec<(Dir, TypeExpr)>,
        Vec<String>,
        Option<String>,
        Vec<String>,
        Option<Map<String, Json>>,
    )> {
        let props: Vec<Prop> = self.rels[r].props.clone();
        let env = self.rels[r].env;
        let mut seen: Vec<&str> = Vec::new();
        let (mut op, mut data, mut techs, mut description, mut tags, mut meta_out) =
            (None, Vec::new(), Vec::new(), None, Vec::new(), None);
        let mut has_op = false;
        for p in &props {
            let key = p.key.name.as_str();
            if !repeatable(key) && seen.contains(&key) {
                self.error(
                    "E206",
                    p.key.span,
                    tr(
                        format!("`{key}` is written more than once"),
                        format!("`{key}` ditulis lebih dari sekali"),
                    ),
                );
                continue;
            }
            seen.push(key);
            match key {
                "op" => {
                    has_op = true;
                    if let Some((w, span)) = one_word(p, self.diags, "op") {
                        match Op::parse(w) {
                            Some(o) => op = Some(o),
                            None => self.error(
                                "E207",
                                span,
                                tr(
                                    format!("unknown op `{w}`; use {}", Op::WORDS.join(", ")),
                                    format!("op `{w}` tidak dikenal; pakai {}", Op::WORDS.join(", ")),
                                ),
                            ),
                        }
                    }
                }
                "data" if !env => {
                    if let Some(d) = self.data(p) {
                        data.push(d);
                    }
                }
                "tech" => techs = self.rel_refs(p, "tech"),
                "tags" => tags = self.rel_refs(p, "tag"),
                "description" => description = one_text(p, self.diags).map(|t| t.value.clone()),
                "meta" => meta_out = meta(p, self.diags),
                _ => {
                    let msg = if env {
                        tr(
                            format!(
                                "`{key}` doesn't apply to an infra relation; these do: `op`, `tech`, `description`, `tags`, `meta`"
                            ),
                            format!(
                                "`{key}` tidak berlaku di relasi infra; yang berlaku: `op`, `tech`, `description`, `tags`, `meta`"
                            ),
                        )
                    } else {
                        tr(
                            format!(
                                "`{key}` doesn't apply to a relation; these do: `op`, `data`, `tech`, `description`, `tags`, `meta`"
                            ),
                            format!(
                                "`{key}` tidak berlaku di relasi; yang berlaku: `op`, `data`, `tech`, `description`, `tags`, `meta`"
                            ),
                        )
                    };
                    self.error("E204", p.key.span, msg);
                }
            }
        }
        if !has_op {
            let span = self.rels[r].id.span;
            self.error(
                "E402",
                span,
                tr(
                    "a relation must have an `op`, e.g. `{ op call; }`",
                    "relasi wajib punya `op`, mis. `{ op call; }`",
                ),
            );
        }
        Some((op, data, techs, description, tags, meta_out))
    }

    fn rel_refs(&mut self, p: &Prop, what: &'static str) -> Vec<String> {
        let Some(ws) = super::values::words(p, self.diags, what) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for (w, span) in ws {
            let known = if what == "tag" {
                self.project.has_tag(w)
            } else {
                self.project.has_tech(w)
            };
            if known {
                out.push(w.to_string());
            } else {
                self.error(
                    "E104",
                    span,
                    tr(
                        format!("{what} `{w}` isn't declared in `dim.config`"),
                        format!("{what} `{w}` tidak dideklarasikan di `dim.config`"),
                    ),
                );
            }
        }
        out
    }

    fn data(&mut self, p: &Prop) -> Option<(Dir, TypeExpr)> {
        match p.values.as_slice() {
            [d, Value::Type(t)] if word(d).and_then(|(w, _)| Dir::parse(w)).is_some() => {
                Some((word(d).and_then(|(w, _)| Dir::parse(w))?, t.clone()))
            }
            [Value::Type(t)] if t.word().and_then(Dir::parse).is_none() => {
                self.error(
                    "E406",
                    p.span,
                    tr(
                        "the data direction must be written: `data push <type>;` or `data pull <type>;`",
                        "arah data wajib ditulis: `data push <tipe>;` atau `data pull <tipe>;`",
                    ),
                );
                None
            }
            _ => {
                self.error(
                    "E207",
                    p.span,
                    tr(
                        "write `data push <type>;` or `data pull <type>;`",
                        "tulis `data push <tipe>;` atau `data pull <tipe>;`",
                    ),
                );
                None
            }
        }
    }

    pub(in crate::analyze) fn relation(
        &mut self,
        r: &RelInfo,
        endpoints: &HashMap<String, Endpoint>,
    ) -> Option<Relation> {
        let scope = self.rels[r.rel].scope;
        let mut data = Vec::new();
        for (dir, t) in &r.data {
            data.push(DataFlow {
                dir: *dir,
                ty: self.ty(scope, t)?,
                derived: false,
            });
        }
        if self.kind(r.to) == Kind::Endpoint
            && let Some(ep) = endpoints.get(&self.nodes[r.to].path)
        {
            data = endpoint_data(ep, r.op);
        }
        let rel = &self.rels[r.rel];
        Some(Relation {
            id: rel.id.name.clone(),
            from: self.nodes[r.from].path.clone(),
            to: self.nodes[r.to].path.clone(),
            op: r.op,
            category: r.op.category(),
            label: rel.label.as_ref().map(|t| t.value.clone()),
            data,
            techs: r.techs.clone(),
            description: r.description.clone(),
            tags: r.tags.clone(),
            meta: r.meta.clone(),
        })
    }
}
