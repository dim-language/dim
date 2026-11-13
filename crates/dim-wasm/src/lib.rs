//! Compiler dim untuk browser. Satu fungsi ekspor, [`compile`], yang menerima nama file utama dan
//! semua file project (JSON `{ "<nama>": "<isi>" }`), lalu mengembalikan JSON:
//! `{ "model": Model | null, "diagnostics": [{ file, severity, code, message, line, col, endLine, endCol }], "files": [nama] }`.
//!
//! Logikanya ada di [`compile_project`] supaya bisa diuji native; pembungkus wasm hanya memanggilnya.

use std::collections::HashMap;

use dim::diag::Severity;
use dim::load::MemLoader;
use dim::model::Model;
use serde::Serialize;
use wasm_bindgen::prelude::{JsError, wasm_bindgen};

/// Nama file untuk [`compile_source`], yang hanya punya satu dokumen.
pub const FILE_NAME: &str = "main.dim";

/// Diagnostik dengan posisi baris/kolom, formatnya sama dengan `SpanOut` di model
/// (mulai dari 1, kolom dihitung per karakter).
#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Diag {
    /// Nama file tempat diagnostik ini berada, sama dengan `span.file` di model.
    pub file: String,
    pub severity: &'static str,
    pub code: &'static str,
    pub message: String,
    pub line: usize,
    pub col: usize,
    pub end_line: usize,
    pub end_col: usize,
}

#[derive(Debug, Serialize)]
pub struct Compiled {
    /// `None` kalau ada minimal satu error.
    pub model: Option<Model>,
    pub diagnostics: Vec<Diag>,
    /// File yang ikut dimuat: file utama, lalu semua yang terjangkau lewat `import`/`amends`.
    pub files: Vec<String>,
}

/// Kompilasi `entry` beserta file lain di `files` yang ia `import` atau `amends`.
/// `entry` yang tidak ada di `files` dianggap file kosong.
pub fn compile_project(entry: &str, files: HashMap<String, String>) -> Compiled {
    let text = files.get(entry).cloned().unwrap_or_default();
    let out = dim::compile_with(entry, &text, &MemLoader { files });
    let diagnostics = out
        .diagnostics
        .iter()
        .map(|d| {
            let file = &out.files[d.span.file as usize];
            let (line, col) = file.line_col(d.span.start);
            let (end_line, end_col) = file.line_col(d.span.end);
            Diag {
                file: file.name.clone(),
                severity: match d.severity {
                    Severity::Error => "error",
                    Severity::Warning => "warning",
                },
                code: d.code,
                message: d.message.clone(),
                line,
                col,
                end_line,
                end_col,
            }
        })
        .collect();
    Compiled {
        model: out.model,
        diagnostics,
        files: out.files.into_iter().map(|f| f.name).collect(),
    }
}

/// Kompilasi satu dokumen tanpa file lain. `import` dan `amends` gagal dengan E040.
pub fn compile_source(text: &str) -> Compiled {
    compile_project(FILE_NAME, HashMap::from([(FILE_NAME.to_string(), text.to_string())]))
}

/// Seperti [`compile_project`], dengan `files` dan hasilnya dalam bentuk JSON.
pub fn compile_json(entry: &str, files: &str) -> Result<String, serde_json::Error> {
    let files: HashMap<String, String> = serde_json::from_str(files)?;
    serde_json::to_string(&compile_project(entry, files))
}

/// Ekspor untuk JavaScript: `compile(entry: string, files: string): string` (keduanya JSON kecuali `entry`).
#[wasm_bindgen(js_name = compile)]
pub fn compile_wasm(entry: &str, files: &str) -> Result<String, JsError> {
    compile_json(entry, files).map_err(|e| JsError::new(&format!("daftar file bukan JSON yang valid: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn json(text: &str) -> Value {
        serde_json::to_value(compile_source(text)).unwrap()
    }

    fn project(entry: &str, files: &[(&str, &str)]) -> Value {
        let files: HashMap<&str, &str> = files.iter().copied().collect();
        let out = compile_json(entry, &serde_json::to_string(&files).unwrap()).unwrap();
        serde_json::from_str(&out).unwrap()
    }

    #[test]
    fn valid_source_produces_model_without_errors() {
        let v = json("system shop \"Online Shop\" {\n  container api \"API\";\n}\n");
        assert_eq!(v["model"]["nodes"][1]["id"], "shop.api");
        assert_eq!(v["model"]["nodes"][1]["span"]["file"], FILE_NAME);
        assert_eq!(v["model"]["nodes"][1]["span"]["line"], 2);
        let errors = v["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|d| d["severity"] == "error")
            .count();
        assert_eq!(errors, 0);
    }

    #[test]
    fn broken_source_has_null_model_and_positioned_diagnostic() {
        // Relasi ke elemen yang tidak ada: E020 di baris 2, kolom 6–10 (path `nope`).
        let v = json("system a;\na -> nope;\n");
        assert!(v["model"].is_null());
        let d = &v["diagnostics"][0];
        assert_eq!(d["severity"], "error");
        assert_eq!(d["code"], "E020");
        assert_eq!((d["line"].as_u64(), d["col"].as_u64()), (Some(2), Some(6)));
        assert_eq!((d["endLine"].as_u64(), d["endCol"].as_u64()), (Some(2), Some(10)));
    }

    #[test]
    fn missing_brace_reports_syntax_error() {
        let v = json("system a {\n  container b;\n");
        assert!(v["model"].is_null());
        assert_eq!(v["diagnostics"][0]["code"], "E001");
    }

    #[test]
    fn non_ascii_does_not_shift_columns() {
        // "Tokó 🛒" berisi karakter multi-byte; `nope` tetap di kolom karakter ke-25.
        let src = "system a \"Tokó 🛒\"; a -> nope;";
        let v = json(src);
        let d = &v["diagnostics"][0];
        assert_eq!(d["code"], "E020");
        let expected = src[..src.find("nope").unwrap()].chars().count() + 1;
        assert_eq!(d["col"].as_u64(), Some(expected as u64));
        assert_eq!(d["endCol"].as_u64(), Some(expected as u64 + 4));
    }

    #[test]
    fn warnings_keep_the_model() {
        let v = json("system a { shape blob }");
        assert!(v["model"].is_object());
        assert_eq!(v["diagnostics"][0]["severity"], "warning");
        assert_eq!(v["diagnostics"][0]["code"], "W001");
    }

    #[test]
    fn import_and_extend_across_files() {
        let v = project(
            "main.dim",
            &[
                ("main.dim", "import \"shop.dim\";\nextend shop.api { tech \"Rust\" }\n"),
                ("shop.dim", "system shop {\n  container api;\n}\n"),
                ("unused.dim", "system nope {"),
            ],
        );
        assert_eq!(v["diagnostics"].as_array().unwrap().len(), 0);
        assert_eq!(v["files"], serde_json::json!(["main.dim", "shop.dim"]));
        let api = &v["model"]["nodes"][1];
        assert_eq!(api["id"], "shop.api");
        assert_eq!(api["tech"], "Rust");
        assert_eq!(api["span"]["file"], "shop.dim");
        assert_eq!(api["span"]["line"], 2);
    }

    #[test]
    fn diagnostics_name_their_file() {
        let v = project(
            "main.dim",
            &[
                ("main.dim", "import \"shop.dim\";\nimport \"gone.dim\";\n"),
                ("shop.dim", "system shop;\nshop -> nope;\n"),
            ],
        );
        assert!(v["model"].is_null());
        let found: Vec<(&str, &str, u64)> = v["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .map(|d| {
                (
                    d["file"].as_str().unwrap(),
                    d["code"].as_str().unwrap(),
                    d["line"].as_u64().unwrap(),
                )
            })
            .collect();
        assert_eq!(found, vec![("main.dim", "E040", 2), ("shop.dim", "E020", 2)]);
    }

    #[test]
    fn amends_entry_overrides_base() {
        let v = project(
            "to-be.dim",
            &[
                ("main.dim", "system shop {\n  container old;\n}\n"),
                (
                    "to-be.dim",
                    "amends \"main.dim\";\nremove shop.old;\nextend shop { container fresh; }\n",
                ),
            ],
        );
        let ids: Vec<&str> = v["model"]["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| n["id"].as_str().unwrap())
            .collect();
        assert_eq!(ids, vec!["shop", "shop.fresh"]);
    }

    #[test]
    fn invalid_file_list_is_an_error() {
        assert!(compile_json("main.dim", "[]").is_err());
    }
}
