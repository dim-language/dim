//! Test integrasi untuk level kode v0.2 (spesifikasi §6.2 relasi struktural, §6.4 detail kode).

use dim::compile;
use dim::model::Model;

const SHOP: &str = include_str!("fixtures/shop-single.dim");

/// Kerangka minimal: satu component tempat elemen `code` ditulis.
fn wrap(body: &str) -> String {
    format!("system s {{ container c {{ component k {{\n{body}\n}} }} }}\n")
}

fn model(src: &str) -> Model {
    let out = compile("test.dim", src);
    assert!(!out.has_errors(), "error tak terduga:\n{}", out.render_diagnostics());
    out.model.unwrap()
}

fn assert_codes(src: &str, expected: &[&str]) {
    let out = compile("test.dim", src);
    let got: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert_eq!(got, expected, "diagnostik:\n{}", out.render_diagnostics());
}

// ---------------------------------------------------------------------------
// Detail kode
// ---------------------------------------------------------------------------

#[test]
fn function_with_params_returns_and_throws() {
    let m = model(&wrap(
        r#"code f "parse_order" {
             form function;
             description "Membaca order dari JSON.";
             param raw "&str" "JSON mentah dari request";
             param strict "bool";
             returns "Result<Order>" "Order yang sudah divalidasi";
             throws "ParseError" "JSON tidak valid";
             throws "ValidationError";
             visibility public;
             async;
           }"#,
    ));
    let code = m.nodes.last().unwrap().code.as_ref().unwrap();
    assert_eq!(code.form.as_deref(), Some("function"));
    assert_eq!(code.visibility.as_deref(), Some("public"));
    assert!(code.is_async);
    assert_eq!(code.params.len(), 2);
    assert_eq!(code.params[0].name, "raw");
    assert_eq!(code.params[0].ty, "&str");
    assert_eq!(code.params[0].description.as_deref(), Some("JSON mentah dari request"));
    assert_eq!(code.params[1].description, None);
    let ret = code.returns.as_ref().unwrap();
    assert_eq!(ret.ty, "Result<Order>");
    assert_eq!(code.throws.len(), 2);
    assert_eq!(code.throws[1].ty, "ValidationError");
}

#[test]
fn class_with_constructor_field_and_method() {
    let m = model(&wrap(
        r#"code repo "OrderRepository" {
             form class;
             description "Akses order di Postgres.";
             param pool "PgPool";
             code pool "pool" { form field; type "PgPool"; visibility private; static }
             code find "find" { form method; description "Ambil satu order."; returns "Option<Order>" }
             abstract;
           }"#,
    ));
    let node = |id: &str| m.nodes.iter().find(|n| n.id == id).unwrap();
    let class = node("s.c.k.repo").code.as_ref().unwrap();
    assert!(class.is_abstract);
    assert_eq!(class.params[0].name, "pool");
    let field = node("s.c.k.repo.pool").code.as_ref().unwrap();
    assert_eq!(field.ty.as_deref(), Some("PgPool"));
    assert!(field.is_static);
    assert_eq!(field.visibility.as_deref(), Some("private"));
}

#[test]
fn code_detail_json_shape() {
    let m = model(&wrap(r#"code f { form function; description "x"; param a "A" }"#));
    let v = serde_json::to_value(&m).unwrap();
    let f = v["nodes"].as_array().unwrap().last().unwrap();
    assert_eq!(
        f["code"],
        serde_json::json!({
            "form": "function",
            "visibility": null,
            "static": false,
            "abstract": false,
            "async": false,
            "type": null,
            "typeRefs": [],
            "params": [{ "name": "a", "type": "A", "description": null, "refs": [] }],
            "returns": null,
            "throws": [],
            "http": null
        })
    );
    assert_eq!(f["httpDefaults"], serde_json::Value::Null);
}

#[test]
fn plain_code_has_empty_detail() {
    let m = model(&wrap("code x;"));
    let code = m.nodes.last().unwrap().code.as_ref().unwrap();
    assert_eq!(code.form, None);
    assert!(code.params.is_empty());
}

#[test]
fn code_attributes_only_on_code() {
    assert_codes("system s { form class; }", &["E031"]);
    assert_codes("system s { container c { param x \"X\"; } }", &["E031"]);
    assert_codes(
        "system s { container a; container b; a -> b { returns \"X\" } }",
        &["E031"],
    );
}

#[test]
fn e031_attribute_does_not_fit_form() {
    // Field di luar tipe juga kena W021.
    assert_codes(&wrap(r#"code f { form field; returns "X" }"#), &["W021", "E031"]);
    assert_codes(
        &wrap(r#"code f { form interface; description "x"; param a "A" }"#),
        &["E031"],
    );
    assert_codes(
        &wrap(r#"code f { form function; description "x"; type "X" }"#),
        &["E031"],
    );
    assert_codes(&wrap(r#"code f { form class; description "x"; async }"#), &["E031"]);
    // Tanpa form, semua atribut kode diterima.
    model(&wrap(r#"code f { param a "A"; returns "B"; type "C"; async }"#));
}

#[test]
fn e032_bad_code_values() {
    assert_codes(&wrap(r#"code f { param "a" "A" }"#), &["E032"]);
    assert_codes(&wrap("code f { param a; }"), &["E032"]);
    assert_codes(&wrap(r#"code f { returns X }"#), &["E032"]);
    assert_codes(&wrap("code f { visibility secret; }"), &["E032"]);
    assert_codes(&wrap(r#"code f { form "class" }"#), &["E032"]);
}

#[test]
fn e033_and_e036_duplicates() {
    assert_codes(&wrap(r#"code f { returns "A"; returns "B" }"#), &["E033"]);
    assert_codes(&wrap("code f { form function; form method; }"), &["W020", "E033"]);
    assert_codes(&wrap(r#"code f { param a "A"; param a "B" }"#), &["E036"]);
}

#[test]
fn w004_unknown_form_is_kept() {
    let out = compile("t.dim", &wrap("code f { form macro; }"));
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert_eq!(codes, ["W004"]);
    let m = out.model.unwrap();
    assert_eq!(
        m.nodes.last().unwrap().code.as_ref().unwrap().form.as_deref(),
        Some("macro")
    );
}

#[test]
fn w020_missing_description() {
    assert_codes(&wrap("code f { form function; }"), &["W020"]);
    assert_codes(&wrap("code f { form class; }"), &["W020"]);
    // Field dan module tidak wajib.
    assert_codes(&wrap("code m { form module; }"), &[]);
    assert_codes(
        &wrap(r#"code t { form struct; description "x"; code f { form field } }"#),
        &[],
    );
}

#[test]
fn w021_member_outside_type() {
    assert_codes(&wrap(r#"code m { form method; description "x" }"#), &["W021"]);
    assert_codes(
        &wrap(r#"code f { form function; description "x"; code m { form method; description "y" } }"#),
        &["W021"],
    );
    assert_codes(&wrap("code f { form field; }"), &["W021"]);
    assert_codes(&wrap(r#"code m { form module; code f { form field } }"#), &[]);
}

// ---------------------------------------------------------------------------
// Relasi struktural dan rekursi
// ---------------------------------------------------------------------------

const TYPES: &str = r#"
code base "Base" { form interface; description "kontrak" }
code impl_ "Impl" { form class; description "implementasi" }
code walk "walk" { form function; description "telusuri pohon" }
"#;

#[test]
fn structural_relations() {
    let src = format!(
        "{}\nimpl_ -> base {{ op implements }}\n",
        wrap(&format!("{TYPES}\nimpl_ -> base {{ op extends }}"))
    );
    // Relasi kedua ditulis di top-level, jadi butuh path lengkap.
    let src = src.replace(
        "impl_ -> base { op implements }",
        "s.c.k.impl_ -> s.c.k.base { op implements }",
    );
    let m = model(&src);
    assert_eq!(m.edges.len(), 2);
    for e in &m.edges {
        assert_eq!(e.category, "structure");
        assert!(e.data.is_empty());
    }
    assert_eq!(m.edges[0].op, "extends");
}

#[test]
fn e037_structural_needs_code_on_both_ends() {
    assert_codes(
        "system s { container a; container b; a -> b { op extends } }",
        &["E037"],
    );
}

#[test]
fn e038_structural_has_no_data() {
    assert_codes(
        &wrap(&format!("{TYPES}\nimpl_ -> base {{ op owns; data push \"X\" }}")),
        &["E038"],
    );
}

#[test]
fn recursion_is_a_self_call() {
    let m = model(&wrap(&format!(
        "{TYPES}\nwalk -> walk \"anak berikutnya\" {{ op call }}"
    )));
    let e = m.edges.last().unwrap();
    assert_eq!(e.from, "s.c.k.walk");
    assert_eq!(e.to, "s.c.k.walk");
    assert_eq!(e.id, "s.c.k.walk->s.c.k.walk#0");
}

#[test]
fn e021_self_relation_still_rejected_otherwise() {
    // Bukan code.
    assert_codes("system s { container a; } s.a -> s.a { op call }", &["E021"]);
    // Code tapi bukan call.
    assert_codes(&wrap(&format!("{TYPES}\nwalk -> walk {{ op read }}")), &["E021"]);
}

#[test]
fn method_calls_sibling_and_uses_field() {
    let m = model(&wrap(
        r#"code repo "Repo" {
             form class; description "x";
             code pool { form field; type "Pool" }
             code a { form method; description "a" }
             code b { form method; description "b" }
           }
           repo.a -> repo.b { op call }
           repo.b -> repo.pool { op read }"#,
    ));
    assert_eq!(m.edges.len(), 2);
    assert_eq!(m.edges[1].data[0].dir, dim::model::Dir::Pull);
}

// ---------------------------------------------------------------------------
// Contoh
// ---------------------------------------------------------------------------

#[test]
fn shop_example_uses_v02_without_warnings() {
    let out = compile("shop.dim", SHOP);
    assert!(out.diagnostics.is_empty(), "{}", out.render_diagnostics());
    let m = out.model.unwrap();
    let save = m.nodes.iter().find(|n| n.id == "shop.api.orders.repo.save").unwrap();
    let code = save.code.as_ref().unwrap();
    assert_eq!(code.form.as_deref(), Some("method"));
    assert_eq!(code.throws[0].ty, "DbError");
    assert!(save.description.is_some());
    let implements = m.edges.iter().find(|e| e.op == "implements").unwrap();
    assert_eq!(implements.category, "structure");
}
