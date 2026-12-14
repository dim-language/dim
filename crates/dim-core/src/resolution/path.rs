//! Resolusi path (SPEC §6.9): relatif terhadap scope tempat path ditulis, absolut dengan `::`, atau dari `this`.

use super::{References, SymbolTable};
use crate::ast::{Kind, Path, PathStart};
use crate::diag::{Diagnostic, Span};
use crate::i18n::tr;

pub(crate) enum Lookup {
    Found(usize),
    /// Path menunjuk elemen yang sudah dihapus dengan `remove`.
    Removed(usize),
    /// E208.
    Missing {
        span: Span,
        msg: crate::i18n::Localized,
    },
    /// E209.
    Shadowed {
        span: Span,
        msg: crate::i18n::Localized,
    },
    /// E210.
    This {
        span: Span,
        msg: crate::i18n::Localized,
    },
}

impl SymbolTable {
    fn scope_name(&self, scope: Option<usize>) -> (String, String) {
        match scope {
            Some(s) => {
                let path = format!("`{}`", self.nodes[s].path);
                (path.clone(), path)
            }
            None => ("the top level".to_string(), "tingkat atas".to_string()),
        }
    }

    /// Scope di luar `scope`: induknya, atau tingkat atas. `None` kalau sudah paling luar.
    fn outer(&self, scope: Option<usize>, env: bool) -> Option<Option<usize>> {
        let s = scope?;
        if env && self.nodes[s].kind == Kind::Environment {
            return None;
        }
        Some(self.nodes[s].parent)
    }

    pub(crate) fn lookup(&self, scope: Option<usize>, path: &Path) -> Lookup {
        if let Some(s) = path.segments.iter().find(|s| s.name == "this") {
            return Lookup::This {
                span: s.span,
                msg: tr(
                    "`this` is only allowed at the start of a path",
                    "`this` hanya boleh di awal path",
                ),
            };
        }
        let env = scope.is_some_and(|s| self.nodes[s].env);
        let (mut cur, rest) = match path.start {
            PathStart::This => match scope {
                Some(s) => (s, &path.segments[..]),
                None => {
                    return Lookup::This {
                        span: path.span,
                        msg: tr(
                            "`this` can't be used at the top level of a file",
                            "`this` tidak boleh dipakai di tingkat atas file",
                        ),
                    };
                }
            },
            PathStart::Absolute => {
                let p1 = &path.segments[0];
                match self.child_any(None, false, &p1.name) {
                    Some(c) => (c, &path.segments[1..]),
                    None => {
                        return Lookup::Missing {
                            span: p1.span,
                            msg: tr(
                                format!("there's no top-level element `{}`", p1.name),
                                format!("tidak ada elemen tingkat atas `{}`", p1.name),
                            ),
                        };
                    }
                }
            }
            PathStart::Relative => {
                let p1 = &path.segments[0];
                let mut s = scope;
                let (found, found_scope) = loop {
                    if let Some(c) = self.child_any(s, env, &p1.name) {
                        break (c, s);
                    }
                    match self.outer(s, env) {
                        Some(o) => s = o,
                        None => {
                            let msg = match scope {
                                None => tr(
                                    format!("`{}` isn't found at the top level", p1.name),
                                    format!("`{}` tidak ditemukan di tingkat atas", p1.name),
                                ),
                                Some(_) => {
                                    let (en, id) = self.scope_name(scope);
                                    tr(
                                        format!("`{}` isn't found from {en} up to the top level", p1.name),
                                        format!("`{}` tidak ditemukan dari {id} sampai tingkat atas", p1.name),
                                    )
                                }
                            };
                            return Lookup::Missing { span: p1.span, msg };
                        }
                    }
                };
                let mut o = found_scope;
                while let Some(next) = self.outer(o, env) {
                    if let Some(other) = self.child_any(next, env, &p1.name)
                        && self.live(other)
                    {
                        let (name, a, b) = (&p1.name, &self.nodes[found].path, &self.nodes[other].path);
                        let msg = tr(
                            format!(
                                "`{name}` could mean `{a}` or `{b}`; write the path from the intended scope, use `this`, or an absolute `::` path"
                            ),
                            format!(
                                "`{name}` bisa berarti `{a}` atau `{b}`; tulis path dari scope yang dimaksud, pakai `this`, atau path absolut `::`"
                            ),
                        );
                        return Lookup::Shadowed { span: p1.span, msg };
                    }
                    o = next;
                }
                (found, &path.segments[1..])
            }
        };
        for seg in rest {
            match self.child_any(Some(cur), env, &seg.name) {
                Some(c) => cur = c,
                None => {
                    let msg = tr(
                        format!("`{}` has no child `{}`", self.nodes[cur].path, seg.name),
                        format!("`{}` tidak punya anak `{}`", self.nodes[cur].path, seg.name),
                    );
                    return Lookup::Missing { span: seg.span, msg };
                }
            }
        }
        if self.live(cur) {
            Lookup::Found(cur)
        } else {
            Lookup::Removed(cur)
        }
    }

    /// Path yang segmen pertamanya id environment.
    pub(crate) fn lookup_env_path(&self, path: &Path) -> Lookup {
        let p1 = &path.segments[0];
        let Some(mut cur) = self.child_any(None, true, &p1.name) else {
            return Lookup::Missing {
                span: p1.span,
                msg: tr(
                    format!("there's no environment `{}`", p1.name),
                    format!("tidak ada environment `{}`", p1.name),
                ),
            };
        };
        for seg in &path.segments[1..] {
            match self.child_any(Some(cur), true, &seg.name) {
                Some(c) => cur = c,
                None => {
                    let msg = tr(
                        format!("`{}` has no child `{}`", self.nodes[cur].path, seg.name),
                        format!("`{}` tidak punya anak `{}`", self.nodes[cur].path, seg.name),
                    );
                    return Lookup::Missing { span: seg.span, msg };
                }
            }
        }
        if self.live(cur) {
            Lookup::Found(cur)
        } else {
            Lookup::Removed(cur)
        }
    }

    pub(crate) fn report_lookup(&self, lookup: Lookup, diags: &mut Vec<Diagnostic>) {
        match lookup {
            Lookup::Found(_) => {}
            Lookup::Removed(i) => {
                let msg = tr(
                    format!("`{}` was already removed with `remove`", self.nodes[i].path),
                    format!("`{}` sudah dihapus dengan `remove`", self.nodes[i].path),
                );
                let span = self.nodes[i].id.span;
                diags.push(Diagnostic::error("E208", span, msg));
            }
            Lookup::Missing { span, msg } => diags.push(Diagnostic::error("E208", span, msg)),
            Lookup::Shadowed { span, msg } => diags.push(Diagnostic::error("E209", span, msg)),
            Lookup::This { span, msg } => diags.push(Diagnostic::error("E210", span, msg)),
        }
    }

    /// Resolve dan laporkan kegagalannya.
    pub(crate) fn resolve(
        &self,
        refs: &mut References,
        diags: &mut Vec<Diagnostic>,
        scope: Option<usize>,
        path: &Path,
    ) -> Option<usize> {
        match self.lookup(scope, path) {
            Lookup::Found(i) => {
                refs.record(path.span, i);
                Some(i)
            }
            Lookup::Removed(i) => {
                let msg = tr(
                    format!("`{}` was already removed with `remove`", self.nodes[i].path),
                    format!("`{}` sudah dihapus dengan `remove`", self.nodes[i].path),
                );
                diags.push(Diagnostic::error("E208", path.span, msg));
                None
            }
            other => {
                self.report_lookup(other, diags);
                None
            }
        }
    }
}
