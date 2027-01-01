//! Shared SDK operations for native Rust and WebAssembly.
pub use dim_core::*;

#[cfg(feature = "edit")]
pub mod edit;
#[cfg(feature = "map")]
pub mod map;

mod project;
pub use project::{CompiledProject, FormattedFile, ProjectDiagnostic, compile_project, format_file};

pub mod diff;
pub mod lint;
