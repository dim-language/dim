//! Pembantu bersama untuk test integrasi.
#![allow(dead_code)]

use std::path::{Path, PathBuf};

use dim::load::{FsLoader, MemLoader};
use dim::model::Model;
use dim::{Output, compile_with};

/// `dim.config` minimal untuk test yang tidak butuh deklarasi khusus.
pub const CONFIG: &str = r#"dim "0.6";

tech kotlin "Kotlin";
tech postgres "PostgreSQL";
tech https "HTTPS";

tag pci "Stores card data";

scope ordersWrite "orders:write";

root shopRepo {
  repo "https://github.com/acme/shop";
  branch "main";
}
"#;

pub fn docs() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps/docs")
}

/// Compile file `main` dari folder di disk.
pub fn compile_dir(dir: &Path, main: &str) -> Output {
    let text = std::fs::read_to_string(dir.join(main)).unwrap();
    compile_with(
        main,
        &text,
        &FsLoader {
            root: dir.to_path_buf(),
        },
    )
}

/// Compile `main.dim` dengan [`CONFIG`] dan file tambahan.
pub fn compile_files(main: &str, extra: &[(&str, &str)]) -> Output {
    compile_project(CONFIG, main, extra)
}

pub fn compile_project(config: &str, main: &str, extra: &[(&str, &str)]) -> Output {
    let mut files: Vec<(String, String)> = vec![("dim.config".into(), config.into())];
    files.extend(extra.iter().map(|(k, v)| (k.to_string(), v.to_string())));
    compile_with("main.dim", main, &MemLoader::new(files))
}

pub fn codes(out: &Output) -> Vec<&'static str> {
    out.diagnostics.iter().map(|d| d.code).collect()
}

pub fn ok(out: Output) -> Model {
    assert!(
        out.diagnostics.is_empty(),
        "diagnostik tak terduga:\n{}",
        out.render_diagnostics()
    );
    out.model.expect("model")
}

/// `dim "0.6";` di depan isi file.
pub fn v(body: &str) -> String {
    format!("dim \"0.6\";\n{body}")
}
