//! Test integrasi untuk `rule` (spesifikasi §15).

use std::path::PathBuf;

use dim::load::FsLoader;
use dim::{Output, compile, compile_with};

const BASE: &str = r#"
person customer;
system shop {
  container web { ui; component page { code button "onClick()" } }
  container api {
    tech "Rust";
    component orders {
      code save "save()";
      code find "find()";
    }
  }
  container worker { tags "batch"; }
  container db { shape database; tech "PostgreSQL"; }
}
system payment { external; container gateway; }

customer -> shop.web.page.button "Klik";
shop.web.page.button -> shop.api.orders.save "POST /orders" { op call; data push "Order"; data pull "OrderId" }
shop.api.orders.save -> shop.db "INSERT" { op write; data "Order" }
shop.api.orders.find -> shop.db "SELECT" { op read; data "Order" }
charge: shop.api -> payment.gateway "Tagih" { op call; tech "HTTPS"; data push "ChargeRequest" }
"#;

fn run(rules: &str) -> Output {
    compile("test.dim", &format!("{BASE}\n{rules}"))
}

fn assert_codes(rules: &str, expected: &[&str]) {
    let out = run(rules);
    let got: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert_eq!(got, expected, "diagnostik:\n{}", out.render_diagnostics());
}

fn messages(rules: &str) -> Vec<String> {
    run(rules).diagnostics.iter().map(|d| d.message.clone()).collect()
}

#[test]
fn base_without_rules_is_clean() {
    assert_codes("", &[]);
}

#[test]
fn satisfied_rules_report_nothing() {
    assert_codes(
        r#"
        rule a { forbid not shop.api -> shop.db }
        rule b "Nama" { description "x"; forbid container[ui] -> *[shape database] }
        rule c { require * -> *[external] { tech "HTTPS" } }
        rule d { forbid data "Order" -> *[external] }
        rule e { forbid cycle container }
        "#,
        &[],
    );
}

// ---------------------------------------------------------------------------
// forbid
// ---------------------------------------------------------------------------

#[test]
fn forbid_is_checked_at_every_level() {
    // Relasi ditulis di level code; rule ditulis di level container.
    let out = compile(
        "test.dim",
        &format!(
            "{BASE}\nshop.web.page.button -> shop.db \"Cek stok\" {{ op read }}\n\
             rule ui_tidak_ke_db \"UI tidak ke DB\" {{ forbid container[ui] -> *[shape database] }}"
        ),
    );
    let d: Vec<_> = out.diagnostics.iter().collect();
    assert_eq!(d.len(), 1, "{}", out.render_diagnostics());
    assert_eq!(d[0].code, "E071");
    assert_eq!(
        d[0].message,
        "melanggar rule `ui_tidak_ke_db` (UI tidak ke DB): relasi `shop.web.page.button -> shop.db` dilarang"
    );
}

#[test]
fn violations_keep_the_model() {
    let out = run("rule r { forbid shop.api -> shop.db }");
    assert!(out.has_errors());
    let m = out.model.expect("model tetap dibuat walau ada pelanggaran rule");
    assert_eq!(m.edges.len(), 5);
}

#[test]
fn forbid_conditions_narrow_the_match() {
    assert_codes("rule r { forbid shop.api -> shop.db { op write } }", &["E071"]);
    assert_codes(
        "rule r { forbid shop.api -> shop.db { op write read } }",
        &["E071", "E071"],
    );
    assert_codes("rule r { forbid shop.api -> shop.db { op publish } }", &[]);
    assert_codes(r#"rule r { forbid * -> * { data "OrderId" } }"#, &["E071"]);
}

#[test]
fn negation_and_filters() {
    // Hanya api yang menyentuh db, jadi `not shop.api` tidak kena.
    assert_codes("rule r { forbid not shop.api -> shop.db }", &[]);
    assert_codes("rule r { forbid not shop.web -> shop.db }", &["E071", "E071"]);
    assert_codes(
        r#"rule r { forbid * -> *[tech "PostgreSQL" "MySQL"] }"#,
        &["E071", "E071"],
    );
    assert_codes(
        r#"rule r { forbid container[tech "Rust"] -> * }"#,
        &["E071", "E071", "E071"],
    );
    assert_codes(r#"rule r { forbid * -> container[tags "batch"] }"#, &[]);
    assert_codes("rule r { forbid person -> container[ui] }", &["E071"]);
}

#[test]
fn forbid_data_follows_the_direction_of_flow() {
    // Order mengalir ke db (push), dan dari db ke api (pull): keduanya masuk ke `shop.db` hanya sekali.
    let m = messages(r#"rule r { forbid data "Order" -> shop.db }"#);
    assert_eq!(
        m,
        [
            "melanggar rule `r`: data `Order` mengalir dari `shop.api.orders.save` ke `shop.db` lewat relasi `shop.api.orders.save -> shop.db`"
        ]
    );
    // Arah pull: data mengalir dari target ke pemula.
    assert_codes(r#"rule r { forbid data "Order" -> shop.api.orders.find }"#, &["E072"]);
    // Aliran di dalam himpunan yang sama tidak dihitung "masuk".
    assert_codes(r#"rule r { forbid data "Order" -> shop }"#, &[]);
}

#[test]
fn forbid_data_to_external() {
    let out = compile(
        "test.dim",
        &format!(
            "{BASE}\npayment.gateway -> shop.api.orders.find \"Ambil order\" {{ op call; data pull \"Order\" }}\n\
             rule r {{ forbid data \"Order\" -> *[external] }}"
        ),
    );
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert_eq!(codes, ["E072"], "{}", out.render_diagnostics());
}

#[test]
fn forbid_cycle() {
    let cyc = "shop.api.orders.find -> shop.worker \"Jadwalkan\" { op publish }\n\
               shop.worker -> shop.api \"Panggil balik\" { op call; data push \"Job\" }";
    let out = compile(
        "test.dim",
        &format!("{BASE}\n{cyc}\nrule r {{ forbid cycle container }}"),
    );
    let d: Vec<_> = out.diagnostics.iter().collect();
    assert_eq!(d.len(), 1, "{}", out.render_diagnostics());
    assert_eq!(d[0].code, "E073");
    assert_eq!(
        d[0].message,
        "melanggar rule `r`: siklus antar-container `shop.api -> shop.worker -> shop.api`"
    );

    // Di level system, kedua container ada di `shop`: tidak ada siklus.
    let out = compile("test.dim", &format!("{BASE}\n{cyc}\nrule r {{ forbid cycle system }}"));
    assert!(out.diagnostics.is_empty(), "{}", out.render_diagnostics());

    // Relasi struktural tidak dihitung.
    let structural = "shop.api.orders.save -> shop.api.orders.find { op refers }";
    let out = compile(
        "test.dim",
        &format!("{BASE}\n{structural}\nrule r {{ forbid cycle code }}"),
    );
    assert!(out.diagnostics.is_empty(), "{}", out.render_diagnostics());
}

// ---------------------------------------------------------------------------
// require
// ---------------------------------------------------------------------------

#[test]
fn require_reports_what_is_missing() {
    let m = messages(r#"rule r { require shop.api -> shop.db { tech "SQL" "TLS"; op write } }"#);
    assert_eq!(
        m,
        [
            "melanggar rule `r`: relasi `shop.api.orders.save -> shop.db` wajib punya `tech \"SQL\"` atau `tech \"TLS\"`",
            "melanggar rule `r`: relasi `shop.api.orders.find -> shop.db` wajib punya `op write` dan `tech \"SQL\"` atau `tech \"TLS\"`",
        ]
    );
    assert_codes(r#"rule r { require * -> *[external] { tags "audited" } }"#, &["E074"]);
    assert_codes(r#"rule r { require * -> *[external] { tech "HTTP" "HTTPS" } }"#, &[]);
}

// ---------------------------------------------------------------------------
// allow
// ---------------------------------------------------------------------------

#[test]
fn allow_exempts_and_unused_allow_warns() {
    assert_codes(
        r#"rule r { forbid shop.api -> shop.db; allow shop.api.orders -> shop.db "lama" }"#,
        &[],
    );
    assert_codes(
        r#"rule r { forbid shop.api -> shop.db; allow shop.api.orders.find -> shop.db "lama" }"#,
        &["E071"],
    );
    assert_codes(
        r#"rule r { forbid shop.web -> shop.db; allow shop.api -> shop.db "lama" }"#,
        &["W050"],
    );
}

#[test]
fn allow_breaks_a_cycle() {
    let cyc = "shop.api.orders.find -> shop.worker \"Jadwalkan\" { op publish }\n\
               shop.worker -> shop.api \"Panggil balik\" { op call; data push \"Job\" }";
    let out = compile(
        "test.dim",
        &format!("{BASE}\n{cyc}\nrule r {{ forbid cycle container; allow shop.worker -> shop.api \"callback\" }}"),
    );
    assert!(out.diagnostics.is_empty(), "{}", out.render_diagnostics());
}

// ---------------------------------------------------------------------------
// Error di definisi rule
// ---------------------------------------------------------------------------

#[test]
fn rule_definition_errors() {
    assert_codes(
        "rule r { forbid a -> b }; rule r { forbid c -> d }",
        &["E020", "E020", "E070"],
    );
    assert_codes("rule r { forbid shop.nope -> shop.db }", &["E020"]);
    assert_codes("rule r { forbid * -> *[warna \"merah\"] }", &["E030"]);
    assert_codes("rule r { forbid * -> *[ui \"x\"] }", &["E032"]);
    assert_codes("rule r { forbid * -> * { tech \"x\" } }", &["E030"]);
    assert_codes("rule r { forbid * -> * { op \"call\" } }", &["E032"]);
    assert_codes("rule r { forbid * -> * { a -> b } }", &["E034"]);
    assert_codes("rule r { forbid * -> * { op call; op read } }", &["E033"]);
    assert_codes("rule r { require * -> * { } }", &["E032"]);
    assert_codes("rule r { forbid * -> shop.db; allow shop.api -> shop.db }", &["E032"]);
    assert_codes("rule r { warna \"merah\"; forbid * -> shop.db }", &["E030"]);
    assert_codes(
        "rule r { description \"a\"; description \"b\"; forbid shop.web -> shop.db }",
        &["E033"],
    );
    assert_codes("rule r { description \"kosong\" }", &["W051"]);
    assert_codes("system s { rule r { forbid cycle container } }", &["E042"]);
    // Error definisi membuat model gagal, seperti error lain.
    assert!(run("rule r { forbid shop.nope -> shop.db }").model.is_none());
}

#[test]
fn rule_paths_cannot_point_at_removed_elements() {
    let mut loader = dim::load::MemLoader::default();
    loader.files.insert("base.dim".into(), BASE.into());
    let main = "amends \"base.dim\"; remove ::shop.worker; rule r { forbid * -> shop.worker }";
    let out = compile_with("main.dim", main, &loader);
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert_eq!(codes, ["E020"], "{}", out.render_diagnostics());
}

// ---------------------------------------------------------------------------
// Contoh di repo
// ---------------------------------------------------------------------------

#[test]
fn shop_rules_example_passes() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/shop");
    let text = std::fs::read_to_string(root.join("rules.dim")).unwrap();
    let out = compile_with("rules.dim", &text, &FsLoader { root });
    assert!(out.diagnostics.is_empty(), "{}", out.render_diagnostics());

    // Tanpa `allow`, skrip laporan lama melanggar `db_lewat_api`.
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/shop");
    let without = text.replace("  allow shop.reports", "  // allow shop.reports");
    let out = compile_with("rules.dim", &without, &FsLoader { root });
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert_eq!(codes, ["E071"], "{}", out.render_diagnostics());
    assert!(out.diagnostics[0].message.contains("`shop.reports -> shop.db`"));
}

#[test]
fn rule_words_are_not_keywords_outside_rules() {
    // `forbid`, `require`, `allow`, `not`, dan `cycle` hanya bermakna di dalam `rule`.
    let out = compile(
        "t.dim",
        "system forbid; system allow; system not; forbid -> allow; not -> forbid;",
    );
    assert!(out.diagnostics.is_empty(), "{}", out.render_diagnostics());
}
