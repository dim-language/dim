//! SDK Rust untuk `dim`: parser dan analyzer bahasa, plus peta zoom (`map`) dan edit lewat peta (`edit`).
//! Spesifikasi: `docs/src/content/docs/referensi/spesifikasi.md` (v0.6).
//!
//! Semua logika dan teks untuk pengguna ada di sini. Binding lain (WASM di `dim-web`, `@dim/sdk` untuk
//! TypeScript) hanya membungkus crate ini.

pub mod analyze;
pub mod ast;
pub mod diag;
#[cfg(feature = "edit")]
pub mod edit;
pub mod format;
pub mod i18n;
pub mod lexer;
pub mod literal;
pub mod load;
#[cfg(feature = "map")]
pub mod map;
pub mod model;
pub mod parser;
pub mod vocab;

use diag::{Diagnostic, SourceFile};
use load::{Loader, MemLoader};
use model::Model;

pub struct Output {
    /// `None` kalau ada minimal satu error (SPEC §15).
    pub model: Option<Model>,
    /// Diagnostik, diurutkan berdasarkan file dan posisi.
    pub diagnostics: Vec<Diagnostic>,
    /// File utama di indeks 0, lalu file lain sesuai urutan dimuat (termasuk `dim.config`).
    pub files: Vec<SourceFile>,
    /// Setiap path elemen di sumber yang berhasil di-resolve, urut per file dan posisi. Dipakai edit lewat
    /// peta untuk menulis ulang rujukan saat elemen dipindah.
    pub references: Vec<Reference>,
}

/// Satu path elemen di sumber (ujung relasi, tipe, `extend`, `deploy`, ...) dan path penuh elemen yang
/// ditunjuknya.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reference {
    pub span: diag::Span,
    pub target: String,
}

impl Output {
    pub fn has_errors(&self) -> bool {
        self.diagnostics.iter().any(Diagnostic::is_error)
    }

    /// Semua diagnostik dalam format terminal.
    pub fn render_diagnostics(&self) -> String {
        self.diagnostics
            .iter()
            .map(|d| diag::render(d, &self.files[d.span.file as usize]))
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/// Compile satu file tanpa akses ke file lain. Karena `dim.config` tidak bisa dibaca, hasilnya selalu E101;
/// pakai [`compile_with`] untuk proyek sungguhan.
pub fn compile(name: &str, text: &str) -> Output {
    compile_with(name, text, &MemLoader::default())
}

/// Compile proyek dengan file utama `name`. `dim.config` di folder file utama, dan file yang di-`import` atau
/// di-`amends`, dibaca lewat `loader` (path relatif terhadap folder file utama).
pub fn compile_with(name: &str, text: &str, loader: &dyn Loader) -> Output {
    let mut files = vec![SourceFile::new(name, text)];
    let mut diagnostics = Vec::new();
    let project = load::load_project(&mut files, loader, &mut diagnostics);
    let (model, references) = analyze::analyze(&project, &files, &mut diagnostics);
    diagnostics.sort_by_key(|d| (d.span.file, d.span.start));
    Output {
        model,
        diagnostics,
        files,
        references,
    }
}
