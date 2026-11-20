use std::collections::HashMap;
use std::ops::Range;

use super::{Analyzer, EdgeData};
use crate::TypeReference;
use crate::ast::{Attribute, Kind, Value};
use crate::code::{TYPE_FORMS, TypeDoc};
use crate::diag::Span;

type TypeIndex = HashMap<String, String>;

impl<'a> Analyzer<'a, '_> {
    pub(super) fn record_element_literal(&mut self, node: usize, a: &'a Attribute) {
        let i = match a.key.name.as_str() {
            "type" | "returns" | "body" | "throws" => 0,
            "param" | "query" | "header" | "cookie" => 1,
            _ => return,
        };
        if let Some(Value::Str(ty)) = a.values.get(i) {
            self.type_literals.push((Some(node), ty));
        }
    }

    pub(super) fn record_data_literals(&mut self, a: &'a Attribute) {
        for v in &a.values {
            if let Value::Str(ty) = v {
                self.type_literals.push((None, ty));
            }
        }
    }

    pub(super) fn collect_types(&mut self) -> TypeIndex {
        let mut by_name = HashMap::<String, Vec<usize>>::new();
        for (i, node) in self.nodes.iter().enumerate() {
            if node.removed.is_none()
                && node.kind == Kind::Code
                && node.code.form.as_deref().is_some_and(|f| TYPE_FORMS.contains(&f))
                && type_words(&node.name).next() == Some(0..node.name.len())
            {
                by_name.entry(node.name.clone()).or_default().push(i);
            }
        }
        let mut index = TypeIndex::new();
        for (name, matches) in by_name {
            let first = &self.nodes[matches[0]];
            if matches.len() == 1 {
                index.insert(name, first.path.clone());
                continue;
            }
            let paths = matches
                .iter()
                .map(|&i| self.nodes[i].path.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            self.error(
                "E025",
                self.nodes[matches[1]].id_span,
                format!("nama tipe `{name}` dipakai oleh {paths}; gunakan nama yang berbeda"),
            );
        }
        index
    }

    pub(super) fn resolve_types(&mut self, index: &TypeIndex, edges: &mut [EdgeData]) -> Vec<TypeReference> {
        for node in &mut self.nodes {
            let code = &mut node.code;
            code.type_refs = ids_for(index, code.ty.iter().map(String::as_str));
            for p in &mut code.params {
                p.refs = ids_for(index, [&p.ty[..]]);
            }
            for ty in code.returns.iter_mut().chain(&mut code.throws) {
                fill_type_doc(index, ty);
            }
            if let Some(http) = &mut code.http {
                for named in http.query.iter_mut().chain(&mut http.headers).chain(&mut http.cookies) {
                    named.refs = ids_for(index, [&named.ty[..]]);
                }
                if let Some(body) = &mut http.body {
                    fill_type_doc(index, body);
                }
            }
        }

        for edge in edges {
            for flow in &mut edge.data {
                flow.refs = ids_for(index, flow.payload.iter().map(String::as_str));
            }
        }

        let mut refs = Vec::new();
        for (owner, lit) in &self.type_literals {
            let span = lit.span;
            let raw = &self.files[span.file as usize].text[span.start..span.end];
            for word in literal_words(raw) {
                if let Some(target) = index.get(&raw[word.clone()]) {
                    refs.push(TypeReference {
                        target: target.clone(),
                        owner: owner.map(|i| self.nodes[i].path.clone()),
                        span: Span::new(span.file, span.start + word.start, span.start + word.end),
                    });
                }
            }
        }
        refs.sort_by_key(|r| (r.span.file, r.span.start));
        refs
    }
}

fn fill_type_doc(index: &TypeIndex, doc: &mut TypeDoc) {
    doc.refs = ids_for(index, [&doc.ty[..]]);
}

fn ids_for<'a>(index: &TypeIndex, types: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut refs = Vec::new();
    for ty in types {
        for word in type_words(ty) {
            if let Some(id) = index.get(&ty[word])
                && !refs.contains(id)
            {
                refs.push(id.clone());
            }
        }
    }
    refs
}

fn type_words(value: &str) -> impl Iterator<Item = Range<usize>> + '_ {
    let mut offset = 0;
    std::iter::from_fn(move || {
        let bytes = value.as_bytes();
        let start = offset
            + bytes[offset..]
                .iter()
                .position(|b| b.is_ascii_alphabetic() || *b == b'_')?;
        offset = start
            + bytes[start..]
                .iter()
                .take_while(|b| b.is_ascii_alphanumeric() || **b == b'_')
                .count();
        Some(start..offset)
    })
}

// All supported escapes decode to delimiters. Skip their raw bytes to keep exact source offsets,
// including in triple-quoted strings where line breaks and indentation also delimit words.
fn literal_words(raw: &str) -> impl Iterator<Item = Range<usize>> + '_ {
    let mut offset = 0;
    std::iter::from_fn(move || {
        if offset >= raw.len() {
            return None;
        }
        let start = offset;
        let end = raw[start..].find('\\').map_or(raw.len(), |i| start + i);
        offset = end + 2;
        Some(type_words(&raw[start..end]).map(move |word| start + word.start..start + word.end))
    })
    .flatten()
}
