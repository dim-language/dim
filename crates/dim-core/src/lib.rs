//! Compiler, formatter, diagnostics and model for the Dim language.

mod compiler;
mod diagnostics;
mod domain;
mod resolution;
mod syntax;

pub mod model;
pub mod vocab;

// Jalur publik SDK tetap sama saat modul internal dipindah.
pub use compiler::{Output, compile, compile_with, loader as load};
pub use diagnostics::{diag, i18n};
pub use resolution::Reference;
pub use syntax::{ast, format, lexer, literal, parser};

pub mod analyze {
    pub use crate::compiler::analyze;
}
