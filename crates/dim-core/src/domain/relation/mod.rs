//! Relasi (SPEC §9, §7.5, §13.5): id, `op`, ujung, dan arah data.

mod ends;
pub(crate) mod model;
mod runtime;

use crate::ast::{Ident, Kind, Path, Prop, Text, TypeExpr, Value};
use crate::diag::{Diagnostic, Span};
use crate::domain::endpoint::endpoint_data;
use crate::domain::repeatable;
use crate::domain::values::{err, meta, one_text, one_word, word};
use crate::domain::{config::Project, element::ElementTree, types::TypeResolver};
use crate::i18n::tr;
use crate::model::{DataFlow, Dir, Endpoint, Op, Relation};
use crate::resolution::{Lookup, References};
use serde_json::{Map, Value as Json};
use std::collections::{HashMap, HashSet};

pub(crate) struct Rel {
    pub id: Ident,
    pub from: Path,
    pub to: Path,
    pub label: Option<Text>,
    pub props: Vec<Prop>,
    /// Elemen yang bloknya berisi relasi ini; `None` untuk tingkat atas.
    pub scope: Option<usize>,
    /// Relasi infra di environment (SPEC §13.5).
    pub env: bool,
    pub removed: bool,
    pub seq: u64,
    pub span: Span,
}

/// Relasi yang lolos resolusi ujungnya.
pub(crate) struct RelInfo {
    /// Indeks di daftar deklarasi relasi.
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

pub(crate) struct RelationRules<'a> {
    pub tree: ElementTree<'a>,
    pub project: &'a Project,
    pub rels: &'a mut [Rel],
    pub removed_rels: &'a mut HashSet<String>,
    pub refs: &'a mut References,
    pub diags: &'a mut Vec<Diagnostic>,
}

impl RelationRules<'_> {
    fn rel_end(&mut self, r: usize, path: &Path) -> End {
        let scope = self.rels[r].scope;
        match self.tree.symbols.lookup(scope, path) {
            Lookup::Found(i) => {
                self.refs.record(path.span, i);
                End::Ok(i)
            }
            Lookup::Removed(i) => {
                if self.tree.symbols.nodes[i]
                    .removed
                    .is_some_and(|at| self.rels[r].seq < at)
                {
                    End::Dropped
                } else {
                    let msg = tr(
                        format!(
                            "`{}` was already removed with `remove`",
                            self.tree.symbols.nodes[i].path
                        ),
                        format!("`{}` sudah dihapus dengan `remove`", self.tree.symbols.nodes[i].path),
                    );
                    err(self.diags, "E208", path.span, msg);
                    End::Failed
                }
            }
            other => {
                self.tree.symbols.report_lookup(other, self.diags);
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
                err(
                    self.diags,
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
            let mut rules = ends::EndRules {
                symbols: self.tree.symbols,
                info: self.tree.info,
                declaration: &self.rels[r],
                diags: self.diags,
            };
            if rules.check(&rel) {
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
                err(
                    self.diags,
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
                            None => err(
                                self.diags,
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
                key if !env && runtime::KEYS.contains(&key) => {}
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
                    err(self.diags, "E204", p.key.span, msg);
                }
            }
        }
        if !has_op {
            let span = self.rels[r].id.span;
            err(
                self.diags,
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
        let Some(ws) = crate::domain::values::words(p, self.diags, what) else {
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
                err(
                    self.diags,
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
                err(
                    self.diags,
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
                err(
                    self.diags,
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
}

pub(crate) fn build(
    types: &mut TypeResolver<'_>,
    declarations: &[Rel],
    checked: &[RelInfo],
    endpoints: &HashMap<&str, &Endpoint>,
) -> Vec<Relation> {
    checked
        .iter()
        .filter(|r| !declarations[r.rel].env)
        .filter_map(|r| relation(types, &declarations[r.rel], r, endpoints))
        .collect()
}

fn relation(
    types: &mut TypeResolver<'_>,
    rel: &Rel,
    r: &RelInfo,
    endpoints: &HashMap<&str, &Endpoint>,
) -> Option<Relation> {
    let scope = rel.scope;
    let mut data = Vec::new();
    for (dir, t) in &r.data {
        data.push(DataFlow {
            dir: *dir,
            ty: types.ty(scope, t)?,
            derived: false,
        });
    }
    if types.tree.symbols.kind(r.to) == Kind::Endpoint
        && let Some(ep) = endpoints.get(types.tree.symbols.nodes[r.to].path.as_str())
    {
        data = endpoint_data(ep, r.op);
    }

    Some(Relation {
        id: rel.id.name.clone(),
        from: types.tree.symbols.nodes[r.from].path.clone(),
        to: types.tree.symbols.nodes[r.to].path.clone(),
        op: r.op,
        category: r.op.category(),
        runtime: runtime::read(types, rel, r.op),
        label: rel.label.as_ref().map(|t| t.value.clone()),
        data,
        techs: r.techs.clone(),
        description: r.description.clone(),
        tags: r.tags.clone(),
        meta: r.meta.clone(),
    })
}
