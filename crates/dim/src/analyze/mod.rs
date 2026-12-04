//! Analisis semantik dim v0.6 (SPEC §5–§15). Model dengan error tidak menghasilkan output (SPEC §1, prinsip 8).
//!
//! Urutan kerja:
//! 1. [`config`] membaca `dim.config`.
//! 2. [`composition`] menerapkan setiap file berurutan (SPEC §11.4). Elemen masuk ke satu pohon,
//!    `extend`, `remove`, dan `unset` langsung diterapkan; relasi dan flow dikumpulkan.
//! 3. [`elements`]: properti dan member setiap elemen, paradigma, `external`.
//! 4. [`relations`]: ujung relasi dan aturan `op`.
//! 5. [`build`]: tipe, endpoint, dan elemen output.
//! 6. [`flows`] dan [`deploy`].

mod build;
mod code;
mod composition;
mod config;
mod deploy;
mod elements;
mod endpoint;
mod flows;
mod members;
mod relations;
mod resolve;
mod source;
mod types;
mod values;

use std::collections::{HashMap, HashSet};

use crate::Reference;
use crate::ast::{Block, Ident, Kind, Member, Path, Prop, Text};
use crate::diag::{Diagnostic, SourceFile, Span};
use crate::load::Project as Loaded;
use crate::model::Model;
use config::Project;
use elements::Info;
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
