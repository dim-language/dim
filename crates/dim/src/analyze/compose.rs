//! `extend` dan `remove` (SPEC §11.2, §11.3), serta aturan "ditulis sebelum `remove`".

use super::Analyzer;
use crate::ast::{Extend, Remove};

impl<'a> Analyzer<'a, '_> {
    /// `extend <path> { … }` (SPEC §11.2): isi blok diperlakukan seperti isi deklarasi aslinya.
    pub(super) fn extend(&mut self, x: &'a Extend, scope: Option<usize>) {
        let Some(target) = self.resolve(&x.target, scope) else {
            return;
        };
        if self.nodes[target].removed.is_some() {
            let path = self.nodes[target].path.clone();
            return self.error("E020", x.target.span, format!("`{path}` sudah dihapus dengan `remove`"));
        }
        self.walk(&x.body, Some(target), true);
    }

    /// `remove <path>` (SPEC §11.3). Nama satu segmen bisa berarti elemen top-level,
    /// id relasi, atau id flow; kalau lebih dari satu cocok, penulis harus memperjelas.
    pub(super) fn remove(&mut self, x: &Remove) {
        if !self.check_this(&x.target, None) {
            return;
        }
        if !self.amends {
            return self.error(
                "E045",
                x.span,
                "`remove` hanya boleh di file yang diawali `amends`; file biasa hanya menambah",
            );
        }
        let target = &x.target;
        let name = target.segments[0].name.as_str();
        let single = !target.absolute && target.segments.len() == 1;
        let rel = single
            && self
                .rels
                .iter()
                .any(|e| e.rel.id.as_ref().is_some_and(|i| i.name == name) && !self.id_removed(name, e.seq));
        let flow = single
            && self
                .flows
                .iter()
                .any(|f| f.flow.id.name == name && !self.id_removed(name, f.seq));
        let elem = self.lookup(target, None);
        let elem_live = elem
            .as_ref()
            .ok()
            .filter(|f| self.nodes[f.node].removed.is_none())
            .map(|f| f.node);

        match (elem_live, rel || flow) {
            (Some(_), true) => self.error(
                "E046",
                target.span,
                format!(
                    "`{name}` bisa berarti elemen top-level atau id relasi/flow; untuk elemen tulis `remove ::{name}`"
                ),
            ),
            (Some(node), false) => {
                for i in 0..self.nodes.len() {
                    if self.nodes[i].removed.is_none() && (i == node || self.is_ancestor(node, i)) {
                        self.nodes[i].removed = Some(self.seq);
                    }
                }
            }
            (None, true) => {
                self.removed_ids.insert(name.to_string(), self.seq);
            }
            (None, false) => {
                let msg = match elem {
                    Err((_, msg)) if !single => msg,
                    _ => format!(
                        "tidak ada elemen, relasi, atau flow bernama `{}` yang bisa dihapus",
                        target.display()
                    ),
                };
                self.error("E020", target.span, msg);
            }
        }
    }

    /// Nomor urut `remove` yang mengenai elemen `node` dari sudut pandang statement `seq`.
    /// Elemen yang dihapus lalu dideklarasikan ulang dianggap tetap terhapus bagi statement
    /// yang ditulis sebelum `remove`, karena statement itu merujuk elemen lamanya.
    pub(super) fn removed_since(&self, node: usize, seq: usize) -> Option<usize> {
        if let Some(r) = self.nodes[node].removed {
            return Some(r);
        }
        let path = &self.nodes[node].path;
        self.nodes
            .iter()
            .filter(|n| n.path == *path)
            .filter_map(|n| n.removed)
            .find(|&r| r > seq)
    }

    /// Id relasi/flow `name` yang ditulis di statement `seq` sudah dihapus oleh `remove` sesudahnya.
    pub(super) fn id_removed(&self, name: &str, seq: usize) -> bool {
        self.removed_ids.get(name).is_some_and(|&r| r > seq)
    }
}
