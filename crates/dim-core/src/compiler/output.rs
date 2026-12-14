use crate::{
    Reference,
    diag::{self, Diagnostic, SourceFile},
    model::Model,
};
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
