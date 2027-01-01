//! Posisi deklarasi pada model keluaran (SPEC §16.7).
use crate::compiler::lowering::{config::Project, flow::FlowDecl, relation::Rel};
use crate::diag::SourceFile;
use crate::model::{Spans, span_out};
use crate::resolution::SymbolTable;

pub(super) fn spans(
    files: &[SourceFile],
    project: &Project,
    symbols: &SymbolTable,
    order: &[usize],
    rels: &[Rel],
    flows: &[FlowDecl],
) -> Spans {
    let mut s = Spans::default();
    for &i in order {
        s.elements
            .insert(symbols.nodes[i].path.clone(), span_out(files, symbols.nodes[i].span));
    }
    for r in rels.iter().filter(|r| !r.removed) {
        s.relations.insert(r.id.name.clone(), span_out(files, r.span));
    }
    for f in flows.iter().filter(|f| !f.removed) {
        s.flows.insert(f.id.name.clone(), span_out(files, f.span));
    }
    for &e in symbols.envs.iter().filter(|&&e| symbols.live(e)) {
        s.environments
            .insert(symbols.nodes[e].path.clone(), span_out(files, symbols.nodes[e].span));
        for d in symbols.descendants(e) {
            s.environments
                .insert(symbols.nodes[d].path.clone(), span_out(files, symbols.nodes[d].span));
        }
    }
    for (k, span) in &project.spans {
        s.config.insert(k.clone(), span_out(files, *span));
    }
    s
}
