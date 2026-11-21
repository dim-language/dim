//! SDK Rust untuk `dim`: parser dan analyzer bahasa, plus peta zoom (`map`) dan edit lewat peta (`edit`).
//! Spesifikasi: `docs/src/content/docs/referensi/spesifikasi.md`.
//!
//! Semua logika dan teks untuk pengguna ada di sini. Binding lain (WASM di `dim-web`, `@dim/sdk` untuk
//! TypeScript) hanya membungkus crate ini.

pub mod analyze;
pub mod ast;
pub mod code;
pub mod diag;
#[cfg(feature = "edit")]
pub mod edit;
pub mod format;
pub mod http;
pub mod i18n;
pub mod lexer;
pub mod load;
#[cfg(feature = "map")]
pub mod map;
pub mod model;
pub mod parser;
pub mod vocab;

use diag::{Diagnostic, SourceFile, Span};
use load::{Loader, MemLoader};
use model::Model;

pub struct Output {
    /// `None` kalau ada minimal satu error.
    pub model: Option<Model>,
    /// Error dan warning, diurutkan berdasarkan posisi di sumber.
    pub diagnostics: Vec<Diagnostic>,
    pub files: Vec<SourceFile>,
    /// Occurrences of resolved type names in explicitly written type strings.
    pub type_references: Vec<TypeReference>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeReference {
    pub target: String,
    /// Element with the type attribute, or `None` for relation data.
    pub owner: Option<String>,
    /// The byte range of the individual name, excluding the string delimiters.
    pub span: Span,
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

/// Lex, parse, dan analisis satu file `.dim` tanpa akses ke file lain (`import` akan gagal dengan E040).
/// `name` dipakai di `span.file` dan pesan diagnostik.
pub fn compile(name: &str, text: &str) -> Output {
    compile_with(name, text, &MemLoader::default())
}

/// Seperti [`compile`], tapi file yang di-`import` atau di-`amends` dibaca lewat `loader`.
/// Path import di-resolve relatif terhadap file pengimpornya, dimulai dari `name`.
pub fn compile_with(name: &str, text: &str, loader: &dyn Loader) -> Output {
    let mut files = vec![SourceFile::new(name, text)];
    let mut diagnostics = Vec::new();
    let units = load::load_all(&mut files, loader, &mut diagnostics);
    let (model, type_references) = analyze::analyze_with_references(&units, &files, &mut diagnostics);
    diagnostics.sort_by_key(|d| (d.span.file, d.span.start));
    Output {
        model,
        diagnostics,
        files,
        type_references,
    }
}
