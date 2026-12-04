//! Lokasi implementasi dan lokasi di berkas sumber (SPEC §6.7, §16.7).

use super::Analyzer;
use super::values::{one_int, one_text, one_word};
use crate::ast::{Prop, Stmt};
use crate::diag::Span;
use crate::i18n::tr;
use crate::literal;
use crate::model::{Spans, span_out};

pub(crate) struct SourceDecl {
    pub root: Option<String>,
    pub path: String,
    pub line: Option<u32>,
    pub span: Span,
}

impl Analyzer<'_> {
    pub(in crate::analyze) fn source(&mut self, p: &Prop) -> Option<SourceDecl> {
        let Some(block) = &p.block else {
            self.error(
                "E207",
                p.span,
                tr(
                    "write `source { root <root>; path \"<path>\"; line <n>; }`",
                    "tulis `source { root <root>; path \"<path>\"; line <n>; }`",
                ),
            );
            return None;
        };
        if !p.values.is_empty() {
            self.error(
                "E207",
                p.values[0].span(),
                tr("`source` takes only a block", "`source` hanya berisi blok"),
            );
        }
        let (mut root, mut file, mut line) = (None, None, None);
        let mut seen: Vec<&str> = Vec::new();
        for stmt in &block.stmts {
            let Stmt::Prop(q) = stmt else {
                self.error(
                    "E204",
                    stmt.span(),
                    tr(
                        "a `source` block holds only `root`, `path`, and `line`",
                        "blok `source` hanya berisi `root`, `path`, dan `line`",
                    ),
                );
                continue;
            };
            let key = q.key.name.as_str();
            if !matches!(key, "root" | "path" | "line") {
                self.error(
                    "E204",
                    q.key.span,
                    tr(
                        format!("`{key}` doesn't apply in `source`; use `root`, `path`, or `line`"),
                        format!("`{key}` tidak berlaku di `source`; pakai `root`, `path`, atau `line`"),
                    ),
                );
                continue;
            }
            if seen.contains(&key) {
                self.error(
                    "E206",
                    q.key.span,
                    tr(
                        format!("`{key}` is written more than once"),
                        format!("`{key}` ditulis lebih dari sekali"),
                    ),
                );
                continue;
            }
            seen.push(key);
            match key {
                "root" => {
                    if let Some((w, span)) = one_word(q, self.diags, "root") {
                        if self.project.has_root(w) {
                            root = Some(w.to_string());
                        } else {
                            self.error(
                                "E104",
                                span,
                                tr(
                                    format!("root `{w}` isn't declared in `dim.config`"),
                                    format!("root `{w}` tidak dideklarasikan di `dim.config`"),
                                ),
                            );
                        }
                    }
                }
                "path" => {
                    if let Some(t) = one_text(q, self.diags) {
                        file = self.checked(t, literal::file_path);
                    }
                }
                _ => {
                    if let Some((n, span)) = one_int(q, self.diags) {
                        if n == 0 {
                            self.error("E207", span, tr("`line` starts at 1", "`line` dimulai dari 1"));
                        } else {
                            line = Some(n);
                        }
                    }
                }
            }
        }
        if !seen.contains(&"path") {
            self.error(
                "E205",
                p.key.span,
                tr("`source` must have a `path`", "`source` wajib punya `path`"),
            );
        }
        Some(SourceDecl {
            root,
            path: file?,
            line,
            span: p.key.span,
        })
    }

    /// Root `source` terdekat dari leluhur-atau-diri.
    pub(crate) fn inherited_root(&self, idx: usize) -> Option<String> {
        let mut cur = Some(idx);
        while let Some(i) = cur {
            if let Some(root) = self.info[i].source.as_ref().and_then(|s| s.root.clone()) {
                return Some(root);
            }
            cur = self.nodes[i].parent;
        }
        None
    }

    pub(crate) fn spans(&self) -> Spans {
        let mut s = Spans::default();
        for i in self.software_order() {
            s.elements
                .insert(self.nodes[i].path.clone(), span_out(self.files, self.nodes[i].span));
        }
        for r in self.rels.iter().filter(|r| !r.removed) {
            s.relations.insert(r.id.name.clone(), span_out(self.files, r.span));
        }
        for f in self.flows.iter().filter(|f| !f.removed) {
            s.flows.insert(f.id.name.clone(), span_out(self.files, f.span));
        }
        for &e in self.envs.iter().filter(|&&e| self.live(e)) {
            s.environments
                .insert(self.nodes[e].path.clone(), span_out(self.files, self.nodes[e].span));
            for d in self.descendants(e) {
                s.environments
                    .insert(self.nodes[d].path.clone(), span_out(self.files, self.nodes[d].span));
            }
        }
        for (k, span) in &self.project.spans {
            s.config.insert(k.clone(), span_out(self.files, *span));
        }
        s
    }
}
