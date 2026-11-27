//! The project the editor has open: the `.dim` files of one folder, held in memory.
//!
//! A project lives in one of three places:
//! - [`Kind::Local`]: a folder in the app's own storage ([`LOCAL_ROOT`]). It is what the web uses, and what
//!   every host opens first. Each edit is written at once, so there is nothing to save.
//! - [`Kind::Folder`]: a folder the person chose (`doc:/<n>/<name>`). Edits stay in memory until ⌘S.
//! - [`Kind::Single`]: one file the person chose on its own (from Finder, say). Its handle reaches nothing
//!   beside it, so the files it imports cannot be read until the person opens the folder.
//!
//! This module is the pure part: what is in memory, and how an edit, a rename or a delete changes the
//! texts. Reading and writing is `lib.rs`'s, as storage requests the host runs.

use std::collections::{BTreeMap, BTreeSet};

use dim::i18n::Localized;

/// Where the local project lives in the app's storage.
pub const LOCAL_ROOT: &str = "app:/data/proyek";

/// The shop example: what a new local project starts with.
pub const EXAMPLE: [(&str, &str); 5] = [
    ("dim.config", include_str!("../../../../docs/examples/shop/dim.config")),
    ("main.dim", include_str!("../../../../docs/examples/shop/main.dim")),
    ("shop.dim", include_str!("../../../../docs/examples/shop/shop.dim")),
    (
        "payment.dim",
        include_str!("../../../../docs/examples/shop/payment.dim"),
    ),
    ("to-be.dim", include_str!("../../../../docs/examples/shop/to-be.dim")),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Local,
    Folder,
    Single,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Local => "local",
            Kind::Folder => "folder",
            Kind::Single => "single",
        }
    }
}

/// What a file's metadata said when it was last read or written; a write expects it unchanged.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stat {
    pub modified: f64,
    pub size: u64,
}

/// The disk and the editor disagree in a way the person has to settle.
#[derive(Clone, Debug, PartialEq)]
pub enum Conflict {
    /// Another program changed the file while it had unsaved edits here: the text on disk now.
    Changed(String),
    /// Another program removed the file while it had unsaved edits here.
    Gone,
}

#[derive(Clone, Debug, PartialEq)]
pub struct File {
    /// What the editor has.
    pub text: String,
    /// What is on disk, as last read or written. `None`: not on disk yet.
    pub disk: Option<String>,
    pub stat: Option<Stat>,
    pub conflict: Option<Conflict>,
    /// Goes up whenever the text changes other than by typing in it (a reload from disk, an import added,
    /// a rename rewritten), so the view drops its draft and shows the new text.
    pub serial: u64,
}

impl File {
    pub fn new(text: &str) -> File {
        File {
            text: text.to_string(),
            disk: None,
            stat: None,
            conflict: None,
            serial: 0,
        }
    }

    pub fn dirty(&self) -> bool {
        self.disk.as_deref() != Some(self.text.as_str())
    }
}

/// One change that can be undone and redone: a file renamed or deleted, or an edit made on the map. Each
/// file it touched, before and after (`None`: the file did not exist), and the entry before and after.
#[derive(Clone, Debug, PartialEq)]
pub struct Undo {
    pub label: Localized,
    pub before: Vec<(String, Option<String>)>,
    pub after: Vec<(String, Option<String>)>,
    pub entry_before: String,
    pub entry_after: String,
    /// Whether it reached the disk: a rename or delete did, so undoing it does too. An edit on the map is
    /// typing, saved with the rest.
    pub disk: bool,
}

/// What undoing or redoing put back: the files to write and the files to remove, and whether the change
/// had reached the disk.
#[derive(Debug)]
pub struct Restored {
    pub write: Vec<String>,
    pub gone: Vec<String>,
    pub disk: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Project {
    pub root: String,
    pub kind: Kind,
    pub files: BTreeMap<String, File>,
    /// The file the compiler starts from.
    pub entry: String,
    /// Shown above the files: why a folder did not open, why a save failed.
    pub message: Localized,
    /// Changes to undo (the last one last) and to redo.
    pub undo: Vec<Undo>,
    pub redo: Vec<Undo>,
    /// Whether the last change's note ("… dihapus. Urungkan") shows. Typing hides it.
    pub notice: bool,
}

impl Project {
    /// The local project with the shop example, before anything is read: what the first frame shows.
    pub fn example() -> Project {
        let mut p = Project::empty(LOCAL_ROOT, Kind::Local);
        for (name, text) in EXAMPLE {
            p.files.insert(name.to_string(), File::new(text));
        }
        p.entry = "main.dim".to_string();
        p
    }

    pub fn empty(root: &str, kind: Kind) -> Project {
        Project {
            root: root.to_string(),
            kind,
            files: BTreeMap::new(),
            entry: String::new(),
            message: Localized::default(),
            undo: vec![],
            redo: vec![],
            notice: false,
        }
    }

    /// Whether this is a local project saved by an editor older than dim 0.6: it has files but no
    /// `dim.config`, which every 0.6 project has (SPEC §5), so the compiler cannot read it.
    pub fn outdated(&self) -> bool {
        self.kind == Kind::Local && !self.files.is_empty() && !self.files.contains_key(dim::load::CONFIG_FILE)
    }

    /// Start again from the shop example. Every file already here is kept under a name ending in `.old.dim`
    /// (`main.dim` becomes `main.old.dim`, `dim.config` becomes `dim-config.old.dim`), with the `import`s and
    /// `amends` between them following, so nothing is lost. No example file imports them, so the compiler
    /// skips them. One change, undoable. Returns the names to remove from disk.
    pub fn load_example(&mut self) -> Vec<String> {
        let old: Vec<String> = self.files.keys().cloned().collect();
        let mut taken: BTreeSet<String> = old
            .iter()
            .cloned()
            .chain(EXAMPLE.iter().map(|(n, _)| n.to_string()))
            .collect();
        let mut renames: Vec<(String, String)> = Vec::new();
        for name in &old {
            let stem = name.strip_suffix(".dim").unwrap_or(name).replace('.', "-");
            let new = std::iter::once(format!("{stem}.old.dim"))
                .chain((2..).map(|n| format!("{stem}.old-{n}.dim")))
                .find(|n| !taken.contains(n))
                .unwrap();
            taken.insert(new.clone());
            renames.push((name.clone(), new));
        }
        let mut kept: Vec<(String, String)> = renames
            .iter()
            .map(|(from, to)| (to.clone(), self.files[from].text.clone()))
            .collect();
        for (from, to) in &renames {
            for (name, text) in kept.iter_mut() {
                if let Some(next) = dim::edit::text::retarget_imports(name, text, from, to) {
                    *text = next;
                }
            }
        }
        let mut before: Vec<(String, Option<String>)> = old
            .iter()
            .map(|n| (n.clone(), Some(self.files[n].text.clone())))
            .collect();
        before.extend(kept.iter().map(|(n, _)| (n.clone(), None)));
        before.extend(
            EXAMPLE
                .iter()
                .filter(|(n, _)| !self.files.contains_key(*n))
                .map(|(n, _)| (n.to_string(), None)),
        );
        // A name that stays (`main.dim`) gets a new serial, so the view drops its draft of the old text.
        let serial = self.files.values().map(|f| f.serial).max().unwrap_or(0) + 1;
        self.files.clear();
        let example = EXAMPLE.iter().map(|(n, t)| (n.to_string(), t.to_string()));
        for (name, text) in kept.into_iter().chain(example) {
            let mut f = File::new(&text);
            f.serial = serial;
            self.files.insert(name, f);
        }
        let entry_before = std::mem::replace(&mut self.entry, "main.dim".to_string());
        let version = dim::model::VERSION;
        self.record(
            Localized::new(
                format!("Loaded the dim {version} example. The earlier files now end in .old.dim."),
                format!("Contoh dim {version} dimuat. File sebelumnya kini berakhiran .old.dim."),
            ),
            before,
            entry_before,
            true,
        );
        old.into_iter().filter(|n| !self.files.contains_key(n)).collect()
    }

    /// The project's name: the folder's or the file's last name.
    pub fn name(&self) -> String {
        match self.kind {
            Kind::Local => "Proyek lokal".to_string(),
            _ => name_of(&self.root),
        }
    }

    /// Where `name` is in storage.
    pub fn path(&self, name: &str) -> String {
        match self.kind {
            Kind::Single => self.root.clone(),
            _ => format!("{}/{name}", self.root),
        }
    }

    /// Whether anything is waiting for ⌘S. A local project writes as it goes, so it never is.
    pub fn unsaved(&self) -> bool {
        self.kind != Kind::Local && self.files.values().any(File::dirty)
    }

    /// Keep the entry pointing at a file that exists: `main.dim`, else the first file.
    pub fn settle_entry(&mut self) {
        if self.files.contains_key(&self.entry) {
            return;
        }
        self.entry = if self.files.contains_key("main.dim") {
            "main.dim".to_string()
        } else {
            self.files
                .keys()
                .find(|n| *n != dim::load::CONFIG_FILE)
                .cloned()
                .unwrap_or_default()
        };
    }

    /// The texts the compiler reads, by name.
    pub fn texts(&self) -> std::collections::HashMap<String, String> {
        self.files.iter().map(|(n, f)| (n.clone(), f.text.clone())).collect()
    }

    /// Typing: the text changes, and the last change's note goes away.
    pub fn put_text(&mut self, name: &str, text: &str) -> bool {
        match self.files.get_mut(name) {
            Some(f) => {
                if f.text != text {
                    f.text = text.to_string();
                    self.notice = false;
                }
                true
            }
            None => false,
        }
    }

    /// Each of `names` as it is now: its text, or `None` when there is no such file.
    fn snapshot(&self, names: &[String]) -> Vec<(String, Option<String>)> {
        names
            .iter()
            .map(|n| (n.clone(), self.files.get(n).map(|f| f.text.clone())))
            .collect()
    }

    /// Keep a change for undo: `before` is how `names` were, and the entry was `entry_before`.
    fn record(&mut self, label: Localized, before: Vec<(String, Option<String>)>, entry_before: String, disk: bool) {
        let names: Vec<String> = before.iter().map(|(n, _)| n.clone()).collect();
        self.undo.push(Undo {
            label,
            after: self.snapshot(&names),
            before,
            entry_before,
            entry_after: self.entry.clone(),
            disk,
        });
        self.redo.clear();
        self.notice = true;
    }

    /// An edit made on the map: new texts for some files, as if typed (not saved yet), and undoable.
    pub fn rewrite(&mut self, label: Localized, changes: Vec<(String, String)>) {
        let names: Vec<String> = changes.iter().map(|(n, _)| n.clone()).collect();
        let before = self.snapshot(&names);
        for (name, text) in changes {
            self.set_text(&name, text);
        }
        let entry = self.entry.clone();
        self.record(label, before, entry, false);
    }

    /// The label of the change undo would put back, and of the one redo would.
    pub fn undo_label(&self, language: &str) -> Option<&str> {
        self.undo.last().map(|u| u.label.for_language(language))
    }

    pub fn redo_label(&self, language: &str) -> Option<&str> {
        self.redo.last().map(|u| u.label.for_language(language))
    }

    /// Replace a file's text from outside the editor (disk, a rewrite), so the view takes it.
    fn set_text(&mut self, name: &str, text: String) {
        if let Some(f) = self.files.get_mut(name) {
            if f.text != text {
                f.text = text;
                f.serial += 1;
            }
        }
    }

    /// A name for a new file that is not taken: `baru.dim`, `baru-2.dim`, …
    pub fn fresh_name(&self) -> String {
        if !self.files.contains_key("baru.dim") {
            return "baru.dim".to_string();
        }
        (2..)
            .map(|n| format!("baru-{n}.dim"))
            .find(|n| !self.files.contains_key(n))
            .unwrap()
    }

    /// `raw` as a file name (`.dim` added), or why it cannot be one. `current` is the file being renamed.
    pub fn check_name(&self, raw: &str, current: &str) -> Result<String, Localized> {
        let name = raw.trim();
        if name.is_empty() {
            return Err(Localized::new("Enter a file name.", "Nama file tidak boleh kosong."));
        }
        let ok = name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'));
        if !ok || name.starts_with('.') {
            return Err(Localized::new(
                "Use letters, numbers, periods, hyphens, or underscores. The name cannot start with a period.",
                "Gunakan huruf, angka, titik, tanda hubung, atau garis bawah. Nama file tidak boleh diawali titik.",
            ));
        }
        let name = if name.to_ascii_lowercase().ends_with(".dim") {
            name.to_string()
        } else {
            format!("{name}.dim")
        };
        if name != current && self.files.contains_key(&name) {
            return Err(Localized::new(
                format!("{name} already exists."),
                format!("Sudah ada file bernama {name}."),
            ));
        }
        Ok(name)
    }

    /// A new file with only the version declaration every file starts with (SPEC §3.1), imported from the
    /// entry so it shows on the map. Returns its name.
    pub fn add_file(&mut self) -> String {
        let name = self.fresh_name();
        let header = format!("dim \"{}\";\n", dim::model::VERSION);
        self.files.insert(name.clone(), File::new(&header));
        let entry = self.entry.clone();
        if let Some(next) = self
            .files
            .get(&entry)
            .and_then(|f| dim::edit::text::add_import(&entry, &f.text, &name))
        {
            self.set_text(&entry, next);
        }
        name
    }

    /// Rename `old` to `new`, rewriting every `import` and `amends` that named it. Returns the files whose
    /// text changed (the renamed one included), which must be written.
    pub fn rename(&mut self, old: &str, new: &str) -> Vec<String> {
        let Some(file) = self.files.remove(old) else {
            return vec![];
        };
        let mut before: Vec<(String, Option<String>)> = vec![(old.to_string(), Some(file.text.clone()))];
        before.push((new.to_string(), None));
        let mut file = file;
        file.disk = None;
        file.stat = None;
        file.conflict = None;
        self.files.insert(new.to_string(), file);
        let mut changed = vec![new.to_string()];
        for name in self.files.keys().cloned().collect::<Vec<_>>() {
            let text = self.files[&name].text.clone();
            if let Some(next) = dim::edit::text::retarget_imports(&name, &text, old, new) {
                if name != new {
                    before.push((name.clone(), Some(text)));
                }
                self.set_text(&name, next);
                if !changed.contains(&name) {
                    changed.push(name);
                }
            }
        }
        let entry_before = self.entry.clone();
        if self.entry == old {
            self.entry = new.to_string();
        }
        self.record(
            Localized::new(
                format!("Renamed {old} to {new}."),
                format!("{old} diganti nama jadi {new}."),
            ),
            before,
            entry_before,
            true,
        );
        changed
    }

    /// Remove `name`, and every line that imports it. Returns the files whose text changed.
    pub fn remove(&mut self, name: &str) -> Vec<String> {
        let Some(file) = self.files.remove(name) else {
            return vec![];
        };
        let mut before = vec![(name.to_string(), Some(file.text))];
        let mut changed = vec![];
        for other in self.files.keys().cloned().collect::<Vec<_>>() {
            let text = self.files[&other].text.clone();
            if let Some(next) = dim::edit::text::drop_plain_imports(&other, &text, name) {
                before.push((other.clone(), Some(text)));
                self.set_text(&other, next);
                changed.push(other);
            }
        }
        let entry_before = self.entry.clone();
        self.settle_entry();
        self.record(
            Localized::new(format!("Deleted {name}."), format!("{name} dihapus.")),
            before,
            entry_before,
            true,
        );
        changed
    }

    /// Put the files back as they were before the last change. Refused when one of them was changed since
    /// (typed in, say), since putting it back would lose that.
    pub fn undo(&mut self) -> Result<Restored, Localized> {
        let u = self
            .undo
            .pop()
            .ok_or_else(|| Localized::new("Nothing to undo.", "Tidak ada yang bisa diurungkan."))?;
        let restored = self.restore(&u, true);
        if restored.is_err() {
            self.undo.push(u);
            return restored;
        }
        self.redo.push(u);
        restored
    }

    /// Make the last undone change again.
    pub fn redo(&mut self) -> Result<Restored, Localized> {
        let u = self
            .redo
            .pop()
            .ok_or_else(|| Localized::new("Nothing to redo.", "Tidak ada yang bisa diulangi."))?;
        let restored = self.restore(&u, false);
        if restored.is_err() {
            self.redo.push(u);
            return restored;
        }
        self.undo.push(u);
        restored
    }

    fn restore(&mut self, u: &Undo, back: bool) -> Result<Restored, Localized> {
        let (from, to, entry) = match back {
            true => (&u.after, &u.before, &u.entry_before),
            false => (&u.before, &u.after, &u.entry_after),
        };
        let names: Vec<String> = from.iter().map(|(n, _)| n.clone()).collect();
        if self.snapshot(&names) != *from {
            let changed: Vec<&str> = from
                .iter()
                .filter(|(n, t)| self.files.get(n).map(|f| &f.text) != t.as_ref())
                .map(|(n, _)| n.as_str())
                .collect();
            let files = changed.join(", ");
            let (en, id) = if back {
                ("undo", "diurungkan")
            } else {
                ("redo", "diulangi")
            };
            return Err(Localized::new(
                format!("Cannot {en} this change because these files have since changed: {files}."),
                format!("{files} sudah diubah sejak itu, jadi tidak bisa {id}."),
            ));
        }
        let (mut write, mut gone) = (vec![], vec![]);
        for (name, text) in to {
            match text {
                Some(text) => {
                    match self.files.get_mut(name) {
                        Some(_) => self.set_text(name, text.clone()),
                        None => {
                            let mut f = File::new(text);
                            f.serial = 1;
                            self.files.insert(name.clone(), f);
                        }
                    }
                    write.push(name.clone());
                }
                None => {
                    self.files.remove(name);
                    gone.push(name.clone());
                }
            }
        }
        self.entry = entry.clone();
        self.settle_entry();
        self.notice = false;
        Ok(Restored {
            write,
            gone,
            disk: u.disk,
        })
    }

    /// The disk listed these names (the `.dim` files of the folder). A file gone from disk leaves, unless it
    /// has edits here, which become a conflict. Returns the names to read.
    pub fn listed(&mut self, names: &[String]) -> Vec<String> {
        for name in self.files.keys().cloned().collect::<Vec<_>>() {
            if names.contains(&name) {
                continue;
            }
            let f = &self.files[&name];
            if f.disk.is_none() {
                // Never on disk: a new file waiting for ⌘S.
                continue;
            }
            if f.dirty() {
                self.files.get_mut(&name).unwrap().conflict = Some(Conflict::Gone);
            } else {
                self.files.remove(&name);
            }
        }
        self.settle_entry();
        names.to_vec()
    }

    /// The disk has `text` for `name`, with `stat`. A file with no edits here takes it; one with edits keeps
    /// them, and the disk's text becomes a conflict. The load that reads it settles the entry once it is done.
    pub fn read(&mut self, name: &str, text: String, stat: Option<Stat>) {
        match self.files.get_mut(name) {
            None => {
                let mut f = File::new(&text);
                f.disk = Some(text);
                f.stat = stat;
                self.files.insert(name.to_string(), f);
            }
            Some(f) => {
                f.stat = stat;
                if f.disk.as_deref() == Some(text.as_str()) {
                    // The same text (the app's own write, or a touch).
                    if matches!(f.conflict, Some(Conflict::Gone)) {
                        f.conflict = None;
                    }
                    return;
                }
                if f.text == text {
                    f.disk = Some(text);
                    f.conflict = None;
                } else if !f.dirty() {
                    f.disk = Some(text.clone());
                    f.conflict = None;
                    self.set_text(name, text);
                } else {
                    f.disk = Some(text.clone());
                    f.conflict = Some(Conflict::Changed(text));
                }
            }
        }
    }

    /// `name` was written with `text`.
    pub fn wrote(&mut self, name: &str, text: &str, stat: Option<Stat>) {
        if let Some(f) = self.files.get_mut(name) {
            f.disk = Some(text.to_string());
            if stat.is_some() {
                f.stat = stat;
            }
            f.conflict = None;
        }
    }

    /// Settle a conflict: keep the editor's text (the next save overwrites the disk), or take the disk's.
    pub fn resolve(&mut self, name: &str, keep_mine: bool) {
        let Some(f) = self.files.get_mut(name) else { return };
        let conflict = f.conflict.take();
        match (conflict, keep_mine) {
            (Some(Conflict::Changed(text)), false) => {
                f.disk = Some(text.clone());
                self.set_text(name, text);
            }
            (Some(Conflict::Gone), false) => {
                self.files.remove(name);
                self.settle_entry();
            }
            (Some(Conflict::Gone), true) => {
                // Not on disk any more: the next save writes it as a new file.
                f.disk = None;
                f.stat = None;
            }
            _ => {}
        }
    }
}

/// A path's last name.
pub fn name_of(path: &str) -> String {
    path.trim_end_matches('/')
        .rsplit('/')
        .next()
        .filter(|n| !n.is_empty())
        .unwrap_or(path)
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(files: &[(&str, &str)]) -> Project {
        let mut p = Project::empty("doc:/1/shop", Kind::Folder);
        for (n, t) in files {
            p.read(
                n,
                t.to_string(),
                Some(Stat {
                    modified: 1.0,
                    size: t.len() as u64,
                }),
            );
        }
        p.settle_entry();
        p
    }

    #[test]
    fn a_new_file_is_imported_after_the_last_import() {
        let mut p = folder(&[("main.dim", "// top\nimport \"a.dim\";\n\nperson x;")]);
        let name = p.add_file();
        assert_eq!(name, "baru.dim");
        assert_eq!(
            p.files["main.dim"].text,
            "// top\nimport \"a.dim\";\nimport \"baru.dim\";\n\nperson x;"
        );
        assert_eq!(p.files["main.dim"].serial, 1);
        assert_eq!(p.add_file(), "baru-2.dim");
    }

    #[test]
    fn a_new_file_without_imports_goes_after_the_header() {
        assert_eq!(
            dim::edit::text::add_import("main.dim", "// a\n// b\nperson x;", "n.dim").unwrap(),
            "// a\n// b\nimport \"n.dim\";\n\nperson x;"
        );
        assert_eq!(
            dim::edit::text::add_import("main.dim", "", "n.dim").unwrap(),
            "import \"n.dim\";\n"
        );
    }

    #[test]
    fn new_file_respects_a_derived_model_header() {
        let mut p = folder(&[
            ("dim.config", "dim \"0.6\";"),
            ("main.dim", "dim \"0.6\";\namends \"base.dim\";"),
            ("base.dim", "dim \"0.6\";\nsystem shop \"Shop\";"),
        ]);
        let name = p.add_file();
        let texts = p.texts();
        let out = dim::compile_with(
            "main.dim",
            &texts["main.dim"],
            &dim::load::MemLoader { files: texts.clone() },
        );
        assert!(!out.has_errors(), "{}", out.render_diagnostics());
        assert!(out.files.iter().any(|file| file.name == name));
    }

    #[test]
    fn rename_rewrites_imports_and_amends_and_undoes() {
        let mut p = folder(&[
            ("main.dim", "import \"./shop.dim\";\nperson x;"),
            ("shop.dim", "system shop;"),
            ("to-be.dim", "amends \"main.dim\";"),
        ]);
        let changed = p.rename("main.dim", "utama.dim");
        assert_eq!(p.entry, "utama.dim");
        assert_eq!(p.files["to-be.dim"].text, "amends \"utama.dim\";");
        assert!(changed.contains(&"utama.dim".to_string()) && changed.contains(&"to-be.dim".to_string()));
        p.rename("shop.dim", "toko.dim");
        assert_eq!(p.files["utama.dim"].text, "import \"toko.dim\";\nperson x;");
        let r = p.undo().unwrap();
        assert_eq!(r.gone, vec!["toko.dim".to_string()]);
        assert!(r.write.contains(&"shop.dim".to_string()) && r.disk);
        assert_eq!(p.files["utama.dim"].text, "import \"./shop.dim\";\nperson x;");
        // Undo goes back one change at a time; redo makes it again.
        p.undo().unwrap();
        assert_eq!(p.entry, "main.dim");
        p.redo().unwrap();
        assert_eq!(p.entry, "utama.dim");
    }

    #[test]
    fn remove_drops_the_import_and_undo_brings_both_back() {
        let mut p = folder(&[
            ("main.dim", "import \"shop.dim\";\nperson x;"),
            ("shop.dim", "system shop;"),
        ]);
        p.remove("shop.dim");
        assert!(!p.files.contains_key("shop.dim"));
        assert_eq!(p.files["main.dim"].text, "person x;");
        p.undo().unwrap();
        assert_eq!(p.files["shop.dim"].text, "system shop;");
        assert_eq!(p.files["main.dim"].text, "import \"shop.dim\";\nperson x;");
    }

    #[test]
    fn a_map_edit_undoes_unless_typed_over() {
        let mut p = folder(&[("main.dim", "person a;"), ("x.dim", "system x;")]);
        p.rewrite(
            Localized::new("Added b.", "b ditambahkan."),
            vec![("main.dim".into(), "person a;\nperson b;".into())],
        );
        assert_eq!((p.undo_label("id"), p.notice), (Some("b ditambahkan."), true));
        assert!(p.files["main.dim"].dirty());
        // Typing in another file keeps it undoable; the note goes.
        p.put_text("x.dim", "system y;");
        assert!(!p.notice);
        let r = p.undo().unwrap();
        assert!(!r.disk);
        assert_eq!(p.files["main.dim"].text, "person a;");
        p.redo().unwrap();
        assert_eq!(p.files["main.dim"].text, "person a;\nperson b;");
        // Typing in the file it changed refuses the undo, and keeps it.
        p.put_text("main.dim", "person a;\nperson c;");
        assert!(p.undo().unwrap_err().en.contains("main.dim"));
        assert_eq!(p.undo.len(), 1);
    }

    #[test]
    fn the_disk_wins_unless_there_are_edits() {
        let mut p = folder(&[("main.dim", "a")]);
        p.read("main.dim", "b".into(), None);
        assert_eq!(p.files["main.dim"].text, "b");
        assert_eq!(p.files["main.dim"].serial, 1);
        p.put_text("main.dim", "mine");
        p.read("main.dim", "c".into(), None);
        assert_eq!(p.files["main.dim"].text, "mine");
        assert_eq!(p.files["main.dim"].conflict, Some(Conflict::Changed("c".into())));
        p.resolve("main.dim", false);
        assert_eq!(p.files["main.dim"].text, "c");
        assert!(!p.files["main.dim"].dirty());
    }

    #[test]
    fn a_file_gone_from_disk_leaves_unless_edited() {
        let mut p = folder(&[("main.dim", "a"), ("x.dim", "x"), ("y.dim", "y")]);
        p.put_text("y.dim", "edited");
        p.listed(&["main.dim".to_string()]);
        assert!(!p.files.contains_key("x.dim"));
        assert_eq!(p.files["y.dim"].conflict, Some(Conflict::Gone));
        p.resolve("y.dim", true);
        assert!(p.files["y.dim"].dirty() && p.files["y.dim"].conflict.is_none());
    }

    #[test]
    fn names() {
        let p = folder(&[("main.dim", "")]);
        assert_eq!(p.check_name(" toko ", ""), Ok("toko.dim".into()));
        assert!(p.check_name("main", "").is_err());
        assert_eq!(p.check_name("main", "main.dim"), Ok("main.dim".into()));
        assert!(p.check_name("a/b", "").is_err());
        assert!(p.check_name("", "").is_err());
    }
}
