//! Edit lewat peta: rencana isi baru file untuk menambah, mengganti nama, memindah, dan menghapus elemen dan
//! relasi. Semua dihitung dari teks versi valid terakhir, karena posisi di model menunjuk ke teks itu, lalu
//! diperiksa compiler sebelum dipakai. [`carry`] memindahkan hasilnya ke teks yang sedang diketik.

use std::collections::HashMap;
use std::ops::Range;

use crate::Output;
use crate::ast::{KINDS, Kind};
use crate::code::TYPE_FORMS;
use crate::load::MemLoader;
use crate::map::Tree;
use crate::model::{Edge, Model, SpanOut};

use crate::edit::text;
use crate::i18n::Localized;

/// `id` adalah `root` atau berada di dalamnya.
pub fn within(id: &str, root: &str) -> bool {
    id.strip_prefix(root)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
}

fn is_type_word(name: &str) -> bool {
    let mut bytes = name.bytes();
    bytes.next().is_some_and(|b| b == b'_' || b.is_ascii_alphabetic())
        && bytes.all(|b| b == b'_' || b.is_ascii_alphanumeric())
}

fn type_links(out: &Output, remap: impl Fn(&str) -> String) -> Vec<(Option<String>, String)> {
    let mut links = out
        .type_references
        .iter()
        .map(|r| (r.owner.as_deref().map(&remap), remap(&r.target)))
        .collect::<Vec<_>>();
    links.sort();
    links
}

/// Jenis elemen yang boleh berada langsung di dalam elemen berjenis `kind` (`None`: tingkat teratas), menurut
/// aturan nesting bahasa ([`Kind::allowed_in`]). Jenis yang tidak dikenal tidak punya anak.
pub fn child_kinds(kind: Option<&str>) -> Vec<&'static str> {
    let parent = match kind {
        None => None,
        Some(k) => match Kind::from_keyword(k) {
            Some(k) => Some(k),
            None => return Vec::new(),
        },
    };
    KINDS
        .into_iter()
        .filter(|k| k.allowed_in(parent))
        .map(Kind::as_str)
        .collect()
}

/// Hasil satu edit: isi baru file yang berubah (dihitung dari versi valid), dan apa yang terjadi.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    /// Kalimat untuk Urungkan, mis. "Admin Panel dihapus."
    pub label: Localized,
    /// Nama aksinya, untuk pesan gagal: "Menghapus Admin Panel".
    pub what: Localized,
    pub files: Vec<(String, String)>,
    /// Elemen yang jadi pusat perhatian sesudahnya: yang baru ditambah atau baru dipindah.
    pub focus: Option<String>,
}

/// Proyek seperti yang dilihat edit lewat peta: file utama, isi file saat model valid terakhir dikompilasi
/// (semua file yang dimuat compiler), dan model itu.
pub struct Base<'a> {
    pub entry: &'a str,
    pub valid: &'a HashMap<String, String>,
    pub model: &'a Model,
}

type Check<'c> = dyn Fn(&Model) -> Result<(), Localized> + 'c;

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
    fn span_range(&self, span: &SpanOut) -> Result<Range<usize>, Localized> {
        let text = self.valid_text(&span.file)?;
        Ok(text::offset_at(text, span.line, span.col)..text::offset_at(text, span.end_line, span.end_col))
    }

    fn node_name(&self, id: &str) -> String {
        self.model
            .nodes
            .iter()
            .find(|n| n.id == id)
            .map_or_else(|| id.to_string(), |n| n.name.clone())
    }

    /// Kompilasi versi valid dengan `planned` (isi baru beberapa file), lalu periksa hasilnya.
    pub fn verify(&self, what: &Localized, planned: &[(String, String)], check: &Check) -> Result<(), Localized> {
        let out = self.compiled(what, planned)?;
        check(out.model.as_ref().expect("checked model")).map_err(|why| {
            Localized::new(
                format!("{} failed: {}", what.en, why.en),
                format!("{} tidak jadi: {}", what.id, why.id),
            )
        })
    }

    fn compiled(&self, what: &Localized, planned: &[(String, String)]) -> Result<Output, Localized> {
        let mut texts = self.valid.clone();
        texts.extend(planned.iter().cloned());
        let entry_text = texts.get(self.entry).cloned().unwrap_or_default();
        let out = crate::compile_with(self.entry, &entry_text, &MemLoader { files: texts });
        if let Some(d) = out.diagnostics.iter().find(|d| d.is_error()) {
            let file = &out.files[d.span.file as usize];
            let (line, col) = file.line_col(d.span.start);
            return Err(Localized::new(
                format!("{} failed at {}:{line}:{col}: {}", what.en, file.name, d.message),
                format!(
                    "{} tidak jadi: hasilnya error di {}:{line}:{col}: {}",
                    what.id, file.name, d.message
                ),
            ));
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

    /// Tambah elemen berjenis `kind` bernama `name` di dalam `parent` (`None`: tingkat teratas file utama).
    /// Fokusnya id elemen baru.
    pub fn add_element(&self, parent: Option<&str>, kind: &str, name: &str) -> Result<Plan, Localized> {
        let name = name.trim();
        if name.is_empty() {
            return Err(Localized::new("Enter a name.", "Nama tidak boleh kosong."));
        }
        let tree = Tree::new(self.model);
        let node = match parent {
            Some(id) => Some(tree.node(id).ok_or_else(|| {
                Localized::new(
                    format!("{id} is missing from the map."),
                    format!("{id} tidak ada di peta."),
                )
            })?),
            None => None,
        };
        if !child_kinds(node.map(|n| n.kind)).contains(&kind) {
            return Err(match node {
                Some(n) => Localized::new(
                    format!("Cannot add a {kind} inside {}.", n.name),
                    format!("{kind} tidak bisa ditaruh di dalam {}.", n.name),
                ),
                None => Localized::new(
                    format!("Cannot add a {kind} at the top level."),
                    format!("{kind} tidak bisa ditaruh di tingkat teratas."),
                ),
            });
        }
        let taken: Vec<&str> = tree
            .children(parent)
            .iter()
            .map(|id| id.rsplit(['.', ':']).next().unwrap_or(id))
            .collect();
        let id = text::unique_id(&text::id_from_name(name), &taken);
        let (file, new_text, full) = match node {
            None => {
                let new_text = text::add_top_level(self.valid_text(self.entry)?, kind, &id, name);
                (self.entry.to_string(), new_text, id)
            }
            Some(node) => {
                let span = self.span_range(&node.span)?;
                let new_text =
                    text::add_child(self.valid_text(&node.span.file)?, span, kind, &id, name).ok_or_else(|| {
                        Localized::new(
                            "The element could not be located in the source.",
                            "Posisi elemen tidak ditemukan di teks.",
                        )
                    })?;
                (node.span.file.clone(), new_text, format!("{}.{id}", node.id))
            }
        };
        let wanted = full.clone();
        let mut plan = self.plan(
            Localized::new(format!("Added {name}."), format!("{name} ditambahkan.")),
            Localized::new("Add element", "Menambah elemen"),
            vec![(file, new_text)],
            &|m| match m.nodes.iter().any(|n| n.id == wanted) {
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

    /// Tambah relasi `from -> to` di akhir file utama. `label` boleh kosong.
    pub fn add_relation(&self, from: &str, to: &str, label: &str) -> Result<Plan, Localized> {
        if from == to {
            return Err(Localized::new(
                "An arrow must point to a different element.",
                "Panah harus menuju elemen lain.",
            ));
        }
        for id in [from, to] {
            if !self.model.nodes.iter().any(|n| n.id == id) {
                return Err(Localized::new(
                    format!("{id} is missing from the map."),
                    format!("{id} tidak ada di peta."),
                ));
            }
        }
        let count = self.model.edges.len();
        let new_text = text::add_relation(self.valid_text(self.entry)?, from, to, label);
        self.plan(
            Localized::new(
                format!("Added arrow {} → {}.", self.node_name(from), self.node_name(to)),
                format!("Panah {} → {} ditambahkan.", self.node_name(from), self.node_name(to)),
            ),
            Localized::new("Add arrow", "Menambah panah"),
            vec![(self.entry.to_string(), new_text)],
            &|m| match m.edges.len() == count + 1 {
                true => Ok(()),
                false => Err(Localized::new(
                    "the arrow is missing from the model.",
                    "panahnya tidak muncul di model.",
                )),
            },
        )
    }

    /// Ganti nama tampilan dan semua kata tipe yang terhubung ke elemen `id`.
    pub fn rename_element(&self, id: &str, name: &str) -> Result<Plan, Localized> {
        let name = name.trim().to_string();
        if name.is_empty() {
            return Err(Localized::new("Enter a name.", "Nama tidak boleh kosong."));
        }
        let node = self.model.nodes.iter().find(|n| n.id == id).ok_or_else(|| {
            Localized::new(
                format!("{id} is missing from the map."),
                format!("{id} tidak ada di peta."),
            )
        })?;
        let label = Localized::new(
            format!("Renamed {} to {name}.", node.name),
            format!("{} diganti nama jadi {name}.", node.name),
        );
        let what = Localized::new("Rename element", "Mengganti nama");
        let source = self.valid_text(&node.span.file)?;
        let (id_at, name_at) = text::element_parts(source, self.span_range(&node.span)?).ok_or_else(|| {
            Localized::new(
                "The element could not be located in the source.",
                "Posisi elemen tidak ditemukan di teks.",
            )
        })?;
        let change = match node.name == name {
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
        let mut edits = HashMap::from([(node.span.file.clone(), vec![change])]);
        let modelled_type = node.kind == "code"
            && node
                .code
                .as_ref()
                .and_then(|c| c.form.as_deref())
                .is_some_and(|form| TYPE_FORMS.contains(&form));
        let before = modelled_type.then(|| self.compiled(&what, &[])).transpose()?;
        if let Some(before) = &before {
            let mut seen = std::collections::HashSet::new();
            for reference in before.type_references.iter().filter(|r| r.target == id) {
                if !is_type_word(&name) {
                    return Err(Localized::new(
                        "Enter a single identifier for a type that is in use.",
                        "Masukkan satu pengenal untuk tipe yang sudah dirujuk.",
                    ));
                }
                let span = reference.span;
                if seen.insert((span.file, span.start, span.end)) {
                    edits
                        .entry(before.files[span.file as usize].name.clone())
                        .or_default()
                        .push((span.start..span.end, name.clone()));
                }
            }
        }
        let mut files = edits
            .into_iter()
            .map(|(file, edits)| Ok((file.clone(), text::apply_canonical(self.valid_text(&file)?, edits))))
            .collect::<Result<Vec<_>, Localized>>()?;
        files.sort();
        let after = self.compiled(&what, &files)?;
        if !after
            .model
            .as_ref()
            .expect("checked model")
            .nodes
            .iter()
            .any(|n| n.id == id && n.name == name)
        {
            return Err(Localized::new(
                "the model does not show the new name.",
                "nama barunya tidak terbaca di model.",
            ));
        }
        if let Some(before) = &before
            && type_links(before, str::to_string) != type_links(&after, str::to_string)
        {
            return Err(Localized::new(
                "This name would change which type some strings refer to.",
                "Nama ini mengubah tipe yang dirujuk oleh beberapa string.",
            ));
        }
        Ok(Plan {
            label,
            what,
            files,
            focus: None,
        })
    }

    /// Yang ikut hilang kalau elemen `id` dihapus: jumlah isinya dan jumlah panah yang menyentuhnya.
    pub fn delete_reach(&self, id: &str) -> (usize, usize) {
        let inside = self
            .model
            .nodes
            .iter()
            .filter(|n| n.id != id && within(&n.id, id))
            .count();
        let edges = self
            .model
            .edges
            .iter()
            .filter(|e| within(&e.from, id) || within(&e.to, id))
            .count();
        (inside, edges)
    }

    /// Statement yang dibuang untuk menghapus relasi `edges`, termasuk `step` flow yang merujuknya,
    /// dikelompokkan per file.
    fn relation_cuts(&self, edges: &[&Edge], cuts: &mut HashMap<String, Vec<Range<usize>>>) -> Result<(), Localized> {
        for e in edges {
            let range = self.span_range(&e.span)?;
            let source = self.valid_text(&e.span.file)?;
            cuts.entry(e.span.file.clone())
                .or_default()
                .push(text::statement_extent(source, range));
        }
        // Flow hanya bisa merujuk relasi lewat id eksplisit; id bawaan berbentuk `a->b#0`.
        let named: Vec<&str> = edges
            .iter()
            .filter(|e| !e.id.contains("->"))
            .map(|e| e.id.as_str())
            .collect();
        if named.is_empty() {
            return Ok(());
        }
        for flow in &self.model.flows {
            let source = self.valid_text(&flow.span.file)?;
            let steps = text::steps_to(source, self.span_range(&flow.span)?, &named);
            cuts.entry(flow.span.file.clone()).or_default().extend(steps);
        }
        Ok(())
    }

    /// Isi baru file yang kehilangan rentang di `cuts`.
    fn cut(&self, cuts: HashMap<String, Vec<Range<usize>>>) -> Result<Vec<(String, String)>, Localized> {
        let mut planned = Vec::new();
        for (name, ranges) in cuts {
            let source = self.valid_text(&name)?;
            let edits = text::outermost(ranges)
                .into_iter()
                .map(|r| (r, String::new()))
                .collect();
            planned.push((name, text::apply_canonical(source, edits)));
        }
        planned.sort();
        Ok(planned)
    }

    /// Hapus elemen `id` beserta isinya, panah yang menyentuhnya, `step` flow yang memakai panah itu, dan
    /// `extend` yang mengisinya.
    pub fn delete_element(&self, id: &str) -> Result<Plan, Localized> {
        let node = self.model.nodes.iter().find(|n| n.id == id).ok_or_else(|| {
            Localized::new(
                format!("{id} is missing from the map."),
                format!("{id} tidak ada di peta."),
            )
        })?;
        let mut cuts: HashMap<String, Vec<Range<usize>>> = HashMap::new();
        let source = self.valid_text(&node.span.file)?;
        cuts.entry(node.span.file.clone())
            .or_default()
            .push(text::statement_extent(source, self.span_range(&node.span)?));
        let touching: Vec<&Edge> = self
            .model
            .edges
            .iter()
            .filter(|e| within(&e.from, id) || within(&e.to, id))
            .collect();
        self.relation_cuts(&touching, &mut cuts)?;
        for (name, source) in self.valid {
            for (range, path) in text::extends(source) {
                if within(&path.text, id) {
                    cuts.entry(name.clone())
                        .or_default()
                        .push(text::statement_extent(source, range));
                }
            }
        }
        let planned = self.cut(cuts)?;
        let gone = self.model.nodes.iter().filter(|n| within(&n.id, id)).count();
        let left = self.model.nodes.len() - gone;
        let root = id.to_string();
        self.plan(
            Localized::new(format!("Deleted {}.", node.name), format!("{} dihapus.", node.name)),
            Localized::new(format!("Delete {}", node.name), format!("Menghapus {}", node.name)),
            planned,
            &|m| match m.nodes.len() == left && !m.nodes.iter().any(|n| within(&n.id, &root)) {
                true => Ok(()),
                false => Err(Localized::new(
                    "some references to this element require manual removal.",
                    "masih ada yang merujuk elemen itu dengan cara yang tidak bisa dibuang otomatis.",
                )),
            },
        )
    }

    /// Pindahkan elemen `id` ke dalam elemen `to`. Id lengkapnya berubah, jadi panah dan `extend` yang
    /// merujuknya ikut ditulis ulang. Fokusnya id baru elemen itu.
    pub fn move_element(&self, id: &str, to: &str) -> Result<Plan, Localized> {
        let tree = Tree::new(self.model);
        let node = tree.node(id).ok_or_else(|| {
            Localized::new(
                format!("{id} is missing from the map."),
                format!("{id} tidak ada di peta."),
            )
        })?;
        let target = tree.node(to).ok_or_else(|| {
            Localized::new(
                format!("{to} is missing from the map."),
                format!("{to} tidak ada di peta."),
            )
        })?;
        if within(to, id) {
            return Err(Localized::new(
                format!("Cannot move {} into itself or one of its children.", node.name),
                format!("{} tidak bisa dipindah ke dalam dirinya sendiri.", node.name),
            ));
        }
        if node.parent.as_deref() == Some(to) {
            return Err(Localized::new(
                format!("{} is already inside {}.", node.name, target.name),
                format!("{} sudah berada di dalam {}.", node.name, target.name),
            ));
        }
        if !child_kinds(Some(target.kind)).contains(&node.kind) {
            return Err(Localized::new(
                format!(
                    "Cannot move {} ({}) into {} ({}).",
                    node.name, node.kind, target.name, target.kind
                ),
                format!(
                    "{} tidak bisa berada di dalam {} ({} di dalam {}).",
                    node.name, target.name, node.kind, target.kind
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
                format!("{} already contains an element with ID {local}.", target.name),
                format!("{} sudah punya isi ber-id {local}.", target.name),
            ));
        }
        let new_id = format!("{to}.{local}");
        let remap = |x: &str| match within(x, id) {
            true => format!("{new_id}{}", &x[id.len()..]),
            false => x.to_string(),
        };
        let mut nodes: Vec<String> = self.model.nodes.iter().map(|n| remap(&n.id)).collect();
        let mut sources = self
            .model
            .nodes
            .iter()
            .map(|n| (remap(&n.id), n.source.clone()))
            .collect::<Vec<_>>();
        sources.sort_by(|a, b| a.0.cmp(&b.0));
        let mut edges: Vec<(String, String, Option<String>)> = self
            .model
            .edges
            .iter()
            .map(|e| (remap(&e.from), remap(&e.to), e.label.clone()))
            .collect();
        nodes.sort();
        edges.sort();
        let check = move |m: &Model| {
            let mut got: Vec<String> = m.nodes.iter().map(|n| n.id.clone()).collect();
            let mut got_edges: Vec<(String, String, Option<String>)> = m
                .edges
                .iter()
                .map(|e| (e.from.clone(), e.to.clone(), e.label.clone()))
                .collect();
            got.sort();
            got_edges.sort();
            let mut got_sources = m
                .nodes
                .iter()
                .map(|n| (n.id.clone(), n.source.clone()))
                .collect::<Vec<_>>();
            got_sources.sort_by(|a, b| a.0.cmp(&b.0));
            match got == nodes && got_edges == edges && got_sources == sources {
                true => Ok(()),
                false => Err(Localized::new(
                    "some references require manual updates.",
                    "ada rujukan yang tidak bisa diperbarui otomatis.",
                )),
            }
        };
        let what = Localized::new(format!("Move {}", node.name), format!("Memindah {}", node.name));
        let links = type_links(&self.compiled(&what, &[])?, remap);
        let verify_move = |files: &[(String, String)]| {
            let result = self.compiled(&what, files)?;
            check(result.model.as_ref().expect("checked model"))?;
            if type_links(&result, str::to_string) != links {
                return Err(Localized::new(
                    "The move would change which type some strings refer to.",
                    "Pemindahan ini mengubah tipe yang dirujuk oleh beberapa string.",
                ));
            }
            Ok(())
        };
        // Coba dulu dengan path seperti biasa ditulis; kalau ada yang jadi merujuk elemen lain, pakai path absolut.
        let plain = self.plan_move(id, &new_id, to, false)?;
        let files = match verify_move(&plain) {
            Ok(()) => plain,
            Err(_) => {
                let absolute = self.plan_move(id, &new_id, to, true)?;
                verify_move(&absolute)?;
                absolute
            }
        };
        Ok(Plan {
            label: Localized::new(
                format!("Moved {} into {}.", node.name, target.name),
                format!("{} dipindah ke {}.", node.name, target.name),
            ),
            what,
            files,
            focus: Some(new_id),
        })
    }

    /// Isi baru file untuk memindah `id` ke dalam `to` (jadi `new_id`). `absolute`: semua rujukan yang
    /// disentuh ditulis sebagai path absolut (`::a.b`), termasuk rujukan keluar dari elemen yang dipindah.
    fn plan_move(&self, id: &str, new_id: &str, to: &str, absolute: bool) -> Result<Vec<(String, String)>, Localized> {
        let remap = |x: &str| match within(x, id) {
            true => format!("{new_id}{}", &x[id.len()..]),
            false => x.to_string(),
        };
        let path = |x: &str| match absolute {
            true => format!("::{}", remap(x)),
            false => remap(x),
        };
        let model = self.model;
        let node = model
            .nodes
            .iter()
            .find(|n| n.id == id)
            .ok_or_else(|| Localized::new("Element not found.", "Elemen tidak ditemukan."))?;
        let target = model
            .nodes
            .iter()
            .find(|n| n.id == to)
            .ok_or_else(|| Localized::new("Destination not found.", "Tujuan tidak ditemukan."))?;
        let source = node.span.file.clone();
        let destination = target.span.file.clone();
        let moved = text::with_semicolon(self.valid_text(&source)?, self.span_range(&node.span)?);

        let mut edits: HashMap<String, Vec<(Range<usize>, String)>> = HashMap::new();
        if source != destination {
            edits.insert(
                source.clone(),
                text::rebase_sources(&source, &destination, self.valid_text(&source)?, moved.clone()),
            );
        }
        let extensions = self
            .valid
            .iter()
            .map(|(name, source)| (name, text::extends(source)))
            .collect::<HashMap<_, _>>();
        for e in &model.edges {
            let range = self.span_range(&e.span)?;
            let inside = (e.span.file == source && range.start >= moved.start && range.end <= moved.end)
                || extensions.get(&e.span.file).is_some_and(|entries| {
                    entries.iter().any(|(extent, at)| {
                        within(&at.text, id) && extent.start <= range.start && range.end <= extent.end
                    })
                });
            let touches = within(&e.from, id) || within(&e.to, id);
            // Path di dalam blok yang dipindah relatif terhadap blok itu, jadi tetap benar; kecuali yang
            // merujuk ke luar, yang baru ditulis ulang di percobaan absolut.
            if !(touches && !inside) && !(absolute && inside) {
                continue;
            }
            let parts = text::relation_parts(self.valid_text(&e.span.file)?, range).ok_or_else(|| {
                Localized::new(
                    "The arrow could not be located in the source.",
                    "Posisi panah tidak ditemukan di teks.",
                )
            })?;
            for (at, end) in [(parts.from, &e.from), (parts.to, &e.to)] {
                if inside && within(&at.text, "this") {
                    continue;
                }
                if within(end, id) || (absolute && inside) {
                    edits
                        .entry(e.span.file.clone())
                        .or_default()
                        .push((at.range, path(end)));
                }
            }
        }
        for (name, extends) in extensions {
            for (_, at) in extends {
                if within(&at.text, id) {
                    edits.entry(name.clone()).or_default().push((at.range, path(&at.text)));
                }
            }
        }

        let mut target_at = self.span_range(&target.span)?;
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

    /// Ganti label relasi `edge`. Label kosong membuang labelnya. Rencana tanpa file kalau labelnya sudah itu.
    pub fn relabel_relation(&self, edge: &str, label: &str) -> Result<Plan, Localized> {
        let e = self
            .model
            .edges
            .iter()
            .find(|e| e.id == edge)
            .ok_or_else(|| Localized::new("This arrow no longer exists.", "Panah itu tidak ada lagi."))?;
        let count = self.model.edges.len();
        let name = format!("{} → {}", self.node_name(&e.from), self.node_name(&e.to));
        let source = self.valid_text(&e.span.file)?;
        let parts = text::relation_parts(source, self.span_range(&e.span)?).ok_or_else(|| {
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
            vec![(e.span.file.clone(), new_text)],
            &|m| match m.edges.len() == count {
                true => Ok(()),
                false => Err(Localized::new(
                    "the number of arrows changed.",
                    "jumlah panahnya berubah.",
                )),
            },
        )
    }

    /// Hapus relasi `edge`, beserta `step` flow yang memakainya.
    pub fn delete_relation(&self, edge: &str) -> Result<Plan, Localized> {
        let e = self
            .model
            .edges
            .iter()
            .find(|e| e.id == edge)
            .ok_or_else(|| Localized::new("This arrow no longer exists.", "Panah itu tidak ada lagi."))?;
        let mut cuts = HashMap::new();
        self.relation_cuts(&[e], &mut cuts)?;
        let planned = self.cut(cuts)?;
        let left = self.model.edges.len() - 1;
        let name = format!("{} → {}", self.node_name(&e.from), self.node_name(&e.to));
        self.plan(
            Localized::new(format!("Deleted arrow {name}."), format!("Panah {name} dihapus.")),
            Localized::new("Delete arrow", "Menghapus panah"),
            planned,
            &|m| match m.edges.len() == left {
                true => Ok(()),
                false => Err(Localized::new(
                    "the number of arrows did not decrease by one.",
                    "jumlah panahnya tidak berkurang satu.",
                )),
            },
        )
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    const SHOP: &str = "\
system toko \"Toko\" {
  container web \"Web\";
  container api \"API\" {
    component order \"Order\";
  }
  container db \"DB\";
}
person p \"Pembeli\";
belanja: p -> toko.web \"Belanja\";
simpan: toko.api.order -> toko.db \"Simpan\";
flow beli \"Beli\" {
  step belanja;
  step simpan;
}
extend toko.api.order { description \"Pesanan\"; }
";

    fn base(texts: &HashMap<String, String>) -> (Model, HashMap<String, String>) {
        let out = crate::compile_with("main.dim", &texts["main.dim"], &MemLoader { files: texts.clone() });
        assert!(!out.has_errors(), "{}", out.render_diagnostics());
        (out.model.unwrap(), texts.clone())
    }

    fn files(main: &str) -> HashMap<String, String> {
        HashMap::from([("main.dim".to_string(), main.to_string())])
    }

    fn after(plan: &Plan, valid: &HashMap<String, String>) -> Model {
        applied(plan, valid).0
    }

    /// Model dan teks sesudah `plan` ditulis, sebagai dasar edit berikutnya.
    fn applied(plan: &Plan, valid: &HashMap<String, String>) -> (Model, HashMap<String, String>) {
        let mut texts = valid.clone();
        texts.extend(plan.files.iter().cloned());
        base(&texts)
    }

    #[test]
    fn add_rename_and_relate() {
        let (model, valid) = base(&files(SHOP));
        let b = Base {
            entry: "main.dim",
            valid: &valid,
            model: &model,
        };
        let plan = b.add_element(Some("toko"), "container", "Admin Panel").unwrap();
        assert_eq!(plan.focus.as_deref(), Some("toko.admin_panel"));
        assert_eq!(plan.label.id, "Admin Panel ditambahkan.");
        assert!(after(&plan, &valid).nodes.iter().any(|n| n.id == "toko.admin_panel"));
        assert!(b.add_element(Some("toko"), "system", "X").is_err());
        assert!(b.add_element(None, "person", "  ").is_err());

        let plan = b.rename_element("toko.web", "Toko Web").unwrap();
        assert!(
            after(&plan, &valid)
                .nodes
                .iter()
                .any(|n| n.id == "toko.web" && n.name == "Toko Web")
        );
        assert!(b.rename_element("toko.web", "Web").unwrap().files.is_empty());

        let plan = b.add_relation("p", "toko.api", "Lihat").unwrap();
        assert_eq!(after(&plan, &valid).edges.len(), 3);
        assert!(b.add_relation("p", "p", "").is_err());
    }

    #[test]
    fn delete_takes_relations_steps_and_extends_with_it() {
        let (model, valid) = base(&files(SHOP));
        let b = Base {
            entry: "main.dim",
            valid: &valid,
            model: &model,
        };
        assert_eq!(b.delete_reach("toko.api"), (1, 1));
        let plan = b.delete_element("toko.api").unwrap();
        let text = &plan.files[0].1;
        assert!(!text.contains("simpan:"), "{text}");
        assert!(!text.contains("step simpan"), "{text}");
        assert!(!text.contains("extend toko.api"), "{text}");
        let m = after(&plan, &valid);
        assert!(!m.nodes.iter().any(|n| within(&n.id, "toko.api")));
        assert_eq!(m.flows[0].steps.len(), 1);

        let plan = b.delete_relation("belanja").unwrap();
        assert_eq!(after(&plan, &valid).edges.len(), 1);
    }

    #[test]
    fn move_rewrites_references() {
        let (model, valid) = base(&files(SHOP));
        let b = Base {
            entry: "main.dim",
            valid: &valid,
            model: &model,
        };
        let plan = b.move_element("toko.api.order", "toko.web").unwrap();
        assert_eq!(plan.focus.as_deref(), Some("toko.web.order"));
        let m = after(&plan, &valid);
        assert!(m.nodes.iter().any(|n| n.id == "toko.web.order"));
        assert!(m.edges.iter().any(|e| e.from == "toko.web.order" && e.to == "toko.db"));
        assert!(b.move_element("toko.api", "toko.api.order").is_err());
        assert!(b.move_element("toko.web", "p").is_err());
    }

    #[test]
    fn removing_an_arrow_label_formats_only_the_arrow() {
        let (model, valid) = base(&files("person  p;\nsystem  s;\nr : p->s \"Found\";\n"));
        let editor = Base {
            entry: "main.dim",
            valid: &valid,
            model: &model,
        };
        let plan = editor.relabel_relation("r", "").unwrap();
        assert_eq!(plan.files[0].1, "person  p;\nsystem  s;\nr: p -> s;\n");
    }

    #[test]
    fn rename_type_updates_only_connected_words_across_files() {
        let valid = HashMap::from([
            ("main.dim".to_string(), "dim \"0.5\";\nimport \"types.dim\";\nimport \"api.dim\";\n".to_string()),
            ("types.dim".to_string(), concat!(
                "system shop {\n",
                "  container server {\n",
                "    component contracts {\n",
                "      code order \"Order\" {form struct}\n",
                "\t\tcode  other \"Other\" { form struct; } // Untouched\n",
                "    }\n  }\n}\n",
            ).to_string()),
            ("api.dim".to_string(), concat!(
                "import \"types.dim\";\n",
                "extend shop.server.contracts {\n",
                "  code call \"call()\" { form function; param p \"Pair<Order, OrderItem>\" \"Order\"; returns \"Order\" }\n",
                "\tcode  x \"Order string\" { form function; }\n",
                "}\n",
            ).to_string()),
        ]);
        let (model, valid) = base(&valid);
        let editor = Base {
            entry: "main.dim",
            valid: &valid,
            model: &model,
        };
        let plan = editor
            .rename_element("shop.server.contracts.order", "Purchase")
            .unwrap();
        assert_eq!(plan.files.len(), 2);
        let texts = plan.files.into_iter().collect::<HashMap<_, _>>();
        assert!(texts["types.dim"].contains("      code order \"Purchase\" { form struct }\n"));
        assert!(texts["types.dim"].contains("\t\tcode  other \"Other\" { form struct; } // Untouched\n"));
        assert!(texts["api.dim"].contains("param p \"Pair<Purchase, OrderItem>\" \"Order\";"));
        assert!(texts["api.dim"].contains("returns \"Purchase\";"));
        assert!(texts["api.dim"].contains("\tcode  x \"Order string\" { form function; }\n"));
        assert!(editor.rename_element("shop.server.contracts.order", "Other").is_err());
        assert!(
            editor
                .rename_element("shop.server.contracts.order", "Order Item")
                .is_err()
        );
        assert!(
            editor
                .rename_element("shop.server.contracts.order", "OrderItem")
                .is_err()
        );
    }

    #[test]
    fn move_preserves_this_type_links_and_source_locations_across_files() {
        let valid = HashMap::from([
            (
                "main.dim".to_string(),
                "import \"from/old.dim\";\nimport \"to/deep/new.dim\";\n".to_string(),
            ),
            (
                "from/old.dim".to_string(),
                concat!(
                    "system shop {\n",
                    "  container api {\n",
                    "    component orders {\n",
                    "      code order \"Order\" { form struct; source \"../src/order.rs:12\" }\n",
                    "      code call \"call()\" { form function; returns \"Order\" }\n",
                    "      this.call -> this.order;\n",
                    "    }\n  }\n}\n",
                )
                .to_string(),
            ),
            (
                "to/deep/new.dim".to_string(),
                "system target { container api; }\n".to_string(),
            ),
        ]);
        let (model, valid) = base(&valid);
        let editor = Base {
            entry: "main.dim",
            valid: &valid,
            model: &model,
        };
        let plan = editor.move_element("shop.api.orders", "target.api").unwrap();
        let (model, texts) = applied(&plan, &valid);
        let order = model.nodes.iter().find(|n| n.id == "target.api.orders.order").unwrap();
        let source = order.source.as_ref().unwrap();
        assert_eq!(source.path.as_deref(), Some("src/order.rs"));
        assert_eq!(source.line, Some(12));
        assert!(texts["to/deep/new.dim"].contains("source \"../../src/order.rs:12\""));
        assert!(texts["to/deep/new.dim"].contains("this.call -> this.order;"));
        assert!(
            texts["from/old.dim"].contains("  container api;\n"),
            "{}",
            texts["from/old.dim"]
        );
    }

    #[test]
    fn nesting_follows_the_language() {
        assert_eq!(child_kinds(None), ["system", "person"]);
        assert_eq!(child_kinds(Some("system")), ["container"]);
        assert_eq!(child_kinds(Some("container")), ["component"]);
        assert_eq!(child_kinds(Some("component")), ["component", "code"]);
        assert_eq!(child_kinds(Some("code")), ["code"]);
        assert!(child_kinds(Some("person")).is_empty());
        assert!(child_kinds(Some("box")).is_empty());

        let (model, valid) = base(&files(SHOP));
        let b = Base {
            entry: "main.dim",
            valid: &valid,
            model: &model,
        };
        let plan = b.add_element(Some("toko.api.order"), "component", "Diskon").unwrap();
        assert!(
            after(&plan, &valid)
                .nodes
                .iter()
                .any(|n| n.id == "toko.api.order.diskon")
        );
        let plan = b.add_element(Some("toko.api.order"), "code", "simpan()").unwrap();
        let (model, valid) = applied(&plan, &valid);
        let b = Base {
            entry: "main.dim",
            valid: &valid,
            model: &model,
        };
        let plan = b
            .add_element(Some("toko.api.order.simpan"), "code", "validasi()")
            .unwrap();
        assert!(
            after(&plan, &valid)
                .nodes
                .iter()
                .any(|n| n.id == "toko.api.order.simpan.validasi")
        );
        assert!(b.add_element(Some("toko.api.order.simpan"), "component", "X").is_err());

        let plan = b.move_element("toko.api.order", "toko.web").unwrap();
        let (model, valid) = applied(&plan, &valid);
        let b = Base {
            entry: "main.dim",
            valid: &valid,
            model: &model,
        };
        let plan = b.add_element(Some("toko.api"), "component", "Bayar").unwrap();
        let (model, valid) = applied(&plan, &valid);
        let b = Base {
            entry: "main.dim",
            valid: &valid,
            model: &model,
        };
        let plan = b.move_element("toko.web.order", "toko.api.bayar").unwrap();
        assert_eq!(plan.focus.as_deref(), Some("toko.api.bayar.order"));
        assert!(
            after(&plan, &valid)
                .nodes
                .iter()
                .any(|n| n.id == "toko.api.bayar.order.simpan")
        );
    }

    #[test]
    fn a_plan_carries_over_typing_elsewhere_but_not_over_the_same_lines() {
        let (model, valid) = base(&files(SHOP));
        let b = Base {
            entry: "main.dim",
            valid: &valid,
            model: &model,
        };
        let plan = b.rename_element("toko.db", "Postgres").unwrap();
        // Typing that breaks the last lines leaves the element's line alone.
        let typed = files(&format!("{SHOP}system rusak {{\n"));
        let out = carry(&plan.what, &valid, &typed, plan.files.clone()).unwrap();
        assert!(out[0].1.contains("container db \"Postgres\";"));
        assert!(out[0].1.ends_with("system rusak {\n"));
        // Typing on the element's own line refuses it.
        let typed = files(&SHOP.replace("container db \"DB\";", "container db \"DB"));
        assert!(carry(&plan.what, &valid, &typed, plan.files).is_err());
    }
}
