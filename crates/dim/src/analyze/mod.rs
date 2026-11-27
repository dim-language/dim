//! Analisis semantik dim v0.6 (SPEC §5–§15). Model dengan error tidak menghasilkan output (SPEC §1, prinsip 8).
//!
//! Urutan kerja:
//! 1. [`config`] membaca `dim.config`.
//! 2. Penerapan (modul ini): setiap file diterapkan berurutan (SPEC §11.4). Elemen masuk ke satu pohon,
//!    `extend`, `remove`, dan `unset` langsung diterapkan; relasi dan flow dikumpulkan.
//! 3. [`check`]: properti dan member setiap elemen, paradigma, `external`.
//! 4. [`relations`]: ujung relasi dan aturan `op`.
//! 5. [`build`]: tipe, endpoint, dan elemen output.
//! 6. [`flows`] dan [`deploy`].

mod build;
mod check;
mod config;
mod deploy;
mod flows;
mod relations;
mod resolve;
mod values;

use crate::i18n::tr;
use std::collections::{HashMap, HashSet};

use crate::Reference;
use crate::ast::{Block, Element, Ident, Kind, MEMBER_KEYWORDS, Member, Path, PathStart, Prop, Stmt, Text, Value};
use crate::diag::{Diagnostic, SourceFile, Span};
use crate::load::Project as Loaded;
use crate::model::Model;
use check::Info;
use config::Project;
use resolve::Lookup;
use values::err;

/// Bangun model dari proyek yang sudah dimuat. `None` kalau ada error.
/// Model (kalau tidak ada error) dan semua path elemen yang ditulis di sumber beserta tujuannya.
pub fn analyze(loaded: &Loaded, files: &[SourceFile], diags: &mut Vec<Diagnostic>) -> (Option<Model>, Vec<Reference>) {
    let project = match &loaded.config {
        Some(unit) => config::read(&unit.stmts, diags),
        None => Project::default(),
    };
    let mut a = Analyzer {
        files,
        diags,
        project,
        nodes: Vec::new(),
        roots: Vec::new(),
        envs: Vec::new(),
        rels: Vec::new(),
        flows: Vec::new(),
        seq: 0,
        block_seq: 0,
        amends: false,
        info: Vec::new(),
        by_path: HashMap::new(),
        removed_rels: HashSet::new(),
        alias_types: HashMap::new(),
        alias_busy: HashSet::new(),
        refs: Vec::new(),
    };
    for unit in &loaded.units {
        a.amends = unit.amends;
        for stmt in &unit.stmts {
            a.top(stmt);
        }
    }
    let model = a.finish();
    let mut refs: Vec<Reference> = a
        .refs
        .iter()
        .map(|&(span, i)| Reference {
            span,
            target: a.nodes[i].path.clone(),
        })
        .collect();
    refs.sort_by_key(|r| (r.span.file, r.span.start, r.span.end));
    refs.dedup();
    (model, refs)
}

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

pub(crate) struct Rel {
    pub id: Ident,
    pub from: Path,
    pub to: Path,
    pub label: Option<Text>,
    pub props: Vec<Prop>,
    /// Elemen yang bloknya berisi relasi ini; `None` untuk tingkat atas.
    pub scope: Option<usize>,
    /// Relasi infra di environment (SPEC §13.5).
    pub env: bool,
    pub removed: bool,
    pub seq: u64,
    pub span: Span,
}

pub(crate) struct FlowDecl {
    pub id: Ident,
    pub name: Option<Text>,
    pub body: Block,
    pub span: Span,
    pub removed: bool,
    pub removed_branches: Vec<String>,
}

pub(crate) struct Analyzer<'a> {
    pub files: &'a [SourceFile],
    pub diags: &'a mut Vec<Diagnostic>,
    pub project: Project,
    pub nodes: Vec<Node>,
    /// Elemen tingkat atas (person, system).
    pub roots: Vec<usize>,
    pub envs: Vec<usize>,
    pub rels: Vec<Rel>,
    pub flows: Vec<FlowDecl>,
    /// Urutan statement yang diterapkan, untuk membandingkan posisi relatif terhadap `remove`.
    pub seq: u64,
    pub block_seq: u32,
    /// File yang sedang diterapkan memakai `amends`.
    pub amends: bool,
    /// Hasil [`check`] per elemen.
    pub info: Vec<Info>,
    /// Path penuh elemen software yang tidak dihapus.
    pub by_path: HashMap<String, usize>,
    /// Id relasi yang hilang karena `remove`, supaya step yang merujuknya ikut hilang tanpa E610.
    pub removed_rels: HashSet<String>,
    /// Tipe `alias` yang sudah di-resolve.
    pub alias_types: HashMap<usize, Option<crate::model::TypeRef>>,
    /// Alias yang sedang di-resolve, untuk memutus siklus (E310).
    pub alias_busy: HashSet<usize>,
    /// Path elemen yang berhasil di-resolve: span path dan elemen yang ditunjuk.
    pub refs: Vec<(Span, usize)>,
}

/// Properti yang boleh ditulis berkali-kali.
pub(crate) fn repeatable(key: &str) -> bool {
    matches!(key, "rate" | "data")
}

/// Leluhur yang diizinkan untuk setiap kind (SPEC §6.1, §7.2, §13).
/// `a` atau `an` di depan sebuah kata kunci dalam pesan bahasa Inggris: "an `endpoint`", "a `container`".
fn article(word: &str) -> &'static str {
    match word.chars().next() {
        Some('a' | 'e' | 'i' | 'o' | 'u') => "an",
        _ => "a",
    }
}

fn kind_list(kinds: &[Kind]) -> String {
    kinds
        .iter()
        .map(|k| format!("`{}`", k.as_str()))
        .collect::<Vec<_>>()
        .join(", ")
}

impl Analyzer<'_> {
    pub(crate) fn error(&mut self, code: &'static str, span: Span, msg: crate::i18n::Localized) {
        err(self.diags, code, span, msg);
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

    // -----------------------------------------------------------------------
    // Penerapan statement (SPEC §11.4)
    // -----------------------------------------------------------------------

    fn top(&mut self, stmt: &Stmt) {
        self.seq += 1;
        match stmt {
            Stmt::Version(..) | Stmt::Import(..) | Stmt::Amends(..) => {}
            Stmt::Decl(d) => {
                let kind = d.kind.as_str();
                self.error(
                    "E102",
                    d.span,
                    tr(
                        format!("`{kind}` can only be declared in `dim.config`"),
                        format!("`{kind}` hanya boleh dideklarasikan di `dim.config`"),
                    ),
                );
            }
            Stmt::Element(e) => match e.kind {
                Kind::Person | Kind::System => self.add_element(None, e),
                Kind::Environment => self.add_environment(e),
                k => {
                    let parents = kind_list(Kind::parents(k));
                    self.error(
                        "E201",
                        e.kind_span,
                        tr(
                            format!(
                                "{} `{}` is only allowed inside {parents}",
                                article(k.as_str()),
                                k.as_str()
                            ),
                            format!("`{}` hanya boleh di dalam {parents}", k.as_str()),
                        ),
                    );
                }
            },
            Stmt::Relation(r) => self.add_relation(None, r),
            Stmt::Extend { target, body, .. } => self.extend(None, target, body),
            Stmt::Remove { target, span } => {
                if self.amends {
                    self.remove(target, *span);
                } else {
                    self.error(
                        "E606",
                        *span,
                        tr(
                            "`remove` is only allowed in a file that uses `amends`",
                            "`remove` hanya boleh di file yang memakai `amends`",
                        ),
                    );
                }
            }
            Stmt::Unset { span, .. } => {
                if self.amends {
                    self.error(
                        "E608",
                        *span,
                        tr(
                            "`unset` is only allowed directly inside an `extend` block",
                            "`unset` hanya boleh langsung di dalam blok `extend`",
                        ),
                    );
                } else {
                    self.error(
                        "E606",
                        *span,
                        tr(
                            "`unset` is only allowed in a file that uses `amends`",
                            "`unset` hanya boleh di file yang memakai `amends`",
                        ),
                    );
                }
            }
            Stmt::Flow { id, name, body, span } => self.add_flow(id, name, body, *span),
            Stmt::Prop(p) => self.error(
                "E001",
                p.span,
                tr(
                    format!("property `{}` isn't allowed at the top level of a file", p.key.name),
                    format!("properti `{}` tidak boleh di tingkat atas file", p.key.name),
                ),
            ),
            Stmt::Member(m) => self.error(
                "E001",
                m.span,
                tr(
                    format!("member `{}` isn't allowed at the top level of a file", m.key.name),
                    format!("member `{}` tidak boleh di tingkat atas file", m.key.name),
                ),
            ),
            Stmt::Step { span, .. }
            | Stmt::Alt { span, .. }
            | Stmt::Par { span, .. }
            | Stmt::Opt(crate::ast::Branch { span, .. })
            | Stmt::Case(crate::ast::Branch { span, .. })
            | Stmt::Lane(crate::ast::Branch { span, .. }) => self.error(
                "E001",
                *span,
                tr(
                    "`step`, `opt`, `alt`, `case`, `par`, and `lane` are only allowed inside a `flow`",
                    "`step`, `opt`, `alt`, `case`, `par`, dan `lane` hanya boleh di dalam `flow`",
                ),
            ),
            Stmt::Deploy { span, .. } => self.error(
                "E201",
                *span,
                tr(
                    "`deploy` is only allowed inside a `node`",
                    "`deploy` hanya boleh di dalam `node`",
                ),
            ),
            Stmt::Omit { span, .. } => self.error(
                "E201",
                *span,
                tr(
                    "`omit` is only allowed directly inside an `environment`",
                    "`omit` hanya boleh langsung di dalam `environment`",
                ),
            ),
        }
    }

    /// Isi blok elemen. `extend` berarti blok ini blok `extend` langsung.
    fn block(&mut self, owner: usize, stmts: &[Stmt], extend: bool) {
        self.block_seq += 1;
        let block = self.block_seq;
        for stmt in stmts {
            self.seq += 1;
            match stmt {
                Stmt::Prop(p) => self.add_prop(owner, p, block, extend),
                Stmt::Member(m) => self.add_member(owner, m, extend),
                Stmt::Element(e) if e.kind == Kind::Environment => self.error(
                    "E603",
                    e.kind_span,
                    tr(
                        "`environment` is only allowed at the top level of a file",
                        "`environment` hanya boleh di tingkat atas file",
                    ),
                ),
                Stmt::Element(e) => self.add_element(Some(owner), e),
                Stmt::Relation(r) => self.add_relation(Some(owner), r),
                Stmt::Extend { target, body, .. } => self.extend(Some(owner), target, body),
                Stmt::Unset { key, arg, span } => {
                    if !self.amends {
                        self.error(
                            "E606",
                            *span,
                            tr(
                                "`unset` is only allowed in a file that uses `amends`",
                                "`unset` hanya boleh di file yang memakai `amends`",
                            ),
                        );
                    } else if !extend {
                        self.error(
                            "E608",
                            *span,
                            tr(
                                "`unset` is only allowed directly inside an `extend` block",
                                "`unset` hanya boleh langsung di dalam blok `extend`",
                            ),
                        );
                    } else {
                        self.unset(owner, key, arg.as_ref(), *span);
                    }
                }
                Stmt::Deploy {
                    id,
                    container,
                    body,
                    span,
                } => {
                    if self.kind(owner) == Kind::Node {
                        self.add_deploy(owner, id, container, body.as_ref(), *span);
                    } else {
                        self.error(
                            "E201",
                            *span,
                            tr(
                                "`deploy` is only allowed inside a `node`",
                                "`deploy` hanya boleh di dalam `node`",
                            ),
                        );
                    }
                }
                Stmt::Omit { container, span } => {
                    if self.kind(owner) == Kind::Environment {
                        let seq = self.seq;
                        self.nodes[owner].omits.push(Omit {
                            path: container.clone(),
                            seq,
                            span: *span,
                        });
                    } else {
                        self.error(
                            "E201",
                            *span,
                            tr(
                                "`omit` is only allowed directly inside an `environment`",
                                "`omit` hanya boleh langsung di dalam `environment`",
                            ),
                        );
                    }
                }
                Stmt::Version(_, span) => self.error(
                    "E006",
                    *span,
                    tr(
                        "the version declaration is only allowed at the top level of a file",
                        "deklarasi versi hanya boleh di tingkat atas file",
                    ),
                ),
                Stmt::Import(_, span) => self.error(
                    "E603",
                    *span,
                    tr(
                        "`import` is only allowed at the top level of a file",
                        "`import` hanya boleh di tingkat atas file",
                    ),
                ),
                Stmt::Amends(_, span) => self.error(
                    "E603",
                    *span,
                    tr(
                        "`amends` is only allowed at the top level of a file",
                        "`amends` hanya boleh di tingkat atas file",
                    ),
                ),
                Stmt::Remove { span, .. } => self.error(
                    "E603",
                    *span,
                    tr(
                        "`remove` is only allowed at the top level of a file",
                        "`remove` hanya boleh di tingkat atas file",
                    ),
                ),
                Stmt::Flow { span, .. } => self.error(
                    "E603",
                    *span,
                    tr(
                        "`flow` is only allowed at the top level of a file",
                        "`flow` hanya boleh di tingkat atas file",
                    ),
                ),
                Stmt::Decl(d) => self.error(
                    "E102",
                    d.span,
                    tr(
                        "configuration declarations are only allowed in `dim.config`",
                        "deklarasi konfigurasi hanya boleh di `dim.config`",
                    ),
                ),
                other => self.error(
                    "E001",
                    other.span(),
                    tr(
                        "`step`, `opt`, `alt`, `case`, `par`, and `lane` are only allowed inside a `flow`",
                        "`step`, `opt`, `alt`, `case`, `par`, dan `lane` hanya boleh di dalam `flow`",
                    ),
                ),
            }
        }
    }

    fn new_node(&mut self, kind: Kind, id: &Ident, name: Option<Text>, parent: Option<usize>, span: Span) -> usize {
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
            seq: self.seq,
        });
        match parent {
            Some(p) => self.nodes[p].children.push(idx),
            None if kind == Kind::Environment => self.envs.push(idx),
            None => self.roots.push(idx),
        }
        idx
    }

    /// Anak yang tidak dihapus dengan id tertentu.
    fn live_child(&self, parent: Option<usize>, env: bool, name: &str) -> Option<usize> {
        let list = match parent {
            Some(p) => &self.nodes[p].children,
            None if env => &self.envs,
            None => &self.roots,
        };
        list.iter()
            .copied()
            .find(|&i| self.live(i) && self.nodes[i].id.name == name)
    }

    fn add_element(&mut self, parent: Option<usize>, e: &Element) {
        let allowed = Kind::parents(e.kind);
        let ok = match parent {
            None => allowed.is_empty(),
            Some(p) => allowed.contains(&self.kind(p)),
        };
        if !ok {
            let kind = e.kind.as_str();
            let msg = if allowed.is_empty() {
                tr(
                    format!("{} `{kind}` is only allowed at the top level of a file", article(kind)),
                    format!("`{kind}` hanya boleh di tingkat atas file"),
                )
            } else {
                let list = kind_list(allowed);
                tr(
                    format!("{} `{kind}` is only allowed inside {list}", article(kind)),
                    format!("`{kind}` hanya boleh di dalam {list}"),
                )
            };
            self.error("E201", e.kind_span, msg);
        }
        if e.name.is_none() {
            self.error(
                "E203",
                e.id.span,
                tr(
                    format!(
                        "element `{}` must have a name: `{} {} \"<name>\"`",
                        e.id.name,
                        e.kind.as_str(),
                        e.id.name
                    ),
                    format!(
                        "elemen `{}` wajib punya nama: `{} {} \"<nama>\"`",
                        e.id.name,
                        e.kind.as_str(),
                        e.id.name
                    ),
                ),
            );
        }
        let env = parent.is_some_and(|p| self.nodes[p].env);
        if let Some(existing) = self.live_child(parent, env, &e.id.name) {
            let what = if parent.is_none() && self.nodes[existing].span.file != e.span.file {
                let (id, path) = (&e.id.name, &self.nodes[existing].path);
                tr(
                    format!("`{id}` is already declared in another file; use `extend {path}` to add to it"),
                    format!("`{id}` sudah dideklarasikan di file lain; pakai `extend {path}` untuk menambah isinya"),
                )
            } else {
                tr(
                    format!(
                        "id `{}` is already used by another element in the same block",
                        e.id.name
                    ),
                    format!("id `{}` sudah dipakai elemen lain di blok yang sama", e.id.name),
                )
            };
            self.error("E202", e.id.span, what);
            return;
        }
        let idx = self.new_node(e.kind, &e.id, e.name.clone(), parent, e.span);
        if let Some(body) = &e.body {
            self.block(idx, &body.stmts, false);
        }
    }

    fn add_environment(&mut self, e: &Element) {
        if e.name.is_none() {
            self.error(
                "E203",
                e.id.span,
                tr(
                    format!("environment `{}` must have a name", e.id.name),
                    format!("environment `{}` wajib punya nama", e.id.name),
                ),
            );
        }
        if self.live_child(None, true, &e.id.name).is_some() {
            self.error(
                "E705",
                e.id.span,
                tr(
                    format!("environment `{}` is already declared", e.id.name),
                    format!("environment `{}` sudah dideklarasikan", e.id.name),
                ),
            );
            return;
        }
        let idx = self.new_node(Kind::Environment, &e.id, e.name.clone(), None, e.span);
        if let Some(body) = &e.body {
            self.block(idx, &body.stmts, false);
        }
    }

    fn add_deploy(&mut self, owner: usize, id: &Ident, container: &Path, body: Option<&Block>, span: Span) {
        if self.live_child(Some(owner), true, &id.name).is_some() {
            self.error(
                "E202",
                id.span,
                tr(
                    format!("id `{}` is already used by another element in the same block", id.name),
                    format!("id `{}` sudah dipakai elemen lain di blok yang sama", id.name),
                ),
            );
            return;
        }
        let idx = self.new_node(Kind::Deploy, id, None, Some(owner), span);
        self.nodes[idx].deploy = Some(container.clone());
        if let Some(body) = body {
            self.block(idx, &body.stmts, false);
        }
    }

    fn add_prop(&mut self, owner: usize, p: &Prop, block: u32, extend: bool) {
        let key = p.key.name.as_str();
        if !repeatable(key)
            && let Some(pos) = self.nodes[owner].props.iter().position(|e| e.prop.key.name == key)
        {
            if self.nodes[owner].props[pos].block == block {
                self.error(
                    "E206",
                    p.key.span,
                    tr(
                        format!("`{key}` is written more than once"),
                        format!("`{key}` ditulis lebih dari sekali"),
                    ),
                );
            } else if extend && self.amends {
                self.nodes[owner].props[pos] = PropEntry { prop: p.clone(), block };
            } else {
                self.error(
                    "E605",
                    p.key.span,
                    tr(format!("`{key}` is already set; in an ordinary file, `extend` only fills in properties that aren't set yet (change it in an `amends` file)"), format!("`{key}` sudah diisi; `extend` di file biasa hanya mengisi properti yang belum ada (ubah lewat file `amends`)")),
                );
            }
            return;
        }
        self.nodes[owner].props.push(PropEntry { prop: p.clone(), block });
    }

    /// Identitas member untuk E303: kind diikuti id atau nama. `None` untuk member yang boleh berulang.
    pub(crate) fn member_key(m: &Member) -> Option<String> {
        let kw = m.key.name.as_str();
        let first = m.values.first();
        match kw {
            "field" | "variant" | "param" | "query" => first.and_then(values::word).map(|(w, _)| format!("{kw}:{w}")),
            "header" => first
                .and_then(values::text)
                .map(|t| format!("header:{}", t.value.to_ascii_lowercase())),
            "cookie" => first.and_then(values::text).map(|t| format!("cookie:{}", t.value)),
            "returns" | "body" => Some(kw.to_string()),
            _ => None,
        }
    }

    fn add_member(&mut self, owner: usize, m: &Member, extend: bool) {
        if let Some(key) = Self::member_key(m)
            && let Some(pos) = self.nodes[owner]
                .members
                .iter()
                .position(|e| Self::member_key(e).as_ref() == Some(&key))
        {
            if extend && self.amends {
                self.nodes[owner].members[pos] = m.clone();
            } else {
                let shown = key.split_once(':').map_or(key.as_str(), |(_, id)| id).to_string();
                self.error(
                    "E303",
                    m.span,
                    tr(
                        format!("`{} {shown}` already exists on this element", m.key.name),
                        format!("`{} {shown}` sudah ada di elemen ini", m.key.name),
                    ),
                );
            }
            return;
        }
        self.nodes[owner].members.push(m.clone());
    }

    fn add_relation(&mut self, scope: Option<usize>, r: &crate::ast::Relation) {
        if r.id.name.is_empty() {
            return;
        }
        let mut props = Vec::new();
        if let Some(body) = &r.body {
            for stmt in &body.stmts {
                match stmt {
                    Stmt::Prop(p) => props.push(p.clone()),
                    other => self.error(
                        "E204",
                        other.span(),
                        tr(
                            "a relation block holds only properties",
                            "blok relasi hanya berisi properti",
                        ),
                    ),
                }
            }
        }
        let env = scope.is_some_and(|s| self.nodes[s].env);
        self.rels.push(Rel {
            id: r.id.clone(),
            from: r.from.clone(),
            to: r.to.clone(),
            label: r.label.clone(),
            props,
            scope,
            env,
            removed: false,
            seq: self.seq,
            span: r.span,
        });
    }

    fn add_flow(&mut self, id: &Ident, name: &Option<Text>, body: &Block, span: Span) {
        if name.is_none() {
            self.error(
                "E203",
                id.span,
                tr(
                    format!("flow `{}` must have a name", id.name),
                    format!("flow `{}` wajib punya nama", id.name),
                ),
            );
        }
        if self.flows.iter().any(|f| !f.removed && f.id.name == id.name) {
            self.error(
                "E611",
                id.span,
                tr(
                    format!("flow `{}` is already declared", id.name),
                    format!("flow `{}` sudah dideklarasikan", id.name),
                ),
            );
            return;
        }
        self.flows.push(FlowDecl {
            id: id.clone(),
            name: name.clone(),
            body: body.clone(),
            span,
            removed: false,
            removed_branches: Vec::new(),
        });
    }

    /// Target `extend` atau `remove`: elemen software, atau elemen deployment kalau segmen pertama adalah id
    /// environment dan tidak ada elemen tingkat atas dengan id itu (SPEC §13.6).
    fn element_target(&mut self, scope: Option<usize>, target: &Path, missing: &'static str) -> Option<usize> {
        let first = target.segments.first().map(|s| s.name.clone());
        let env_first = scope.is_none()
            && target.start != PathStart::This
            && first
                .as_deref()
                .is_some_and(|f| self.live_child(None, true, f).is_some());
        let software_first = scope.is_some()
            || target.start == PathStart::This
            || first
                .as_deref()
                .is_some_and(|f| self.live_child(None, false, f).is_some());
        if env_first && software_first {
            self.error(
                "E607",
                target.span,
                tr(
                    format!(
                        "`{}` matches both an element and an environment; write `::{}` for the element",
                        target.display(),
                        target.display()
                    ),
                    format!(
                        "`{}` cocok dengan elemen dan environment; tulis `::{}` untuk elemen",
                        target.display(),
                        target.display()
                    ),
                ),
            );
            return None;
        }
        let lookup = if env_first {
            self.lookup_env_path(target)
        } else {
            self.lookup(scope, target)
        };
        match lookup {
            Lookup::Found(i) => {
                self.refs.push((target.span, i));
                Some(i)
            }
            Lookup::Removed(_) => {
                self.error(
                    "E208",
                    target.span,
                    tr(
                        format!("`{}` was already removed with `remove`", target.display()),
                        format!("`{}` sudah dihapus dengan `remove`", target.display()),
                    ),
                );
                None
            }
            Lookup::Missing { span, msg } => {
                self.error(missing, span, msg);
                None
            }
            other => {
                self.report_lookup(other);
                None
            }
        }
    }

    fn extend(&mut self, scope: Option<usize>, target: &Path, body: &Block) {
        let Some(idx) = self.element_target(scope, target, "E609") else {
            return;
        };
        self.block(idx, &body.stmts, true);
    }

    fn remove(&mut self, target: &Path, span: Span) {
        let seq = self.seq;
        // Path satu segmen tanpa `::` bisa berarti elemen, relasi, flow, atau environment (SPEC §11.3).
        if target.start == PathStart::Relative && target.segments.len() == 1 {
            let name = target.segments[0].name.clone();
            let element = self.live_child(None, false, &name);
            let rel = self.rels.iter().position(|r| !r.removed && r.id.name == name);
            let flow = self.flows.iter().position(|f| !f.removed && f.id.name == name);
            let env = self.live_child(None, true, &name);
            let count = [element.is_some(), rel.is_some(), flow.is_some(), env.is_some()]
                .iter()
                .filter(|b| **b)
                .count();
            if count > 1 {
                self.error(
                    "E607",
                    target.span,
                    tr(
                        format!(
                            "`{name}` matches more than one kind of target; write `remove ::{name}` for the element"
                        ),
                        format!(
                            "`{name}` cocok dengan lebih dari satu jenis target; tulis `remove ::{name}` untuk elemen"
                        ),
                    ),
                );
                return;
            }
            if let Some(r) = rel {
                self.rels[r].removed = true;
                self.removed_rels.insert(name);
                return;
            }
            if let Some(f) = flow {
                self.flows[f].removed = true;
                return;
            }
            if let Some(e) = element.or(env) {
                self.mark_removed(e, seq);
                return;
            }
            self.error(
                "E208",
                target.span,
                tr(
                    format!("there's no element, relation, flow, or environment named `{name}`"),
                    format!("tidak ada elemen, relasi, flow, atau environment bernama `{name}`"),
                ),
            );
            return;
        }
        // `<flow>.<cabang>`
        if target.start == PathStart::Relative
            && target.segments.len() == 2
            && let Some(f) = self
                .flows
                .iter()
                .position(|f| !f.removed && f.id.name == target.segments[0].name)
        {
            if self.live_child(None, false, &target.segments[0].name).is_some() {
                self.error(
                    "E607",
                    target.span,
                    tr(
                        format!(
                            "`{}` matches both an element and a flow branch; write `::` for the element",
                            target.display()
                        ),
                        format!(
                            "`{}` cocok dengan elemen dan cabang flow; tulis `::` untuk elemen",
                            target.display()
                        ),
                    ),
                );
                return;
            }
            let branch = target.segments[1].name.clone();
            if !flows::has_branch(&self.flows[f].body, &branch) {
                self.error(
                    "E208",
                    target.segments[1].span,
                    tr(
                        format!("flow `{}` has no branch `{branch}`", target.segments[0].name),
                        format!("flow `{}` tidak punya cabang `{branch}`", target.segments[0].name),
                    ),
                );
                return;
            }
            self.flows[f].removed_branches.push(branch);
            return;
        }
        if target.start == PathStart::This {
            self.error(
                "E210",
                span,
                tr(
                    "`this` can't be used at the top level of a file",
                    "`this` tidak boleh dipakai di tingkat atas file",
                ),
            );
            return;
        }
        if let Some(idx) = self.element_target(None, target, "E208") {
            self.mark_removed(idx, seq);
        }
    }

    fn mark_removed(&mut self, idx: usize, seq: u64) {
        let mut stack = vec![idx];
        while let Some(i) = stack.pop() {
            if self.nodes[i].removed.is_none() {
                self.nodes[i].removed = Some(seq);
            }
            stack.extend(self.nodes[i].children.iter().copied());
        }
    }

    fn unset(&mut self, owner: usize, key: &Ident, arg: Option<&Value>, span: Span) {
        let kw = key.name.as_str();
        if MEMBER_KEYWORDS.contains(&kw) {
            let wanted = match arg {
                Some(v) => match (values::word(v), values::text(v)) {
                    (Some((w, _)), _) => Some(format!("{kw}:{w}")),
                    (_, Some(t)) if kw == "header" => Some(format!("header:{}", t.value.to_ascii_lowercase())),
                    (_, Some(t)) => Some(format!("{kw}:{}", t.value)),
                    _ => None,
                },
                None => None,
            };
            let before = self.nodes[owner].members.len();
            self.nodes[owner].members.retain(|m| {
                if m.key.name != kw {
                    return true;
                }
                match &wanted {
                    Some(w) => Self::member_key(m).as_ref() != Some(w),
                    None => Self::member_key(m).is_some_and(|k| k.contains(':')),
                }
            });
            if self.nodes[owner].members.len() == before {
                let what = arg.map_or(String::new(), |v| format!(" {}", value_text(v)));
                self.error(
                    "E608",
                    span,
                    tr(
                        format!("there's no `{kw}{what}` to unset"),
                        format!("tidak ada `{kw}{what}` untuk di-unset"),
                    ),
                );
            }
            return;
        }
        if arg.is_some() {
            self.error(
                "E608",
                span,
                tr(
                    format!("`unset {kw}` takes no value"),
                    format!("`unset {kw}` tidak memakai nilai"),
                ),
            );
            return;
        }
        if !self.nodes[owner].props.iter().any(|p| p.prop.key.name == kw) {
            self.error(
                "E608",
                span,
                tr(
                    format!(
                        "`{kw}` isn't written on `{}`, so it can't be unset",
                        self.nodes[owner].path
                    ),
                    format!(
                        "`{kw}` tidak ditulis di `{}`, jadi tidak bisa di-unset",
                        self.nodes[owner].path
                    ),
                ),
            );
            return;
        }
        if check::is_required(self.kind(owner), kw) {
            self.error(
                "E608",
                span,
                tr(
                    format!(
                        "`{kw}` is required on a `{}`; write the property again to change its value",
                        self.kind(owner).as_str()
                    ),
                    format!(
                        "`{kw}` wajib di `{}`; tulis ulang propertinya untuk mengubah nilainya",
                        self.kind(owner).as_str()
                    ),
                ),
            );
            return;
        }
        self.nodes[owner].props.retain(|p| p.prop.key.name != kw);
    }

    // -----------------------------------------------------------------------
    // Setelah semua file diterapkan
    // -----------------------------------------------------------------------

    fn finish(&mut self) -> Option<Model> {
        for i in 0..self.nodes.len() {
            if self.live(i) && !self.nodes[i].env {
                self.by_path.insert(self.nodes[i].path.clone(), i);
            }
        }
        self.info = (0..self.nodes.len()).map(|_| Info::default()).collect();
        for i in 0..self.nodes.len() {
            if self.live(i) {
                self.check_node(i);
            }
        }
        self.check_tree();
        let rels = self.check_relations();
        let (elements, relations) = self.build(&rels);
        let flows = self.build_flows();
        let environments = self.build_environments(&rels);
        if self.diags.iter().any(Diagnostic::is_error) {
            return None;
        }
        Some(Model {
            version: crate::model::VERSION.to_string(),
            config: self.project.config.clone(),
            elements,
            relations,
            flows,
            environments,
            spans: Some(self.spans()),
        })
    }
}

fn value_text(v: &Value) -> String {
    match v {
        Value::Text(t) => format!("\"{}\"", t.value),
        Value::Int(n, _) => n.to_string(),
        Value::Duration(ms, _) => format!("{ms}ms"),
        Value::Type(t) => t.word().map_or_else(|| "…".to_string(), str::to_string),
    }
}
