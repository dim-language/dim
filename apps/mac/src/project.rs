//! File utama di disk: baca, kompilasi bersama file yang di-import, dan pantau perubahannya.

use std::collections::{BTreeSet, HashMap};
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
    /// Nama file (relatif terhadap folder file utama) dan posisi byte di dalamnya.
    pub file: String,
    pub offset: usize,
    /// Akhir rentang (eksklusif) yang bermasalah.
    pub end: usize,
}

pub struct Compiled {
    /// `None` kalau ada error.
    pub model: Option<Model>,
    pub problems: Vec<Problem>,
    /// Folder semua file yang ikut dibaca, untuk dipantau.
    pub folders: BTreeSet<PathBuf>,
    /// Semua file yang ikut dibaca: nama (relatif terhadap folder file utama) dan isinya. File utama lebih dulu.
    pub files: Vec<(String, String)>,
}

/// Teks yang sedang diedit menang atas isi disk, supaya peta mengikuti ketikan sebelum disimpan.
struct EditedFirst<'a> {
    root: PathBuf,
    edited: &'a HashMap<String, String>,
}

impl dim::load::Loader for EditedFirst<'_> {
    fn load(&self, path: &str) -> Result<String, String> {
        match self.edited.get(path) {
            Some(text) => Ok(text.clone()),
            None => std::fs::read_to_string(self.root.join(path)).map_err(|e| e.to_string()),
        }
    }
}

/// Nama file utama seperti yang dipakai compiler: nama file tanpa foldernya.
pub fn entry_name(entry: &Path) -> Option<&str> {
    entry.file_name().and_then(|n| n.to_str())
}

/// Kompilasi `entry`. Isi file diambil dari `edited` kalau ada di sana, selain itu dari disk.
/// `Err` kalau file utamanya sendiri tidak terbaca.
pub fn compile(entry: &Path, edited: &HashMap<String, String>) -> Result<Compiled, String> {
    let name = entry_name(entry).ok_or("nama file tidak valid")?;
    let root = entry.parent().map(Path::to_path_buf).unwrap_or_default();
    let loader = EditedFirst {
        root: root.clone(),
        edited,
    };
    let text = dim::load::Loader::load(&loader, name)?;
    let out = dim::compile_with(name, &text, &loader);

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
                file: file.name.clone(),
                offset: d.span.start,
                end: d.span.end,
            }
        })
        .collect();
    let folders = out
        .files
        .iter()
        .filter_map(|f| root.join(&f.name).parent().map(Path::to_path_buf))
        .collect();
    let files = out.files.iter().map(|f| (f.name.clone(), f.text.clone())).collect();
    Ok(Compiled {
        model: out.model,
        problems,
        folders,
        files,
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

/// Pindahkan `path` ke Tong Sampah, sama dengan "Pindahkan ke Tong Sampah" di Finder: file di disk
/// eksternal masuk ke Tong Sampah disk itu, dan "Kembalikan" di Finder tetap bekerja.
/// Mengembalikan letak file itu di Tong Sampah.
pub fn trash(path: &Path) -> Result<PathBuf, String> {
    use objc2_foundation::{NSFileManager, NSString, NSURL};
    let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
    let mut landed = None;
    NSFileManager::defaultManager()
        .trashItemAtURL_resultingItemURL_error(&url, Some(&mut landed))
        .map_err(|e| {
            format!(
                "Tidak bisa memindahkan {} ke Tong Sampah: {}",
                path.display(),
                e.localizedDescription()
            )
        })?;
    landed
        .and_then(|url| url.path())
        .map(|p| PathBuf::from(p.to_string()))
        .ok_or_else(|| {
            format!(
                "{} dipindahkan, tapi letaknya di Tong Sampah tidak diketahui.",
                path.display()
            )
        })
}
