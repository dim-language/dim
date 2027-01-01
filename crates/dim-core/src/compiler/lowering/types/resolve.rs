//! Resolusi tipe dan alias (SPEC §8).

use crate::ast::{Kind, TypeExpr};
use crate::compiler::lowering::element::ElementTree;
use crate::compiler::lowering::values::err;
use crate::diag::Diagnostic;
use crate::i18n::tr;
use crate::model::{MapType, Primitive, TypeRef};
use crate::resolution::References;
use std::collections::HashMap;

pub(crate) struct TypeResolver<'a> {
    pub tree: ElementTree<'a>,
    pub diags: &'a mut Vec<Diagnostic>,
    refs: &'a mut References,
    alias_types: HashMap<usize, Option<TypeRef>>,
}

impl<'a> TypeResolver<'a> {
    pub(crate) fn new(tree: ElementTree<'a>, refs: &'a mut References, diags: &'a mut Vec<Diagnostic>) -> Self {
        Self {
            tree,
            refs,
            diags,
            alias_types: HashMap::new(),
        }
    }

    pub(crate) fn resolve(&mut self, scope: Option<usize>, path: &crate::ast::Path) -> Option<usize> {
        self.tree.symbols.resolve(self.refs, self.diags, scope, path)
    }

    /// Resolve ekspresi tipe dari `scope`. Melaporkan E208–E210, E306, dan E308.
    pub(crate) fn ty(&mut self, scope: Option<usize>, t: &TypeExpr) -> Option<TypeRef> {
        match t {
            TypeExpr::Primitive(i) => Primitive::parse(&i.name).map(TypeRef::Primitive),
            TypeExpr::Named(p) => {
                let idx = self.resolve(scope, p)?;
                if !self.tree.symbols.kind(idx).is_named_type() {
                    let (path, kind) = (&self.tree.symbols.nodes[idx].path, self.tree.symbols.kind(idx).as_str());
                    let msg = tr(
                        format!(
                            "`{path}` is a `{kind}`, not a type; types are `record`, `enum`, `union`, `alias`, `class`, or `interface`"
                        ),
                        format!(
                            "`{path}` adalah `{kind}`, bukan tipe; tipe adalah `record`, `enum`, `union`, `alias`, `class`, atau `interface`"
                        ),
                    );
                    err(self.diags, "E306", p.span, msg);
                    return None;
                }
                Some(TypeRef::Ref(self.tree.symbols.nodes[idx].path.clone()))
            }
            TypeExpr::List(inner, _) => Some(TypeRef::List(Box::new(self.ty(scope, inner)?))),
            TypeExpr::Optional(inner, _) => Some(TypeRef::Optional(Box::new(self.ty(scope, inner)?))),
            TypeExpr::Map { key, value, .. } => {
                let k = self.ty(scope, key);
                let v = self.ty(scope, value);
                let k = k?;
                if !self.map_key_ok(&k, 0) {
                    err(
                        self.diags,
                        "E308",
                        key.span(),
                        tr(
                            "a `map` key must be `string`, `int`, `uuid`, or an `enum`",
                            "key `map` harus `string`, `int`, `uuid`, atau `enum`",
                        ),
                    );
                    return None;
                }
                Some(TypeRef::Map(Box::new(MapType { key: k, value: v? })))
            }
        }
    }

    /// Tipe `alias`, di-resolve sekali (E310 untuk siklus dilaporkan terpisah).
    pub(crate) fn alias_type(&mut self, idx: usize) -> Option<TypeRef> {
        if let Some(t) = self.alias_types.get(&idx) {
            return t.clone();
        }
        // Putus rekursi sebelum mengikuti alias lain. Siklus dilaporkan oleh check_recursion.
        self.alias_types.insert(idx, None);
        let expr = self.tree.info[idx].alias_type.clone();
        let t = expr.and_then(|e| self.ty(Some(idx), &e));
        self.alias_types.insert(idx, t.clone());
        t
    }

    /// Tipe bernama di ujung rantai `alias` langsung (tanpa `[]`, `?`, atau `map`).
    fn through_aliases(&mut self, t: &TypeRef, depth: usize) -> Option<TypeRef> {
        if depth > 32 {
            return None;
        }
        if let TypeRef::Ref(p) = t
            && let Some(i) = self.tree.symbols.software_id(p)
            && self.tree.symbols.kind(i) == Kind::Alias
        {
            let target = self.alias_type(i)?;
            return self.through_aliases(&target, depth + 1);
        }
        Some(t.clone())
    }

    fn map_key_ok(&mut self, t: &TypeRef, depth: usize) -> bool {
        match self.through_aliases(t, depth) {
            Some(TypeRef::Primitive(Primitive::String | Primitive::Int | Primitive::Uuid)) => true,
            Some(TypeRef::Ref(p)) => self
                .tree
                .symbols
                .software_id(&p)
                .is_some_and(|i| self.tree.symbols.kind(i) == Kind::Enum),
            // Alias yang tidak bisa di-resolve sudah dilaporkan di tempat lain.
            None => true,
            _ => false,
        }
    }

    /// Tipe `throws` di level kode harus `record`, `enum`, `union`, atau `class` (E307).
    pub(crate) fn code_throws(&mut self, scope: usize, t: &TypeExpr) -> Option<TypeRef> {
        let r = self.ty(Some(scope), t)?;
        let ok = match self.through_aliases(&r, 0) {
            Some(TypeRef::Ref(p)) => self.tree.symbols.software_id(&p).is_some_and(|i| {
                matches!(
                    self.tree.symbols.kind(i),
                    Kind::Record | Kind::Enum | Kind::Union | Kind::Class
                )
            }),
            None => true,
            _ => false,
        };
        if !ok {
            err(
                self.diags,
                "E307",
                t.span(),
                tr(
                    "a `throws` type must be a `record`, `enum`, `union`, or `class`",
                    "tipe `throws` harus `record`, `enum`, `union`, atau `class`",
                ),
            );
            return None;
        }
        Some(r)
    }
}
