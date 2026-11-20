//! Test integrasi v0.3: `import`, `extend`, `amends`, `remove` (spesifikasi §11) dan `flow` (§12).

use std::path::PathBuf;

use dim::load::{FsLoader, MemLoader};
use dim::model::Model;
use dim::{Output, compile, compile_with};

/// Kompilasi `main.dim` dengan file lain di memori.
fn project(files: &[(&str, &str)]) -> Output {
    let mut loader = MemLoader::default();
    for (name, text) in files {
        loader.files.insert((*name).to_string(), (*text).to_string());
    }
    let main = loader.files["main.dim"].clone();
    compile_with("main.dim", &main, &loader)
}

fn model(files: &[(&str, &str)]) -> Model {
    let out = project(files);
    assert!(!out.has_errors(), "error tak terduga:\n{}", out.render_diagnostics());
    out.model.unwrap()
}

fn codes(files: &[(&str, &str)]) -> Vec<&'static str> {
    project(files).diagnostics.iter().map(|d| d.code).collect()
}

fn ids(m: &Model) -> Vec<&str> {
    m.nodes.iter().map(|n| n.id.as_str()).collect()
}

fn edge_ids(m: &Model) -> Vec<&str> {
    m.edges.iter().map(|e| e.id.as_str()).collect()
}

const BASE: &str = r#"
system shop {
  container api { tech "Rust"; }
  container db;
  container old;
  write_db: api -> db { op write }
  api -> old;
}
"#;

// ---------------------------------------------------------------------------
// import
// ---------------------------------------------------------------------------

#[test]
fn import_merges_elements_and_relations() {
    let m = model(&[
        (
            "main.dim",
            "import \"shop.dim\";\nperson customer;\ncustomer -> shop.api;",
        ),
        ("shop.dim", BASE),
    ]);
    assert_eq!(ids(&m), ["shop", "shop.api", "shop.db", "shop.old", "customer"]);
    // Relasi dari file yang di-import diproses lebih dulu.
    assert_eq!(
        edge_ids(&m),
        ["write_db", "shop.api->shop.old#0", "customer->shop.api#0"]
    );
    assert_eq!(m.nodes[0].span.file, "shop.dim");
    assert_eq!(m.nodes[4].span.file, "main.dim");
}

#[test]
fn import_path_is_relative_to_importer() {
    let m = model(&[
        ("main.dim", "import \"systems/shop.dim\";"),
        ("systems/shop.dim", "import \"../common/people.dim\"; system shop;"),
        ("common/people.dim", "person admin;"),
    ]);
    assert_eq!(ids(&m), ["admin", "shop"]);
    assert_eq!(m.nodes[0].span.file, "common/people.dim");
}

#[test]
fn shared_import_is_loaded_once() {
    let m = model(&[
        ("main.dim", "import \"a.dim\"; import \"b.dim\";"),
        ("a.dim", "import \"common.dim\"; system a;"),
        ("b.dim", "import \"./common.dim\"; system b;"),
        ("common.dim", "person admin;"),
    ]);
    assert_eq!(ids(&m), ["admin", "a", "b"]);
}

#[test]
fn e040_missing_file() {
    assert_eq!(codes(&[("main.dim", "import \"nope.dim\";")]), ["E040"]);
    // compile() tanpa loader tidak bisa membaca file lain.
    let out = compile("x.dim", "import \"y.dim\";");
    assert_eq!(out.diagnostics[0].code, "E040");
}

#[test]
fn e041_circular_import() {
    assert_eq!(
        codes(&[("main.dim", "import \"a.dim\";"), ("a.dim", "import \"main.dim\";")]),
        ["E041"]
    );
}

#[test]
fn e042_composition_only_at_top_level() {
    let src = r#"system s { import "x.dim"; flow f { } }"#;
    assert_eq!(codes(&[("main.dim", src)]), ["E042", "E042"]);
}

#[test]
fn e011_same_top_level_in_two_files_suggests_extend() {
    let out = project(&[
        ("main.dim", "import \"shop.dim\"; system shop;"),
        ("shop.dim", "system shop;"),
    ]);
    assert_eq!(out.diagnostics[0].code, "E011");
    assert!(out.diagnostics[0].message.contains("extend shop"));
}

#[test]
fn errors_in_imported_file_point_to_that_file() {
    let out = project(&[("main.dim", "import \"bad.dim\";"), ("bad.dim", "system s { tech 1 }")]);
    let d = &out.diagnostics[0];
    assert_eq!(out.files[d.span.file as usize].name, "bad.dim");
}

// ---------------------------------------------------------------------------
// extend
// ---------------------------------------------------------------------------

#[test]
fn extend_adds_children_relations_and_missing_attributes() {
    let m = model(&[
        (
            "main.dim",
            r#"import "shop.dim";
               extend shop.api {
                 description "Backend";
                 component audit;
                 audit -> db { op write }
               }"#,
        ),
        ("shop.dim", BASE),
    ]);
    let api = m.nodes.iter().find(|n| n.id == "shop.api").unwrap();
    assert_eq!(api.description.as_deref(), Some("Backend"));
    assert_eq!(api.tech.as_deref(), Some("Rust"));
    assert!(ids(&m).contains(&"shop.api.audit"));
    // `db` di-resolve dari scope `shop.api`, naik ke `shop`.
    assert_eq!(m.edges.last().unwrap().id, "shop.api.audit->shop.db#0");
}

#[test]
fn extend_in_same_file_and_nested() {
    let m = model(&[(
        "main.dim",
        "system s { container a; extend a { component c; } }\nextend s.a.c { code f; }",
    )]);
    assert_eq!(ids(&m), ["s", "s.a", "s.a.c", "s.a.c.f"]);
}

#[test]
fn e044_extend_cannot_overwrite() {
    assert_eq!(
        codes(&[
            ("main.dim", "import \"shop.dim\"; extend shop.api { tech \"Go\" }"),
            ("shop.dim", BASE)
        ]),
        ["E044"]
    );
    // E033 tetap untuk duplikat di blok yang sama.
    assert_eq!(
        codes(&[(
            "main.dim",
            "system s { container a; extend a { tech \"x\"; tech \"y\" } }"
        )]),
        ["E033"]
    );
}

#[test]
fn extend_unknown_target_or_nesting() {
    assert_eq!(codes(&[("main.dim", "extend nope { }")]), ["E020"]);
    // Nesting tetap divalidasi terhadap elemen yang di-extend.
    assert_eq!(codes(&[("main.dim", "system s; extend s { component c; }")]), ["E010"]);
}

// ---------------------------------------------------------------------------
// amends dan remove
// ---------------------------------------------------------------------------

#[test]
fn amends_may_overwrite_and_add() {
    let m = model(&[
        (
            "main.dim",
            r#"amends "base.dim";
               extend shop.api { tech "Go"; component audit; }"#,
        ),
        ("base.dim", BASE),
    ]);
    let api = m.nodes.iter().find(|n| n.id == "shop.api").unwrap();
    assert_eq!(api.tech.as_deref(), Some("Go"));
    assert!(ids(&m).contains(&"shop.api.audit"));
}

#[test]
fn amends_replaces_params_by_name() {
    let base = r#"system s { container c { component k {
        code f { form function; description "x"; param a "A"; param b "B"; throws "E" }
    } } }"#;
    let m = model(&[
        (
            "main.dim",
            r#"amends "base.dim"; extend s.c.k.f { param a "A2" "baru"; throws "E" "jelas" }"#,
        ),
        ("base.dim", base),
    ]);
    let code = m.nodes.last().unwrap().code.as_ref().unwrap();
    assert_eq!(code.params.len(), 2);
    assert_eq!(code.params[0].ty, "A2");
    assert_eq!(code.throws.len(), 1);
    assert_eq!(code.throws[0].description.as_deref(), Some("jelas"));
}

#[test]
fn remove_element_takes_children_and_relations() {
    let m = model(&[
        ("main.dim", "amends \"base.dim\"; remove shop.old; remove shop.db;"),
        ("base.dim", BASE),
    ]);
    assert_eq!(ids(&m), ["shop", "shop.api"]);
    assert!(m.edges.is_empty());
}

#[test]
fn remove_relation_by_id_keeps_other_ids_stable() {
    let base = "system s { container a; container b; a -> b \"x\"; a -> b \"y\"; r: a -> b \"z\"; }";
    let m = model(&[("main.dim", "amends \"base.dim\"; remove r;"), ("base.dim", base)]);
    assert_eq!(edge_ids(&m), ["s.a->s.b#0", "s.a->s.b#1"]);
    let base = "system s { container a; container b; r: a -> b; a -> b \"y\"; }";
    let m = model(&[("main.dim", "amends \"base.dim\"; remove r;"), ("base.dim", base)]);
    // Relasi kedua tetap #1 seperti di model dasar.
    assert_eq!(edge_ids(&m), ["s.a->s.b#1"]);
}

#[test]
fn removed_element_can_be_declared_again() {
    let m = model(&[
        (
            "main.dim",
            "amends \"base.dim\"; remove shop.old; extend shop { container old { tech \"new\" } }",
        ),
        ("base.dim", BASE),
    ]);
    let old = m.nodes.iter().find(|n| n.id == "shop.old").unwrap();
    assert_eq!(old.tech.as_deref(), Some("new"));
    // Relasi lama ke `old` ikut terhapus bersama elemen lamanya.
    assert_eq!(edge_ids(&m), ["write_db"]);
}

#[test]
fn e020_relation_to_removed_element() {
    assert_eq!(
        codes(&[
            (
                "main.dim",
                "amends \"base.dim\"; remove shop.old; shop.api -> shop.old;"
            ),
            ("base.dim", BASE),
        ]),
        ["E020"]
    );
}

#[test]
fn e043_amends_must_be_first() {
    assert_eq!(
        codes(&[
            ("main.dim", "person a; amends \"base.dim\";"),
            ("base.dim", "person b;")
        ]),
        ["E043"]
    );
}

#[test]
fn e045_remove_needs_amends() {
    assert_eq!(codes(&[("main.dim", "person a; remove a;")]), ["E045"]);
}

#[test]
fn e046_ambiguous_remove() {
    let base = "system s { container a; } system t; s: s.a -> t;";
    assert_eq!(
        codes(&[("main.dim", "amends \"base.dim\"; remove s;"), ("base.dim", base)]),
        ["E046"]
    );
    // `::s` selalu berarti elemen.
    let m = model(&[("main.dim", "amends \"base.dim\"; remove ::s;"), ("base.dim", base)]);
    assert_eq!(ids(&m), ["t"]);
}

#[test]
fn e020_remove_unknown() {
    assert_eq!(
        codes(&[("main.dim", "amends \"base.dim\"; remove ghost;"), ("base.dim", BASE)]),
        ["E020"]
    );
}

// ---------------------------------------------------------------------------
// flow
// ---------------------------------------------------------------------------

const FLOW_BASE: &str = r#"
system s { container a; container b; container c; }
ab: s.a -> s.b;
bc: s.b -> s.c "lanjut";
"#;

#[test]
fn flow_steps_reference_explicit_relation_ids() {
    let src =
        format!("{FLOW_BASE}\nflow f \"Alur\" {{ description \"x\"; step ab; step bc \"kedua\"; tags \"utama\" }}");
    let m = model(&[("main.dim", &src)]);
    let f = &m.flows[0];
    assert_eq!((f.id.as_str(), f.name.as_str()), ("f", "Alur"));
    let steps: Vec<_> = f.steps.iter().map(|s| (s.edge.as_str(), s.label.as_deref())).collect();
    assert_eq!(steps, [("ab", None), ("bc", Some("kedua"))]);
    assert_eq!(f.tags, ["utama"]);

    let v = serde_json::to_value(&m).unwrap();
    assert_eq!(
        v["flows"][0]["steps"][1],
        serde_json::json!({ "edge": "bc", "label": "kedua" })
    );
    assert!(v["flows"][0]["span"]["line"].is_number());
}

#[test]
fn flow_may_reference_relation_declared_later_or_elsewhere() {
    let m = model(&[
        ("main.dim", "flow f { step ab; }\nimport \"base.dim\";"),
        ("base.dim", FLOW_BASE),
    ]);
    assert_eq!(m.flows[0].steps.len(), 1);
}

#[test]
fn flow_errors() {
    let with = |body: &str| codes(&[("main.dim", &format!("{FLOW_BASE}\n{body}"))]);
    // W031 menunjuk id flow, jadi muncul sebelum error di step-nya.
    assert_eq!(with("flow f { step nope; }"), ["W031", "E050"]);
    assert_eq!(with("flow f { step ab; } flow f { step bc; }"), ["E051"]);
    assert_eq!(with("flow f { }"), ["W031"]);
    assert_eq!(with("flow f { step ab; color \"red\" }"), ["E030"]);
    assert_eq!(with("flow f { step ab; person p; }"), ["E034"]);
    assert_eq!(with("flow f { step \"ab\"; }"), ["W031", "E032"]);
}

#[test]
fn removing_a_relation_drops_its_step_with_warning() {
    let base = format!("{FLOW_BASE}\nflow f {{ step ab; step bc; }}");
    let out = project(&[("main.dim", "amends \"base.dim\"; remove bc;"), ("base.dim", &base)]);
    let got: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert_eq!(got, ["W030"]);
    assert_eq!(out.model.unwrap().flows[0].steps.len(), 1);
    // Sama halnya kalau ujung relasinya yang dihapus.
    let out = project(&[("main.dim", "amends \"base.dim\"; remove s.c;"), ("base.dim", &base)]);
    assert_eq!(out.diagnostics[0].code, "W030");
}

#[test]
fn remove_flow() {
    let base = format!("{FLOW_BASE}\nflow f {{ step ab; }}");
    let m = model(&[("main.dim", "amends \"base.dim\"; remove f;"), ("base.dim", &base)]);
    assert!(m.flows.is_empty());
}

// ---------------------------------------------------------------------------
// Contoh di repo
// ---------------------------------------------------------------------------

fn example(name: &str) -> Output {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../public/examples/shop");
    let text = std::fs::read_to_string(root.join(name)).unwrap();
    compile_with(name, &text, &FsLoader { root })
}

#[test]
fn shop_example_compiles_without_diagnostics() {
    let out = example("main.dim");
    assert!(out.diagnostics.is_empty(), "{}", out.render_diagnostics());
    let names: Vec<_> = out.files.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["main.dim", "shop.dim", "payment.dim"]);
    let m = out.model.unwrap();
    assert_eq!(m.flows[0].steps.len(), 7);
    let db = m.nodes.iter().find(|n| n.id == "shop.db").unwrap();
    assert_eq!(db.tags, ["ops"]);
}

#[test]
fn to_be_example_is_a_diff_of_main() {
    let base = example("main.dim").model.unwrap();
    let out = example("to-be.dim");
    assert!(out.diagnostics.is_empty(), "{}", out.render_diagnostics());
    let derived = out.model.unwrap();

    let before: Vec<_> = base.nodes.iter().map(|n| n.id.as_str()).collect();
    let after: Vec<_> = derived.nodes.iter().map(|n| n.id.as_str()).collect();
    let removed: Vec<_> = before.iter().filter(|id| !after.contains(id)).collect();
    let added: Vec<_> = after.iter().filter(|id| !before.contains(id)).collect();
    assert_eq!(removed, [&"shop.reports"]);
    assert_eq!(added, [&"shop.analytics", &"shop.api.audit"]);

    // Id relasi yang tidak disentuh sama persis di kedua model.
    for e in &derived.edges {
        if let Some(old) = base.edges.iter().find(|b| b.id == e.id) {
            assert_eq!((&old.from, &old.to), (&e.from, &e.to));
        }
    }
}
