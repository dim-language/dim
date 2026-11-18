//! Analisis semantik (SPEC §5–§8, §11, §12): membangun pohon elemen dari semua file,
//! menerapkan `extend`/`remove`, me-resolve path, dan memvalidasi relasi serta flow.
//!
//! Urutan kerja:
//! 1. [`elements`] dan [`compose`]: elemen, atribut, `extend`, `remove`, berurutan per file.
//!    Relasi dan flow hanya dikumpulkan.
//! 2. [`code_rules`]: pengecekan level kode yang butuh seluruh isi elemen.
//! 3. [`http_rules`]: pewarisan `prefix`/`auth`/`rate` ke endpoint.
//! 4. [`relations`]: resolusi dan validasi relasi, id default, isian dari kontrak endpoint.
//! 5. [`flows`]: step dicocokkan dengan id relasi.
//! 6. [`rules`]: rule divalidasi, lalu dicek terhadap model kalau tidak ada error lain.

mod code_rules;
mod compose;
mod elements;
mod flows;
mod http_rules;
mod relations;
mod resolve;
mod rules;
mod values;

use std::collections::{HashMap, HashSet};

use crate::ast::{self, Kind, Relation};
use crate::code::{CodeAttrSpans, CodeDetail};
use crate::diag::{Diagnostic, SourceFile, Span};
use crate::load::Unit;
use crate::model::{DataFlow, Dir, Edge, Flow, Model, Node, Step, VERSION, span_out};
use http_rules::HttpAttrs;

const KNOWN_SHAPES: &[&str] = &[
    "box", "person", "database", "queue", "browser", "mobile", "folder", "cylinder",
];
const INTERACTION_OPS: &[&str] = &["use", "call", "read", "write", "publish", "subscribe"];
/// Relasi struktural antar elemen kode (spesifikasi §6.2): tidak punya aliran data.
const STRUCTURAL_OPS: &[&str] = &["extends", "implements", "owns", "refers"];

/// Bangun model dari AST. Mengembalikan `None` kalau ada error (warning dan pelanggaran rule
/// tidak menggagalkan).
/// `units` sudah berurutan: file dasar dan file yang di-import sebelum file yang memakainya.
pub fn analyze(units: &[Unit], files: &[SourceFile], diags: &mut Vec<Diagnostic>) -> Option<Model> {
    let mut a = Analyzer {
        nodes: Vec::new(),
        roots: HashMap::new(),
        diags,
        seq: 0,
        amends: false,
        rels: Vec::new(),
        flows: Vec::new(),
        rules: Vec::new(),
        removed_ids: HashMap::new(),
    };
    for unit in units {
        a.amends = unit.amends;
        a.walk(&unit.stmts, None);
    }
    for idx in 0..a.nodes.len() {
        if a.nodes[idx].kind == Kind::Code && a.nodes[idx].removed.is_none() {
            a.finish_code(idx);
        }
    }
    a.resolve_endpoints();
    let edges = a.relations();
    let flows = a.flows(&edges);
    let rules = a.compile_rules();

    if a.diags.iter().any(Diagnostic::is_error) {
        return None;
    }
    // Pelanggaran rule adalah error, tapi modelnya sendiri valid, jadi output tetap dibuat.
    a.check_rules(&rules, &edges);

    let nodes = a
        .nodes
        .iter()
        .enumerate()
        .filter(|(_, n)| n.removed.is_none())
        .map(|(i, n)| Node {
            id: n.path.clone(),
            kind: n.kind.as_str(),
            name: n.name.clone(),
            parent: n.parent.map(|p| a.nodes[p].path.clone()),
            description: n.description.clone(),
            tech: n.tech.clone(),
            shape: n.shape.clone(),
            tags: n.tags.clone(),
            external: n.external,
            ui: n.ui,
            http_defaults: a.http_defaults(i),
            code: (n.kind == Kind::Code).then(|| n.code.clone()),
            span: span_out(files, n.span),
        })
        .collect();

    let edges = edges
        .into_iter()
        .map(|e| Edge {
            id: e.id,
            from: a.nodes[e.from].path.clone(),
            to: a.nodes[e.to].path.clone(),
            label: e.label,
            category: if STRUCTURAL_OPS.contains(&e.op.as_str()) {
                "structure"
            } else {
                "interaction"
            },
            op: e.op,
            data: e.data,
            tech: e.tech,
            description: e.description,
            tags: e.tags,
            span: span_out(files, e.span),
        })
        .collect();

    let flows = flows
        .into_iter()
        .map(|f| Flow {
            id: f.id,
            name: f.name,
            description: f.description,
            tags: f.tags,
            steps: f.steps,
            span: span_out(files, f.span),
        })
        .collect();

    Some(Model {
        version: VERSION,
        nodes,
        edges,
        flows,
    })
}

struct NodeData {
    path: String,
    kind: Kind,
    name: String,
    parent: Option<usize>,
    children: HashMap<String, usize>,
    seen_attrs: HashSet<String>,
    description: Option<String>,
    tech: Option<String>,
    shape: String,
    tags: Vec<String>,
    external: bool,
    ui: bool,
    code: CodeDetail,
    code_attrs: CodeAttrSpans,
    http: HttpAttrs,
    span: Span,
    /// Span id di deklarasi, untuk warning yang menunjuk elemennya.
    id_span: Span,
    /// Nomor urut statement `remove` yang menghapus elemen ini.
    removed: Option<usize>,
}

struct EdgeData {
    id: String,
    from: usize,
    to: usize,
    label: Option<String>,
    op: String,
    data: Vec<DataFlow>,
    tech: Option<String>,
    description: Option<String>,
    tags: Vec<String>,
    span: Span,
    /// Punya id eksplisit (`id: a -> b`), jadi bisa dirujuk `step` dan `remove`.
    explicit: bool,
    /// Sudah dihapus lewat `remove <id>`; tetap dihitung untuk id default supaya id lain stabil.
    removed: bool,
}

struct FlowData {
    id: String,
    name: String,
    description: Option<String>,
    tags: Vec<String>,
    steps: Vec<Step>,
    span: Span,
}

/// Relasi yang dikumpulkan di pass 1 beserta scope dan nomor urut statement-nya.
struct RelEntry<'a> {
    rel: &'a Relation,
    scope: Option<usize>,
    seq: usize,
}

struct FlowEntry<'a> {
    flow: &'a ast::Flow,
    seq: usize,
}

impl EdgeData {
    fn removed(from: usize, to: usize) -> Self {
        EdgeData {
            id: "-".to_string(),
            from,
            to,
            label: None,
            op: String::new(),
            data: Vec::new(),
            tech: None,
            description: None,
            tags: Vec::new(),
            span: Span::new(0, 0, 0),
            explicit: false,
            removed: true,
        }
    }
}

/// Satu atribut `data`: arah eksplisit (kalau ditulis), payload, dan span atributnya.
struct DataAttr {
    dir: Option<(Dir, Span)>,
    payload: Vec<String>,
    span: Span,
}

#[derive(Default)]
struct RelAttrs {
    seen: HashSet<String>,
    op: Option<(String, Span)>,
    data: Vec<DataAttr>,
    tech: Option<String>,
    description: Option<String>,
    tags: Vec<String>,
}

struct Analyzer<'a, 'd> {
    nodes: Vec<NodeData>,
    roots: HashMap<String, usize>,
    diags: &'d mut Vec<Diagnostic>,
    /// Nomor urut statement di seluruh file. Dipakai untuk tahu apakah sesuatu
    /// ditulis sebelum atau sesudah `remove` yang mengenainya.
    seq: usize,
    /// File yang sedang dibaca diawali `amends`.
    amends: bool,
    rels: Vec<RelEntry<'a>>,
    flows: Vec<FlowEntry<'a>>,
    rules: Vec<&'a ast::Rule>,
    /// Id relasi dan flow yang dihapus, dengan nomor urut `remove`-nya.
    removed_ids: HashMap<String, usize>,
}

/// Hasil pencarian path tanpa efek samping.
struct Found {
    node: usize,
    /// Elemen yang cocok dengan segmen pertama, dan scope tempat ia ditemukan (untuk W011).
    first: usize,
    found_in: Option<usize>,
}

impl<'a> Analyzer<'a, '_> {
    fn error(&mut self, code: &'static str, span: Span, msg: impl Into<String>) {
        self.diags.push(Diagnostic::error(code, span, msg));
    }

    fn warning(&mut self, code: &'static str, span: Span, msg: impl Into<String>) {
        self.diags.push(Diagnostic::warning(code, span, msg));
    }

    fn children_of(&self, scope: Option<usize>) -> &HashMap<String, usize> {
        match scope {
            Some(n) => &self.nodes[n].children,
            None => &self.roots,
        }
    }

    fn is_ancestor(&self, ancestor: usize, mut node: usize) -> bool {
        while let Some(p) = self.nodes[node].parent {
            if p == ancestor {
                return true;
            }
            node = p;
        }
        false
    }
}
