//! Penerapan statement tingkat atas dan isi blok (SPEC §11.4).

mod amendments;
mod declarations;
mod elements;

use crate::ast::{Kind, Stmt};
use crate::compiler::lowering::values::err;
use crate::compiler::lowering::{article, kind_list};
use crate::compiler::lowering::{flow::FlowDecl, relation::Rel};
use crate::diag::Diagnostic;
use crate::i18n::tr;
use crate::resolution::{Omit, References, SymbolTable};
use std::collections::HashSet;

pub(crate) struct Composer<'a> {
    pub symbols: SymbolTable,
    pub rels: Vec<Rel>,
    pub flows: Vec<FlowDecl>,
    pub architecture: Vec<crate::ast::Prop>,
    pub removed_rels: HashSet<String>,
    refs: &'a mut References,
    diags: &'a mut Vec<Diagnostic>,
    dependencies: Option<amendments::Dependencies>,
    block_seq: u32,
    amends: bool,
}

impl<'a> Composer<'a> {
    pub(crate) fn new(refs: &'a mut References, diags: &'a mut Vec<Diagnostic>) -> Self {
        Self {
            symbols: SymbolTable::default(),
            rels: Vec::new(),
            flows: Vec::new(),
            architecture: Vec::new(),
            removed_rels: HashSet::new(),
            refs,
            diags,
            dependencies: None,
            block_seq: 0,
            amends: false,
        }
    }

    pub(crate) fn apply(&mut self, stmts: &[Stmt], amends: bool) {
        self.amends = amends;
        for stmt in stmts {
            // Deklarasi baru bisa mengubah resolusi path, termasuk rujukan ke depan.
            if matches!(stmt, Stmt::Element(_) | Stmt::Relation(_) | Stmt::Extend { .. }) {
                self.dependencies = None;
            }
            self.top(stmt);
        }
    }

    fn top(&mut self, stmt: &Stmt) {
        match stmt {
            Stmt::Version(..) | Stmt::Import(..) | Stmt::Amends(..) => {}
            Stmt::Decl(d) => {
                let kind = d.kind.as_str();
                err(
                    self.diags,
                    "E102",
                    d.span,
                    tr(
                        format!("`{kind}` can only be declared in `dim.config`"),
                        format!("`{kind}` hanya boleh dideklarasikan di `dim.config`"),
                    ),
                );
            }
            Stmt::Element(e) => match e.kind {
                Kind::Environment => self.add_environment(e),
                kind if kind.parents().is_empty() => self.add_element(None, e),
                k => {
                    let parents = kind_list(Kind::parents(k));
                    err(
                        self.diags,
                        "E201",
                        e.kind_span,
                        tr(
                            format!(
                                "{} `{}` is only allowed inside {parents}",
                                article(k.as_str()),
                                k.as_str()
                            ),
                            format!("`{}` hanya boleh di dalam {parents}", k.as_str()),
                        ),
                    );
                }
            },
            Stmt::Relation(r) => self.add_relation(None, r),
            Stmt::Extend { target, body, .. } => self.extend(None, target, body),
            Stmt::Remove { target, span } => {
                if self.amends {
                    self.remove(target, *span);
                } else {
                    err(
                        self.diags,
                        "E606",
                        *span,
                        tr(
                            "`remove` is only allowed in a file that uses `amends`",
                            "`remove` hanya boleh di file yang memakai `amends`",
                        ),
                    );
                }
            }
            Stmt::Unset { span, .. } => {
                if self.amends {
                    err(
                        self.diags,
                        "E608",
                        *span,
                        tr(
                            "`unset` is only allowed directly inside an `extend` block",
                            "`unset` hanya boleh langsung di dalam blok `extend`",
                        ),
                    );
                } else {
                    err(
                        self.diags,
                        "E606",
                        *span,
                        tr(
                            "`unset` is only allowed in a file that uses `amends`",
                            "`unset` hanya boleh di file yang memakai `amends`",
                        ),
                    );
                }
            }
            Stmt::Flow { id, name, body, span } => self.add_flow(id, name, body, *span),
            Stmt::Prop(p) if crate::ast::ARCHITECTURE.contains(&p.key.name.as_str()) => {
                self.architecture.push(p.clone())
            }
            Stmt::Prop(p) => err(
                self.diags,
                "E001",
                p.span,
                tr(
                    format!("property `{}` isn't allowed at the top level of a file", p.key.name),
                    format!("properti `{}` tidak boleh di tingkat atas file", p.key.name),
                ),
            ),
            Stmt::Member(m) => err(
                self.diags,
                "E001",
                m.span,
                tr(
                    format!("member `{}` isn't allowed at the top level of a file", m.key.name),
                    format!("member `{}` tidak boleh di tingkat atas file", m.key.name),
                ),
            ),
            Stmt::Step { span, .. }
            | Stmt::Alt { span, .. }
            | Stmt::Par { span, .. }
            | Stmt::Opt(crate::ast::Branch { span, .. })
            | Stmt::Case(crate::ast::Branch { span, .. })
            | Stmt::Lane(crate::ast::Branch { span, .. }) => err(
                self.diags,
                "E001",
                *span,
                tr(
                    "`step`, `opt`, `alt`, `case`, `par`, and `lane` are only allowed inside a `flow`",
                    "`step`, `opt`, `alt`, `case`, `par`, dan `lane` hanya boleh di dalam `flow`",
                ),
            ),
            Stmt::Deploy { span, .. } => err(
                self.diags,
                "E201",
                *span,
                tr(
                    "`deploy` is only allowed inside a `node`",
                    "`deploy` hanya boleh di dalam `node`",
                ),
            ),
            Stmt::Omit { span, .. } => err(
                self.diags,
                "E201",
                *span,
                tr(
                    "`omit` is only allowed directly inside an `environment`",
                    "`omit` hanya boleh langsung di dalam `environment`",
                ),
            ),
        }
    }

    /// Isi blok elemen. `extend` berarti blok ini blok `extend` langsung.
    fn block(&mut self, owner: usize, stmts: &[Stmt], extend: bool) {
        self.block_seq += 1;
        let block = self.block_seq;
        for stmt in stmts {
            match stmt {
                Stmt::Prop(p) => self.add_prop(owner, p, block, extend),
                Stmt::Member(m) => self.add_member(owner, m, extend),
                Stmt::Element(e) if e.kind == Kind::Environment => err(
                    self.diags,
                    "E603",
                    e.kind_span,
                    tr(
                        "`environment` is only allowed at the top level of a file",
                        "`environment` hanya boleh di tingkat atas file",
                    ),
                ),
                Stmt::Element(e) => self.add_element(Some(owner), e),
                Stmt::Relation(r) => self.add_relation(Some(owner), r),
                Stmt::Extend { target, body, .. } => self.extend(Some(owner), target, body),
                Stmt::Unset { key, arg, span } => {
                    if !self.amends {
                        err(
                            self.diags,
                            "E606",
                            *span,
                            tr(
                                "`unset` is only allowed in a file that uses `amends`",
                                "`unset` hanya boleh di file yang memakai `amends`",
                            ),
                        );
                    } else if !extend {
                        err(
                            self.diags,
                            "E608",
                            *span,
                            tr(
                                "`unset` is only allowed directly inside an `extend` block",
                                "`unset` hanya boleh langsung di dalam blok `extend`",
                            ),
                        );
                    } else {
                        self.unset(owner, key, arg.as_ref(), *span);
                    }
                }
                Stmt::Deploy {
                    id,
                    container,
                    body,
                    span,
                } => {
                    if self.symbols.kind(owner) == Kind::Node {
                        self.add_deploy(owner, id, container, body.as_ref(), *span);
                    } else {
                        err(
                            self.diags,
                            "E201",
                            *span,
                            tr(
                                "`deploy` is only allowed inside a `node`",
                                "`deploy` hanya boleh di dalam `node`",
                            ),
                        );
                    }
                }
                Stmt::Omit { container, span } => {
                    if self.symbols.kind(owner) == Kind::Environment {
                        self.symbols.nodes[owner].omits.push(Omit {
                            removed: false,
                            path: container.clone(),
                            span: *span,
                        });
                    } else {
                        err(
                            self.diags,
                            "E201",
                            *span,
                            tr(
                                "`omit` is only allowed directly inside an `environment`",
                                "`omit` hanya boleh langsung di dalam `environment`",
                            ),
                        );
                    }
                }
                Stmt::Version(_, span) => err(
                    self.diags,
                    "E006",
                    *span,
                    tr(
                        "the version declaration is only allowed at the top level of a file",
                        "deklarasi versi hanya boleh di tingkat atas file",
                    ),
                ),
                Stmt::Import(_, span) => err(
                    self.diags,
                    "E603",
                    *span,
                    tr(
                        "`import` is only allowed at the top level of a file",
                        "`import` hanya boleh di tingkat atas file",
                    ),
                ),
                Stmt::Amends(_, span) => err(
                    self.diags,
                    "E603",
                    *span,
                    tr(
                        "`amends` is only allowed at the top level of a file",
                        "`amends` hanya boleh di tingkat atas file",
                    ),
                ),
                Stmt::Remove { span, .. } => err(
                    self.diags,
                    "E603",
                    *span,
                    tr(
                        "`remove` is only allowed at the top level of a file",
                        "`remove` hanya boleh di tingkat atas file",
                    ),
                ),
                Stmt::Flow { span, .. } => err(
                    self.diags,
                    "E603",
                    *span,
                    tr(
                        "`flow` is only allowed at the top level of a file",
                        "`flow` hanya boleh di tingkat atas file",
                    ),
                ),
                Stmt::Decl(d) => err(
                    self.diags,
                    "E102",
                    d.span,
                    tr(
                        "configuration declarations are only allowed in `dim.config`",
                        "deklarasi konfigurasi hanya boleh di `dim.config`",
                    ),
                ),
                other => err(
                    self.diags,
                    "E001",
                    other.span(),
                    tr(
                        "`step`, `opt`, `alt`, `case`, `par`, and `lane` are only allowed inside a `flow`",
                        "`step`, `opt`, `alt`, `case`, `par`, dan `lane` hanya boleh di dalam `flow`",
                    ),
                ),
            }
        }
    }
}
