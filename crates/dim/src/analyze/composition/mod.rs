//! Penerapan statement tingkat atas dan isi blok (SPEC §11.4).

mod amendments;
mod elements;

use super::{Analyzer, Omit, article, kind_list};
use crate::ast::{Kind, Stmt};
use crate::i18n::tr;

impl Analyzer<'_> {
    pub(super) fn top(&mut self, stmt: &Stmt) {
        self.seq += 1;
        match stmt {
            Stmt::Version(..) | Stmt::Import(..) | Stmt::Amends(..) => {}
            Stmt::Decl(d) => {
                let kind = d.kind.as_str();
                self.error(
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
                    self.error(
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
                    self.error(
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
                    self.error(
                        "E608",
                        *span,
                        tr(
                            "`unset` is only allowed directly inside an `extend` block",
                            "`unset` hanya boleh langsung di dalam blok `extend`",
                        ),
                    );
                } else {
                    self.error(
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
            Stmt::Prop(p) => self.error(
                "E001",
                p.span,
                tr(
                    format!("property `{}` isn't allowed at the top level of a file", p.key.name),
                    format!("properti `{}` tidak boleh di tingkat atas file", p.key.name),
                ),
            ),
            Stmt::Member(m) => self.error(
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
            | Stmt::Lane(crate::ast::Branch { span, .. }) => self.error(
                "E001",
                *span,
                tr(
                    "`step`, `opt`, `alt`, `case`, `par`, and `lane` are only allowed inside a `flow`",
                    "`step`, `opt`, `alt`, `case`, `par`, dan `lane` hanya boleh di dalam `flow`",
                ),
            ),
            Stmt::Deploy { span, .. } => self.error(
                "E201",
                *span,
                tr(
                    "`deploy` is only allowed inside a `node`",
                    "`deploy` hanya boleh di dalam `node`",
                ),
            ),
            Stmt::Omit { span, .. } => self.error(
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
            self.seq += 1;
            match stmt {
                Stmt::Prop(p) => self.add_prop(owner, p, block, extend),
                Stmt::Member(m) => self.add_member(owner, m, extend),
                Stmt::Element(e) if e.kind == Kind::Environment => self.error(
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
                        self.error(
                            "E606",
                            *span,
                            tr(
                                "`unset` is only allowed in a file that uses `amends`",
                                "`unset` hanya boleh di file yang memakai `amends`",
                            ),
                        );
                    } else if !extend {
                        self.error(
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
                    if self.kind(owner) == Kind::Node {
                        self.add_deploy(owner, id, container, body.as_ref(), *span);
                    } else {
                        self.error(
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
                    if self.kind(owner) == Kind::Environment {
                        let seq = self.seq;
                        self.nodes[owner].omits.push(Omit {
                            path: container.clone(),
                            seq,
                            span: *span,
                        });
                    } else {
                        self.error(
                            "E201",
                            *span,
                            tr(
                                "`omit` is only allowed directly inside an `environment`",
                                "`omit` hanya boleh langsung di dalam `environment`",
                            ),
                        );
                    }
                }
                Stmt::Version(_, span) => self.error(
                    "E006",
                    *span,
                    tr(
                        "the version declaration is only allowed at the top level of a file",
                        "deklarasi versi hanya boleh di tingkat atas file",
                    ),
                ),
                Stmt::Import(_, span) => self.error(
                    "E603",
                    *span,
                    tr(
                        "`import` is only allowed at the top level of a file",
                        "`import` hanya boleh di tingkat atas file",
                    ),
                ),
                Stmt::Amends(_, span) => self.error(
                    "E603",
                    *span,
                    tr(
                        "`amends` is only allowed at the top level of a file",
                        "`amends` hanya boleh di tingkat atas file",
                    ),
                ),
                Stmt::Remove { span, .. } => self.error(
                    "E603",
                    *span,
                    tr(
                        "`remove` is only allowed at the top level of a file",
                        "`remove` hanya boleh di tingkat atas file",
                    ),
                ),
                Stmt::Flow { span, .. } => self.error(
                    "E603",
                    *span,
                    tr(
                        "`flow` is only allowed at the top level of a file",
                        "`flow` hanya boleh di tingkat atas file",
                    ),
                ),
                Stmt::Decl(d) => self.error(
                    "E102",
                    d.span,
                    tr(
                        "configuration declarations are only allowed in `dim.config`",
                        "deklarasi konfigurasi hanya boleh di `dim.config`",
                    ),
                ),
                other => self.error(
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
