//! File utama di disk: baca, kompilasi bersama file yang di-import, dan pantau perubahannya.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use dim::diag::Severity;
use dim::model::Model;
use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};

pub struct Problem {
    pub error: bool,
    pub code: &'static str,
    pub message: String,
    /// `file:baris:kolom`, relatif terhadap folder file utama.
    pub at: String,
}

pub struct Compiled {
    /// `None` kalau ada error.
    pub model: Option<Model>,
    pub problems: Vec<Problem>,
    /// Folder semua file yang ikut dibaca, untuk dipantau.
    pub folders: BTreeSet<PathBuf>,
}

/// Kompilasi `entry` dari disk. `Err` kalau file utamanya sendiri tidak terbaca.
pub fn compile(entry: &Path) -> Result<Compiled, String> {
    let text = std::fs::read_to_string(entry).map_err(|e| e.to_string())?;
    let name = entry
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or("nama file tidak valid")?;
    let root = entry.parent().map(Path::to_path_buf).unwrap_or_default();
    let out = dim::compile_with(name, &text, &dim::load::FsLoader { root: root.clone() });

    let problems = out
        .diagnostics
        .iter()
        .map(|d| {
            let file = &out.files[d.span.file as usize];
            let (line, col) = file.line_col(d.span.start);
            Problem {
                error: d.severity == Severity::Error,
                code: d.code,
                message: d.message.clone(),
                at: format!("{}:{line}:{col}", file.name),
            }
        })
        .collect();
    let folders = out
        .files
        .iter()
        .filter_map(|f| root.join(&f.name).parent().map(Path::to_path_buf))
        .collect();
    Ok(Compiled {
        model: out.model,
        problems,
        folders,
    })
}

/// Pantau `folders`; `changed` dipanggil (dari thread lain) setiap ada file `.dim` yang berubah.
pub fn watch(folders: &BTreeSet<PathBuf>, changed: impl Fn() + Send + 'static) -> notify::Result<RecommendedWatcher> {
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        let Ok(event) = event else { return };
        let relevant = matches!(
            event.kind,
            EventKind::Create(_) | EventKind::Modify(_) | EventKind::Remove(_)
        );
        if relevant && event.paths.iter().any(|p| p.extension().is_some_and(|e| e == "dim")) {
            changed();
        }
    })?;
    for folder in folders {
        watcher.watch(folder, RecursiveMode::NonRecursive)?;
    }
    Ok(watcher)
}
