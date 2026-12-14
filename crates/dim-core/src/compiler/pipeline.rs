//! Urutan kompilasi mengikuti SPEC §5–§15. Model hanya diterbitkan jika semua tahap berhasil.
use super::{
    Output,
    loader::{self, Loader, MemLoader, Project as Loaded},
};
use crate::domain::{
    composition::Composer,
    config::{self, Project},
    deployment::DeploymentRules,
    element::{self, ElementReader, ElementTree},
    endpoint,
    flow::FlowRules,
    relation::{self, RelationRules},
    types::{self, TypeResolver},
};
use crate::{
    Reference,
    diag::{Diagnostic, SourceFile},
    model::Model,
    resolution::References,
};

/// Compile satu file tanpa akses ke file lain. Karena `dim.config` tidak bisa dibaca, hasilnya selalu E101;
/// pakai [`compile_with`] untuk proyek sungguhan.
pub fn compile(name: &str, text: &str) -> Output {
    compile_with(name, text, &MemLoader::default())
}

/// Compile proyek dengan file utama `name`. `dim.config` di folder file utama, dan file yang di-`import` atau
/// di-`amends`, dibaca lewat `loader` (path relatif terhadap folder file utama).
pub fn compile_with(name: &str, text: &str, loader: &dyn Loader) -> Output {
    let mut files = vec![SourceFile::new(name, text)];
    let mut diagnostics = Vec::new();
    let project = loader::load_project(&mut files, loader, &mut diagnostics);
    let (model, references) = analyze(&project, &files, &mut diagnostics);
    diagnostics.sort_by_key(|d| (d.span.file, d.span.start));
    Output {
        model,
        diagnostics,
        files,
        references,
    }
}

/// Bangun model dari proyek yang sudah dimuat. `None` kalau ada error.
/// Model (kalau tidak ada error) dan semua path elemen yang ditulis di sumber beserta tujuannya.
pub fn analyze(loaded: &Loaded, files: &[SourceFile], diags: &mut Vec<Diagnostic>) -> (Option<Model>, Vec<Reference>) {
    let project = match &loaded.config {
        Some(unit) => config::read(&unit.stmts, diags),
        None => Project::default(),
    };
    let mut refs = References::default();
    let mut composer = Composer::new(&mut refs, diags);
    for unit in &loaded.units {
        composer.apply(&unit.stmts, unit.amends);
    }
    let Composer {
        mut symbols,
        mut rels,
        flows,
        architecture,
        mut removed_rels,
        ..
    } = composer;
    symbols.index_software();

    let info = ElementReader {
        symbols: &symbols,
        project: &project,
        files,
        diags,
    }
    .read();
    let tree = ElementTree {
        symbols: &symbols,
        info: &info,
    };
    let order = symbols.software_order();
    tree.check_tree(&order, diags);
    let checked = RelationRules {
        tree,
        project: &project,
        rels: &mut rels,
        removed_rels: &mut removed_rels,
        refs: &mut refs,
        diags,
    }
    .check_relations();

    let mut types = TypeResolver::new(tree, &mut refs, diags);
    let elements = element::build(&mut types, &order);
    let endpoints = endpoint::index_endpoints(&elements);
    endpoint::check_endpoint_contracts(&symbols, types.diags, &order, &endpoints);
    types::check_recursion(&symbols, types.diags, &elements);
    let relations = relation::build(&mut types, &rels, &checked, &endpoints);

    let built_flows = if flows.is_empty() {
        Vec::new()
    } else {
        FlowRules {
            project: &project,
            active_rels: rels.iter().filter(|r| !r.removed).map(|r| r.id.name.as_str()).collect(),
            removed_rels: &removed_rels,
            diags,
        }
        .build_flows(&flows)
    };
    let environments = DeploymentRules {
        tree,
        rels: &rels,
        refs: &mut refs,
        diags,
    }
    .build_environments(&checked);

    let model = if diags.iter().any(Diagnostic::is_error) {
        None
    } else {
        let spans = super::spans::spans(files, &project, &symbols, &order, &rels, &flows);
        let mut model = Model {
            version: crate::model::VERSION.to_string(),
            config: project.config,
            architecture: Default::default(),
            elements,
            relations,
            flows: built_flows,
            environments,
            spans: Some(spans),
        };
        crate::domain::architecture::apply(&mut model, &architecture, &symbols, &mut refs, diags);
        (!diags.iter().any(Diagnostic::is_error)).then_some(model)
    };
    (model, refs.finish(&symbols))
}
