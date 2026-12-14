//! Pernyataan relasi dan flow disimpan sampai seluruh file selesai diterapkan.
use super::Composer;
use crate::ast::{Block, Ident, Stmt, Text};
use crate::diag::Span;
use crate::domain::values::err;
use crate::domain::{flow::FlowDecl, relation::Rel};
use crate::i18n::tr;

impl Composer<'_> {
    pub(super) fn add_flow(&mut self, id: &Ident, name: &Option<Text>, body: &Block, span: Span) {
        if name.is_none() {
            err(
                self.diags,
                "E203",
                id.span,
                tr(
                    format!("flow `{}` must have a name", id.name),
                    format!("flow `{}` wajib punya nama", id.name),
                ),
            );
        }
        if self.flows.iter().any(|f| !f.removed && f.id.name == id.name) {
            err(
                self.diags,
                "E611",
                id.span,
                tr(
                    format!("flow `{}` is already declared", id.name),
                    format!("flow `{}` sudah dideklarasikan", id.name),
                ),
            );
            return;
        }
        self.flows.push(FlowDecl {
            id: id.clone(),
            name: name.clone(),
            body: body.clone(),
            span,
            removed: false,
            removed_branches: Vec::new(),
        });
    }

    pub(super) fn add_relation(&mut self, scope: Option<usize>, r: &crate::ast::Relation) {
        if r.id.name.is_empty() {
            return;
        }
        let mut props = Vec::new();
        if let Some(body) = &r.body {
            for stmt in &body.stmts {
                match stmt {
                    Stmt::Prop(p) => props.push(p.clone()),
                    other => err(
                        self.diags,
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
        let env = scope.is_some_and(|s| self.symbols.nodes[s].env);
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
}
