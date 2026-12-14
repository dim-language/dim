//! Pohon deklarasi dan indeks nama. Urutan keluaran selalu mengikuti pohon.
use super::scope::Scope;
use crate::ast::{Ident, Kind, Member, Path, Prop, Text};
use crate::diag::Span;
use std::collections::HashMap;

/// Satu elemen: software, level kode, atau deployment.
pub(crate) struct Node {
    pub kind: Kind,
    pub id: Ident,
    pub name: Option<Text>,
    pub parent: Option<usize>,
    pub children: Vec<usize>,
    /// Path penuh. Untuk deployment, diawali id environment.
    pub path: String,
    pub span: Span,
    pub props: Vec<PropEntry>,
    pub members: Vec<Member>,
    /// Container yang di-`deploy`.
    pub deploy: Option<Path>,
    /// `omit` di environment.
    pub omits: Vec<Omit>,
    /// Bagian hierarki deployment.
    pub env: bool,
    /// Urutan `remove` yang menghapus elemen ini.
    pub removed: Option<u64>,
    pub seq: u64,
}

pub(crate) struct PropEntry {
    pub prop: Prop,
    /// Blok tempat properti ditulis, untuk membedakan E206 dari E605.
    pub block: u32,
}

pub(crate) struct Omit {
    pub path: Path,
    pub seq: u64,
    pub span: Span,
}

// Hanya deklarasi terakhir yang bisa aktif. Kalau semuanya dihapus, resolusi
// tetap memakai deklarasi pertama untuk diagnostik dan urutan `remove`.
struct Declarations {
    first: usize,
    latest: usize,
}

#[derive(Default)]
pub(crate) struct SymbolTable {
    pub nodes: Vec<Node>,
    children_by_name: HashMap<Scope, HashMap<String, Declarations>>,
    /// Elemen tingkat atas (person, system).
    pub roots: Vec<usize>,
    pub envs: Vec<usize>,
    by_path: HashMap<String, usize>,
}

impl SymbolTable {
    pub(crate) fn software_id(&self, path: &str) -> Option<usize> {
        self.by_path.get(path).copied()
    }

    pub(crate) fn index_software(&mut self) {
        for i in 0..self.nodes.len() {
            if self.live(i) && !self.nodes[i].env {
                self.by_path.insert(self.nodes[i].path.clone(), i);
            }
        }
    }

    pub(crate) fn insert(
        &mut self,
        seq: u64,
        kind: Kind,
        id: &Ident,
        name: Option<Text>,
        parent: Option<usize>,
        span: Span,
    ) -> usize {
        let env = kind == Kind::Environment || parent.is_some_and(|p| self.nodes[p].env);
        let path = match parent {
            Some(p) => format!("{}.{}", self.nodes[p].path, id.name),
            None => id.name.clone(),
        };
        let idx = self.nodes.len();
        self.nodes.push(Node {
            kind,
            id: id.clone(),
            name,
            parent,
            children: Vec::new(),
            path,
            span,
            props: Vec::new(),
            members: Vec::new(),
            deploy: None,
            omits: Vec::new(),
            env,
            removed: None,
            seq,
        });
        self.children_by_name
            .entry(Scope::new(parent, env))
            .or_default()
            .entry(id.name.clone())
            .and_modify(|decl| decl.latest = idx)
            .or_insert(Declarations {
                first: idx,
                latest: idx,
            });
        match parent {
            Some(p) => self.nodes[p].children.push(idx),
            None if kind == Kind::Environment => self.envs.push(idx),
            None => self.roots.push(idx),
        }
        idx
    }

    /// Anak yang tidak dihapus dengan id tertentu.
    pub(crate) fn live_child(&self, parent: Option<usize>, env: bool, name: &str) -> Option<usize> {
        self.child_any(parent, env, name).filter(|&i| self.live(i))
    }

    /// Anak dengan id tertentu; yang tidak dihapus didahulukan.
    pub(super) fn child_any(&self, parent: Option<usize>, env: bool, name: &str) -> Option<usize> {
        let decl = self.children_by_name.get(&Scope::new(parent, env))?.get(name)?;
        Some(if self.live(decl.latest) {
            decl.latest
        } else {
            decl.first
        })
    }

    pub(crate) fn live(&self, idx: usize) -> bool {
        self.nodes[idx].removed.is_none()
    }

    pub(crate) fn kind(&self, idx: usize) -> Kind {
        self.nodes[idx].kind
    }

    /// Leluhur-atau-diri pertama dengan kind tertentu.
    pub(crate) fn ancestor_or_self(&self, idx: usize, kind: Kind) -> Option<usize> {
        let mut cur = Some(idx);
        while let Some(i) = cur {
            if self.nodes[i].kind == kind {
                return Some(i);
            }
            cur = self.nodes[i].parent;
        }
        None
    }

    pub(crate) fn is_ancestor(&self, anc: usize, idx: usize) -> bool {
        let mut cur = self.nodes[idx].parent;
        while let Some(i) = cur {
            if i == anc {
                return true;
            }
            cur = self.nodes[i].parent;
        }
        false
    }

    /// Semua keturunan yang tidak dihapus, pre-order.
    pub(crate) fn descendants(&self, idx: usize) -> Vec<usize> {
        let mut out = Vec::new();
        let mut stack: Vec<usize> = self.nodes[idx].children.iter().rev().copied().collect();
        while let Some(i) = stack.pop() {
            if !self.live(i) {
                continue;
            }
            out.push(i);
            stack.extend(self.nodes[i].children.iter().rev());
        }
        out
    }

    /// Semua elemen software yang tidak dihapus, pre-order (urutan output, SPEC §16.1).
    pub(crate) fn software_order(&self) -> Vec<usize> {
        let mut out = Vec::new();
        for &r in &self.roots {
            if self.live(r) {
                out.push(r);
                out.extend(self.descendants(r));
            }
        }
        out
    }

    pub(crate) fn prop(&self, idx: usize, key: &str) -> Option<&Prop> {
        self.nodes[idx]
            .props
            .iter()
            .map(|p| &p.prop)
            .find(|p| p.key.name == key)
    }

    pub(crate) fn mark_removed(&mut self, idx: usize, seq: u64) {
        let mut stack = vec![idx];
        while let Some(i) = stack.pop() {
            if self.nodes[i].removed.is_none() {
                self.nodes[i].removed = Some(seq);
            }
            stack.extend(self.nodes[i].children.iter().copied());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn root_namespaces_and_replacements_are_independent() {
        let mut symbols = SymbolTable::default();
        let span = Span::default();
        let id = Ident {
            name: "shop".into(),
            span,
        };
        let first = symbols.insert(1, Kind::System, &id, None, None, span);
        let env = symbols.insert(2, Kind::Environment, &id, None, None, span);
        symbols.mark_removed(first, 3);
        let replacement = symbols.insert(4, Kind::System, &id, None, None, span);
        symbols.index_software();

        assert_eq!(symbols.live_child(None, true, "shop"), Some(env));
        assert_eq!(symbols.live_child(None, false, "shop"), Some(replacement));
        assert_eq!(symbols.software_id("shop"), Some(replacement));
        assert_eq!(symbols.software_order(), [replacement]);
    }
}
