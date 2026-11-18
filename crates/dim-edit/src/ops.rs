//! Edit lewat peta: rencana isi baru file untuk menambah, mengganti nama, memindah, dan menghapus elemen dan
//! relasi. Semua dihitung dari teks versi valid terakhir, karena posisi di model menunjuk ke teks itu, lalu
//! diperiksa compiler sebelum dipakai. [`carry`] memindahkan hasilnya ke teks yang sedang diketik.

use std::collections::HashMap;
use std::ops::Range;

use dim::ast::{KINDS, Kind};
use dim::load::MemLoader;
use dim::model::{Edge, Model, SpanOut};
use dim_map::Tree;

use crate::text;

/// `id` adalah `root` atau berada di dalamnya.
pub fn within(id: &str, root: &str) -> bool {
    id.strip_prefix(root)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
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
    pub label: String,
    /// Nama aksinya, untuk pesan gagal: "Menghapus Admin Panel".
    pub what: String,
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

type Check<'c> = dyn Fn(&Model) -> Result<(), String> + 'c;

impl Base<'_> {
    fn valid_text(&self, file: &str) -> Result<&str, String> {
        self.valid
            .get(file)
            .map(String::as_str)
            .ok_or_else(|| format!("{file} tidak ada di versi valid terakhir."))
    }

    /// Rentang byte `span` di teks versi valid terakhir.
    fn span_range(&self, span: &SpanOut) -> Result<Range<usize>, String> {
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
    pub fn verify(&self, what: &str, planned: &[(String, String)], check: &Check) -> Result<(), String> {
        let mut texts = self.valid.clone();
        texts.extend(planned.iter().cloned());
        let entry_text = texts.get(self.entry).cloned().unwrap_or_default();
        let out = dim::compile_with(self.entry, &entry_text, &MemLoader { files: texts });
        if let Some(d) = out.diagnostics.iter().find(|d| d.is_error()) {
            let file = &out.files[d.span.file as usize];
            let (line, col) = file.line_col(d.span.start);
            return Err(format!(
                "{what} tidak jadi: hasilnya error di {}:{line}:{col}: {}",
                file.name, d.message
            ));
        }
        let model = out
            .model
            .ok_or_else(|| format!("{what} tidak jadi: hasilnya tidak bisa dibaca."))?;
        check(&model).map_err(|why| format!("{what} tidak jadi: {why}"))
    }

    fn plan(&self, label: String, what: String, files: Vec<(String, String)>, check: &Check) -> Result<Plan, String> {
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
    pub fn add_element(&self, parent: Option<&str>, kind: &str, name: &str) -> Result<Plan, String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("Nama tidak boleh kosong.".into());
        }
        let tree = Tree::new(self.model);
        let node = match parent {
            Some(id) => Some(tree.node(id).ok_or_else(|| format!("{id} tidak ada di peta."))?),
            None => None,
        };
        if !child_kinds(node.map(|n| n.kind)).contains(&kind) {
            return Err(match node {
                Some(n) => format!("{kind} tidak bisa ditaruh di dalam {}.", n.name),
                None => format!("{kind} tidak bisa ditaruh di tingkat teratas."),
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
                let new_text = text::add_child(self.valid_text(&node.span.file)?, span, kind, &id, name)
                    .ok_or("Posisi elemen tidak ditemukan di teks.")?;
                (node.span.file.clone(), new_text, format!("{}.{id}", node.id))
            }
        };
        let wanted = full.clone();
        let mut plan = self.plan(
            format!("{name} ditambahkan."),
            "Menambah elemen".into(),
            vec![(file, new_text)],
            &|m| match m.nodes.iter().any(|n| n.id == wanted) {
                true => Ok(()),
                false => Err(format!("{wanted} tidak muncul di model.")),
            },
        )?;
        plan.focus = Some(full);
        Ok(plan)
    }

    /// Tambah relasi `from -> to` di akhir file utama. `label` boleh kosong.
    pub fn add_relation(&self, from: &str, to: &str, label: &str) -> Result<Plan, String> {
        if from == to {
            return Err("Panah harus menuju elemen lain.".into());
        }
        for id in [from, to] {
            if !self.model.nodes.iter().any(|n| n.id == id) {
                return Err(format!("{id} tidak ada di peta."));
            }
        }
        let count = self.model.edges.len();
        let new_text = text::add_relation(self.valid_text(self.entry)?, from, to, label);
        self.plan(
            format!("Panah {} → {} ditambahkan.", self.node_name(from), self.node_name(to)),
            "Menambah panah".into(),
            vec![(self.entry.to_string(), new_text)],
            &|m| match m.edges.len() == count + 1 {
                true => Ok(()),
                false => Err("panahnya tidak muncul di model.".into()),
            },
        )
    }

    /// Ganti nama tampilan elemen `id`. Id-nya tetap, jadi semua rujukan tetap tersambung. Rencana tanpa file
    /// kalau namanya sudah itu.
    pub fn rename_element(&self, id: &str, name: &str) -> Result<Plan, String> {
        let name = name.trim().to_string();
        if name.is_empty() {
            return Err("Nama tidak boleh kosong.".into());
        }
        let node = self
            .model
            .nodes
            .iter()
            .find(|n| n.id == id)
            .ok_or_else(|| format!("{id} tidak ada di peta."))?;
        let label = format!("{} diganti nama jadi {name}.", node.name);
        let what = "Mengganti nama".to_string();
        let source = self.valid_text(&node.span.file)?;
        let (id_at, name_at) = text::element_parts(source, self.span_range(&node.span)?)
            .ok_or("Posisi elemen tidak ditemukan di teks.")?;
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
        let new_text = text::apply(source, vec![change], &mut []);
        let wanted = (id.to_string(), name.clone());
        self.plan(label, what, vec![(node.span.file.clone(), new_text)], &|m| match m
            .nodes
            .iter()
            .any(|n| n.id == wanted.0 && n.name == wanted.1)
        {
            true => Ok(()),
            false => Err("nama barunya tidak terbaca di model.".into()),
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
    fn relation_cuts(&self, edges: &[&Edge], cuts: &mut HashMap<String, Vec<Range<usize>>>) -> Result<(), String> {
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
    fn cut(&self, cuts: HashMap<String, Vec<Range<usize>>>) -> Result<Vec<(String, String)>, String> {
        let mut planned = Vec::new();
        for (name, ranges) in cuts {
            let source = self.valid_text(&name)?;
            let edits = text::outermost(ranges)
                .into_iter()
                .map(|r| (r, String::new()))
                .collect();
            planned.push((name, text::apply(source, edits, &mut [])));
        }
        planned.sort();
        Ok(planned)
    }

    /// Hapus elemen `id` beserta isinya, panah yang menyentuhnya, `step` flow yang memakai panah itu, dan
    /// `extend` yang mengisinya.
    pub fn delete_element(&self, id: &str) -> Result<Plan, String> {
        let node = self
            .model
            .nodes
            .iter()
            .find(|n| n.id == id)
            .ok_or_else(|| format!("{id} tidak ada di peta."))?;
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
            format!("{} dihapus.", node.name),
            format!("Menghapus {}", node.name),
            planned,
            &|m| match m.nodes.len() == left && !m.nodes.iter().any(|n| within(&n.id, &root)) {
                true => Ok(()),
                false => Err("masih ada yang merujuk elemen itu dengan cara yang tidak bisa dibuang otomatis.".into()),
            },
        )
    }

    /// Pindahkan elemen `id` ke dalam elemen `to`. Id lengkapnya berubah, jadi panah dan `extend` yang
    /// merujuknya ikut ditulis ulang. Fokusnya id baru elemen itu.
    pub fn move_element(&self, id: &str, to: &str) -> Result<Plan, String> {
        let tree = Tree::new(self.model);
        let node = tree.node(id).ok_or_else(|| format!("{id} tidak ada di peta."))?;
        let target = tree.node(to).ok_or_else(|| format!("{to} tidak ada di peta."))?;
        if within(to, id) {
            return Err(format!("{} tidak bisa dipindah ke dalam dirinya sendiri.", node.name));
        }
        if node.parent.as_deref() == Some(to) {
            return Err(format!("{} sudah berada di dalam {}.", node.name, target.name));
        }
        if !child_kinds(Some(target.kind)).contains(&node.kind) {
            return Err(format!(
                "{} tidak bisa berada di dalam {} ({} di dalam {}).",
                node.name, target.name, node.kind, target.kind
            ));
        }
        let local = id.rsplit('.').next().unwrap_or(id);
        if tree
            .children(Some(to))
            .iter()
            .any(|c| c.rsplit('.').next() == Some(local))
        {
            return Err(format!("{} sudah punya isi ber-id {local}.", target.name));
        }
        let new_id = format!("{to}.{local}");
        let remap = |x: &str| match within(x, id) {
            true => format!("{new_id}{}", &x[id.len()..]),
            false => x.to_string(),
        };
        let mut nodes: Vec<String> = self.model.nodes.iter().map(|n| remap(&n.id)).collect();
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
            match got == nodes && got_edges == edges {
                true => Ok(()),
                false => Err("ada rujukan yang tidak bisa diperbarui otomatis.".into()),
            }
        };
        let what = format!("Memindah {}", node.name);
        // Coba dulu dengan path seperti biasa ditulis; kalau ada yang jadi merujuk elemen lain, pakai path absolut.
        let plain = self.plan_move(id, &new_id, to, false)?;
        let files = match self.verify(&what, &plain, &check) {
            Ok(()) => plain,
            Err(_) => self.plan_move(id, &new_id, to, true)?,
        };
        let mut plan = self.plan(
            format!("{} dipindah ke {}.", node.name, target.name),
            what,
            files,
            &check,
        )?;
        plan.focus = Some(new_id);
        Ok(plan)
    }

    /// Isi baru file untuk memindah `id` ke dalam `to` (jadi `new_id`). `absolute`: semua rujukan yang
    /// disentuh ditulis sebagai path absolut (`::a.b`), termasuk rujukan keluar dari elemen yang dipindah.
    fn plan_move(&self, id: &str, new_id: &str, to: &str, absolute: bool) -> Result<Vec<(String, String)>, String> {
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
            .ok_or("Elemen tidak ditemukan.")?;
        let target = model
            .nodes
            .iter()
            .find(|n| n.id == to)
            .ok_or("Tujuan tidak ditemukan.")?;
        let source = node.span.file.clone();
        let moved = text::with_semicolon(self.valid_text(&source)?, self.span_range(&node.span)?);

        let mut edits: HashMap<String, Vec<(Range<usize>, String)>> = HashMap::new();
        for e in &model.edges {
            let range = self.span_range(&e.span)?;
            let inside = e.span.file == source && range.start >= moved.start && range.end <= moved.end;
            let touches = within(&e.from, id) || within(&e.to, id);
            // Path di dalam blok yang dipindah relatif terhadap blok itu, jadi tetap benar; kecuali yang
            // merujuk ke luar, yang baru ditulis ulang di percobaan absolut.
            if !(touches && !inside) && !(absolute && inside) {
                continue;
            }
            let parts = text::relation_parts(self.valid_text(&e.span.file)?, range)
                .ok_or("Posisi panah tidak ditemukan di teks.")?;
            for (at, end) in [(parts.from, &e.from), (parts.to, &e.to)] {
                if within(end, id) || (absolute && inside) {
                    edits
                        .entry(e.span.file.clone())
                        .or_default()
                        .push((at.range, path(end)));
                }
            }
        }
        for (name, source) in self.valid {
            for (_, at) in text::extends(source) {
                if within(&at.text, id) {
                    edits.entry(name.clone()).or_default().push((at.range, path(&at.text)));
                }
            }
        }

        let mut target_at = self.span_range(&target.span)?;
        let destination = target.span.file.clone();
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
        let indent: String = from_text[..moved_at.start]
            .rsplit('\n')
            .next()
            .unwrap_or("")
            .chars()
            .take_while(|c| c.is_whitespace())
            .collect();
        let mut tracked = [target_at.clone()];
        let removal = text::statement_extent(from_text, moved_at);
        let without = text::apply(from_text, vec![(removal, String::new())], &mut tracked);
        texts.insert(source.clone(), without);
        if destination == source {
            target_at = tracked[0].clone();
        }
        let inserted = text::insert_child(&texts[&destination], target_at, &statement, &indent)
            .ok_or("Posisi tujuan tidak ditemukan di teks.")?;
        texts.insert(destination, inserted);
        let mut out: Vec<(String, String)> = texts
            .into_iter()
            .filter(|(name, t)| self.valid.get(name) != Some(t))
            .collect();
        out.sort();
        Ok(out)
    }

    /// Ganti label relasi `edge`. Label kosong membuang labelnya. Rencana tanpa file kalau labelnya sudah itu.
    pub fn relabel_relation(&self, edge: &str, label: &str) -> Result<Plan, String> {
        let e = self
            .model
            .edges
            .iter()
            .find(|e| e.id == edge)
            .ok_or("Panah itu tidak ada lagi.")?;
        let count = self.model.edges.len();
        let name = format!("{} → {}", self.node_name(&e.from), self.node_name(&e.to));
        let source = self.valid_text(&e.span.file)?;
        let parts =
            text::relation_parts(source, self.span_range(&e.span)?).ok_or("Posisi panah tidak ditemukan di teks.")?;
        let (label_text, what) = (format!("Label panah {name} diganti."), "Mengganti label".to_string());
        let Some(change) = text::set_string(source, parts.label, parts.to.range.end, label) else {
            return Ok(Plan {
                label: label_text,
                what,
                files: vec![],
                focus: None,
            });
        };
        let new_text = text::apply(source, vec![change], &mut []);
        self.plan(
            label_text,
            what,
            vec![(e.span.file.clone(), new_text)],
            &|m| match m.edges.len() == count {
                true => Ok(()),
                false => Err("jumlah panahnya berubah.".into()),
            },
        )
    }

    /// Hapus relasi `edge`, beserta `step` flow yang memakainya.
    pub fn delete_relation(&self, edge: &str) -> Result<Plan, String> {
        let e = self
            .model
            .edges
            .iter()
            .find(|e| e.id == edge)
            .ok_or("Panah itu tidak ada lagi.")?;
        let mut cuts = HashMap::new();
        self.relation_cuts(&[e], &mut cuts)?;
        let planned = self.cut(cuts)?;
        let left = self.model.edges.len() - 1;
        let name = format!("{} → {}", self.node_name(&e.from), self.node_name(&e.to));
        self.plan(
            format!("Panah {name} dihapus."),
            "Menghapus panah".into(),
            planned,
            &|m| match m.edges.len() == left {
                true => Ok(()),
                false => Err("jumlah panahnya tidak berkurang satu.".into()),
            },
        )
    }
}

/// Pindahkan `planned` (isi baru beberapa file, dihitung dari `valid`) ke teks yang sedang diketik,
/// `current`. File yang teksnya masih sama dengan versi valid langsung memakai isi barunya. File yang sedang
/// diketik (dan error) menerima perubahannya hanya kalau bagian yang diubah tidak sedang diedit.
pub fn carry(
    what: &str,
    valid: &HashMap<String, String>,
    current: &HashMap<String, String>,
    planned: Vec<(String, String)>,
) -> Result<Vec<(String, String)>, String> {
    let mut out = Vec::new();
    for (name, new_text) in planned {
        let from = valid
            .get(&name)
            .ok_or_else(|| format!("{name} tidak ada di versi valid terakhir."))?;
        let now = current.get(&name).ok_or_else(|| format!("{name} tidak terbuka."))?;
        let result = if now == from {
            new_text
        } else {
            let (range, with) = text::difference(from, &new_text);
            let range = text::carry(from, now, range).ok_or_else(|| {
                format!(
                    "{what} tidak jadi: bagian {name} yang perlu diubah sedang diedit dan masih error. Perbaiki error-nya dulu."
                )
            })?;
            let mut result = now.clone();
            result.replace_range(range, &with);
            result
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
        let out = dim::compile_with("main.dim", &texts["main.dim"], &MemLoader { files: texts.clone() });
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
        assert_eq!(plan.label, "Admin Panel ditambahkan.");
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
