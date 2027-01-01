#![doc = include_str!("../README.md")]
#[cfg(feature = "edit")]
pub use dim_sdk::edit;
#[cfg(feature = "map")]
pub use dim_sdk::map;
pub use dim_sdk::{
    CompiledProject, FormattedFile, Output, ProjectDiagnostic, Reference, analyze, ast, compile, compile_project,
    compile_with, diag, format, format_file, i18n, lexer, literal, load, model, parser, vocab,
};

pub use dim_sdk::{diff, lint};
