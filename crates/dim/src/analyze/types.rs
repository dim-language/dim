//! Resolusi tipe, alias, dan validasi rekursi (SPEC §8).

use std::collections::{HashMap, HashSet};

use super::Analyzer;
use crate::ast::{Kind, TypeExpr};
use crate::i18n::tr;
use crate::model::{CodeForm, Element, MapType, Primitive, TypeRef};

impl Analyzer<'_> {
    /// Resolve ekspresi tipe dari `scope`. Melaporkan E208–E210, E306, dan E308.
    pub(crate) fn ty(&mut self, scope: Option<usize>, t: &TypeExpr) -> Option<TypeRef> {
        match t {
            TypeExpr::Primitive(i) => Primitive::parse(&i.name).map(TypeRef::Primitive),
            TypeExpr::Named(p) => {
                let idx = self.resolve(scope, p)?;
                if !self.kind(idx).is_named_type() {
                    let (path, kind) = (&self.nodes[idx].path, self.kind(idx).as_str());
                    let msg = tr(
                        format!(
                            "`{path}` is a `{kind}`, not a type; types are `record`, `enum`, `union`, `alias`, `class`, or `interface`"
                        ),
                        format!(
                            "`{path}` adalah `{kind}`, bukan tipe; tipe adalah `record`, `enum`, `union`, `alias`, `class`, atau `interface`"
                        ),
                    );
                    self.error("E306", p.span, msg);
                    return None;
                }
                Some(TypeRef::Ref(self.nodes[idx].path.clone()))
            }
            TypeExpr::List(inner, _) => Some(TypeRef::List(Box::new(self.ty(scope, inner)?))),
            TypeExpr::Optional(inner, _) => Some(TypeRef::Optional(Box::new(self.ty(scope, inner)?))),
            TypeExpr::Map { key, value, .. } => {
                let k = self.ty(scope, key);
                let v = self.ty(scope, value);
                let k = k?;
                if !self.map_key_ok(&k, 0) {
                    self.error(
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

    fn node_of(&self, path: &str) -> Option<usize> {
        self.by_path.get(path).copied()
    }

    /// Tipe `alias`, di-resolve sekali (E310 untuk siklus dilaporkan terpisah).
    pub(crate) fn alias_type(&mut self, idx: usize) -> Option<TypeRef> {
        if let Some(t) = self.alias_types.get(&idx) {
            return t.clone();
        }
        if !self.alias_busy.insert(idx) {
            return None;
        }
        let expr = self.info[idx].alias_type.clone();
        let t = expr.and_then(|e| self.ty(Some(idx), &e));
        self.alias_busy.remove(&idx);
        self.alias_types.insert(idx, t.clone());
        t
    }

    /// Tipe bernama di ujung rantai `alias` langsung (tanpa `[]`, `?`, atau `map`).
    fn through_aliases(&mut self, t: &TypeRef, depth: usize) -> Option<TypeRef> {
        if depth > 32 {
            return None;
        }
        if let TypeRef::Ref(p) = t
            && let Some(i) = self.node_of(p)
            && self.kind(i) == Kind::Alias
        {
            let target = self.alias_type(i)?;
            return self.through_aliases(&target, depth + 1);
        }
        Some(t.clone())
    }

    fn map_key_ok(&mut self, t: &TypeRef, depth: usize) -> bool {
        match self.through_aliases(t, depth) {
            Some(TypeRef::Primitive(Primitive::String | Primitive::Int | Primitive::Uuid)) => true,
            Some(TypeRef::Ref(p)) => self.node_of(&p).is_some_and(|i| self.kind(i) == Kind::Enum),
            // Alias yang tidak bisa di-resolve sudah dilaporkan di tempat lain.
            None => true,
            _ => false,
        }
    }

    /// Tipe `throws` di level kode harus `record`, `enum`, `union`, atau `class` (E307).
    pub(in crate::analyze) fn code_throws(&mut self, scope: usize, t: &TypeExpr) -> Option<TypeRef> {
        let r = self.ty(Some(scope), t)?;
        let ok = match self.through_aliases(&r, 0) {
            Some(TypeRef::Ref(p)) => self
                .node_of(&p)
                .is_some_and(|i| matches!(self.kind(i), Kind::Record | Kind::Enum | Kind::Union | Kind::Class)),
            None => true,
            _ => false,
        };
        if !ok {
            self.error(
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

    /// E309 (record yang merujuk dirinya tanpa `[]`, `?`, atau `map`) dan E310 (alias yang merujuk dirinya).
    pub(in crate::analyze) fn check_recursion(&mut self, elements: &[Element]) {
        let mut aliases: HashMap<String, TypeRef> = HashMap::new();
        let mut records: HashMap<String, Vec<(String, TypeRef)>> = HashMap::new();
        for e in elements {
            if let Element::Code(c) = e {
                match &c.form {
                    CodeForm::Alias(a) => {
                        aliases.insert(c.base.id.clone(), a.ty.clone());
                    }
                    CodeForm::Record(r) => {
                        records.insert(
                            c.base.id.clone(),
                            r.fields.iter().map(|f| (f.id.clone(), f.ty.clone())).collect(),
                        );
                    }
                    _ => {}
                }
            }
        }
        // Alias: ikuti semua rujukan alias di dalam tipenya.
        for (name, ty) in &aliases {
            let mut stack: Vec<String> = ty.refs().into_iter().map(str::to_string).collect();
            let mut seen = HashSet::new();
            let mut cyclic = false;
            while let Some(r) = stack.pop() {
                if r == *name {
                    cyclic = true;
                    break;
                }
                if seen.insert(r.clone())
                    && let Some(t) = aliases.get(&r)
                {
                    stack.extend(t.refs().into_iter().map(str::to_string));
                }
            }
            if cyclic && let Some(&i) = self.by_path.get(name) {
                let span = self.nodes[i].id.span;
                self.error(
                    "E310",
                    span,
                    tr(
                        format!("alias `{name}` refers to itself"),
                        format!("alias `{name}` merujuk dirinya sendiri"),
                    ),
                );
            }
        }
        // Record: rujukan langsung (tanpa pembungkus) ke record lain, lewat alias langsung juga.
        let direct = |t: &TypeRef| -> Option<String> {
            let mut cur = t.clone();
            for _ in 0..32 {
                match cur {
                    TypeRef::Ref(p) if records.contains_key(&p) => return Some(p),
                    TypeRef::Ref(p) => cur = aliases.get(&p)?.clone(),
                    _ => return None,
                }
            }
            None
        };
        let edges: HashMap<&String, Vec<(String, String)>> = records
            .iter()
            .map(|(r, fields)| {
                (
                    r,
                    fields
                        .iter()
                        .filter_map(|(f, t)| direct(t).map(|to| (f.clone(), to)))
                        .collect(),
                )
            })
            .collect();
        let mut names: Vec<&String> = records.keys().collect();
        names.sort();
        for r in names {
            for (field, to) in &edges[r] {
                let mut stack = vec![to.clone()];
                let mut seen = HashSet::new();
                let mut cyclic = false;
                while let Some(n) = stack.pop() {
                    if n == *r {
                        cyclic = true;
                        break;
                    }
                    if seen.insert(n.clone())
                        && let Some(next) = edges.get(&n)
                    {
                        stack.extend(next.iter().map(|(_, t)| t.clone()));
                    }
                }
                if cyclic && let Some(&i) = self.by_path.get(r) {
                    let span = self.nodes[i].id.span;
                    let msg = tr(
                        format!(
                            "field `{field}` makes `{r}` refer to itself without `[]`, `?`, or `map`, so its value never ends"
                        ),
                        format!(
                            "field `{field}` membuat `{r}` merujuk dirinya tanpa `[]`, `?`, atau `map`, jadi nilainya tidak pernah selesai"
                        ),
                    );
                    self.error("E309", span, msg);
                    break;
                }
            }
        }
    }
}
