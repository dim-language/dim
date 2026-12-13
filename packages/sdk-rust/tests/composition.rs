//! Komposisi file (SPEC §11) dan resolusi path (SPEC §6.9).

mod common;

use common::*;
use dim::model::{CodeForm, Element, FlowItem};

const BASE: &str = r#"dim "0.6";

system shop "Shop" {
  container web "Web" { role app; }
  container api "API" {
    role service;
    tech kotlin;
    component orders "Orders" {
      description "Orders.";
      record order "Order" { description "Order."; field id: uuid; field total: decimal; }
    }
  }
  container db "DB" { role database; }
  container reports "Reports" { role service; }

  call: web -> api { op call; }
  save: api -> db { op write; data push api.orders.order; }
  nightly: reports -> db { op read; }
}

flow checkout "Checkout" {
  step call;
  alt {
    case ok "OK" { step save; }
    case report "Report" { step nightly; }
    case again "Again" { step call; }
  }
}

environment prod "Prod" {
  node n "N" {
    deploy w shop.web { replicas 1; }
    deploy a shop.api { replicas 1; }
    deploy d shop.db { replicas 1; }
    deploy r shop.reports { replicas 1; }
  }
}
"#;

fn derived(body: &str) -> dim::Output {
    compile_files(&v(&format!("amends \"base.dim\";\n{body}")), &[("base.dim", BASE)])
}

#[test]
fn base_compiles() {
    ok(compile_files(BASE, &[]));
}

#[test]
fn extend_fills_and_adds_in_ordinary_files() {
    let m = ok(compile_files(
        &v(
            "import \"base.dim\";\nextend shop.db { description \"Primary.\"; tech postgres; }\nextend shop.api.orders.order { field note: string?; }\nextend shop { container cache \"Cache\" { role cache; } }\nextend prod.n { deploy c shop.cache { replicas 1; } }",
        ),
        &[("base.dim", BASE)],
    ));
    assert_eq!(
        m.element("shop.db").unwrap().base().description.as_deref(),
        Some("Primary.")
    );
    let Some(Element::Code(order)) = m.element("shop.api.orders.order") else {
        panic!()
    };
    let CodeForm::Record(r) = &order.form else { panic!() };
    assert_eq!(
        r.fields.iter().map(|f| f.id.as_str()).collect::<Vec<_>>(),
        ["id", "total", "note"]
    );
    let ids: Vec<&str> = m.elements.iter().map(Element::id).collect();
    assert_eq!(
        ids.last(),
        Some(&"shop.cache"),
        "anak dari `extend` ditambahkan di akhir induknya"
    );
}

#[test]
fn amends_overrides_unsets_and_removes() {
    let m = ok(derived(
        r#"
extend shop.api {
  tech postgres;
  unset tech;
  description "API.";
}
extend shop.api.orders.order {
  field total: string "Replaced";
  unset field id;
}
remove checkout.report;
remove shop.reports;
"#,
    ));
    let Some(Element::Container(api)) = m.element("shop.api") else {
        panic!()
    };
    assert!(api.techs.is_empty(), "`unset tech` setelah menimpa menghapus properti");
    let Some(Element::Code(order)) = m.element("shop.api.orders.order") else {
        panic!()
    };
    let CodeForm::Record(r) = &order.form else { panic!() };
    assert_eq!(r.fields.len(), 1);
    assert_eq!(r.fields[0].description.as_deref(), Some("Replaced"));
    assert!(m.element("shop.reports").is_none());
    assert!(m.relation("nightly").is_none());
    let prod = m.environment("prod").unwrap();
    assert!(
        !prod.elements.iter().any(|e| e.id() == "n.r"),
        "deploy ke container yang dihapus ikut hilang"
    );
    let FlowItem::Alt(alt) = &m.flow("checkout").unwrap().steps[1] else {
        panic!()
    };
    assert_eq!(
        alt.branches
            .iter()
            .map(|b| (b.id.as_str(), b.letter.as_str()))
            .collect::<Vec<_>>(),
        [("ok", "a"), ("again", "b")]
    );
}

#[test]
fn removed_relation_takes_its_steps_but_an_emptied_branch_is_an_error() {
    let out = derived("remove nightly;");
    assert_eq!(codes(&out), ["E612"], "{}", out.render_diagnostics());
    assert!(out.diagnostics[0].message.contains("removed"));
    assert!(out.diagnostics[0].message_id.contains("dihapus"));
    let m = ok(derived("remove nightly;\nremove checkout.report;"));
    assert!(m.relation("nightly").is_none());
}

#[test]
fn references_after_remove_are_errors() {
    let out = derived("remove checkout.report;\nremove shop.reports;\nlate: shop.reports -> shop.db { op read; }");
    assert_eq!(codes(&out), ["E208"], "{}", out.render_diagnostics());
    let out = derived("remove checkout.report;\nremove shop.reports;\nextend shop.reports { description \"Gone.\"; }");
    assert_eq!(codes(&out), ["E208"]);
}

#[test]
fn removed_element_can_be_declared_again() {
    let m = ok(derived(
        "remove checkout.report;\nremove shop.reports;\nextend shop { container reports \"Reports v2\" { role service; } }\nextend prod.n { deploy r2 shop.reports { replicas 1; } }",
    ));
    assert_eq!(m.element("shop.reports").unwrap().name(), "Reports v2");
}

#[test]
fn repeated_removal_keeps_the_original_path_for_diagnostics() {
    let out = compile_files(
        &v(r#"
amends "base.dim";
remove shop.api;
extend shop { container api "Replacement" { role service; } }
remove shop.api;
extend shop.api.orders { description "Gone."; }
"#),
        &[(
            "base.dim",
            r#"dim "0.6";
system shop "Shop" {
  container api "API" {
    role service;
    component orders "Orders" { description "Orders."; }
  }
}"#,
        )],
    );
    assert_eq!(codes(&out), ["E208"], "{}", out.render_diagnostics());
    assert!(out.diagnostics[0].message.contains("already removed"));
}

#[test]
fn files_load_once_in_order() {
    let common_file = "dim \"0.6\";\nperson shared \"Shared\";";
    let a = "dim \"0.6\";\nimport \"common.dim\";\nperson a \"A\";";
    let b = "dim \"0.6\";\nimport \"common.dim\";\nperson b \"B\";";
    let m = ok(compile_files(
        &v("import \"a.dim\";\nimport \"b.dim\";\nperson main \"Main\";"),
        &[("a.dim", a), ("b.dim", b), ("common.dim", common_file)],
    ));
    let ids: Vec<&str> = m.elements.iter().map(Element::id).collect();
    assert_eq!(ids, ["shared", "a", "b", "main"]);
}

#[test]
fn imports_resolve_relative_to_the_importer() {
    let inner = "dim \"0.6\";\nimport \"deeper/leaf.dim\";\nperson inner \"Inner\";";
    let leaf = "dim \"0.6\";\nperson leaf \"Leaf\";";
    let m = ok(compile_files(
        &v("import \"sub/inner.dim\";"),
        &[("sub/inner.dim", inner), ("sub/deeper/leaf.dim", leaf)],
    ));
    assert!(m.element("leaf").is_some());
    // `filePath` tidak mengizinkan `..` (SPEC §3.9), jadi file hanya bisa meng-import ke bawah foldernya.
    let out = compile_files(
        &v("import \"sub/inner.dim\";"),
        &[
            ("sub/inner.dim", "dim \"0.6\";\nimport \"../x.dim\";"),
            ("x.dim", "dim \"0.6\";"),
        ],
    );
    assert_eq!(codes(&out), ["E007"]);
}

#[test]
fn extend_target_may_be_an_environment_node() {
    let out = derived("extend prod.n { description \"Nodes.\"; }");
    let m = ok(out);
    let n = &m.environment("prod").unwrap().elements[0];
    assert!(matches!(n, dim::model::DeploymentElement::Node(node) if node.description.as_deref() == Some("Nodes.")));
}

#[test]
fn ambiguous_extend_between_element_and_environment() {
    let out = compile_files(
        &v("system prod \"P\";\nenvironment prod \"Prod\" {}\nextend prod { description \"X.\"; }"),
        &[],
    );
    assert_eq!(codes(&out), ["E607"], "{}", out.render_diagnostics());
}

#[test]
fn paths_resolve_from_their_scope() {
    let m = ok(compile_files(
        &v(r#"
system shop "Shop" {
  container api "API" {
    role service;
    component orders "Orders" {
      description "Orders.";
      a: this -> ::shop.db { op write; }
      b: orders -> db { op write; }
    }
    c: orders -> db { op write; }
  }
  container db "DB" { role database; }
}
"#),
        &[],
    ));
    for id in ["a", "b", "c"] {
        let r = m.relation(id).unwrap();
        assert_eq!((r.from.as_str(), r.to.as_str()), ("shop.api.orders", "shop.db"), "{id}");
    }
}

#[test]
fn every_error_is_an_error_and_no_model_is_produced() {
    let out = compile_files(&v("person p \"P\" { tech kotlin; }"), &[]);
    assert!(out.has_errors());
    assert!(out.model.is_none());
    assert!(
        out.diagnostics.iter().all(|d| d.is_error()),
        "v0.6 tidak punya warning (SPEC §15)"
    );
}
