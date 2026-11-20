//! Pass 1: deklarasi elemen dan atribut elemen (SPEC §5, §6.1).

use std::collections::{HashMap, HashSet};

use super::unset::repeat_key;
use super::{Analyzer, FlowEntry, HttpAttrs, KNOWN_SHAPES, NodeData, RelEntry};
use crate::ast::{Attribute, Element, Kind, Stmt};
use crate::code::{self, CodeDetail};
use crate::http;
use crate::vocab;

impl<'a> Analyzer<'a, '_> {
    /// Membaca satu blok. Atribut yang sama dua kali di blok yang sama adalah E033.
    pub(super) fn walk(&mut self, stmts: &'a [Stmt], parent: Option<usize>, in_extend: bool) {
        let mut block_seen = HashSet::new();
        for stmt in stmts {
            self.seq += 1;
            let seq = self.seq;
            match stmt {
                Stmt::Element(e) => self.element(e, parent),
                Stmt::Relation(rel) => {
                    for stmt in &rel.body {
                        if let Stmt::Attribute(a) = stmt
                            && a.key.name == "data"
                        {
                            self.record_data_literals(a);
                        }
                    }
                    self.rels.push(RelEntry {
                        rel,
                        scope: parent,
                        seq,
                    });
                }
                Stmt::Attribute(a) => match parent {
                    Some(p) => self.element_attr(p, a, &mut block_seen),
                    None => self.error("E034", a.span, "atribut tidak boleh ditulis di top-level"),
                },
                Stmt::Extend(x) => self.extend(x, parent),
                Stmt::Unset(a) if in_extend && self.amends => {
                    self.unset(parent.expect("extend has a target node"), a, &mut block_seen);
                }
                Stmt::Unset(_) | Stmt::Version(_) => {}
                Stmt::Import(_) | Stmt::Amends(_) | Stmt::Remove(_) | Stmt::Flow(_) if parent.is_some() => {
                    let what = match stmt {
                        Stmt::Import(_) => "import",
                        Stmt::Amends(_) => "amends",
                        Stmt::Remove(_) => "remove",
                        _ => "flow",
                    };
                    self.error(
                        "E042",
                        stmt.span(),
                        format!("`{what}` hanya boleh ditulis di top-level"),
                    );
                }
                // Sudah ditangani saat memuat file (load.rs).
                Stmt::Import(_) | Stmt::Amends(_) => {}
                Stmt::Remove(x) => self.remove(x),
                Stmt::Flow(flow) => self.flows.push(FlowEntry { flow, seq }),
            }
        }
    }

    pub(super) fn element(&mut self, e: &'a Element, parent: Option<usize>) {
        let parent_kind = parent.map(|p| self.nodes[p].kind);
        if let Some(msg) = nesting_error(e.kind, parent_kind) {
            self.error("E010", e.id.span, msg);
        }

        if let Some(&existing) = self.children_of(parent).get(&e.id.name)
            && self.nodes[existing].removed.is_none()
        {
            let path = self.nodes[existing].path.clone();
            self.error(
                "E011",
                e.id.span,
                format!(
                    "id `{}` sudah dipakai oleh `{path}`; untuk menambah isinya, tulis `extend {path} {{ … }}`",
                    e.id.name
                ),
            );
            return;
        }

        let path = match parent {
            Some(p) => format!("{}.{}", self.nodes[p].path, e.id.name),
            None => e.id.name.clone(),
        };
        let idx = self.nodes.len();
        self.nodes.push(NodeData {
            path,
            kind: e.kind,
            name: e.name.as_ref().map_or_else(|| e.id.name.clone(), |n| n.value.clone()),
            parent,
            children: HashMap::new(),
            attrs: Vec::new(),
            description: None,
            tech: None,
            shape: "box".to_string(),
            tags: Vec::new(),
            external: false,
            ui: false,
            source: None,
            code: CodeDetail::default(),
            http: HttpAttrs::default(),
            span: e.span,
            id_span: e.id.span,
            removed: None,
        });
        match parent {
            Some(p) => self.nodes[p].children.insert(e.id.name.clone(), idx),
            None => self.roots.insert(e.id.name.clone(), idx),
        };

        self.walk(&e.body, Some(idx), false);
    }

    pub(super) fn element_attr(&mut self, node: usize, a: &'a Attribute, block_seen: &mut HashSet<String>) {
        let key = a.key.name.as_str();
        let kind = self.nodes[node].kind;
        if kind == Kind::Code {
            self.record_element_literal(node, a);
        }
        match key {
            k if vocab::ELEMENT_ATTRS.contains(&k) => {}
            k if http::ENDPOINT_ATTRS.contains(&k) => {
                if kind != Kind::Code {
                    return self.error(
                        "E031",
                        a.key.span,
                        format!(
                            "atribut `{key}` hanya berlaku untuk endpoint (`code` dengan `form endpoint`), bukan `{}`",
                            kind.as_str()
                        ),
                    );
                }
                return self.http_attr(node, a, block_seen);
            }
            k if http::SCOPE_ATTRS.contains(&k) => {
                if !matches!(kind, Kind::Container | Kind::Component | Kind::Code) {
                    return self.error(
                        "E031",
                        a.key.span,
                        format!(
                            "atribut `{key}` berlaku untuk `container`, `component`, dan `code`, bukan `{}`",
                            kind.as_str()
                        ),
                    );
                }
                return self.http_attr(node, a, block_seen);
            }
            k if code::CODE_ATTRS.contains(&k) => {
                if kind != Kind::Code {
                    return self.error(
                        "E031",
                        a.key.span,
                        format!("atribut `{key}` hanya berlaku untuk `code`, bukan `{}`", kind.as_str()),
                    );
                }
                return self.code_attr(node, a, block_seen);
            }
            "op" | "data" => {
                return self.error(
                    "E031",
                    a.key.span,
                    format!("atribut `{key}` hanya berlaku untuk relasi"),
                );
            }
            _ => return self.error("E030", a.key.span, format!("atribut `{key}` tidak dikenal")),
        }
        if !self.first_write(node, a, block_seen) {
            return;
        }
        match key {
            "description" => {
                if let Some(v) = self.one_string(a) {
                    self.nodes[node].description = Some(v);
                }
            }
            "tech" => {
                if kind == Kind::Person {
                    return self.error("E031", a.key.span, "atribut `tech` tidak berlaku untuk `person`");
                }
                if let Some(v) = self.one_string(a) {
                    self.nodes[node].tech = Some(v);
                }
            }
            "tags" => {
                if let Some(v) = self.strings(a) {
                    self.nodes[node].tags = v;
                }
            }
            "shape" => {
                if let Some(v) = self.one_ident(a) {
                    if KNOWN_SHAPES.contains(&v.name.as_str()) {
                        self.nodes[node].shape = v.name;
                    } else {
                        self.nodes[node].shape = "box".to_string();
                        self.warning(
                            "W001",
                            v.span,
                            format!(
                                "shape `{}` tidak dikenal, dipakai `box` (dikenal: {})",
                                v.name,
                                KNOWN_SHAPES.join(", ")
                            ),
                        );
                    }
                }
            }
            "external" => {
                if self.flag(a) {
                    self.nodes[node].external = true;
                }
            }
            "ui" => {
                if !matches!(kind, Kind::Container | Kind::Component) {
                    return self.error(
                        "E031",
                        a.key.span,
                        format!(
                            "atribut `ui` hanya berlaku untuk `container` dan `component`, bukan `{}`",
                            kind.as_str()
                        ),
                    );
                }
                if self.flag(a) {
                    self.nodes[node].ui = true;
                }
            }
            "source" => {
                if kind == Kind::Person {
                    return self.error("E031", a.key.span, "atribut `source` tidak berlaku untuk `person`");
                }
                self.nodes[node].source = self.source_attr(a);
            }
            _ => unreachable!(),
        }
    }

    /// Atribut non-repeatable: E033 kalau dua kali di blok yang sama, E044 kalau sudah diisi
    /// blok lain (deklarasi asli atau `extend` sebelumnya) dan file ini bukan `amends`.
    pub(super) fn first_write(&mut self, node: usize, a: &'a Attribute, block_seen: &mut HashSet<String>) -> bool {
        let key = a.key.name.as_str();
        if !block_seen.insert(key.to_string()) {
            self.error("E033", a.key.span, format!("atribut `{key}` ditulis lebih dari sekali"));
            return false;
        }
        let attrs = &mut self.nodes[node].attrs;
        if let Some(old) = attrs.iter_mut().find(|old| old.key.name == key) {
            if self.amends {
                *old = a;
                return true;
            }
            let path = self.nodes[node].path.clone();
            self.error(
                "E044",
                a.key.span,
                format!(
                    "`{path}` sudah punya `{key}`; `extend` hanya boleh mengisi atribut yang belum ada (untuk menimpa, pakai file `amends`)"
                ),
            );
            return false;
        }
        attrs.push(a);
        true
    }

    pub(super) fn repeat_write(&mut self, node: usize, a: &'a Attribute) -> Option<RepeatWrite> {
        let key = a.key.name.as_str();
        let new = repeat_key(key, &a.values).expect("repeatable attribute key has been validated");
        let attrs = &mut self.nodes[node].attrs;
        let existing = attrs
            .iter_mut()
            .filter(|old| old.key.name == key)
            .enumerate()
            .find(|(_, old)| repeat_key(key, &old.values).is_some_and(|k| k == new));
        if let Some((i, old)) = existing {
            if self.amends {
                *old = a;
                return Some(RepeatWrite::Replace(i));
            }
            if !matches!(key, "throws" | "sets") {
                self.error("E036", a.span, format!("{key} `{new}` ditulis lebih dari sekali"));
                return None;
            }
        }
        attrs.push(a);
        Some(RepeatWrite::Append)
    }
}

pub(super) enum RepeatWrite {
    Append,
    Replace(usize),
}

impl RepeatWrite {
    pub(super) fn apply<T>(self, items: &mut Vec<T>, item: T) {
        match self {
            Self::Append => items.push(item),
            Self::Replace(i) => items[i] = item,
        }
    }
}

fn nesting_error(kind: Kind, parent: Option<Kind>) -> Option<String> {
    if kind.allowed_in(parent) {
        return None;
    }
    let allowed = kind.allowed_place();
    let here = match parent {
        None => "top-level".to_string(),
        Some(p) => format!("di dalam `{}`", p.as_str()),
    };
    Some(format!("`{}` harus berada {allowed}, bukan {here}", kind.as_str()))
}
