//! Unit kode dan aturan paradigma (SPEC §7).

use super::members::members;
use crate::compiler::lowering::article;
use crate::compiler::lowering::code::members::ResolvedMem;
use crate::compiler::lowering::values::err;
use crate::compiler::lowering::{element::ElementTree, types::TypeResolver};
use crate::diag::{Diagnostic, Span};
use crate::i18n::tr;
use crate::model::Kind;
use crate::model::{
    Alias, Class, CodeForm, Constructor, Enum, Function, Interface, Method, Module, Paradigm, Record, Returns, Throws,
    Union,
};

impl ElementTree<'_> {
    /// Paradigma efektif: `paradigm` komponen atau container terdekat yang menulisnya (SPEC §6.6).
    pub(crate) fn effective_paradigms(&self, idx: usize) -> Option<&[Paradigm]> {
        let mut cur = Some(idx);
        while let Some(i) = cur {
            if matches!(self.symbols.kind(i), Kind::Container | Kind::Component) && !self.info[i].paradigms.is_empty() {
                return Some(&self.info[i].paradigms);
            }
            cur = self.symbols.nodes[i].parent;
        }
        None
    }

    pub(crate) fn check_paradigms(&self, i: usize, diags: &mut Vec<Diagnostic>) {
        let kind = self.symbols.kind(i);
        let id_span = self.symbols.nodes[i].id.span;
        if kind == Kind::Container && self.info[i].paradigms.is_empty() && !self.is_external(i) {
            let needs = self
                .symbols
                .descendants(i)
                .into_iter()
                .find(|&d| self.symbols.kind(d).is_code() && !self.symbols.kind(d).is_data_type());
            if let Some(d) = needs {
                let what = self.symbols.kind(d).as_str();
                err(
                    diags,
                    "E213",
                    id_span,
                    tr(
                        format!(
                            "this container holds a `{what}`, so it must write `paradigm` (procedural, functional, and/or oop)"
                        ),
                        format!(
                            "container berisi `{what}`, jadi wajib menulis `paradigm` (procedural, functional, dan/atau oop)"
                        ),
                    ),
                );
            }
        }
        if kind == Kind::Component && !self.info[i].paradigms.is_empty() {
            let outer = self.symbols.nodes[i]
                .parent
                .and_then(|p| self.effective_paradigms(p))
                .map(<[_]>::to_vec)
                .unwrap_or_default();
            let extra: Vec<_> = self.info[i]
                .paradigms
                .iter()
                .filter(|p| !outer.contains(p))
                .map(|p| p.as_str())
                .collect();
            if !extra.is_empty() {
                let span = self.info[i].paradigm_span.unwrap_or(id_span);
                err(
                    diags,
                    "E213",
                    span,
                    tr(
                        format!(
                            "a component's `paradigm` can only narrow its ancestors' paradigms; `{}` isn't one of them",
                            extra.join("`, `")
                        ),
                        format!(
                            "`paradigm` komponen hanya boleh mempersempit paradigma leluhurnya; `{}` tidak ada di leluhur",
                            extra.join("`, `")
                        ),
                    ),
                );
            }
        }
        if !kind.is_code() {
            return;
        }
        let eff = self.effective_paradigms(i).map(<[_]>::to_vec);
        let has = |p: Paradigm| eff.as_ref().is_some_and(|e| e.contains(&p));
        if let Some(e) = &eff {
            let ok = match kind {
                Kind::Module | Kind::Function => e.contains(&Paradigm::Procedural) || e.contains(&Paradigm::Functional),
                Kind::Class | Kind::Interface | Kind::Method | Kind::Constructor => e.contains(&Paradigm::Oop),
                _ => true,
            };
            if !ok {
                let (need_en, need) = if matches!(kind, Kind::Module | Kind::Function) {
                    ("`procedural` or `functional`", "`procedural` atau `functional`")
                } else {
                    ("`oop`", "`oop`")
                };
                let span = self.symbols.nodes[i].span;
                let kspan = crate::diag::Span::new(span.file, span.start, id_span.end);
                err(
                    diags,
                    "E301",
                    kspan,
                    tr(
                        format!(
                            "{} `{}` needs the {need_en} paradigm",
                            article(kind.as_str()),
                            kind.as_str()
                        ),
                        format!("`{}` butuh paradigma {need}", kind.as_str()),
                    ),
                );
            }
        }
        let info = &self.info[i];
        let (pure, effects) = (info.flag_span("pure"), info.flag_span("effects"));
        if kind == Kind::Function {
            if has(Paradigm::Functional) {
                if pure.is_some() == effects.is_some() {
                    let span = pure.or(effects).unwrap_or(id_span);
                    err(
                        diags,
                        "E304",
                        span,
                        tr(
                            "a function under the `functional` paradigm must write exactly one of `pure` or `effects`",
                            "fungsi di paradigma `functional` wajib menulis tepat satu dari `pure` atau `effects`",
                        ),
                    );
                }
            } else {
                for span in [pure, effects].into_iter().flatten() {
                    err(
                        diags,
                        "E304",
                        span,
                        tr(
                            "`pure` and `effects` apply only under the `functional` paradigm",
                            "`pure` dan `effects` hanya berlaku di paradigma `functional`",
                        ),
                    );
                }
            }
        }
        let info = &self.info[i];
        let oop_only: Vec<(&str, Span)> = [
            info.visibility.map(|(_, s)| ("visibility", s)),
            info.flag_span("static").map(|s| ("static", s)),
            info.flag_span("abstract").map(|s| ("abstract", s)),
        ]
        .into_iter()
        .flatten()
        .collect();
        if eff.is_some() && !has(Paradigm::Oop) {
            for (what, span) in oop_only {
                err(
                    diags,
                    "E305",
                    span,
                    tr(
                        format!("`{what}` applies only under the `oop` paradigm"),
                        format!("`{what}` hanya berlaku di paradigma `oop`"),
                    ),
                );
            }
        } else if kind == Kind::Method
            && let Some(span) = self.info[i].flag_span("abstract")
        {
            let parent = self.symbols.nodes[i].parent;
            let abstract_class =
                parent.is_some_and(|p| self.symbols.kind(p) == Kind::Class && self.info[p].has_flag("abstract"));
            if !abstract_class {
                err(
                    diags,
                    "E305",
                    span,
                    tr(
                        "an `abstract` method is only allowed inside an `abstract` class",
                        "method `abstract` hanya boleh di dalam `class` yang `abstract`",
                    ),
                );
            }
        }
    }
}

pub(crate) fn code_form(types: &mut TypeResolver<'_>, i: usize) -> Option<CodeForm> {
    let kind = types.tree.symbols.kind(i);
    let mems = members(types, i);
    let info = &types.tree.info[i];
    let flag = |f: &str| info.has_flag(f);
    let visibility = info.visibility.map(|(v, _)| v);
    let fields = || {
        mems.iter()
            .filter_map(|m| {
                if let ResolvedMem::Field(f) = m {
                    Some(f.clone())
                } else {
                    None
                }
            })
            .collect()
    };
    let variants = || {
        mems.iter()
            .filter_map(|m| {
                if let ResolvedMem::Variant(v) = m {
                    Some(v.clone())
                } else {
                    None
                }
            })
            .collect()
    };
    let params = || {
        mems.iter()
            .filter_map(|m| {
                if let ResolvedMem::Param(p) = m {
                    Some(p.clone())
                } else {
                    None
                }
            })
            .collect()
    };
    let returns = || {
        mems.iter().find_map(|m| match m {
            ResolvedMem::Returns { ty: Some(ty), note, .. } => Some(Returns {
                ty: ty.clone(),
                description: note.clone(),
            }),
            _ => None,
        })
    };
    let throws = || {
        mems.iter()
            .filter_map(|m| match m {
                ResolvedMem::Throws { ty, note, .. } => Some(Throws {
                    ty: ty.clone(),
                    description: note.clone(),
                }),
                _ => None,
            })
            .collect()
    };
    Some(match kind {
        Kind::Module => CodeForm::Module(Module {}),
        Kind::Function => CodeForm::Function(Function {
            is_async: flag("async"),
            pure: flag("pure"),
            effects: flag("effects"),
            params: params(),
            returns: returns(),
            throws: throws(),
        }),
        Kind::Class => CodeForm::Class(Class {
            visibility,
            is_abstract: flag("abstract"),
            fields: fields(),
        }),
        Kind::Interface => CodeForm::Interface(Interface { visibility }),
        Kind::Method => CodeForm::Method(Method {
            is_async: flag("async"),
            visibility,
            is_static: flag("static"),
            is_abstract: flag("abstract"),
            params: params(),
            returns: returns(),
            throws: throws(),
        }),
        Kind::Constructor => CodeForm::Constructor(Constructor {
            visibility,
            params: params(),
            throws: throws(),
        }),
        Kind::Record => CodeForm::Record(Record { fields: fields() }),
        Kind::Enum => CodeForm::Enum(Enum { variants: variants() }),
        Kind::Union => CodeForm::Union(Union { variants: variants() }),
        Kind::Alias => CodeForm::Alias(Alias {
            ty: types.alias_type(i)?,
        }),
        _ => return None,
    })
}
