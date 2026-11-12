//! Compiler dim untuk browser. Satu fungsi ekspor, [`compile`], yang mengembalikan JSON:
//! `{ "model": Model | null, "diagnostics": [{ severity, code, message, line, col, endLine, endCol }] }`.
//!
//! Logikanya ada di [`compile_json`] supaya bisa diuji native; pembungkus wasm hanya memanggilnya.

use dim::diag::Severity;
use dim::model::Model;
use serde::Serialize;
use wasm_bindgen::prelude::wasm_bindgen;

/// Nama file di `span.file` dan pesan diagnostik. Editor hanya punya satu dokumen.
pub const FILE_NAME: &str = "main.dim";

/// Diagnostik dengan posisi baris/kolom, formatnya sama dengan `SpanOut` di model
/// (mulai dari 1, kolom dihitung per karakter).
#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Diag {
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
}

/// Kompilasi satu dokumen. `import` dan `amends` gagal dengan E040 karena tidak ada file lain.
pub fn compile_source(text: &str) -> Compiled {
    let out = dim::compile(FILE_NAME, text);
    let diagnostics = out
        .diagnostics
        .iter()
        .map(|d| {
            let file = &out.files[d.span.file as usize];
            let (line, col) = file.line_col(d.span.start);
            let (end_line, end_col) = file.line_col(d.span.end);
            Diag {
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
    }
}

/// Seperti [`compile_source`], tapi langsung dalam bentuk JSON.
pub fn compile_json(text: &str) -> String {
    serde_json::to_string(&compile_source(text)).expect("model dim selalu bisa diserialisasi")
}

/// Ekspor untuk JavaScript: `compile(text: string): string` (JSON).
#[wasm_bindgen(js_name = compile)]
pub fn compile_wasm(text: &str) -> String {
    compile_json(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn json(text: &str) -> Value {
        serde_json::from_str(&compile_json(text)).unwrap()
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
}
