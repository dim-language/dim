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

fn infra_variant(body: &str) -> dim::Output {
    compile_files(
        &v(&format!("amends \"infra.dim\";\n{body}")),
        &[(
            "infra.dim",
            r#"dim "0.6";
system shop "Shop" {
  send: web -> api { op call; }
  container web "Web" { role app; }
  container api "API" { role service; }
  container db "DB" { role database; }
  readDb: web -> db { op read; }
}
environment prod "Production" {
  omit shop.db;
  node zone "Zone" {
    infra proxy "Proxy" { role apiGateway; }
    route: proxy -> svc { op call; }
    serve: proxy -> ui { op call; }
    deploy ui shop.web { replicas 1; }
    deploy svc shop.api { replicas 1; }
  }
}
flow checkout "Checkout" { step send; step readDb; }
"#,
        )],
    )
}

#[test]
fn removing_container_cascades_to_infra_spans_and_steps() {
    let out = infra_variant("remove shop.api;");
    assert!(!out.references.iter().any(|r| r.target == "prod.zone.svc"));
    let model = ok(out);
    let spans = model.spans.as_ref().unwrap();
    assert!(!spans.environments.contains_key("prod.zone.svc"));
    assert!(!spans.relations.contains_key("route"));
    assert!(model.relation("send").is_none());
    let steps = model.flow("checkout").unwrap().all_steps();
    assert_eq!(steps.len(), 1);
    assert_eq!(steps[0].relation, "readDb");
    assert_eq!(steps[0].number, "1");
    let decoded: dim::model::Model = serde_json::from_str(&model.to_json(true)).unwrap();
    assert_eq!(decoded, model);
    let prod = decoded.environment("prod").unwrap();
    assert_eq!(prod.relations.len(), 1);
    assert_eq!(prod.relations[0].id, "serve");
    for rel in &prod.relations {
        for id in [&rel.from, &rel.to] {
            assert!(prod.elements.iter().any(|e| e.id() == id));
        }
    }
}

#[test]
fn replacements_never_inherit_previous_deploys_omits_or_relations() {
    let model = ok(infra_variant(
        r#"
remove shop.api;
extend shop {
  retry: web -> api { op call; }
  container api "Second" { role service; }
}
extend prod.zone {
  reroute: proxy -> svc { op call; }
  deploy svc shop.api { replicas 2; }
}
remove shop.api;
remove shop.db;
extend shop {
  container api "Third" { role service; }
  container db "Storage" { role database; }
  readDb: api -> db { op read; }
}
extend prod { omit shop.api; }
extend prod.zone { deploy storage shop.db { replicas 1; } }
"#,
    ));
    let prod = model.environment("prod").unwrap();
    assert_eq!(prod.omitted, ["shop.api"]);
    assert!(!prod.elements.iter().any(|e| e.id() == "zone.svc"));
    assert_eq!(prod.relations.len(), 1);
    assert_eq!(prod.relations[0].id, "serve");
    assert_eq!(model.relations.len(), 1);
    assert_eq!(model.relation("readDb").unwrap().from, "shop.api");
    let steps = model.flow("checkout").unwrap().all_steps();
    assert_eq!(steps.len(), 1);
    assert_eq!(steps[0].relation, "readDb");
}

#[test]
fn replacement_needs_new_coverage_and_old_steps_cannot_keep_a_flow_alive() {
    let out = infra_variant(
        r#"remove shop.api;
extend shop { container api "New" { role service; } }"#,
    );
    assert_eq!(codes(&out), ["E701"], "{}", out.render_diagnostics());
    let out = infra_variant("remove shop;");
    assert_eq!(codes(&out), ["E612"], "{}", out.render_diagnostics());
    let out = infra_variant("remove shop.api; extend prod.zone { late: proxy -> svc { op call; } }");
    assert_eq!(codes(&out), ["E208"], "{}", out.render_diagnostics());
}

#[test]
fn absolute_extend_and_remove_select_software_even_when_an_environment_shares_its_id() {
    let base = v(r#"system prod "Software"; environment prod "Deployment" {}"#);
    let extended = ok(compile_files(
        &v(r#"amends "base.dim"; extend ::prod { description "Changed."; }"#),
        &[("base.dim", &base)],
    ));
    assert_eq!(
        extended.element("prod").unwrap().base().description.as_deref(),
        Some("Changed.")
    );
    assert!(extended.environment("prod").unwrap().description.is_none());
    let removed = ok(compile_files(
        &v(r#"amends "base.dim"; remove ::prod;"#),
        &[("base.dim", &base)],
    ));
    assert!(removed.element("prod").is_none());
    assert!(removed.environment("prod").is_some());
}

#[test]
fn consecutive_removals_observe_cascades_in_source_order() {
    for target in ["send", "route", "prod.zone.svc"] {
        let out = infra_variant(&format!("remove shop.api; remove {target};"));
        assert_eq!(codes(&out), ["E208"], "{}", out.render_diagnostics());
    }
    let model = ok(infra_variant(
        "remove send; remove route; remove shop.api; remove shop.db; remove checkout;",
    ));
    assert!(model.relations.is_empty());
    assert!(model.flows.is_empty());
    let env = model.environment("prod").unwrap();
    assert!(env.omitted.is_empty());
    assert_eq!(env.relations.len(), 1);
    assert_eq!(env.relations[0].id, "serve");
}

#[test]
fn batch_of_removals_tracks_each_omit_and_relation_independently() {
    let mut system = String::new();
    let mut env = String::new();
    let mut amendments = String::from("amends \"base.dim\";\n");
    for i in 0..100 {
        system.push_str(&format!(
            "container svc{i} \"Service\" {{ role service; }} call{i}: web -> svc{i} {{ op call; }}\n"
        ));
        env.push_str(&format!("omit shop.svc{i};\n"));
        if i % 2 == 0 {
            amendments.push_str(&format!("remove shop.svc{i};\n"));
        }
    }
    let base = v(&format!(
        "system shop \"Shop\" {{ container web \"Web\" {{ role app; }} {system} }} environment prod \"Prod\" {{ omit shop.web; {env} }}"
    ));
    let m = ok(compile_files(&v(&amendments), &[("base.dim", &base)]));
    let omissions = &m.environment("prod").unwrap().omitted;
    assert_eq!(omissions.len(), 51);
    assert_eq!(m.relations.len(), 50);
    for (i, rel) in m.relations.iter().enumerate() {
        assert_eq!(rel.to, format!("shop.svc{}", 2 * i + 1));
        assert_eq!(rel.to, omissions[i + 1]);
    }
}

#[test]
fn deleting_an_outer_name_can_disambiguate_the_next_cascade() {
    let base = v(r#"
person api "User";
system shop "Shop" {
  container web "Web" { role app; }
  container api "API" { role service; }
  send: web -> api { op call; }
}
"#);
    let model = ok(compile_files(
        &v(r#"amends "base.dim";
remove ::api;
remove shop.api;
extend shop { container api "New" { role service; } }
"#),
        &[("base.dim", &base)],
    ));
    assert!(model.relations.is_empty());
}
