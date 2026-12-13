use dim::{compile_project, format_file, load::MemLoader};

#[test]
fn project_api_preserves_file_order_and_positions() {
    let files = MemLoader::new([
        ("dim.config", r#"dim "0.6";"#),
        (
            "main.dim",
            "dim \"0.6\";\nsystem a \"Tokó 🛒\";\nr: a -> nope { op use; }\n",
        ),
    ]);
    let result = compile_project("main.dim", &files);
    assert_eq!(result.files, ["main.dim", "dim.config"]);
    assert!(result.model.is_none());
    let error = &result.diagnostics[0];
    assert_eq!(error.code, "E208");
    assert_eq!((error.line, error.col, error.end_col), (3, 9, 13));
    assert_ne!(error.message, error.message_id);
}

#[test]
fn project_and_formatter_errors_identify_the_input() {
    let missing = compile_project("missing.dim", &MemLoader::default());
    assert!(missing.files.is_empty());
    assert_eq!(missing.diagnostics[0].code, "E601");
    assert_eq!(missing.diagnostics[0].file, "missing.dim");
    let invalid = format_file("bad.dim", "system shop {");
    assert!(invalid.text.is_none());
    assert_eq!(invalid.diagnostics[0].file, "bad.dim");
    assert_eq!(invalid.diagnostics[0].code, "E001");
}
