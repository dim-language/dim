mod architecture;
pub mod loader;
mod lowering;
mod output;
mod pipeline;
mod spans;

pub use output::Output;
pub use pipeline::{analyze, compile, compile_with};
