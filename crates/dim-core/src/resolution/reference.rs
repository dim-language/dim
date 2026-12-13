use super::SymbolTable;
use crate::diag::{self, Span};

/// Satu path elemen di sumber (ujung relasi, tipe, `extend`, `deploy`, ...) dan path penuh elemen yang
/// ditunjuknya.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reference {
    pub span: diag::Span,
    pub target: String,
}

#[derive(Default)]
pub(crate) struct References(Vec<(Span, usize)>);

impl References {
    pub(crate) fn record(&mut self, span: Span, target: usize) {
        self.0.push((span, target));
    }

    pub(crate) fn finish(self, symbols: &SymbolTable) -> Vec<Reference> {
        let mut refs: Vec<_> = self
            .0
            .into_iter()
            .map(|(span, i)| Reference {
                span,
                target: symbols.nodes[i].path.clone(),
            })
            .collect();
        refs.sort_by_key(|r| (r.span.file, r.span.start, r.span.end));
        refs.dedup();
        refs
    }
}
