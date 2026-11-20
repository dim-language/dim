//! Resolusi path (SPEC §7).

use super::{Analyzer, Found};
use crate::ast::{Ident, Path};
use crate::diag::Span;

impl Analyzer<'_, '_> {
    pub(super) fn resolve(&mut self, path: &Path, scope: Option<usize>) -> Option<usize> {
        if !self.check_this(path, scope) {
            return None;
        }
        match self.lookup(path, scope) {
            Ok(found) => {
                if !path.absolute {
                    self.check_shadowing(&path.segments[0], found.found_in, found.first);
                }
                Some(found.node)
            }
            Err((span, msg)) => {
                self.error("E020", span, msg);
                None
            }
        }
    }

    pub(super) fn check_this(&mut self, path: &Path, scope: Option<usize>) -> bool {
        for (i, segment) in path.segments.iter().enumerate() {
            if segment.name != "this" {
                continue;
            }
            if path.absolute || i != 0 {
                self.error("E024", segment.span, "`this` hanya boleh di awal path tanpa `::`");
                return false;
            }
            if scope.is_none() {
                self.error(
                    "E024",
                    segment.span,
                    "`this` hanya boleh dipakai di dalam blok elemen atau `extend`",
                );
                return false;
            }
        }
        true
    }

    /// Cari elemen tanpa mencatat diagnostik. Elemen yang sudah dihapus tetap ditemukan;
    /// pemanggil yang memutuskan apa artinya.
    pub(super) fn lookup(&self, path: &Path, scope: Option<usize>) -> Result<Found, (Span, String)> {
        let first = &path.segments[0];
        let start = if path.starts_with_this() {
            scope.map(|n| (n, None))
        } else if path.absolute {
            self.roots.get(&first.name).map(|&n| (n, None))
        } else {
            let mut s = scope;
            loop {
                if let Some(&n) = self.children_of(s).get(&first.name) {
                    break Some((n, s));
                }
                match s {
                    Some(n) => s = self.nodes[n].parent,
                    None => break None,
                }
            }
        };
        let Some((first_node, found_in)) = start else {
            let msg = if path.absolute {
                format!("tidak ada elemen top-level bernama `{}`", first.name)
            } else {
                format!("`{}` tidak ditemukan di scope ini maupun scope di atasnya", first.name)
            };
            return Err((first.span, msg));
        };
        let mut cur = first_node;
        for seg in &path.segments[1..] {
            match self.nodes[cur].children.get(&seg.name) {
                Some(&next) => cur = next,
                None => {
                    let msg = format!("`{}` tidak punya anak bernama `{}`", self.nodes[cur].path, seg.name);
                    return Err((seg.span, msg));
                }
            }
        }
        Ok(Found {
            node: cur,
            first: first_node,
            found_in,
        })
    }

    /// W011: nama yang ditemukan di scope dalam menutupi nama yang sama di scope luar.
    pub(super) fn check_shadowing(&mut self, first: &Ident, found_in: Option<usize>, found: usize) {
        let Some(mut s) = found_in else { return };
        loop {
            let outer = self.nodes[s].parent;
            if let Some(&shadowed) = self.children_of(outer).get(&first.name) {
                let msg = format!(
                    "`{}` di sini merujuk ke `{}` dan menutupi `{}`; pakai `::{}` kalau maksudnya yang itu",
                    first.name, self.nodes[found].path, self.nodes[shadowed].path, self.nodes[shadowed].path
                );
                self.warning("W011", first.span, msg);
                return;
            }
            match outer {
                Some(o) => s = o,
                None => return,
            }
        }
    }
}
