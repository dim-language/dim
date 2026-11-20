use std::collections::HashSet;
use std::fmt;

use super::Analyzer;
use crate::ast::{Attribute, Stmt, Value};
use crate::vocab;

impl<'a> Analyzer<'a, '_> {
    pub(super) fn check_unset_placement(&mut self, stmts: &[Stmt], in_extend: bool) {
        for stmt in stmts {
            match stmt {
                Stmt::Unset(a) if !self.amends => {
                    self.error("E045", a.span, "`unset` hanya boleh di file yang diawali `amends`")
                }
                Stmt::Unset(a) if !in_extend => {
                    self.error("E047", a.span, "`unset` harus ditulis langsung di dalam blok `extend`")
                }
                Stmt::Extend(e) => self.check_unset_placement(&e.body, true),
                Stmt::Element(e) => self.check_unset_placement(&e.body, false),
                Stmt::Relation(r) => self.check_unset_placement(&r.body, false),
                Stmt::Flow(f) => self.check_unset_placement(&f.body, false),
                _ => {}
            }
        }
    }

    pub(super) fn unset(&mut self, index: usize, a: &'a Attribute, block_seen: &mut HashSet<String>) {
        let key = a.key.name.as_str();
        if !vocab::attributes().contains(&key) {
            return self.error("E030", a.key.span, format!("atribut `{key}` tidak dikenal"));
        }
        let selection = if a.values.is_empty() {
            None
        } else {
            let selection = match (key, a.values.as_slice()) {
                ("param" | "rate", [Value::Ident(_)])
                | ("query" | "header" | "cookie" | "throws", [Value::Str(_)])
                | ("throws", [Value::Int(_)])
                | ("sets", [Value::Ident(_), Value::Str(_)]) => repeat_key(key, &a.values),
                _ => None,
            };
            let Some(selection) = selection else {
                return self.error(
                    "E032",
                    a.span,
                    format!("kunci `unset {key}` tidak sesuai dengan atributnya"),
                );
            };
            Some(selection)
        };

        let node = &mut self.nodes[index];
        let mut position = 0;
        let mut removed = Vec::new();
        node.attrs.retain(|old| {
            if old.key.name != key {
                return true;
            }
            let matches = selection
                .as_ref()
                .is_none_or(|s| repeat_key(key, &old.values).as_ref() == Some(s));
            if matches {
                removed.push(position);
            }
            position += 1;
            !matches
        });
        if removed.is_empty() {
            let name = match selection {
                Some(s) => format!("`{key}` dengan kunci `{s}`"),
                None => format!("`{key}`"),
            };
            let msg = format!("`{}` tidak punya atribut {name} yang bisa dihapus", node.path);
            return self.error("E047", a.span, msg);
        }

        block_seen.remove(key);
        match key {
            "description" => node.description = None,
            "tech" => node.tech = None,
            "tags" => node.tags.clear(),
            "shape" => node.shape = "box".to_string(),
            "external" => node.external = false,
            "ui" => node.ui = false,
            "source" => node.source = None,
            "form" => node.code.form = None,
            "visibility" => node.code.visibility = None,
            "static" => node.code.is_static = false,
            "abstract" => node.code.is_abstract = false,
            "async" => node.code.is_async = false,
            "type" => node.code.ty = None,
            "param" => remove_entries(&mut node.code.params, &removed),
            "returns" => node.code.returns = None,
            "throws" => remove_entries(&mut node.code.throws, &removed),
            _ => node.http.unset(key, &removed),
        }
        if key == "throws" {
            self.record_element_literal(index, a);
        }
    }
}

pub(super) fn remove_entries<T>(items: &mut Vec<T>, indices: &[usize]) {
    for &i in indices.iter().rev() {
        items.remove(i);
    }
}

pub(super) enum RepeatKey<'a> {
    Name(&'a str),
    Header(&'a str),
    Status(u32),
    Set(&'a str, &'a str),
}

impl PartialEq for RepeatKey<'_> {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Name(a), Self::Name(b)) => a == b,
            (Self::Header(a), Self::Header(b)) => a.eq_ignore_ascii_case(b),
            (Self::Status(a), Self::Status(b)) => a == b,
            (Self::Set(ak, an), Self::Set(bk, bn)) => ak == bk && an == bn,
            _ => false,
        }
    }
}

impl fmt::Display for RepeatKey<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Name(name) | Self::Header(name) => f.write_str(name),
            Self::Status(status) => status.fmt(f),
            Self::Set(kind, name) => write!(f, "{kind} {name}"),
        }
    }
}

pub(super) fn repeat_key<'a>(key: &str, values: &'a [Value]) -> Option<RepeatKey<'a>> {
    Some(match (key, values) {
        ("param" | "rate", [Value::Ident(name), ..]) => RepeatKey::Name(&name.name),
        ("query" | "cookie" | "throws", [Value::Str(name), ..]) => RepeatKey::Name(&name.value),
        ("header", [Value::Str(name), ..]) => RepeatKey::Header(&name.value),
        ("throws", [Value::Int(status), ..]) => RepeatKey::Status(status.value),
        ("sets", [Value::Ident(kind), Value::Str(name), ..]) if matches!(kind.name.as_str(), "cookie" | "header") => {
            RepeatKey::Set(&kind.name, &name.value)
        }
        _ => return None,
    })
}
