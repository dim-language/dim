//! Memuat file yang di-`import` atau di-`amends` (SPEC §11.1) dan menentukan urutan penerapannya.

use std::collections::HashMap;
use std::path::PathBuf;

use crate::ast::{FileRef, Stmt};
use crate::diag::{Diagnostic, SourceFile};
use crate::{lexer, parser};

/// Sumber isi file. Path yang diminta sudah dinormalisasi relatif terhadap file utama.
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

impl Loader for MemLoader {
    fn load(&self, path: &str) -> Result<String, String> {
        self.files
            .get(path)
            .cloned()
            .ok_or_else(|| "file tidak ditemukan".to_string())
    }
}

/// Satu file yang sudah di-parse, siap dianalisis.
pub struct Unit {
    pub file: u32,
    pub stmts: Vec<Stmt>,
    /// File ini diawali `amends`, jadi `extend` boleh menimpa dan `remove` boleh dipakai.
    pub amends: bool,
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

pub(crate) fn relative_to_main(main: &str, path: &str) -> String {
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

/// Lex dan parse file utama (`files[0]`) beserta semua yang di-import atau di-amends.
/// Hasilnya berurutan: dependensi selalu sebelum file yang memakainya.
pub fn load_all(files: &mut Vec<SourceFile>, loader: &dyn Loader, diags: &mut Vec<Diagnostic>) -> Vec<Unit> {
    let entry_key = join_path("", &files[0].name);
    let mut l = Load {
        files,
        loader,
        diags,
        entry_key,
        state: Vec::new(),
        units: Vec::new(),
    };
    l.visit(0);
    l.units
}

struct Load<'a> {
    files: &'a mut Vec<SourceFile>,
    loader: &'a dyn Loader,
    diags: &'a mut Vec<Diagnostic>,
    entry_key: String,
    state: Vec<State>,
    units: Vec<Unit>,
}

impl Load<'_> {
    fn visit(&mut self, file: usize) {
        self.state.resize(self.files.len(), State::Done);
        self.state[file] = State::Loading;
        let tokens = lexer::lex(file as u32, &self.files[file].text, self.diags);
        let stmts = parser::parse(tokens, self.diags);

        let first = usize::from(matches!(stmts.first(), Some(Stmt::Version(_))));
        let amends = matches!(stmts.get(first), Some(Stmt::Amends(_)));
        for (i, s) in stmts.iter().enumerate() {
            if let Stmt::Amends(r) = s
                && i != first
            {
                self.diags.push(Diagnostic::error(
                    "E043",
                    r.span,
                    "`amends` hanya boleh sekali, di awal file setelah deklarasi `dim` jika ada",
                ));
            }
        }
        for s in &stmts {
            if let Stmt::Import(r) | Stmt::Amends(r) = s {
                self.dependency(file, r);
            }
        }
        self.state[file] = State::Done;
        self.units.push(Unit {
            file: file as u32,
            stmts,
            amends,
        });
    }

    fn dependency(&mut self, from: usize, r: &FileRef) {
        let name = join_path(&self.files[from].name, &r.path.value);
        let existing = if name == self.entry_key {
            Some(0)
        } else {
            self.files.iter().position(|f| f.name == name)
        };
        if let Some(idx) = existing {
            if self.state.get(idx) == Some(&State::Loading) {
                self.diags.push(Diagnostic::error(
                    "E041",
                    r.path.span,
                    format!("import melingkar: `{name}` sedang dimuat dan kembali di-import di sini"),
                ));
            }
            // Sudah dimuat: satu file hanya diterapkan sekali.
            return;
        }
        match self.loader.load(&name) {
            Ok(text) => {
                self.files.push(SourceFile::new(&name, &text));
                self.visit(self.files.len() - 1);
            }
            Err(e) => self.diags.push(Diagnostic::error(
                "E040",
                r.path.span,
                format!("tidak bisa membaca `{name}`: {e}"),
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::join_path;

    #[test]
    fn joins_relative_to_importer() {
        assert_eq!(join_path("main.dim", "shop.dim"), "shop.dim");
        assert_eq!(join_path("main.dim", "./systems/shop.dim"), "systems/shop.dim");
        assert_eq!(join_path("systems/shop.dim", "../common.dim"), "common.dim");
        assert_eq!(join_path("main.dim", "../shared/x.dim"), "../shared/x.dim");
        assert_eq!(join_path("a/b/c.dim", "/abs/x.dim"), "/abs/x.dim");
        assert_eq!(join_path("/main.dim", "../shared/x.dim"), "/shared/x.dim");
    }
}
