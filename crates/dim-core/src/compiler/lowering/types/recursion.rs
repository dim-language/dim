use crate::compiler::lowering::values::err;
use crate::diag::Diagnostic;
use crate::i18n::tr;
use crate::model::{CodeForm, Element, TypeRef};
use crate::resolution::SymbolTable;
use std::collections::{HashMap, HashSet};

/// E309 (record yang merujuk dirinya tanpa `[]`, `?`, atau `map`) dan E310 (alias yang merujuk dirinya).
pub(crate) fn check_recursion(symbols: &SymbolTable, diags: &mut Vec<Diagnostic>, elements: &[Element]) {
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
        if cyclic && let Some(i) = symbols.software_id(name) {
            let span = symbols.nodes[i].id.span;
            err(
                diags,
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
            if cyclic && let Some(i) = symbols.software_id(r) {
                let span = symbols.nodes[i].id.span;
                let msg = tr(
                    format!(
                        "field `{field}` makes `{r}` refer to itself without `[]`, `?`, or `map`, so its value never ends"
                    ),
                    format!(
                        "field `{field}` membuat `{r}` merujuk dirinya tanpa `[]`, `?`, atau `map`, jadi nilainya tidak pernah selesai"
                    ),
                );
                err(diags, "E309", span, msg);
                break;
            }
        }
    }
}
