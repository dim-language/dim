//! Memuat proyek (SPEC §5.1, §11): `dim.config` di folder file utama, lalu file yang di-`amends` dan di-`import`,
//! dalam urutan penerapan (SPEC §11.4). Di sini juga diperiksa deklarasi versi (E006) dan posisi `amends` dan
//! `import` (E603, E604).

use crate::i18n::tr;
use std::collections::HashMap;
use std::path::PathBuf;

use crate::ast::{Stmt, Text};
use crate::diag::{Diagnostic, SourceFile, Span};
use crate::model::VERSION;
use crate::{lexer, literal, parser};

/// Nama file konfigurasi proyek.
pub const CONFIG_FILE: &str = "dim.config";

/// Sumber isi file. Path yang diminta sudah dinormalisasi relatif terhadap folder file utama.
pub trait Loader {
    fn load(&self, path: &str) -> Result<String, String>;
}

/// Membaca file dari disk, relatif terhadap folder `root` (folder file utama).
pub struct FsLoader {
    pub root: PathBuf,
}

impl Loader for FsLoader {
    fn load(&self, path: &str) -> Result<String, String> {
        std::fs::read_to_string(self.root.join(path)).map_err(|e| e.to_string())
    }
}

/// File di memori, untuk test dan editor.
#[derive(Default)]
pub struct MemLoader {
    pub files: HashMap<String, String>,
}

impl MemLoader {
    /// Kompilasi proyek di memori. Jika file utama tidak ada, kembalikan E601.
    /// Diagnostik dari isi proyek ada di [`crate::Output`].
    pub fn compile(&self, entry: &str) -> Result<crate::Output, Diagnostic> {
        let text = self.files.get(entry).ok_or_else(|| {
            Diagnostic::error(
                "E601",
                Span::default(),
                tr(
                    format!("can't read file `{entry}`"),
                    format!("file `{entry}` tidak bisa dibaca"),
                ),
            )
        })?;
        Ok(crate::compile_with(entry, text, self))
    }

    pub fn new<K: Into<String>, V: Into<String>>(files: impl IntoIterator<Item = (K, V)>) -> Self {
        MemLoader {
            files: files.into_iter().map(|(k, v)| (k.into(), v.into())).collect(),
        }
    }
}

impl Loader for MemLoader {
    fn load(&self, path: &str) -> Result<String, String> {
        self.files
            .get(path)
            .cloned()
            .ok_or_else(|| "file not found".to_string())
    }
}

/// Satu file `.dim` yang sudah di-parse, siap dianalisis.
pub struct Unit {
    pub file: u32,
    pub stmts: Vec<Stmt>,
    /// File ini memakai `amends`, jadi `extend` boleh menimpa dan `remove`/`unset` boleh dipakai.
    pub amends: bool,
}

pub struct Project {
    /// File `.dim` dalam urutan penerapan: dependensi selalu sebelum file yang memakainya.
    pub units: Vec<Unit>,
    /// `dim.config`, kalau ada.
    pub config: Option<Unit>,
}

/// Gabungkan direktori file pengimpor dengan path relatif, lalu rapikan `.` dan `..`.
pub fn join_path(importer: &str, rel: &str) -> String {
    let absolute = rel.starts_with('/') || importer.starts_with('/');
    let mut parts: Vec<&str> = if rel.starts_with('/') {
        Vec::new()
    } else {
        normalized_parts(importer.rsplit_once('/').map_or("", |(dir, _)| dir), absolute)
    };
    for seg in rel.split('/') {
        push_part(&mut parts, seg, absolute);
    }
    let joined = parts.join("/");
    if absolute { format!("/{joined}") } else { joined }
}

fn normalized_parts(path: &str, absolute: bool) -> Vec<&str> {
    let mut parts = Vec::new();
    for seg in path.split('/') {
        push_part(&mut parts, seg, absolute);
    }
    parts
}

fn push_part<'a>(parts: &mut Vec<&'a str>, seg: &'a str, absolute: bool) {
    match seg {
        "" | "." => {}
        ".." if parts.last().is_some_and(|l| *l != "..") => {
            parts.pop();
        }
        ".." if absolute => {}
        s => parts.push(s),
    }
}

/// Path `path` dilihat dari folder file utama `main`.
pub fn relative_to_main(main: &str, path: &str) -> String {
    let absolute = main.starts_with('/');
    let main_dir = main.rsplit_once('/').map_or("", |(dir, _)| dir);
    let base = normalized_parts(main_dir, absolute);
    let target = normalized_parts(path, absolute);
    let common = base.iter().zip(&target).take_while(|(a, b)| a == b).count();
    let rel = std::iter::repeat_n("..", base.len() - common)
        .chain(target[common..].iter().copied())
        .collect::<Vec<_>>()
        .join("/");
    if rel.is_empty() { ".".to_string() } else { rel }
}

#[derive(Clone, Copy, PartialEq)]
enum State {
    Loading,
    Done,
}

/// Lex dan parse file utama (`files[0]`), `dim.config` di foldernya, dan semua yang di-`amends` atau di-`import`.
pub fn load_project(files: &mut Vec<SourceFile>, loader: &dyn Loader, diags: &mut Vec<Diagnostic>) -> Project {
    let main = files[0].name.clone();
    let entry_key = join_path("", &main);
    let mut l = Load {
        files,
        loader,
        diags,
        main,
        entry_key,
        state: Vec::new(),
        units: Vec::new(),
    };
    l.visit(0);
    let config = l.config();
    Project { units: l.units, config }
}

struct Load<'a> {
    files: &'a mut Vec<SourceFile>,
    loader: &'a dyn Loader,
    diags: &'a mut Vec<Diagnostic>,
    main: String,
    entry_key: String,
    state: Vec<State>,
    units: Vec<Unit>,
}

impl Load<'_> {
    fn error(&mut self, code: &'static str, span: Span, msg: crate::i18n::Localized) {
        self.diags.push(Diagnostic::error(code, span, msg));
    }

    fn parse(&mut self, file: usize) -> Vec<Stmt> {
        let tokens = lexer::lex(file as u32, &self.files[file].text, self.diags);
        let stmts = parser::parse(tokens, self.diags);
        self.check_version(file, &stmts);
        stmts
    }

    fn config(&mut self) -> Option<Unit> {
        let name = join_path(&self.main, CONFIG_FILE);
        match self.loader.load(&name) {
            Ok(text) => {
                self.files.push(SourceFile::new(&name, &text));
                let file = self.files.len() - 1;
                let stmts = self.parse(file);
                Some(Unit {
                    file: file as u32,
                    stmts,
                    amends: false,
                })
            }
            Err(_) => {
                self.error(
                    "E101",
                    Span::new(0, 0, 0),
                    tr(
                        format!("`{CONFIG_FILE}` wasn't found in the main file's folder; create one with `dim init`"),
                        format!("`{CONFIG_FILE}` tidak ditemukan di folder file utama; buat dengan `dim init`"),
                    ),
                );
                None
            }
        }
    }

    /// E006: `dim "0.6";` wajib sekali, sebagai statement pertama.
    fn check_version(&mut self, file: usize, stmts: &[Stmt]) {
        match stmts.first() {
            Some(Stmt::Version(..)) => {}
            first => {
                let span = first.map_or(Span::new(file as u32, 0, 0), Stmt::span);
                self.error(
                    "E006",
                    span,
                    tr(
                        format!("a file must start with the version declaration `dim \"{VERSION}\";`"),
                        format!("file harus diawali deklarasi versi `dim \"{VERSION}\";`"),
                    ),
                );
            }
        }
        let mut seen = false;
        for s in stmts {
            if let Stmt::Version(v, span) = s {
                if seen {
                    self.error(
                        "E006",
                        *span,
                        tr(
                            "the version declaration can only be written once",
                            "deklarasi versi hanya boleh ditulis sekali",
                        ),
                    );
                } else if v.value != VERSION {
                    self.error(
                        "E006",
                        v.span,
                        tr(
                            format!(
                                "version `{}` isn't supported; the supported version is `{VERSION}`",
                                v.value
                            ),
                            format!(
                                "versi `{}` tidak didukung; versi yang didukung adalah `{VERSION}`",
                                v.value
                            ),
                        ),
                    );
                }
                seen = true;
            }
        }
    }

    fn visit(&mut self, file: usize) {
        self.state.resize(self.files.len(), State::Done);
        self.state[file] = State::Loading;
        let stmts = self.parse(file);

        let amends_at: Vec<usize> = stmts
            .iter()
            .enumerate()
            .filter(|(_, s)| matches!(s, Stmt::Amends(..)))
            .map(|(i, _)| i)
            .collect();
        for (n, &i) in amends_at.iter().enumerate() {
            if n > 0 {
                self.error(
                    "E604",
                    stmts[i].span(),
                    tr(
                        "`amends` can only be written once",
                        "`amends` hanya boleh ditulis sekali",
                    ),
                );
            } else if i > 1 && !stmts[1..i].iter().all(|s| matches!(s, Stmt::Import(..))) {
                // Kalau yang mendahului hanya `import`, E603 untuk import-nya sudah cukup. Di indeks 0, deklarasi
                // versinya yang hilang, dan itu sudah E006.
                self.error(
                    "E604",
                    stmts[i].span(),
                    tr(
                        "`amends` must be the second statement, right after the version declaration",
                        "`amends` harus statement kedua, tepat setelah deklarasi versi",
                    ),
                );
            }
        }
        if let Some(&first_amends) = amends_at.first() {
            for s in &stmts[..first_amends] {
                if let Stmt::Import(_, span) = s {
                    self.error(
                        "E603",
                        *span,
                        tr(
                            "`import` must come after `amends`",
                            "`import` harus ditulis setelah `amends`",
                        ),
                    );
                }
            }
        }

        let amends: Vec<&Text> = stmts
            .iter()
            .filter_map(|s| if let Stmt::Amends(t, _) = s { Some(t) } else { None })
            .collect();
        let imports: Vec<&Text> = stmts
            .iter()
            .filter_map(|s| if let Stmt::Import(t, _) = s { Some(t) } else { None })
            .collect();
        for r in amends.iter().take(1).chain(&imports) {
            self.dependency(file, r);
        }
        let is_amends = !amends.is_empty();
        self.state[file] = State::Done;
        self.units.push(Unit {
            file: file as u32,
            stmts,
            amends: is_amends,
        });
    }

    fn dependency(&mut self, from: usize, r: &Text) {
        let has_parent = r.value.split('/').any(|s| s == "..");
        let name = join_path(&self.files[from].name, &r.value);
        if has_parent && relative_to_main(&self.main, &name).starts_with("..") {
            self.error(
                "E107",
                r.span,
                tr(
                    format!("`{}` is outside the `{CONFIG_FILE}` folder", r.value),
                    format!("`{}` ada di luar folder `{CONFIG_FILE}`", r.value),
                ),
            );
            return;
        }
        if let Err(e) = literal::file_path(&r.value) {
            self.error(
                "E007",
                r.span,
                tr(
                    format!("`{}` isn't {}", r.value, e.en),
                    format!("`{}` bukan {}", r.value, e.id),
                ),
            );
            return;
        }
        let existing = if name == self.entry_key {
            Some(0)
        } else {
            self.files.iter().position(|f| f.name == name)
        };
        if let Some(idx) = existing {
            if self.state.get(idx) == Some(&State::Loading) {
                self.error(
                    "E602",
                    r.span,
                    tr(
                        format!("circular import: `{name}` is still loading and is imported again here"),
                        format!("import melingkar: `{name}` sedang dimuat dan di-import lagi di sini"),
                    ),
                );
            }
            // Sudah dimuat: satu file hanya diterapkan sekali.
            return;
        }
        match self.loader.load(&name) {
            Ok(text) => {
                self.files.push(SourceFile::new(&name, &text));
                self.visit(self.files.len() - 1);
            }
            Err(e) => self.error(
                "E601",
                r.span,
                tr(
                    format!("can't read `{name}`: {e}"),
                    format!("tidak bisa membaca `{name}`: {e}"),
                ),
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{join_path, relative_to_main};

    #[test]
    fn joins_relative_to_importer() {
        assert_eq!(join_path("main.dim", "shop.dim"), "shop.dim");
        assert_eq!(join_path("main.dim", "./systems/shop.dim"), "systems/shop.dim");
        assert_eq!(join_path("systems/shop.dim", "../common.dim"), "common.dim");
        assert_eq!(join_path("main.dim", "../shared/x.dim"), "../shared/x.dim");
        assert_eq!(join_path("a/b/c.dim", "/abs/x.dim"), "/abs/x.dim");
        assert_eq!(join_path("/main.dim", "../shared/x.dim"), "/shared/x.dim");
        assert_eq!(
            join_path("examples/shop/main.dim", "dim.config"),
            "examples/shop/dim.config"
        );
    }

    #[test]
    fn relative_paths() {
        assert_eq!(relative_to_main("main.dim", "../x.dim"), "../x.dim");
        assert_eq!(relative_to_main("p/main.dim", "p/a/x.dim"), "a/x.dim");
    }
}
