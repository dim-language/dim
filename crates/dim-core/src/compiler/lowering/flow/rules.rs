//! Flow (SPEC §12): step, cabang `opt`/`alt`/`par`, dan penomoran.

use super::FlowDecl;
use crate::ast::{Block, Branch as AstBranch, Stmt};
use crate::compiler::lowering::config::Project;
use crate::compiler::lowering::values::{err, meta, one_text};
use crate::diag::{Diagnostic, Span};
use crate::i18n::tr;
use crate::model::{Branch, Branches, Flow, FlowItem, FlowStep, OptBlock};
use std::collections::HashSet;

/// Flow `body` punya cabang (`opt`, `case`, atau `lane`) dengan id ini, di kedalaman mana pun.
pub(crate) fn has_branch(body: &Block, id: &str) -> bool {
    body.stmts.iter().any(|s| match s {
        Stmt::Opt(b) | Stmt::Case(b) | Stmt::Lane(b) => {
            b.id.as_ref().is_some_and(|i| i.name == id) || has_branch(&b.body, id)
        }
        Stmt::Alt { body, .. } | Stmt::Par { body, .. } => has_branch(body, id),
        _ => false,
    })
}

/// Item sebelum penomoran.
enum Item {
    Step { relation: String, note: Option<String> },
    Opt(Br),
    Alt(Vec<Br>),
    Par(Vec<Br>),
}

struct Br {
    id: String,
    label: String,
    items: Vec<Item>,
}

struct FlowCtx {
    branch_ids: HashSet<String>,
    removed: Vec<String>,
    /// Ada step yang hilang karena relasinya dihapus; pesan E612 menyebutnya.
    lost: bool,
    /// Sudah ada error step atau cabang (E610, E613), jadi blok kosong tidak dilaporkan lagi sebagai E612.
    bad: bool,
}

pub(crate) struct FlowRules<'a> {
    pub project: &'a Project,
    pub active_rels: HashSet<&'a str>,
    pub removed_rels: &'a HashSet<String>,
    pub diags: &'a mut Vec<Diagnostic>,
}

impl FlowRules<'_> {
    pub(crate) fn build_flows(&mut self, flows: &[FlowDecl]) -> Vec<Flow> {
        let mut out = Vec::new();
        for decl in flows {
            if decl.removed {
                continue;
            }
            let (id, name, body) = (&decl.id, &decl.name, &decl.body);
            let mut ctx = FlowCtx {
                branch_ids: HashSet::new(),
                removed: decl.removed_branches.clone(),
                lost: false,
                bad: false,
            };
            let mut flow = Flow {
                id: id.name.clone(),
                name: name.as_ref().map(|n| n.value.clone()).unwrap_or_default(),
                description: None,
                tags: Vec::new(),
                meta: None,
                steps: Vec::new(),
            };
            let mut seen_props: Vec<String> = Vec::new();
            for stmt in &body.stmts {
                if let Stmt::Prop(p) = stmt {
                    let key = p.key.name.as_str();
                    if seen_props.iter().any(|k| k == key) {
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
                    seen_props.push(key.to_string());
                    match key {
                        "description" => flow.description = one_text(p, self.diags).map(|t| t.value.clone()),
                        "tags" => {
                            if let Some(ws) = crate::compiler::lowering::values::words(p, self.diags, "tag") {
                                for (w, s) in ws {
                                    if self.project.has_tag(w) {
                                        flow.tags.push(w.to_string());
                                    } else {
                                        err(
                                            self.diags,
                                            "E104",
                                            s,
                                            tr(
                                                format!("tag `{w}` isn't declared in `dim.config`"),
                                                format!("tag `{w}` tidak dideklarasikan di `dim.config`"),
                                            ),
                                        );
                                    }
                                }
                            }
                        }
                        "meta" => flow.meta = meta(p, self.diags),
                        _ => err(
                            self.diags,
                            "E204",
                            p.key.span,
                            tr(
                                format!("`{key}` doesn't apply to a `flow`; these do: `description`, `tags`, `meta`"),
                                format!("`{key}` tidak berlaku di `flow`; yang berlaku: `description`, `tags`, `meta`"),
                            ),
                        ),
                    }
                }
            }
            let items = self.sequence(&body.stmts, &mut ctx, None);
            if items.is_empty() {
                if !ctx.bad {
                    let (why_en, why) = if ctx.lost {
                        (
                            " (all its steps disappeared because their relations were removed; remove this flow too)",
                            " (semua step-nya hilang karena relasinya dihapus; hapus flow ini juga)",
                        )
                    } else {
                        ("", "")
                    };
                    err(
                        self.diags,
                        "E612",
                        id.span,
                        tr(
                            format!("flow `{}` has no steps{why_en}", id.name),
                            format!("flow `{}` tidak punya step{why}", id.name),
                        ),
                    );
                }
                continue;
            }
            flow.steps = number(&items, "");
            out.push(flow);
        }
        out
    }

    fn sequence(&mut self, stmts: &[Stmt], ctx: &mut FlowCtx, branch: Option<&str>) -> Vec<Item> {
        let mut out = Vec::new();
        for stmt in stmts {
            match stmt {
                Stmt::Prop(p) => {
                    if let Some(kw) = branch {
                        let key = &p.key.name;
                        err(
                            self.diags,
                            "E204",
                            p.key.span,
                            tr(
                                format!(
                                    "`{key}` is not allowed inside `{kw}`; use only `step`, `opt`, `alt`, or `par`"
                                ),
                                format!(
                                    "`{key}` tidak boleh di dalam `{kw}`; gunakan hanya `step`, `opt`, `alt`, atau `par`"
                                ),
                            ),
                        );
                        ctx.bad = true;
                    }
                }
                Stmt::Step { relation, note, .. } => {
                    if self.active_rels.contains(relation.name.as_str()) {
                        out.push(Item::Step {
                            relation: relation.name.clone(),
                            note: note.as_ref().map(|n| n.value.clone()),
                        });
                    } else if self.removed_rels.contains(&relation.name) {
                        ctx.lost = true;
                    } else {
                        err(
                            self.diags,
                            "E610",
                            relation.span,
                            tr(
                                format!("there's no relation with id `{}`", relation.name),
                                format!("tidak ada relasi dengan id `{}`", relation.name),
                            ),
                        );
                        ctx.bad = true;
                    }
                }
                Stmt::Opt(b) => {
                    if let Some(br) = self.branch(b, "opt", ctx) {
                        out.push(Item::Opt(br));
                    }
                }
                Stmt::Alt { body, span } => {
                    let brs = self.branches(body, *span, "alt", "case", ctx);
                    if !brs.is_empty() {
                        out.push(Item::Alt(brs));
                    }
                }
                Stmt::Par { body, span } => {
                    let brs = self.branches(body, *span, "par", "lane", ctx);
                    if !brs.is_empty() {
                        out.push(Item::Par(brs));
                    }
                }
                Stmt::Case(b) | Stmt::Lane(b) => {
                    let (kw, parent) = if matches!(stmt, Stmt::Case(_)) {
                        ("case", "alt")
                    } else {
                        ("lane", "par")
                    };
                    err(
                        self.diags,
                        "E001",
                        b.span,
                        tr(
                            format!("`{kw}` is only allowed directly inside `{parent}`"),
                            format!("`{kw}` hanya boleh langsung di dalam `{parent}`"),
                        ),
                    );
                }
                other => err(
                    self.diags,
                    "E204",
                    other.span(),
                    tr(
                        "a flow holds only `description`, `tags`, `meta`, `step`, `opt`, `alt`, and `par`",
                        "flow hanya berisi `description`, `tags`, `meta`, `step`, `opt`, `alt`, dan `par`",
                    ),
                ),
            }
        }
        out
    }

    fn branch(&mut self, b: &AstBranch, kw: &str, ctx: &mut FlowCtx) -> Option<Br> {
        let (Some(id), Some(label)) = (&b.id, &b.label) else {
            let span = Span::new(b.span.file, b.span.start, b.body.span.start);
            err(
                self.diags,
                "E613",
                span,
                tr(
                    format!("`{kw}` must have an id and a label: `{kw} <id> \"<label>\" {{ … }}`"),
                    format!("`{kw}` wajib punya id dan label: `{kw} <id> \"<label>\" {{ … }}`"),
                ),
            );
            ctx.bad = true;
            return None;
        };
        if !ctx.branch_ids.insert(id.name.clone()) {
            err(
                self.diags,
                "E611",
                id.span,
                tr(
                    format!("branch `{}` already exists in this flow", id.name),
                    format!("cabang `{}` sudah ada di flow ini", id.name),
                ),
            );
            return None;
        }
        if ctx.removed.contains(&id.name) {
            return None;
        }
        let items = self.sequence(&b.body.stmts, ctx, Some(kw));
        if items.is_empty() && !ctx.bad {
            let (why_en, why) = if ctx.lost {
                (
                    " (its steps disappeared because their relations were removed; remove this branch too)",
                    " (step-nya hilang karena relasinya dihapus; hapus cabang ini juga)",
                )
            } else {
                ("", "")
            };
            err(
                self.diags,
                "E612",
                id.span,
                tr(
                    format!("branch `{}` is empty{why_en}", id.name),
                    format!("cabang `{}` kosong{why}", id.name),
                ),
            );
            return None;
        }
        Some(Br {
            id: id.name.clone(),
            label: label.value.clone(),
            items,
        })
    }

    fn branches(&mut self, body: &Block, span: Span, block: &str, kw: &str, ctx: &mut FlowCtx) -> Vec<Br> {
        let mut out = Vec::new();
        let mut written = 0;
        for stmt in &body.stmts {
            let b = match (kw, stmt) {
                ("case", Stmt::Case(b)) | ("lane", Stmt::Lane(b)) => b,
                _ => {
                    err(
                        self.diags,
                        "E001",
                        stmt.span(),
                        tr(
                            format!("an `{block}` block holds only `{kw}`"),
                            format!("blok `{block}` hanya berisi `{kw}`"),
                        ),
                    );
                    continue;
                }
            };
            written += 1;
            if let Some(br) = self.branch(b, kw, ctx) {
                out.push(br);
            }
        }
        let removed = body
            .stmts
            .iter()
            .filter(|s| {
                matches!(s, Stmt::Case(b) | Stmt::Lane(b) if b.id.as_ref().is_some_and(|i| ctx.removed.contains(&i.name)))
            })
            .count();
        if written - removed < 2 {
            let kspan = Span::new(span.file, span.start, span.start + block.len());
            err(
                self.diags,
                "E612",
                kspan,
                tr(
                    format!("`{block}` needs at least two `{kw}`s"),
                    format!("`{block}` butuh minimal dua `{kw}`"),
                ),
            );
        }
        out
    }
}

/// Penomoran step (SPEC §12.3).
fn number(items: &[Item], prefix: &str) -> Vec<FlowItem> {
    let mut out = Vec::new();
    for (n, item) in items.iter().enumerate() {
        let num = format!("{prefix}{}", n + 1);
        let branch = |br: &Br, letter: char| Branch {
            id: br.id.clone(),
            label: br.label.clone(),
            letter: letter.to_string(),
            steps: number(&br.items, &format!("{num}{letter}.")),
        };
        out.push(match item {
            Item::Step { relation, note } => FlowItem::Step(FlowStep {
                relation: relation.clone(),
                number: num.clone(),
                note: note.clone(),
            }),
            Item::Opt(br) => FlowItem::Opt(OptBlock {
                number: num.clone(),
                branch: branch(br, 'a'),
            }),
            Item::Alt(brs) | Item::Par(brs) => {
                let branches = brs.iter().zip('a'..='z').map(|(br, l)| branch(br, l)).collect();
                let b = Branches {
                    number: num.clone(),
                    branches,
                };
                if matches!(item, Item::Alt(_)) {
                    FlowItem::Alt(b)
                } else {
                    FlowItem::Par(b)
                }
            }
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::Ident;

    #[test]
    fn active_steps_take_precedence_over_removed_names() {
        let span = Span::default();
        let id = |name: &str| Ident {
            name: name.into(),
            span,
        };
        let step = |name| Stmt::Step {
            relation: id(name),
            note: None,
            span,
        };
        let flow = FlowDecl {
            id: id("checkout"),
            name: None,
            body: Block {
                stmts: vec![step("old"), step("save")],
                span,
            },
            span,
            removed: false,
            removed_branches: Vec::new(),
        };
        let mut diags = Vec::new();
        let flows = FlowRules {
            project: &Project::default(),
            active_rels: HashSet::from(["save"]),
            removed_rels: &HashSet::from(["old".into(), "save".into()]),
            diags: &mut diags,
        }
        .build_flows(&[flow]);

        assert!(diags.is_empty());
        let steps = flows[0].all_steps();
        assert_eq!(steps.len(), 1);
        assert_eq!(steps[0].relation, "save");
        assert_eq!(steps[0].number, "1");
    }
}
