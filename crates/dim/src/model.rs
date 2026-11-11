//! Analisis semantik: membangun pohon elemen, resolusi path, validasi, dan output JSON (SPEC §5–§9).

use std::collections::{HashMap, HashSet};

use serde::Serialize;

use crate::ast::{self, Attribute, Element, Extend, Ident, Kind, Path, Relation, Remove, Stmt, Value};
use crate::code::{
    self, CodeAttrSpans, CodeDetail, DOCUMENTED_FORMS, KNOWN_FORMS, REPEATABLE, TYPE_FORMS, VISIBILITIES,
};
use crate::diag::{Diagnostic, SourceFile, Span};
use crate::load::Unit;

pub const VERSION: &str = "0.3";

const KNOWN_SHAPES: &[&str] = &[
    "box", "person", "database", "queue", "browser", "mobile", "folder", "cylinder",
];
const INTERACTION_OPS: &[&str] = &["use", "call", "read", "write", "publish", "subscribe"];
/// Relasi struktural antar elemen kode (spesifikasi §6.2): tidak punya aliran data.
const STRUCTURAL_OPS: &[&str] = &["extends", "implements", "owns", "refers"];

// ---------------------------------------------------------------------------
// Output (SPEC §9)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Model {
    pub version: &'static str,
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    pub flows: Vec<Flow>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Node {
    pub id: String,
    pub kind: &'static str,
    pub name: String,
    pub parent: Option<String>,
    pub description: Option<String>,
    pub tech: Option<String>,
    pub shape: String,
    pub tags: Vec<String>,
    pub external: bool,
    pub ui: bool,
    /// Detail level kode; selalu ada untuk `kind: "code"`, `null` untuk jenis lain.
    pub code: Option<CodeDetail>,
    pub span: SpanOut,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Edge {
    pub id: String,
    pub from: String,
    pub to: String,
    pub label: Option<String>,
    pub op: String,
    /// `"interaction"` atau `"structure"` (untuk `extends`, `implements`, `owns`, `refers`).
    pub category: &'static str,
    pub data: Vec<DataFlow>,
    pub tech: Option<String>,
    pub description: Option<String>,
    pub tags: Vec<String>,
    pub span: SpanOut,
}

/// Urutan relasi yang membentuk satu user journey (SPEC §12).
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Flow {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub tags: Vec<String>,
    pub steps: Vec<Step>,
    pub span: SpanOut,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Step {
    /// Id relasi (selalu id eksplisit).
    pub edge: String,
    pub label: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Dir {
    Push,
    Pull,
}

impl Dir {
    fn as_str(self) -> &'static str {
        match self {
            Dir::Push => "push",
            Dir::Pull => "pull",
        }
    }
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct DataFlow {
    pub dir: Dir,
    pub payload: Vec<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SpanOut {
    pub file: String,
    pub line: usize,
    pub col: usize,
    pub end_line: usize,
    pub end_col: usize,
}

fn span_out(files: &[SourceFile], span: Span) -> SpanOut {
    let file = &files[span.file as usize];
    let (line, col) = file.line_col(span.start);
    let (end_line, end_col) = file.line_col(span.end);
    SpanOut {
        file: file.name.clone(),
        line,
        col,
        end_line,
        end_col,
    }
}

// ---------------------------------------------------------------------------
// Analisis
// ---------------------------------------------------------------------------

/// Bangun model dari AST. Mengembalikan `None` kalau ada error (warning tidak menggagalkan).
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
    let edges = a.relations();
    let flows = a.flows(&edges);

    if a.diags.iter().any(Diagnostic::is_error) {
        return None;
    }

    let nodes = a
        .nodes
        .iter()
        .filter(|n| n.removed.is_none())
        .map(|n| Node {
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

    // -- Pass 1: elemen, atribut, extend, remove ---------------------------

    /// Membaca satu blok. Atribut yang sama dua kali di blok yang sama adalah E033.
    fn walk(&mut self, stmts: &'a [Stmt], parent: Option<usize>) {
        let mut block_seen = HashSet::new();
        for stmt in stmts {
            self.seq += 1;
            let seq = self.seq;
            match stmt {
                Stmt::Element(e) => self.element(e, parent),
                Stmt::Relation(rel) => self.rels.push(RelEntry {
                    rel,
                    scope: parent,
                    seq,
                }),
                Stmt::Attribute(a) => match parent {
                    Some(p) => self.element_attr(p, a, &mut block_seen),
                    None => self.error("E034", a.span, "atribut tidak boleh ditulis di top-level"),
                },
                Stmt::Extend(x) => self.extend(x, parent),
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

    fn element(&mut self, e: &'a Element, parent: Option<usize>) {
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
            seen_attrs: HashSet::new(),
            description: None,
            tech: None,
            shape: "box".to_string(),
            tags: Vec::new(),
            external: false,
            ui: false,
            code: CodeDetail::default(),
            code_attrs: CodeAttrSpans::default(),
            span: e.span,
            id_span: e.id.span,
            removed: None,
        });
        match parent {
            Some(p) => self.nodes[p].children.insert(e.id.name.clone(), idx),
            None => self.roots.insert(e.id.name.clone(), idx),
        };

        self.walk(&e.body, Some(idx));
    }

    /// `extend <path> { … }` (SPEC §11.2): isi blok diperlakukan seperti isi deklarasi aslinya.
    fn extend(&mut self, x: &'a Extend, scope: Option<usize>) {
        let Some(target) = self.resolve(&x.target, scope) else {
            return;
        };
        if self.nodes[target].removed.is_some() {
            let path = self.nodes[target].path.clone();
            return self.error("E020", x.target.span, format!("`{path}` sudah dihapus dengan `remove`"));
        }
        self.walk(&x.body, Some(target));
    }

    /// `remove <path>` (SPEC §11.3). Nama satu segmen bisa berarti elemen top-level,
    /// id relasi, atau id flow; kalau lebih dari satu cocok, penulis harus memperjelas.
    fn remove(&mut self, x: &Remove) {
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
    fn removed_since(&self, node: usize, seq: usize) -> Option<usize> {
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
    fn id_removed(&self, name: &str, seq: usize) -> bool {
        self.removed_ids.get(name).is_some_and(|&r| r > seq)
    }

    fn element_attr(&mut self, node: usize, a: &Attribute, block_seen: &mut HashSet<String>) {
        let key = a.key.name.as_str();
        let kind = self.nodes[node].kind;
        match key {
            "description" | "tech" | "tags" | "shape" | "external" | "ui" => {}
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
            _ => unreachable!(),
        }
    }

    /// Atribut detail kode (spesifikasi §6.4). Kecocokan dengan `form` dicek di `finish_code`.
    fn code_attr(&mut self, node: usize, a: &Attribute, block_seen: &mut HashSet<String>) {
        let key = a.key.name.as_str();
        if !REPEATABLE.contains(&key) && !self.first_write(node, a, block_seen) {
            return;
        }
        self.nodes[node].code_attrs.push(key, a.key.span);
        match key {
            "form" => {
                if let Some(v) = self.one_ident(a) {
                    if !KNOWN_FORMS.contains(&v.name.as_str()) {
                        self.warning(
                            "W004",
                            v.span,
                            format!("form `{}` tidak dikenal (dikenal: {})", v.name, KNOWN_FORMS.join(", ")),
                        );
                    }
                    self.nodes[node].code.form = Some(v.name);
                }
            }
            "visibility" => {
                if let Some(v) = self.one_ident(a) {
                    if VISIBILITIES.contains(&v.name.as_str()) {
                        self.nodes[node].code.visibility = Some(v.name);
                    } else {
                        self.error(
                            "E032",
                            v.span,
                            format!("visibility harus salah satu dari: {}", VISIBILITIES.join(", ")),
                        );
                    }
                }
            }
            "static" => {
                if self.flag(a) {
                    self.nodes[node].code.is_static = true;
                }
            }
            "abstract" => {
                if self.flag(a) {
                    self.nodes[node].code.is_abstract = true;
                }
            }
            "async" => {
                if self.flag(a) {
                    self.nodes[node].code.is_async = true;
                }
            }
            "type" => {
                if let Some(v) = self.one_string(a) {
                    self.nodes[node].code.ty = Some(v);
                }
            }
            "param" => match code::parse_param(a) {
                Ok(p) => {
                    let params = &mut self.nodes[node].code.params;
                    match params.iter().position(|x| x.name == p.name) {
                        // Di file amends, param dengan nama sama menggantikan yang lama.
                        Some(i) if self.amends => params[i] = p,
                        Some(_) => self.error(
                            "E036",
                            a.span,
                            format!("parameter `{}` ditulis lebih dari sekali", p.name),
                        ),
                        None => params.push(p),
                    }
                }
                Err(d) => self.diags.push(d),
            },
            "returns" => match code::parse_type_doc(a) {
                Ok(t) => self.nodes[node].code.returns = Some(t),
                Err(d) => self.diags.push(d),
            },
            "throws" => match code::parse_type_doc(a) {
                Ok(t) => {
                    let throws = &mut self.nodes[node].code.throws;
                    match throws.iter().position(|x| x.ty == t.ty) {
                        Some(i) if self.amends => throws[i] = t,
                        _ => throws.push(t),
                    }
                }
                Err(d) => self.diags.push(d),
            },
            _ => unreachable!(),
        }
    }

    /// Pengecekan yang butuh seluruh isi elemen `code` sudah dibaca.
    fn finish_code(&mut self, idx: usize) {
        let form = self.nodes[idx].code.form.clone();
        let used = std::mem::take(&mut self.nodes[idx].code_attrs.used);

        // E031: atribut yang tidak cocok dengan form.
        if let Some(form) = &form {
            for (key, span) in &used {
                if let Some(allowed) = code::allowed_forms(key)
                    && KNOWN_FORMS.contains(&form.as_str())
                    && !allowed.contains(&form.as_str())
                {
                    self.error(
                        "E031",
                        *span,
                        format!(
                            "atribut `{key}` tidak berlaku untuk `form {form}` (berlaku untuk: {})",
                            allowed.join(", ")
                        ),
                    );
                }
            }
        }

        let Some(form) = form else { return };

        // W020: unit kode yang dipakai pihak lain wajib menjelaskan dirinya.
        if DOCUMENTED_FORMS.contains(&form.as_str()) && self.nodes[idx].description.is_none() {
            self.warning(
                "W020",
                self.nodes[idx].id_span,
                format!(
                    "`{}` (`form {form}`) belum punya `description`; jelaskan apa tugasnya supaya manusia dan AI tidak menebak",
                    self.nodes[idx].path
                ),
            );
        }

        // W021: method/field di luar tipe yang bisa menampungnya.
        if matches!(form.as_str(), "method" | "field") {
            let parent_form = self.nodes[idx].parent.and_then(|p| self.nodes[p].code.form.clone());
            let ok = match form.as_str() {
                "method" => parent_form.as_deref().is_some_and(|f| TYPE_FORMS.contains(&f)),
                _ => parent_form
                    .as_deref()
                    .is_some_and(|f| TYPE_FORMS.contains(&f) || f == "module"),
            };
            if !ok {
                let wanted = if form == "method" {
                    "class, interface, struct, enum, atau trait"
                } else {
                    "class, interface, struct, enum, trait, atau module"
                };
                self.warning(
                    "W021",
                    self.nodes[idx].id_span,
                    format!("`form {form}` sebaiknya berada di dalam `code` dengan form {wanted}"),
                );
            }
        }
    }

    /// Atribut non-repeatable: E033 kalau dua kali di blok yang sama, E044 kalau sudah diisi
    /// blok lain (deklarasi asli atau `extend` sebelumnya) dan file ini bukan `amends`.
    fn first_write(&mut self, node: usize, a: &Attribute, block_seen: &mut HashSet<String>) -> bool {
        let key = a.key.name.as_str();
        if !block_seen.insert(key.to_string()) {
            self.error("E033", a.key.span, format!("atribut `{key}` ditulis lebih dari sekali"));
            return false;
        }
        if !self.nodes[node].seen_attrs.insert(key.to_string()) && !self.amends {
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
        true
    }

    fn one_string(&mut self, a: &Attribute) -> Option<String> {
        match a.values.as_slice() {
            [Value::Str(s)] => Some(s.value.clone()),
            _ => {
                self.error(
                    "E032",
                    a.span,
                    format!("atribut `{}` butuh tepat satu string", a.key.name),
                );
                None
            }
        }
    }

    fn one_ident(&mut self, a: &Attribute) -> Option<Ident> {
        match a.values.as_slice() {
            [Value::Ident(i)] => Some(i.clone()),
            _ => {
                self.error(
                    "E032",
                    a.span,
                    format!(
                        "atribut `{}` butuh tepat satu nilai berupa nama (tanpa kutip)",
                        a.key.name
                    ),
                );
                None
            }
        }
    }

    fn strings(&mut self, a: &Attribute) -> Option<Vec<String>> {
        let all: Option<Vec<String>> = a
            .values
            .iter()
            .map(|v| {
                if let Value::Str(s) = v {
                    Some(s.value.clone())
                } else {
                    None
                }
            })
            .collect();
        match all {
            Some(v) if !v.is_empty() => Some(v),
            _ => {
                self.error(
                    "E032",
                    a.span,
                    format!("atribut `{}` butuh satu atau lebih string", a.key.name),
                );
                None
            }
        }
    }

    fn flag(&mut self, a: &Attribute) -> bool {
        if a.values.is_empty() {
            true
        } else {
            self.error(
                "E032",
                a.span,
                format!("atribut `{}` adalah flag dan tidak menerima nilai", a.key.name),
            );
            false
        }
    }

    // -- Pass 2: relasi ------------------------------------------------------

    fn relations(&mut self) -> Vec<EdgeData> {
        let mut edges = Vec::new();
        let mut explicit_ids: HashSet<String> = HashSet::new();
        let rels = std::mem::take(&mut self.rels);

        'rels: for entry in &rels {
            let (r, scope) = (entry.rel, entry.scope);

            // Dihapus lewat `remove <id>`: tidak divalidasi ulang, hanya dihitung untuk id default.
            if let Some(id) = &r.id
                && self.id_removed(&id.name, entry.seq)
            {
                if let (Ok(from), Ok(to)) = (self.lookup(&r.from, scope), self.lookup(&r.to, scope)) {
                    edges.push(EdgeData::removed(from.node, to.node));
                }
                continue;
            }

            let from = self.resolve(&r.from, scope);
            let to = self.resolve(&r.to, scope);
            let attrs = self.relation_attrs(r);
            // Dihitung sebelum cek ujung relasi supaya error atribut tetap dilaporkan walau path gagal.
            let op = attrs.op.as_ref().map_or_else(|| "use".to_string(), |(o, _)| o.clone());
            let structural = STRUCTURAL_OPS.contains(&op.as_str());
            let data = if structural {
                if let Some(d) = attrs.data.first() {
                    self.error(
                        "E038",
                        d.span,
                        format!("relasi struktural `op {op}` tidak punya aliran data; hapus `data`"),
                    );
                }
                Vec::new()
            } else {
                self.resolve_data(&op, &attrs)
            };

            if let Some(id) = &r.id
                && !explicit_ids.insert(id.name.clone())
            {
                self.error("E023", id.span, format!("id relasi `{}` sudah dipakai", id.name));
            }

            let (Some(from), Some(to)) = (from, to) else { continue };
            for (end, path) in [(from, &r.from), (to, &r.to)] {
                let Some(removed_at) = self.removed_since(end, entry.seq) else {
                    continue;
                };
                if removed_at > entry.seq {
                    // Ujungnya dihapus belakangan: relasi ikut hilang, begitu juga step yang merujuknya.
                    if let Some(id) = &r.id {
                        self.removed_ids.entry(id.name.clone()).or_insert(removed_at);
                    }
                } else {
                    let msg = format!("`{}` sudah dihapus dengan `remove`", self.nodes[end].path);
                    self.error("E020", path.span, msg);
                }
                continue 'rels;
            }
            if structural && (self.nodes[from].kind != Kind::Code || self.nodes[to].kind != Kind::Code) {
                self.error(
                    "E037",
                    r.span,
                    format!("`op {op}` hanya boleh antara dua elemen `code`"),
                );
                continue;
            }
            if from == to {
                // Rekursi langsung: satu-satunya relasi ke diri sendiri yang bermakna.
                if !(self.nodes[from].kind == Kind::Code && op == "call") {
                    self.error(
                        "E021",
                        r.span,
                        format!(
                            "relasi ke diri sendiri (`{}`) hanya boleh untuk rekursi: elemen `code` dengan `op call`",
                            self.nodes[from].path
                        ),
                    );
                    continue;
                }
            } else if self.is_ancestor(from, to) || self.is_ancestor(to, from) {
                self.error(
                    "E022",
                    r.span,
                    format!(
                        "relasi antara `{}` dan `{}` tidak boleh: salah satunya leluhur yang lain, jadi relasi ini selalu hilang saat zoom out",
                        self.nodes[from].path, self.nodes[to].path
                    ),
                );
                continue;
            }

            self.check_person_ui(from, to, r.span);

            edges.push(EdgeData {
                id: r.id.as_ref().map(|i| i.name.clone()).unwrap_or_default(),
                from,
                to,
                label: r.label.as_ref().map(|l| l.value.clone()),
                op,
                data,
                tech: attrs.tech,
                description: attrs.description,
                tags: attrs.tags,
                span: r.span,
                explicit: r.id.is_some(),
                removed: false,
            });
        }

        // Id default `<from>-><to>#<k>`, k dihitung atas semua relasi dengan pasangan sama (SPEC §9),
        // termasuk yang dihapus, supaya id relasi lain tidak bergeser di model turunan.
        let mut counts: HashMap<(usize, usize), usize> = HashMap::new();
        for e in &mut edges {
            let k = counts.entry((e.from, e.to)).or_insert(0);
            if e.id.is_empty() {
                e.id = format!("{}->{}#{}", self.nodes[e.from].path, self.nodes[e.to].path, k);
            }
            *k += 1;
        }
        edges.retain(|e| !e.removed);
        edges
    }

    // -- Pass 3: flow (SPEC §12) --------------------------------------------

    fn flows(&mut self, edges: &[EdgeData]) -> Vec<FlowData> {
        let live: HashSet<&str> = edges.iter().filter(|e| e.explicit).map(|e| e.id.as_str()).collect();
        let mut seen_ids = HashSet::new();
        let mut out = Vec::new();
        let flows = std::mem::take(&mut self.flows);

        for &FlowEntry { flow, seq } in &flows {
            if self.id_removed(&flow.id.name, seq) {
                continue;
            }
            if !seen_ids.insert(flow.id.name.clone()) {
                self.error(
                    "E051",
                    flow.id.span,
                    format!("id flow `{}` sudah dipakai", flow.id.name),
                );
                continue;
            }
            let mut f = FlowData {
                id: flow.id.name.clone(),
                name: flow
                    .name
                    .as_ref()
                    .map_or_else(|| flow.id.name.clone(), |n| n.value.clone()),
                description: None,
                tags: Vec::new(),
                steps: Vec::new(),
                span: flow.span,
            };
            let mut seen_attrs = HashSet::new();
            for stmt in &flow.body {
                let Stmt::Attribute(a) = stmt else {
                    self.error("E034", stmt.span(), "blok `flow` hanya berisi `step` dan atribut");
                    continue;
                };
                let key = a.key.name.as_str();
                if !matches!(key, "step" | "description" | "tags") {
                    self.error(
                        "E030",
                        a.key.span,
                        format!("atribut `{key}` tidak dikenal di `flow` (yang dikenal: step, description, tags)"),
                    );
                    continue;
                }
                if key != "step" && !seen_attrs.insert(key) {
                    self.error("E033", a.key.span, format!("atribut `{key}` ditulis lebih dari sekali"));
                    continue;
                }
                match key {
                    "description" => f.description = self.one_string(a),
                    "tags" => f.tags = self.strings(a).unwrap_or_default(),
                    _ => {
                        let (edge, label) = match a.values.as_slice() {
                            [Value::Ident(i)] => (i, None),
                            [Value::Ident(i), Value::Str(l)] => (i, Some(l.value.clone())),
                            _ => {
                                self.error("E032", a.span, "`step` ditulis `step <id-relasi> [\"<keterangan>\"]`");
                                continue;
                            }
                        };
                        if live.contains(edge.name.as_str()) {
                            f.steps.push(Step {
                                edge: edge.name.clone(),
                                label,
                            });
                        } else if self.id_removed(&edge.name, seq) {
                            self.warning(
                                "W030",
                                edge.span,
                                format!("step `{}` dibuang karena relasinya dihapus", edge.name),
                            );
                        } else {
                            self.error(
                                "E050",
                                edge.span,
                                format!(
                                    "tidak ada relasi dengan id `{}`; step hanya bisa merujuk relasi yang punya id eksplisit (`{}: a -> b`)",
                                    edge.name, edge.name
                                ),
                            );
                        }
                    }
                }
            }
            if f.steps.is_empty() {
                self.warning("W031", flow.id.span, format!("flow `{}` tidak punya step", f.id));
            }
            out.push(f);
        }
        out
    }

    fn relation_attrs(&mut self, r: &Relation) -> RelAttrs {
        let mut out = RelAttrs::default();
        for stmt in &r.body {
            let a = match stmt {
                Stmt::Attribute(a) => a,
                Stmt::Element(e) => {
                    self.error("E034", e.span, "elemen tidak boleh dideklarasikan di dalam blok relasi");
                    continue;
                }
                Stmt::Relation(x) => {
                    self.error("E034", x.span, "relasi tidak boleh ditulis di dalam blok relasi");
                    continue;
                }
                other => {
                    self.error("E034", other.span(), "blok relasi hanya berisi atribut");
                    continue;
                }
            };
            let key = a.key.name.as_str();
            match key {
                "op" | "data" | "tech" | "description" | "tags" => {}
                k if matches!(k, "shape" | "external" | "ui") || code::CODE_ATTRS.contains(&k) => {
                    self.error(
                        "E031",
                        a.key.span,
                        format!("atribut `{key}` hanya berlaku untuk elemen"),
                    );
                    continue;
                }
                _ => {
                    self.error("E030", a.key.span, format!("atribut `{key}` tidak dikenal"));
                    continue;
                }
            }
            if key != "data" && !out.seen.insert(key.to_string()) {
                self.error("E033", a.key.span, format!("atribut `{key}` ditulis lebih dari sekali"));
                continue;
            }
            match key {
                "op" => {
                    if let Some(op) = self.one_ident(a) {
                        if !INTERACTION_OPS.contains(&op.name.as_str()) && !STRUCTURAL_OPS.contains(&op.name.as_str()) {
                            let known = [INTERACTION_OPS, STRUCTURAL_OPS].concat().join(", ");
                            self.warning(
                                "W002",
                                op.span,
                                format!("op `{}` tidak dikenal (dikenal: {known})", op.name),
                            );
                        }
                        out.op = Some((op.name, op.span));
                    }
                }
                "data" => {
                    if let Some(d) = self.data_attr(a) {
                        out.data.push(d);
                    }
                }
                "tech" => out.tech = self.one_string(a),
                "description" => out.description = self.one_string(a),
                "tags" => out.tags = self.strings(a).unwrap_or_default(),
                _ => unreachable!(),
            }
        }
        out
    }

    /// `data [push|pull] "payload"...` (SPEC §6.3).
    fn data_attr(&mut self, a: &Attribute) -> Option<DataAttr> {
        if a.values.is_empty() {
            self.error(
                "E032",
                a.span,
                "`data` butuh arah (`push`/`pull`), payload, atau keduanya",
            );
            return None;
        }
        let mut dir = None;
        let mut payload = Vec::new();
        let mut ok = true;
        for (i, v) in a.values.iter().enumerate() {
            match v {
                Value::Ident(id) if i == 0 => match id.name.as_str() {
                    "push" => dir = Some((Dir::Push, id.span)),
                    "pull" => dir = Some((Dir::Pull, id.span)),
                    other => {
                        self.error(
                            "E032",
                            id.span,
                            format!("arah data harus `push` atau `pull`, bukan `{other}`"),
                        );
                        ok = false;
                    }
                },
                Value::Ident(id) => {
                    self.error(
                        "E032",
                        id.span,
                        format!(
                            "payload `data` harus string (tulis \"{}\"), dan arah hanya boleh di posisi pertama",
                            id.name
                        ),
                    );
                    ok = false;
                }
                Value::Str(s) => payload.push(s.value.clone()),
            }
        }
        ok.then_some(DataAttr {
            dir,
            payload,
            span: a.span,
        })
    }

    fn resolve_data(&mut self, op: &str, attrs: &RelAttrs) -> Vec<DataFlow> {
        let default = default_dir(op);
        if attrs.data.is_empty() {
            return default
                .map(|dir| {
                    vec![DataFlow {
                        dir,
                        payload: Vec::new(),
                    }]
                })
                .unwrap_or_default();
        }
        let mut out = Vec::new();
        for DataAttr {
            dir: explicit,
            payload,
            span,
        } in &attrs.data
        {
            let dir = match (explicit, default) {
                (Some((d, dspan)), Some(def)) => {
                    if *d != def {
                        self.warning(
                            "W003",
                            *dspan,
                            format!(
                                "arah `{}` bertentangan dengan `op {op}` (defaultnya `{}`)",
                                d.as_str(),
                                def.as_str()
                            ),
                        );
                    }
                    *d
                }
                (Some((d, _)), None) => *d,
                (None, Some(def)) => def,
                (None, None) => {
                    self.error(
                        "E035",
                        *span,
                        format!(
                            "arah `data` wajib ditulis (`push` atau `pull`) karena `op {op}` tidak punya arah default"
                        ),
                    );
                    continue;
                }
            };
            out.push(DataFlow {
                dir,
                payload: payload.clone(),
            });
        }
        out
    }

    /// W010: person yang terhubung ke elemen di dalam container tanpa penanda `ui`.
    fn check_person_ui(&mut self, from: usize, to: usize, span: Span) {
        for (person, other) in [(from, to), (to, from)] {
            if self.nodes[person].kind != Kind::Person {
                continue;
            }
            if matches!(self.nodes[other].kind, Kind::Person | Kind::System) {
                continue;
            }
            let mut cur = Some(other);
            let mut has_ui = false;
            while let Some(n) = cur {
                if self.nodes[n].ui {
                    has_ui = true;
                    break;
                }
                if self.nodes[n].kind == Kind::Container {
                    break;
                }
                cur = self.nodes[n].parent;
            }
            if !has_ui {
                let msg = format!(
                    "`{}` (person) terhubung ke `{}`, tapi tidak ada container/component bertanda `ui` di jalurnya",
                    self.nodes[person].path, self.nodes[other].path
                );
                self.warning("W010", span, msg);
            }
        }
    }

    // -- Resolusi path (SPEC §7) ---------------------------------------------

    fn resolve(&mut self, path: &Path, scope: Option<usize>) -> Option<usize> {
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

    /// Cari elemen tanpa mencatat diagnostik. Elemen yang sudah dihapus tetap ditemukan;
    /// pemanggil yang memutuskan apa artinya.
    fn lookup(&self, path: &Path, scope: Option<usize>) -> Result<Found, (Span, String)> {
        let first = &path.segments[0];
        let start = if path.absolute {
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
    fn check_shadowing(&mut self, first: &Ident, found_in: Option<usize>, found: usize) {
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

fn nesting_error(kind: Kind, parent: Option<Kind>) -> Option<String> {
    use Kind::*;
    let ok = match kind {
        Person | System => parent.is_none(),
        Container => parent == Some(System),
        Component => matches!(parent, Some(Container | Component)),
        Code => matches!(parent, Some(Component | Code)),
    };
    if ok {
        return None;
    }
    let allowed = match kind {
        Person | System => "top-level",
        Container => "di dalam `system`",
        Component => "di dalam `container` atau `component`",
        Code => "di dalam `component` atau `code`",
    };
    let here = match parent {
        None => "top-level".to_string(),
        Some(p) => format!("di dalam `{}`", p.as_str()),
    };
    Some(format!("`{}` harus berada {allowed}, bukan {here}", kind.as_str()))
}

fn default_dir(op: &str) -> Option<Dir> {
    match op {
        "read" | "subscribe" => Some(Dir::Pull),
        "write" | "publish" => Some(Dir::Push),
        _ => None,
    }
}
