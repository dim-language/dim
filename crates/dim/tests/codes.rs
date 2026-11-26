//! Setiap kode diagnostik di SPEC §15, masing-masing dengan contoh terkecil yang memicunya. Daftar kode dibaca
//! dari `validasi.md`, jadi kode baru di spesifikasi tanpa contoh di sini membuat test gagal.

mod common;

use std::collections::BTreeSet;

use common::*;

struct Case {
    code: &'static str,
    /// Isi `main.dim` tanpa deklarasi versi (ditambahkan otomatis kecuali `raw`).
    main: &'static str,
    extra: &'static [(&'static str, &'static str)],
    /// `dim.config` pengganti.
    config: Option<&'static str>,
    /// `main` ditulis apa adanya, tanpa `dim "0.6";`.
    raw: bool,
}

const fn case(code: &'static str, main: &'static str) -> Case {
    Case {
        code,
        main,
        extra: &[],
        config: None,
        raw: false,
    }
}

const fn with(code: &'static str, main: &'static str, extra: &'static [(&'static str, &'static str)]) -> Case {
    Case {
        code,
        main,
        extra,
        config: None,
        raw: false,
    }
}

const fn config(code: &'static str, config: &'static str) -> Case {
    Case {
        code,
        main: "person p \"P\";",
        extra: &[],
        config: Some(config),
        raw: false,
    }
}

const fn raw(code: &'static str, main: &'static str) -> Case {
    Case {
        code,
        main,
        extra: &[],
        config: None,
        raw: true,
    }
}

const SHOP: &str = r#"
system shop "Shop" {
  container web "Web" { role app; }
  container api "API" { role service; }
  container db "DB" { role database; }
  container events "Events" { role queue; }
}
"#;

fn cases() -> Vec<Case> {
    vec![
        // §15.1 Leksikal dan grammar
        case("E001", r#"person p "P" { description "P." }"#),
        case("E001", r#"person p "P";;"#),
        case("E001", r#"description "Top";"#),
        case("E002", r#"person p "";"#),
        case("E002", "person p \"unterminated\n;"),
        case("E003", r#"person system "S";"#),
        case(
            "E004",
            "system s \"S\" {\n  description \"\"\"\n      a\n    b\n      \"\"\";\n}",
        ),
        case("E005", r#"person order_repo "R";"#),
        raw("E006", r#"person p "P";"#),
        raw("E006", "dim \"0.5\";\nperson p \"P\";"),
        raw("E006", "dim \"0.6\";\ndim \"0.6\";\nperson p \"P\";"),
        case("E007", r#"system s "S" { source { root shopRepo; path "/abs"; } }"#),
        case(
            "E008",
            r#"system s "S" { source { root shopRepo; path "x"; line 007; } }"#,
        ),
        case("E009", r#"person p "P" { meta { "Owner": "x" } }"#),
        case("E009", r#"person p "P" { meta { "description": "x" } }"#),
        case("E009", r#"person p "P" { meta { "a": } }"#),
        // §15.2 Konfigurasi
        Case {
            code: "E101",
            main: r#"person p "P";"#,
            extra: &[],
            config: Some(""),
            raw: false,
        },
        case("E102", r#"tech rust "Rust";"#),
        config("E102", "dim \"0.6\";\nperson p \"P\";"),
        config("E103", "dim \"0.6\";\ntech a \"A\";\ntech a \"B\";"),
        config("E103", "dim \"0.6\";\nscope a \"x:y\";\nscope b \"x:y\";"),
        case("E104", r#"system s "S" { container c "C" { role app; tech nope; } }"#),
        case("E104", r#"person p "P" { tags nope; }"#),
        config("E104", "dim \"0.6\";\nstyle tag nope { background info; }"),
        config("E105", "dim \"0.6\";\nstyle role spaceship { icon server; }"),
        config("E105", "dim \"0.6\";\nstyle kind container { icon rocket; }"),
        config(
            "E105",
            "dim \"0.6\";\nstyle kind container { icon server; }\nstyle kind container { background info; }",
        ),
        config("E105", "dim \"0.6\";\nstyle kind container {}"),
        config("E106", "dim \"0.6\";\nroot r { repo \"https://github.com/acme/x\"; }"),
        case("E107", r#"import "../outside.dim";"#),
        // §15.3 Elemen dan path
        case("E201", r#"container c "C" { role app; }"#),
        case(
            "E201",
            r#"system s "S" { container c "C" { role service; paradigm procedural; function f "f()" { description "F."; } } }"#,
        ),
        case(
            "E201",
            r#"system s "S" { external; container c "C" { role service; component k "K" { description "K."; function f "f()" { description "F."; } } } }"#,
        ),
        case("E202", "person p \"P\";\nperson p \"Q\";"),
        with(
            "E202",
            "import \"other.dim\";\nperson p \"P\";",
            &[("other.dim", "dim \"0.6\";\nperson p \"P\";")],
        ),
        case("E203", "person p;"),
        case("E204", r#"person p "P" { tech kotlin; }"#),
        case(
            "E205",
            r#"system s "S" { container c "C" { role app; component k "K"; } }"#,
        ),
        case("E205", r#"system s "S" { container c "C"; }"#),
        case("E206", r#"person p "P" { description "A."; description "B."; }"#),
        case("E207", r#"system s "S" { container c "C" { role spaceship; } }"#),
        case(
            "E207",
            r#"system s "S" { container c "C" { role app; paradigm oop oop; } }"#,
        ),
        case("E208", "person p \"P\";\nr: p -> nowhere { op use; }"),
        case(
            "E209",
            r#"system shop "Online Shop" {
  container payments "Payments Service" { role service; }
  container api "API" {
    role service;
    component payments "Payment Client" { description "Calls the Payments Service."; }
    component orders "Orders" {
      description "Stores orders.";
      charge: this -> payments { op call; }
    }
  }
}"#,
        ),
        case("E210", "person p \"P\";\nr: this -> p { op use; }"),
        case(
            "E210",
            "system s \"S\" { container c \"C\" { role app; }\n  r: s.this -> c { op use; } }",
        ),
        case("E211", r#"system s "S" { source { path "x"; } }"#),
        case(
            "E212",
            r#"system s "S" { external; container c "C" { role service; external; } }"#,
        ),
        case(
            "E213",
            r#"system s "S" { container c "C" { role service; component k "K" { description "K."; function f "f()" { description "F."; } } } }"#,
        ),
        case(
            "E213",
            r#"system s "S" { container c "C" { role service; paradigm procedural; component k "K" { description "K."; paradigm oop; } } }"#,
        ),
        // §15.4 Level kode dan tipe
        case(
            "E301",
            r#"system s "S" { container c "C" { role service; paradigm functional; component k "K" { description "K."; class x "X" { description "X."; } } } }"#,
        ),
        case(
            "E302",
            r#"system s "S" { container c "C" { role service; component k "K" { description "K."; enum e "E" { description "E."; field x: int; variant a; } } } }"#,
        ),
        case(
            "E302",
            r#"system s "S" { container c "C" { role service; component k "K" { description "K."; enum e "E" { description "E."; } } } }"#,
        ),
        case(
            "E302",
            r#"system s "S" { container c "C" { role service; component k "K" { description "K."; union u "U" { description "U."; variant a: int; } } } }"#,
        ),
        case(
            "E303",
            r#"system s "S" { container c "C" { role service; component k "K" { description "K."; record r "R" { description "R."; field a: int; field a: string; } } } }"#,
        ),
        case(
            "E304",
            r#"system s "S" { container c "C" { role service; paradigm functional; component k "K" { description "K."; function f "f()" { description "F."; } } } }"#,
        ),
        case(
            "E304",
            r#"system s "S" { container c "C" { role service; paradigm procedural; component k "K" { description "K."; function f "f()" { description "F."; pure; } } } }"#,
        ),
        case(
            "E305",
            r#"system s "S" { container c "C" { role service; paradigm oop; component k "K" { description "K."; class x "X" { description "X."; method m "m()" { description "M."; abstract; } } } } }"#,
        ),
        case(
            "E306",
            r#"system s "S" { container c "C" { role service; component k "K" { description "K."; record r "R" { description "R."; field a: c; } } } }"#,
        ),
        case(
            "E307",
            r#"system s "S" { container c "C" { role service; paradigm procedural; component k "K" { description "K."; function f "f()" { description "F."; throws string; } } } }"#,
        ),
        case(
            "E308",
            r#"system s "S" { container c "C" { role service; component k "K" { description "K."; record r "R" { description "R."; field m: map<bool, string>; } } } }"#,
        ),
        case(
            "E309",
            r#"system s "S" { container c "C" { role service; component k "K" { description "K."; record r "R" { description "R."; field self: r; } } } }"#,
        ),
        case(
            "E310",
            r#"system s "S" { container c "C" { role service; component k "K" { description "K."; alias a "A" { description "A."; type a[]; } } } }"#,
        ),
        // §15.5 Relasi
        case(
            "E401",
            "person p \"P\";\nsystem s \"S\";\nr: p -> s { op use; }\nr: p -> s { op use; }",
        ),
        case("E401", "person p \"P\";\nsystem s \"S\";\np -> s { op use; }"),
        case("E402", "person p \"P\";\nsystem s \"S\";\nr: p -> s;"),
        case("E403", "system s \"S\";\nr: s -> s { op use; }"),
        case(
            "E404",
            "system s \"S\" { container c \"C\" { role app; } }\nr: s.c -> s { op use; }",
        ),
        case(
            "E405",
            "person p \"P\";\nsystem s \"S\" { container c \"C\" { role service; } }\nr: p -> s.c { op use; }",
        ),
        case(
            "E405",
            "system s \"S\" { container a \"A\" { role service; } container b \"B\" { role service; } }\nr: s.a -> s.b { op read; }",
        ),
        case(
            "E406",
            "system s \"S\" { container a \"A\" { role service; } container b \"B\" { role database; } }\nr: s.a -> s.b { op read; data push int; }",
        ),
        case(
            "E406",
            "system s \"S\" { container a \"A\" { role service; } container b \"B\" { role database; } }\nr: s.a -> s.b { op read; data int; }",
        ),
        case(
            "E407",
            r#"system s "S" { container c "C" { role service; component k "K" { description "K."; record a "A" { description "A."; } record b "B" { description "B."; } r: a -> b { op implements; } } } }"#,
        ),
        // §15.6 Endpoint
        case(
            "E501",
            r#"system s "S" { container c "C" { role service; component k "K" { description "K."; endpoint e "E" { description "E."; } } } }"#,
        ),
        case(
            "E502",
            r#"system s "S" { container c "C" { role service; component k "K" { description "K."; endpoint e "E" { description "E."; grpc "Svc" "Get"; request int; returns int; query q: int; } } } }"#,
        ),
        case(
            "E502",
            r#"system s "S" { container c "C" { role service; component k "K" { description "K."; endpoint e "E" { description "E."; http get "/"; payload int; returns 200; } } } }"#,
        ),
        case(
            "E503",
            r#"system s "S" { container c "C" { role service; component k "K" { description "K."; endpoint e "E" { description "E."; http get "/x/{id}"; returns 200; } } } }"#,
        ),
        case(
            "E504",
            r#"system s "S" { container c "C" { role service; component k "K" { description "K."; endpoint e "E" { description "E."; http get "/"; returns 404; } } } }"#,
        ),
        case(
            "E504",
            r#"system s "S" { container c "C" { role service; component k "K" { description "K."; record x "X" { description "X."; } endpoint e "E" { description "E."; grpc "Svc" "Get"; request int; returns int; throws teapot x; } } } }"#,
        ),
        case(
            "E505",
            r#"system s "S" { container c "C" { role service; component k "K" { description "K."; endpoint a "A" { description "A."; http get "/x/{id}"; param id: int; returns 200; } endpoint b "B" { description "B."; http get "/x/{key}"; param key: int; returns 200; } } } }"#,
        ),
        case(
            "E506",
            r#"system s "S" { container c "C" { role service; component k "K" { description "K."; record x "X" { description "X."; } endpoint e "E" { description "E."; http get "/"; handler x; returns 200; } } } }"#,
        ),
        case(
            "E507",
            r#"system s "S" { container c "C" { role service; component k "K" { description "K."; endpoint e "E" { description "E."; event "Done" on ::s.c; payload int; } } } }"#,
        ),
        case(
            "E508",
            r#"system s "S" { container c "C" { role service; component k "K" { description "K."; endpoint e "E" { description "E."; http get "/"; auth none ordersWrite; returns 200; } } } }"#,
        ),
        case(
            "E508",
            r#"system s "S" { container c "C" { role service; rate ip 1 per 1s; rate ip 2 per 1s; component k "K" { description "K."; endpoint e "E" { description "E."; http get "/"; returns 200; } } } }"#,
        ),
        case(
            "E509",
            r#"system s "S" { container c "C" { role service; component k "K" { description "K."; endpoint e "E" { description "E."; http get "/"; body int; returns 200; } } } }"#,
        ),
        case(
            "E510",
            r#"system s "S" { container c "C" { role service; prefix "/v1"; } }"#,
        ),
        // §15.7 Komposisi dan flow
        case("E601", r#"import "missing.dim";"#),
        with(
            "E602",
            "import \"b.dim\";\nperson p \"P\";",
            &[("b.dim", "dim \"0.6\";\nimport \"main.dim\";")],
        ),
        with(
            "E603",
            "import \"b.dim\";\namends \"a.dim\";",
            &[("a.dim", "dim \"0.6\";"), ("b.dim", "dim \"0.6\";")],
        ),
        case("E603", "person p \"P\" { flow f \"F\" { } }"),
        with(
            "E604",
            "person p \"P\";\namends \"a.dim\";",
            &[("a.dim", "dim \"0.6\";")],
        ),
        case(
            "E605",
            "person p \"P\" { description \"A.\"; }\nextend p { description \"B.\"; }",
        ),
        case("E606", "person p \"P\";\nremove p;"),
        with(
            "E607",
            "amends \"a.dim\";\nremove x;",
            &[(
                "a.dim",
                "dim \"0.6\";\nsystem x \"X\";\nsystem y \"Y\";\nx: x -> y { op use; }",
            )],
        ),
        with(
            "E608",
            "amends \"a.dim\";\nextend p { unset tags; }",
            &[("a.dim", "dim \"0.6\";\nperson p \"P\";")],
        ),
        with(
            "E608",
            "amends \"a.dim\";\nunset description;",
            &[("a.dim", "dim \"0.6\";\nperson p \"P\";")],
        ),
        case("E609", "extend nowhere { description \"X.\"; }"),
        case("E610", "flow f \"F\" { step nope; }"),
        case(
            "E611",
            "person p \"P\";\nsystem s \"S\";\nr: p -> s { op use; }\nflow f \"F\" { step r; }\nflow f \"G\" { step r; }",
        ),
        case(
            "E611",
            "person p \"P\";\nsystem s \"S\";\nr: p -> s { op use; }\nflow f \"F\" { opt a \"A\" { step r; } opt a \"B\" { step r; } }",
        ),
        case("E612", "flow f \"F\" { description \"Empty.\"; }"),
        case(
            "E612",
            "person p \"P\";\nsystem s \"S\";\nr: p -> s { op use; }\nflow f \"F\" { alt { case a \"A\" { step r; } } }",
        ),
        case(
            "E613",
            "person p \"P\";\nsystem s \"S\";\nr: p -> s { op use; }\nflow f \"F\" { opt a { step r; } }",
        ),
        // §15.8 Deployment
        Case {
            code: "E701",
            main: "",
            extra: &[],
            config: None,
            raw: false,
        },
        case(
            "E702",
            "system s \"S\" { container c \"C\" { role app; } }\nenvironment e \"E\" { node n \"N\" { deploy x s { replicas 1; } deploy y s.c { replicas 1; } } }",
        ),
        case(
            "E703",
            "system s \"S\" { container c \"C\" { role app; } }\nenvironment e \"E\" { node n \"N\" { deploy x s.c { replicas 0; } } }",
        ),
        case(
            "E703",
            "system s \"S\" { container c \"C\" { role app; } }\nenvironment e \"E\" { node n \"N\" { deploy x s.c; } }",
        ),
        case(
            "E704",
            "system s \"S\" { container c \"C\" { role app; } }\nenvironment e \"E\" { node n \"N\" { deploy a s.c { replicas 1; } deploy b s.c { replicas 1; } }\n  r: n.a -> n.b { op use; } }",
        ),
        case("E705", "environment e \"E\" {}\nenvironment e \"F\" {}"),
    ]
}

fn run(c: &Case) -> dim::Output {
    let main = if c.raw { c.main.to_string() } else { v(c.main) };
    let main = if c.code == "E701" {
        // Container `api` tidak di-deploy dan tidak di-omit.
        v(&format!(
            "{SHOP}\nenvironment prod \"Prod\" {{ node n \"N\" {{ deploy w shop.web {{ replicas 1; }} deploy d shop.db {{ replicas 1; }} }}\n  omit shop.events; }}"
        ))
    } else {
        main
    };
    match c.config {
        Some("") => dim::compile_with("main.dim", &main, &dim::load::MemLoader::default()),
        Some(cfg) => compile_project(cfg, &main, c.extra),
        None => compile_files(&main, c.extra),
    }
}

#[test]
fn every_case_reports_only_its_code() {
    let mut failures = Vec::new();
    for c in cases() {
        let out = run(&c);
        let got = codes(&out);
        if got.is_empty() || got.iter().any(|g| *g != c.code) {
            failures.push(format!(
                "{}: dapat {:?}\n{}\n{}",
                c.code,
                got,
                c.main,
                out.render_diagnostics()
            ));
        }
        if out.model.is_some() {
            failures.push(format!("{}: model tetap dihasilkan walau ada error", c.code));
        }
        for d in &out.diagnostics {
            if let Some(word) = untranslated(&d.message) {
                failures.push(format!(
                    "{}: pesan Inggris memuat kata Indonesia `{word}`: {}",
                    d.code, d.message
                ));
            }
            if d.message_id.is_empty() || d.message_id == d.message {
                failures.push(format!(
                    "{}: pesan Indonesia kosong atau sama dengan pesan Inggris: {}",
                    d.code, d.message
                ));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} kasus gagal:\n\n{}",
        failures.len(),
        failures.join("\n\n")
    );
}

#[test]
fn every_code_in_the_spec_has_a_case() {
    let spec = std::fs::read_to_string(docs().join("src/content/docs/en/referensi/spesifikasi/validasi.md")).unwrap();
    let in_spec: BTreeSet<String> = spec
        .lines()
        .filter_map(|l| l.strip_prefix("| `E"))
        .map(|rest| format!("E{}", &rest[..3]))
        .collect();
    assert_eq!(in_spec.len(), 74, "jumlah kode di validasi.md berubah");
    let covered: BTreeSet<String> = cases().iter().map(|c| c.code.to_string()).collect();
    let missing: Vec<_> = in_spec.difference(&covered).collect();
    assert!(missing.is_empty(), "kode tanpa contoh: {missing:?}");
}

#[test]
fn diagnostics_point_at_the_source() {
    let out = compile_files(&v("person p \"P\";\nr: p -> nowhere { op use; }"), &[]);
    let d = &out.diagnostics[0];
    let (line, col) = out.files[d.span.file as usize].line_col(d.span.start);
    assert_eq!((line, col), (3, 9));
    assert!(out.render_diagnostics().contains("--> main.dim:3:9"));
}

#[test]
fn identifier_errors_suggest_camel_case() {
    let out = compile_files(&v("person HTTPClient \"C\";"), &[]);
    assert!(
        out.diagnostics[0].message.contains("`httpClient`"),
        "{}",
        out.diagnostics[0].message
    );
}

#[test]
fn duplicate_top_level_across_files_suggests_extend() {
    let out = compile_files(
        &v("import \"other.dim\";\nperson p \"P\";"),
        &[("other.dim", "dim \"0.6\";\nperson p \"P\";")],
    );
    assert!(
        out.diagnostics[0].message.contains("extend p"),
        "{}",
        out.diagnostics[0].message
    );
}

/// File 0.5 lama yang diawali `amends` tanpa deklarasi versi: E006, bukan panic di pengecekan posisi `amends`.
#[test]
fn amends_without_a_version_is_e006_not_a_panic() {
    let out = compile_project(
        "dim \"0.6\";",
        "amends \"a.dim\";\nremove x;",
        &[("a.dim", "dim \"0.6\";")],
    );
    assert!(codes(&out).contains(&"E006"), "{}", out.render_diagnostics());
}

/// Kata Indonesia umum yang tidak boleh muncul di pesan bahasa Inggris (`Diagnostic::message`).
fn untranslated(message: &str) -> Option<&'static str> {
    const WORDS: &[&str] = &[
        "tidak", "harus", "wajib", "sudah", "hanya", "bukan", "belum", "pakai", "tulis", "butuh", "dengan", "atau",
        "berlaku", "boleh", "dipakai", "ditulis", "di dalam",
    ];
    let lower = message.to_lowercase();
    let words: Vec<&str> = lower.split(|c: char| !c.is_alphanumeric() && c != ' ').collect();
    WORDS.iter().copied().find(|w| {
        if w.contains(' ') {
            lower.contains(w)
        } else {
            words.iter().any(|chunk| chunk.split(' ').any(|t| t == *w))
        }
    })
}
