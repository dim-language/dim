//! Edit lewat peta: rencana isi baru file untuk menambah, mengganti nama, memindah, dan menghapus elemen dan
//! relasi. Semua dihitung dari teks versi valid terakhir, karena posisi di model menunjuk ke teks itu, lalu
//! diperiksa compiler sebelum dipakai. [`carry`] memindahkan hasilnya ke teks yang sedang diketik.

use std::collections::{HashMap, HashSet};
use std::ops::Range;

use crate::ast::{Kind, Stmt};
use crate::diag::Diagnostic;
use crate::load::MemLoader;
use crate::map::{Tree, within};
use crate::model::{ContainerRole, Element, Model, Op, Protocol, SourceSpan};
use crate::{Output, Reference};

use crate::edit::text;
use crate::i18n::Localized;

/// Kind yang bisa ditambah lewat peta: yang bisa dibuat valid dengan properti bawaan. `endpoint`, `enum`, dan
/// `union` butuh kontrak atau varian yang harus ditulis sendiri.
const ADDABLE: &[Kind] = &[
    Kind::Person,
    Kind::System,
    Kind::Container,
    Kind::Component,
    Kind::Module,
    Kind::Function,
    Kind::Class,
    Kind::Interface,
    Kind::Method,
    Kind::Constructor,
    Kind::Record,
    Kind::Alias,
];

/// Jenis elemen yang bisa ditambah langsung di dalam elemen ber-keyword `kind` (`None`: tingkat teratas),
/// menurut aturan nesting bahasa ([`Kind::parents`]). Keyword yang tidak dikenal tidak punya anak.
pub fn child_kinds(kind: Option<&str>) -> Vec<&'static str> {
    let parent = match kind {
        None => None,
        Some(k) => match Kind::from_keyword(k) {
            Some(k) => Some(k),
            None => return Vec::new(),
        },
    };
    ADDABLE
        .iter()
        .filter(|k| match parent {
            None => k.parents().is_empty(),
            Some(p) => k.parents().contains(&p),
        })
        .map(|k| k.as_str())
        .collect()
}

/// Properti wajib untuk elemen baru (SPEC §6.5, §7.3): `role`, `type`, dan `description` sementara yang
/// berisi namanya.
fn required_props(kind: Kind, name: &str) -> Vec<String> {
    let mut props = Vec::new();
    if matches!(kind, Kind::Container) {
        props.push("role service;".to_string());
    }
    let described = !matches!(kind, Kind::Person | Kind::System | Kind::Container);
    if described {
        let sentence = match name.ends_with(['.', '!', '?']) {
            true => name.to_string(),
            false => format!("{name}."),
        };
        props.push(format!("description {};", text::quoted(&sentence)));
    }
    if kind == Kind::Alias {
        props.push("type string;".to_string());
    }
    props
}

fn find<'m>(model: &'m Model, id: &str) -> Option<&'m Element> {
    model.element(id)
}

fn role_of(model: &Model, id: &str) -> Option<ContainerRole> {
    let mut at = find(model, id);
    while let Some(e) = at {
        if let Element::Container(c) = e {
            return Some(c.role);
        }
        at = e.parent().and_then(|p| find(model, p));
    }
    None
}

/// `op` yang boleh untuk relasi `from -> to` menurut aturan ujung (SPEC §9.4), dengan yang paling umum lebih
/// dulu. `op` struktural hanya ditawarkan di antara dua unit kode; tabelnya (§7.5) diperiksa compiler.
pub fn relation_ops(model: &Model, from: &str, to: &str) -> Vec<Op> {
    let (Some(a), Some(b)) = (find(model, from), find(model, to)) else {
        return Vec::new();
    };
    let person = |e: &Element| matches!(e, Element::Person(_));
    let storage = matches!(
        role_of(model, to),
        Some(ContainerRole::Database | ContainerRole::Storage | ContainerRole::Cache)
    );
    let queue = matches!(b, Element::Container(c) if c.role == ContainerRole::Queue);
    let event = matches!(b, Element::Endpoint(ep) if matches!(ep.protocol, Protocol::Event(_)));
    let endpoint = matches!(b, Element::Endpoint(_));
    let app = matches!(b, Element::System(_)) || role_of(model, to) == Some(ContainerRole::App);
    if person(a) {
        return match !person(b) && app && !storage && !queue && !endpoint {
            true => vec![Op::Use],
            false => Vec::new(),
        };
    }
    let mut ops = Vec::new();
    if endpoint {
        ops.push(if event { Op::Publish } else { Op::Call });
        if event {
            ops.push(Op::Subscribe);
        }
        return ops;
    }
    if storage {
        return vec![Op::Write, Op::Read];
    }
    if queue {
        return vec![Op::Publish, Op::Subscribe];
    }
    if !person(b) {
        ops.push(Op::Call);
    }
    ops.push(Op::Use);
    if matches!(a, Element::Code(_)) && matches!(b, Element::Code(_)) {
        ops.extend([Op::Refers, Op::Inherits, Op::Implements, Op::Owns]);
    }
    ops
}

/// Hasil satu edit: isi baru file yang berubah (dihitung dari versi valid), dan apa yang terjadi.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    /// Kalimat untuk Urungkan, mis. "Admin Panel dihapus."
    pub label: Localized,
    /// Nama aksinya, untuk pesan gagal: "Menghapus Admin Panel".
    pub what: Localized,
    pub files: Vec<(String, String)>,
    /// Yang jadi pusat perhatian sesudahnya: id elemen yang baru ditambah atau dipindah, atau id relasi baru.
    pub focus: Option<String>,
}

/// Proyek seperti yang dilihat edit lewat peta: file utama, isi file saat model valid terakhir dikompilasi
/// (semua file yang dimuat compiler, termasuk `dim.config`), dan model itu.
pub struct Base<'a> {
    pub entry: &'a str,
    pub valid: &'a HashMap<String, String>,
    pub model: &'a Model,
}

type Check<'c> = dyn Fn(&Model) -> Result<(), Localized> + 'c;

fn missing(id: &str) -> Localized {
    Localized::new(
        format!("{id} is missing from the map."),
        format!("{id} tidak ada di peta."),
    )
}

fn not_located() -> Localized {
    Localized::new(
        "The element could not be located in the source.",
        "Posisi elemen tidak ditemukan di teks.",
    )
}

/// Ganti awalan `id` di `x` dengan `new_id`.
fn remap(x: &str, id: &str, new_id: &str) -> String {
    match within(x, id) {
        true => format!("{new_id}{}", &x[id.len()..]),
        false => x.to_string(),
    }
}

impl Base<'_> {
    fn valid_text(&self, file: &str) -> Result<&str, Localized> {
        self.valid.get(file).map(String::as_str).ok_or_else(|| {
            Localized::new(
                format!("{file} is missing from the last valid version."),
                format!("{file} tidak ada di versi valid terakhir."),
            )
        })
    }

    /// Rentang byte `span` di teks versi valid terakhir.
    fn span_range(&self, span: &SourceSpan) -> Result<Range<usize>, Localized> {
        let text = self.valid_text(&span.file)?;
        Ok(text::offset_at(text, span.line, span.col)..text::offset_at(text, span.end_line, span.end_col))
    }

    fn element_span(&self, id: &str) -> Result<&SourceSpan, Localized> {
        self.model
            .spans
            .as_ref()
            .and_then(|s| s.elements.get(id))
            .ok_or_else(not_located)
    }

    fn relation_span(&self, id: &str) -> Result<&SourceSpan, Localized> {
        self.model
            .spans
            .as_ref()
            .and_then(|s| s.relations.get(id))
            .ok_or_else(|| {
                Localized::new(
                    "The arrow could not be located in the source.",
                    "Posisi panah tidak ditemukan di teks.",
                )
            })
    }

    fn node_name(&self, id: &str) -> String {
        find(self.model, id).map_or_else(|| id.to_string(), |n| n.name().to_string())
    }

    /// Kompilasi versi valid dengan `planned` (isi baru beberapa file), lalu periksa hasilnya.
    pub fn verify(&self, what: &Localized, planned: &[(String, String)], check: &Check) -> Result<(), Localized> {
        let out = self.compiled(what, planned)?;
        check(out.model.as_ref().expect("checked model")).map_err(|why| failed(what, &why))
    }

    fn compiled(&self, what: &Localized, planned: &[(String, String)]) -> Result<Output, Localized> {
        let mut texts = self.valid.clone();
        texts.extend(planned.iter().cloned());
        let entry_text = texts.get(self.entry).cloned().unwrap_or_default();
        let out = crate::compile_with(self.entry, &entry_text, &MemLoader { files: texts });
        if let Some(d) = out.diagnostics.iter().find(|d| d.is_error()) {
            return Err(error_at(what, &out, d));
        }
        if out.model.is_none() {
            return Err(Localized::new(
                format!("{} failed because the result could not be read.", what.en),
                format!("{} tidak jadi: hasilnya tidak bisa dibaca.", what.id),
            ));
        }
        Ok(out)
    }

    fn plan(
        &self,
        label: Localized,
        what: Localized,
        files: Vec<(String, String)>,
        check: &Check,
    ) -> Result<Plan, Localized> {
        self.verify(&what, &files, check)?;
        Ok(Plan {
            label,
            what,
            files,
            focus: None,
        })
    }

    /// Tambah elemen ber-keyword `kind` bernama `name` di dalam `parent` (`None`: tingkat teratas file utama),
    /// dengan properti wajibnya. Fokusnya id elemen baru.
    pub fn add_element(&self, parent: Option<&str>, kind: &str, name: &str) -> Result<Plan, Localized> {
        let name = name.trim();
        if name.is_empty() {
            return Err(Localized::new("Enter a name.", "Nama tidak boleh kosong."));
        }
        let tree = Tree::new(self.model);
        let node = match parent {
            Some(id) => Some(tree.node(id).ok_or_else(|| missing(id))?),
            None => None,
        };
        let k = Kind::from_keyword(kind).filter(|_| child_kinds(node.map(Element::keyword)).contains(&kind));
        let Some(k) = k else {
            return Err(match node {
                Some(n) => Localized::new(
                    format!("Cannot add a {kind} inside {}.", n.name()),
                    format!("{kind} tidak bisa ditaruh di dalam {}.", n.name()),
                ),
                None => Localized::new(
                    format!("Cannot add a {kind} at the top level."),
                    format!("{kind} tidak bisa ditaruh di tingkat teratas."),
                ),
            });
        };
        let taken: Vec<&str> = tree
            .children(parent)
            .iter()
            .map(|id| id.rsplit('.').next().unwrap_or(id))
            .collect();
        let id = text::unique_id(&text::id_from_name(name), &taken);
        let statement = text::element_statement(kind, &id, name, &required_props(k, name));
        let (file, new_text, full) = match node {
            None => {
                let new_text = text::append_statement(self.valid_text(self.entry)?, &statement);
                (
                    self.entry.to_string(),
                    text::canonicalize_changes(self.valid_text(self.entry)?, &new_text),
                    id,
                )
            }
            Some(node) => {
                let span = self.element_span(node.id())?;
                let range = self.span_range(span)?;
                let new_text =
                    text::add_child(self.valid_text(&span.file)?, range, &statement).ok_or_else(not_located)?;
                (span.file.clone(), new_text, format!("{}.{id}", node.id()))
            }
        };
        let mut files = vec![(file, new_text)];
        if k == Kind::Container {
            self.omit_everywhere(&full, &mut files)?;
        }
        let wanted = full.clone();
        let mut plan = self.plan(
            Localized::new(format!("Added {name}."), format!("{name} ditambahkan.")),
            Localized::new("Add element", "Menambah elemen"),
            files,
            &|m| match m.element(&wanted).is_some() {
                true => Ok(()),
                false => Err(Localized::new(
                    format!("{wanted} is missing from the model."),
                    format!("{wanted} tidak muncul di model."),
                )),
            },
        )?;
        plan.focus = Some(full);
        Ok(plan)
    }

    /// Container baru belum di-deploy di mana pun: tulis `omit` di setiap environment (SPEC §13, E701), supaya
    /// modelnya tetap valid sampai penggunanya memilih tempat deploy. `files` sudah berisi isi baru file yang
    /// berubah; environment di file itu ditulis di atasnya.
    fn omit_everywhere(&self, container: &str, files: &mut Vec<(String, String)>) -> Result<(), Localized> {
        let Some(spans) = self.model.spans.as_ref() else {
            return Ok(());
        };
        // Dari belakang, supaya posisi environment sebelumnya di file yang sama tidak bergeser.
        let mut envs: Vec<&SourceSpan> = self
            .model
            .environments
            .iter()
            .filter_map(|e| spans.environments.get(&e.id))
            .collect();
        envs.sort_by_key(|s| (s.file.clone(), std::cmp::Reverse((s.line, s.col))));
        for span in envs {
            let valid = self.valid_text(&span.file)?;
            let current = files
                .iter()
                .find(|(f, _)| *f == span.file)
                .map_or(valid.to_string(), |(_, t)| t.clone());
            // Posisi environment dihitung di teks valid; perubahan sebelumnya di file ini selalu di tempat lain
            // (di dalam `system`, atau environment sesudahnya), jadi posisinya dibawa lewat `carry`.
            let range = self.span_range(span)?;
            let range = text::carry(valid, &current, range).ok_or_else(not_located)?;
            let next = text::add_child(&current, range, &format!("omit ::{container};")).ok_or_else(not_located)?;
            match files.iter_mut().find(|(f, _)| *f == span.file) {
                Some(entry) => entry.1 = next,
                None => files.push((span.file.clone(), next)),
            }
        }
        Ok(())
    }

    /// Tambah relasi `from -> to` dengan `op` di akhir file utama. Id relasinya dibuat dari `op` dan tujuannya;
    /// `label` boleh kosong. Fokusnya id relasi baru. [`relation_ops`] memberi `op` yang masuk akal.
    pub fn add_relation(&self, from: &str, to: &str, op: Op, label: &str) -> Result<Plan, Localized> {
        if from == to {
            return Err(Localized::new(
                "An arrow must point to a different element.",
                "Panah harus menuju elemen lain.",
            ));
        }
        for id in [from, to] {
            if find(self.model, id).is_none() {
                return Err(missing(id));
            }
        }
        let taken: Vec<&str> = self.model.relations.iter().map(|r| r.id.as_str()).collect();
        let target = to.rsplit('.').next().unwrap_or(to);
        let mut base = op.as_str().to_string();
        let mut chars = target.chars();
        if let Some(c) = chars.next() {
            base.push(c.to_ascii_uppercase());
            base.extend(chars);
        }
        let id = text::unique_id(&base, &taken);
        // Path absolut supaya tidak bergantung pada isi file utama.
        let statement = text::relation_statement(&id, &format!("::{from}"), &format!("::{to}"), op.as_str(), label);
        let source = self.valid_text(self.entry)?;
        let new_text = text::canonicalize_changes(source, &text::append_statement(source, &statement));
        let wanted = id.clone();
        let mut plan = self.plan(
            Localized::new(
                format!("Added arrow {} → {}.", self.node_name(from), self.node_name(to)),
                format!("Panah {} → {} ditambahkan.", self.node_name(from), self.node_name(to)),
            ),
            Localized::new("Add arrow", "Menambah panah"),
            vec![(self.entry.to_string(), new_text)],
            &|m| match m.relation(&wanted).is_some() {
                true => Ok(()),
                false => Err(Localized::new(
                    "the arrow is missing from the model.",
                    "panahnya tidak muncul di model.",
                )),
            },
        )?;
        plan.focus = Some(id);
        Ok(plan)
    }

    /// Ganti nama tampilan elemen `id`. Tipe dirujuk lewat path, jadi rujukannya tidak ikut berubah.
    pub fn rename_element(&self, id: &str, name: &str) -> Result<Plan, Localized> {
        let name = name.trim().to_string();
        if name.is_empty() {
            return Err(Localized::new("Enter a name.", "Nama tidak boleh kosong."));
        }
        let node = find(self.model, id).ok_or_else(|| missing(id))?;
        let label = Localized::new(
            format!("Renamed {} to {name}.", node.name()),
            format!("{} diganti nama jadi {name}.", node.name()),
        );
        let what = Localized::new("Rename element", "Mengganti nama");
        let span = self.element_span(id)?;
        let source = self.valid_text(&span.file)?;
        let (id_at, name_at) = text::element_parts(source, self.span_range(span)?).ok_or_else(not_located)?;
        let change = match node.name() == name {
            true => None,
            false => text::set_string(source, name_at, id_at.end, &name),
        };
        let Some(change) = change else {
            return Ok(Plan {
                label,
                what,
                files: vec![],
                focus: None,
            });
        };
        let files = vec![(span.file.clone(), text::apply_canonical(source, vec![change]))];
        let wanted = (id.to_string(), name.clone());
        self.plan(
            label,
            what,
            files,
            &|m| match m.element(&wanted.0).is_some_and(|e| e.name() == wanted.1) {
                true => Ok(()),
                false => Err(Localized::new(
                    "the model does not show the new name.",
                    "nama barunya tidak terbaca di model.",
                )),
            },
        )
    }

    /// Yang ikut hilang kalau elemen `id` dihapus: jumlah isinya dan jumlah panah yang menyentuhnya.
    pub fn delete_reach(&self, id: &str) -> (usize, usize) {
        let inside = self
            .model
            .elements
            .iter()
            .filter(|n| n.id() != id && within(n.id(), id))
            .count();
        let relations = self
            .model
            .relations
            .iter()
            .filter(|r| within(&r.from, id) || within(&r.to, id))
            .count();
        (inside, relations)
    }

    /// Statement relasi `ids` yang dibuang, dan `step` flow yang memakainya beserta cabang yang jadi kosong.
    fn relation_cuts(
        &self,
        ids: &[&str],
        cuts: &mut HashMap<String, Vec<(Range<usize>, String)>>,
    ) -> Result<(), Localized> {
        for id in ids {
            let span = self.relation_span(id)?;
            let source = self.valid_text(&span.file)?;
            let range = text::statement_extent(source, self.span_range(span)?);
            cuts.entry(span.file.clone()).or_default().push((range, String::new()));
        }
        for (name, source) in self.valid {
            let edits = text::trim_flows(source, ids);
            if !edits.is_empty() {
                cuts.entry(name.clone()).or_default().extend(edits);
            }
        }
        Ok(())
    }

    /// Isi baru file setelah `cuts` diterapkan. Rentang yang berada di dalam rentang lain dilewati.
    fn cut(&self, cuts: HashMap<String, Vec<(Range<usize>, String)>>) -> Result<Vec<(String, String)>, Localized> {
        let mut planned = Vec::new();
        for (name, mut edits) in cuts {
            let source = self.valid_text(&name)?;
            edits.sort_by_key(|(r, _)| (r.start, std::cmp::Reverse(r.end)));
            let mut kept: Vec<(Range<usize>, String)> = Vec::new();
            for (r, with) in edits {
                match kept.last() {
                    Some((last, _)) if r.start < last.end => {}
                    _ => kept.push((r, with)),
                }
            }
            planned.push((name, text::apply_canonical(source, kept)));
        }
        planned.sort();
        Ok(planned)
    }

    /// Hapus elemen `id` beserta isinya, panah yang menyentuhnya, `step` flow yang memakai panah itu, dan
    /// `extend`, `remove`, `deploy`, serta `omit` yang menunjuknya. Rujukan lain (mis. tipe) harus dibuang sendiri.
    pub fn delete_element(&self, id: &str) -> Result<Plan, Localized> {
        let node = find(self.model, id).ok_or_else(|| missing(id))?;
        let what = Localized::new(format!("Delete {}", node.name()), format!("Menghapus {}", node.name()));
        let mut cuts: HashMap<String, Vec<(Range<usize>, String)>> = HashMap::new();
        let span = self.element_span(id)?;
        let source = self.valid_text(&span.file)?;
        cuts.entry(span.file.clone())
            .or_default()
            .push((text::statement_extent(source, self.span_range(span)?), String::new()));
        let touching: Vec<&str> = self
            .model
            .relations
            .iter()
            .filter(|r| within(&r.from, id) || within(&r.to, id))
            .map(|r| r.id.as_str())
            .collect();
        self.relation_cuts(&touching, &mut cuts)?;

        // Statement yang path-nya menunjuk elemen ini: dicari lewat rujukan yang dicatat compiler.
        let out = self.compiled(&what, &[])?;
        let pointing: HashSet<(String, usize, usize)> = out
            .references
            .iter()
            .filter(|r| within(&r.target, id))
            .map(|r| (out.files[r.span.file as usize].name.clone(), r.span.start, r.span.end))
            .collect();
        for (name, source) in self.valid {
            for stmt in statements(source) {
                let (Stmt::Extend { target: path, span, .. } | Stmt::Remove { target: path, span }) = &stmt else {
                    continue;
                };
                if pointing.contains(&(name.clone(), path.span.start, path.span.end)) {
                    cuts.entry(name.clone())
                        .or_default()
                        .push((text::statement_extent(source, span.start..span.end), String::new()));
                }
            }
            for nested in deploys(source) {
                if pointing.contains(&(name.clone(), nested.0.start, nested.0.end)) {
                    cuts.entry(name.clone())
                        .or_default()
                        .push((text::statement_extent(source, nested.1), String::new()));
                }
            }
        }
        let planned = self.cut(cuts)?;
        let gone = self.model.elements.iter().filter(|n| within(n.id(), id)).count();
        let left = self.model.elements.len() - gone;
        let root = id.to_string();
        self.plan(
            Localized::new(format!("Deleted {}.", node.name()), format!("{} dihapus.", node.name())),
            what,
            planned,
            &|m| match m.elements.len() == left && !m.elements.iter().any(|n| within(n.id(), &root)) {
                true => Ok(()),
                false => Err(Localized::new(
                    "some references to this element require manual removal.",
                    "masih ada yang merujuk elemen itu dengan cara yang tidak bisa dibuang otomatis.",
                )),
            },
        )
    }

    /// Pindahkan elemen `id` ke dalam elemen `to`. Path lengkapnya berubah, jadi semua rujukan ke elemen itu
    /// (ujung relasi, tipe, `extend`, `deploy`, ...) ikut ditulis ulang. Fokusnya id baru elemen itu.
    pub fn move_element(&self, id: &str, to: &str) -> Result<Plan, Localized> {
        let tree = Tree::new(self.model);
        let node = tree.node(id).ok_or_else(|| missing(id))?;
        let target = tree.node(to).ok_or_else(|| missing(to))?;
        if within(to, id) {
            return Err(Localized::new(
                format!("Cannot move {} into itself or one of its children.", node.name()),
                format!("{} tidak bisa dipindah ke dalam dirinya sendiri.", node.name()),
            ));
        }
        if node.parent() == Some(to) {
            return Err(Localized::new(
                format!("{} is already inside {}.", node.name(), target.name()),
                format!("{} sudah berada di dalam {}.", node.name(), target.name()),
            ));
        }
        let allowed = Kind::from_keyword(node.keyword())
            .zip(Kind::from_keyword(target.keyword()))
            .is_some_and(|(k, t)| k.parents().contains(&t));
        if !allowed {
            return Err(Localized::new(
                format!(
                    "Cannot move {} ({}) into {} ({}).",
                    node.name(),
                    node.keyword(),
                    target.name(),
                    target.keyword()
                ),
                format!(
                    "{} tidak bisa berada di dalam {} ({} di dalam {}).",
                    node.name(),
                    target.name(),
                    node.keyword(),
                    target.keyword()
                ),
            ));
        }
        let local = id.rsplit('.').next().unwrap_or(id);
        if tree
            .children(Some(to))
            .iter()
            .any(|c| c.rsplit('.').next() == Some(local))
        {
            return Err(Localized::new(
                format!("{} already contains an element with ID {local}.", target.name()),
                format!("{} sudah punya isi ber-id {local}.", target.name()),
            ));
        }
        let new_id = format!("{to}.{local}");
        let what = Localized::new(format!("Move {}", node.name()), format!("Memindah {}", node.name()));
        let before = self.compiled(&what, &[])?;
        let expected = Shape::of(&before, |x| remap(x, id, &new_id));
        let verify_move = |files: &[(String, String)]| {
            let result = self.compiled(&what, files)?;
            match Shape::of(&result, str::to_string) == expected {
                true => Ok(()),
                false => Err(failed(
                    &what,
                    &Localized::new(
                        "some references require manual updates.",
                        "ada rujukan yang tidak bisa diperbarui otomatis.",
                    ),
                )),
            }
        };
        // Coba dulu dengan path seperti biasa ditulis; kalau ada yang jadi merujuk elemen lain, pakai path absolut.
        let plain = self.plan_move(&before, id, &new_id, to, false)?;
        let files = match verify_move(&plain) {
            Ok(()) => plain,
            Err(_) => {
                let absolute = self.plan_move(&before, id, &new_id, to, true)?;
                verify_move(&absolute)?;
                absolute
            }
        };
        Ok(Plan {
            label: Localized::new(
                format!("Moved {} into {}.", node.name(), target.name()),
                format!("{} dipindah ke {}.", node.name(), target.name()),
            ),
            what,
            files,
            focus: Some(new_id),
        })
    }

    /// Isi baru file untuk memindah `id` ke dalam `to` (jadi `new_id`). `absolute`: semua rujukan yang disentuh
    /// ditulis sebagai path absolut (`::a.b`), termasuk rujukan keluar dari elemen yang dipindah.
    fn plan_move(
        &self,
        before: &Output,
        id: &str,
        new_id: &str,
        to: &str,
        absolute: bool,
    ) -> Result<Vec<(String, String)>, Localized> {
        let path = |x: &str| match absolute {
            true => format!("::{}", remap(x, id, new_id)),
            false => remap(x, id, new_id),
        };
        let span = self.element_span(id)?;
        let target_span = self.element_span(to)?;
        let source = span.file.clone();
        let destination = target_span.file.clone();
        let moved = text::with_semicolon(self.valid_text(&source)?, self.span_range(span)?);

        // Blok yang isinya relatif terhadap elemen yang dipindah: statement-nya sendiri dan `extend`-nya.
        let mut blocks: Vec<(String, Range<usize>)> = vec![(source.clone(), moved.clone())];
        let extensions: HashMap<&String, Vec<(Range<usize>, text::PathAt)>> =
            self.valid.iter().map(|(name, s)| (name, text::extends(s))).collect();
        for (name, list) in &extensions {
            for (extent, at) in list {
                if self.extends_moved(before, name, at, id) {
                    blocks.push(((*name).clone(), extent.clone()));
                }
            }
        }

        let mut edits: HashMap<String, Vec<(Range<usize>, String)>> = HashMap::new();
        for r in &before.references {
            let file = before.files[r.span.file as usize].name.clone();
            let Some(valid) = self.valid.get(&file) else { continue };
            let range = r.span.start..r.span.end;
            let written = &valid[range.clone()];
            let inside = blocks
                .iter()
                .any(|(f, b)| *f == file && b.start <= range.start && range.end <= b.end);
            let points_in = within(&r.target, id);
            // Path di dalam blok yang dipindah relatif terhadap blok itu, jadi tetap benar; kecuali yang merujuk
            // ke luar, yang baru ditulis ulang di percobaan absolut. `this.` selalu tetap benar.
            if inside && (written.starts_with("this") || !absolute) {
                continue;
            }
            if !inside && !points_in {
                continue;
            }
            edits.entry(file).or_default().push((range, path(&r.target)));
        }

        let mut target_at = self.span_range(target_span)?;
        let mut files: Vec<String> = edits.keys().cloned().collect();
        files.extend([source.clone(), destination.clone()]);
        files.sort();
        files.dedup();
        let mut texts: HashMap<String, String> = HashMap::new();
        let mut moved_at = moved.clone();
        for name in files {
            let mut tracked = vec![moved_at.clone(), target_at.clone()];
            let changed = text::apply(
                self.valid_text(&name)?,
                edits.remove(&name).unwrap_or_default(),
                &mut tracked,
            );
            if name == source {
                moved_at = tracked[0].clone();
            }
            if name == destination {
                target_at = tracked[1].clone();
            }
            texts.insert(name, changed);
        }

        // Potong statement-nya dari tempat lama, lalu taruh di dalam tujuan.
        let from_text = &texts[&source];
        let statement = from_text[moved_at.clone()].to_string();
        let mut tracked = [target_at.clone()];
        let removal = text::statement_extent(from_text, moved_at);
        let without = text::apply(from_text, vec![(removal, String::new())], &mut tracked);
        texts.insert(source.clone(), without);
        if destination == source {
            target_at = tracked[0].clone();
        }
        let inserted = text::insert_child(&texts[&destination], target_at, &statement, "").ok_or_else(|| {
            Localized::new(
                "The destination could not be located in the source.",
                "Posisi tujuan tidak ditemukan di teks.",
            )
        })?;
        texts.insert(destination, inserted);
        let mut out: Vec<(String, String)> = texts
            .into_iter()
            .filter(|(name, t)| self.valid.get(name) != Some(t))
            .map(|(name, t)| {
                let formatted = text::canonicalize_changes(&self.valid[&name], &t);
                (name, formatted)
            })
            .collect();
        out.sort();
        Ok(out)
    }

    /// `extend` di file `name` dengan path `at` menunjuk elemen `id` atau isinya.
    fn extends_moved(&self, before: &Output, name: &str, at: &text::PathAt, id: &str) -> bool {
        before.references.iter().any(|r| {
            before.files[r.span.file as usize].name == name
                && r.span.start == at.range.start
                && r.span.end == at.range.end
                && within(&r.target, id)
        })
    }

    /// Ganti label relasi `relation`. Label kosong membuang labelnya. Rencana tanpa file kalau labelnya sudah itu.
    pub fn relabel_relation(&self, relation: &str, label: &str) -> Result<Plan, Localized> {
        let r = self
            .model
            .relation(relation)
            .ok_or_else(|| Localized::new("This arrow no longer exists.", "Panah itu tidak ada lagi."))?;
        let count = self.model.relations.len();
        let name = format!("{} → {}", self.node_name(&r.from), self.node_name(&r.to));
        let span = self.relation_span(relation)?;
        let source = self.valid_text(&span.file)?;
        let parts = text::relation_parts(source, self.span_range(span)?).ok_or_else(|| {
            Localized::new(
                "The arrow could not be located in the source.",
                "Posisi panah tidak ditemukan di teks.",
            )
        })?;
        let (label_text, what) = (
            Localized::new(
                format!("Updated the label for arrow {name}."),
                format!("Label panah {name} diganti."),
            ),
            Localized::new("Edit arrow label", "Mengganti label"),
        );
        let Some(change) = text::set_string(source, parts.label, parts.to.range.end, label) else {
            return Ok(Plan {
                label: label_text,
                what,
                files: vec![],
                focus: None,
            });
        };
        let new_text = text::apply_canonical(source, vec![change]);
        self.plan(
            label_text,
            what,
            vec![(span.file.clone(), new_text)],
            &|m| match m.relations.len() == count {
                true => Ok(()),
                false => Err(Localized::new(
                    "the number of arrows changed.",
                    "jumlah panahnya berubah.",
                )),
            },
        )
    }

    /// Hapus relasi `relation`, beserta `step` flow yang memakainya dan cabang yang jadi kosong karenanya.
    pub fn delete_relation(&self, relation: &str) -> Result<Plan, Localized> {
        let r = self
            .model
            .relation(relation)
            .ok_or_else(|| Localized::new("This arrow no longer exists.", "Panah itu tidak ada lagi."))?;
        let mut cuts = HashMap::new();
        self.relation_cuts(&[relation], &mut cuts)?;
        let planned = self.cut(cuts)?;
        let left = self.model.relations.len() - 1;
        let name = format!("{} → {}", self.node_name(&r.from), self.node_name(&r.to));
        self.plan(
            Localized::new(format!("Deleted arrow {name}."), format!("Panah {name} dihapus.")),
            Localized::new("Delete arrow", "Menghapus panah"),
            planned,
            &|m| match m.relations.len() == left {
                true => Ok(()),
                false => Err(Localized::new(
                    "the number of arrows did not decrease by one.",
                    "jumlah panahnya tidak berkurang satu.",
                )),
            },
        )
    }
}

/// Bentuk model yang harus sama sebelum dan sesudah pemindahan: id elemen, ujung dan label relasi, dan tujuan
/// setiap rujukan. Kalau ada rujukan yang jadi menunjuk elemen lain, bentuknya berbeda.
#[derive(Debug, PartialEq)]
struct Shape {
    elements: Vec<String>,
    relations: Vec<(String, String, String, Option<String>)>,
    references: Vec<String>,
}

impl Shape {
    fn of(out: &Output, remap: impl Fn(&str) -> String) -> Shape {
        let model = out.model.as_ref().expect("checked model");
        let mut elements: Vec<String> = model.elements.iter().map(|e| remap(e.id())).collect();
        let mut relations: Vec<_> = model
            .relations
            .iter()
            .map(|r| (r.id.clone(), remap(&r.from), remap(&r.to), r.label.clone()))
            .collect();
        let mut references: Vec<String> = out.references.iter().map(|r: &Reference| remap(&r.target)).collect();
        elements.sort();
        relations.sort();
        references.sort();
        Shape {
            elements,
            relations,
            references,
        }
    }
}

fn failed(what: &Localized, why: &Localized) -> Localized {
    Localized::new(
        format!("{} failed: {}", what.en, why.en),
        format!("{} tidak jadi: {}", what.id, why.id),
    )
}

fn error_at(what: &Localized, out: &Output, d: &Diagnostic) -> Localized {
    let file = &out.files[d.span.file as usize];
    let (line, col) = file.line_col(d.span.start);
    Localized::new(
        format!(
            "{} failed at {}:{line}:{col}: {} {}",
            what.en, file.name, d.code, d.message
        ),
        format!(
            "{} tidak jadi: hasilnya error di {}:{line}:{col}: {} {}",
            what.id, file.name, d.code, d.message
        ),
    )
}

fn statements(text: &str) -> Vec<Stmt> {
    let mut diagnostics = Vec::new();
    let tokens = crate::lexer::lex(0, text, &mut diagnostics);
    crate::parser::parse(tokens, &mut diagnostics)
}

/// `deploy` dan `omit` di dalam environment (bersarang di `node`): span path container dan rentang statement.
fn deploys(text: &str) -> Vec<(Range<usize>, Range<usize>)> {
    fn walk(stmts: &[Stmt], out: &mut Vec<(Range<usize>, Range<usize>)>) {
        for s in stmts {
            match s {
                Stmt::Deploy { container, span, .. } | Stmt::Omit { container, span } => {
                    out.push((container.span.start..container.span.end, span.start..span.end));
                }
                _ => {
                    if let Some(b) = s.block() {
                        walk(&b.stmts, out);
                    }
                }
            }
        }
    }
    let mut out = Vec::new();
    walk(&statements(text), &mut out);
    out
}

/// Pindahkan `planned` (isi baru beberapa file, dihitung dari `valid`) ke teks yang sedang diketik,
/// `current`. File yang teksnya masih sama dengan versi valid langsung memakai isi barunya. File yang sedang
/// diketik (dan error) menerima perubahannya hanya kalau bagian yang diubah tidak sedang diedit.
pub fn carry(
    what: &Localized,
    valid: &HashMap<String, String>,
    current: &HashMap<String, String>,
    planned: Vec<(String, String)>,
) -> Result<Vec<(String, String)>, Localized> {
    let mut out = Vec::new();
    for (name, new_text) in planned {
        let from = valid.get(&name).ok_or_else(|| {
            Localized::new(
                format!("{name} is missing from the last valid version."),
                format!("{name} tidak ada di versi valid terakhir."),
            )
        })?;
        let now = current
            .get(&name)
            .ok_or_else(|| Localized::new(format!("{name} is not open."), format!("{name} tidak terbuka.")))?;
        let result = if now == from {
            new_text
        } else {
            let conflict = || {
                Localized::new(
                    format!("{} failed. Fix the errors in {name} before trying again.", what.en),
                    format!(
                        "{} tidak jadi: bagian {name} yang perlu diubah sedang diedit dan masih error. Perbaiki error-nya dulu.",
                        what.id
                    ),
                )
            };
            let edits = text::differences(from, &new_text)
                .into_iter()
                .map(|(range, with)| {
                    let range = text::carry(from, now, range).ok_or_else(conflict)?;
                    Ok((range, with))
                })
                .collect::<Result<Vec<_>, Localized>>()?;
            text::apply(now, edits, &mut [])
        };
        out.push((name, result));
    }
    Ok(out)
}
