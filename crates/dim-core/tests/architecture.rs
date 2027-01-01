use dim_core::{compile_with, format, load::MemLoader, model::Model};

const EXAMPLE: &str = include_str!("../../../apps/docs/examples/review/main.dim");
fn compile(src: &str) -> dim_core::Output {
    let loader = MemLoader::new([("dim.config", r#"dim "0.6";"#)]);
    compile_with("main.dim", src, &loader)
}
fn valid(src: &str) -> Model {
    let out = compile(src);
    assert!(out.model.is_some(), "{}", out.render_diagnostics());
    out.model.unwrap()
}
fn fails(src: &str, code: &str) {
    let out = compile(src);
    assert!(
        out.model.is_none() && out.render_diagnostics().contains(code),
        "expected {code}: {}",
        out.render_diagnostics()
    );
}

#[test]
fn round_trip_review() {
    let model = valid(EXAMPLE);
    assert_eq!(
        model.view_paths("onboarding").unwrap(),
        ["buyer", "shop", "shop.web", "shop.api"]
    );
    assert_eq!(model.architecture.decisions["durableCheckout"].affects.len(), 3);
    assert_eq!(
        model.relation("checkout").unwrap().runtime.as_ref().unwrap().timeout_ms,
        Some(3000)
    );
    assert_eq!(
        model.relation("notify").unwrap().runtime.as_ref().unwrap().retention_ms,
        Some(86400000)
    );
    assert_eq!(Model::from_json(&model.to_json(true)).unwrap(), model);
    assert_eq!(format::format(EXAMPLE).unwrap(), EXAMPLE);
    assert!(compile(EXAMPLE).references.iter().any(|r| r.target == "shop.failed"));
}

#[test]
fn rules_apply_to_descendants_and_respect_exceptions() {
    let src = EXAMPLE.replacen(
        "role app;",
        r#"role app; component cart "Cart" { description "Order entry."; }"#,
        1,
    ) + "\nbypass: shop.web.cart -> shop.db { op read; }";
    fails(&src, "E802");
    valid(&src.replace("from role app;", "from role app; except shop.web.cart;"));
    valid(&src.replace("from role app;", "from role app; op write;"));
    fails(&src.replace("from role app;", "from group frontend;"), "E802");
    fails(&src.replace("from role app;", "from group missing;"), "E801");
}

#[test]
fn detect_only_real_cycles() {
    let src = format!("{EXAMPLE}\nfeedback: shop.api -> shop.web {{ op call; }}");
    assert_eq!(
        valid(&src).cyclic_containers().into_iter().collect::<Vec<_>>(),
        ["shop.api", "shop.web"]
    );
    fails(&(src + "\nrule avoidCycles { acyclic container; }"), "E802");
    valid(&format!("{EXAMPLE}\nrule avoidCycles {{ acyclic container; }}"));
}

#[test]
fn reject_invalid_metadata_paths_and_runtime() {
    for (from, to, code) in [
        ("retry 2;", "retry 0;", "E408"),
        ("timeout 3s;", "timeout 3;", "E408"),
        ("timeout 3s;", "delivery atMostOnce;", "E408"),
        ("shop.failed;", "shop.db;", "E408"),
        ("shop.failed;", "shop.missing;", "E208"),
        ("2026-12-13", "2026-02-29", "E801"),
        ("include buyer", "include missing", "E208"),
        ("depth container", "depth unknown", "E801"),
        ("orders-api", " ", "E803"),
    ] {
        fails(&EXAMPLE.replace(from, to), code);
    }
}

#[test]
fn view_keeps_only_one_hop_and_hides_external_subtrees() {
    let model = valid(
        r#"dim "0.6";
system shop "Shop" {
 container api "API" { role service; }
 container apis "Others" { role service; }
 container web "Web" { role app; }
 container storageDb "DB" { role database; }
}
system partner "Partner" { external; }
requestApi: shop.web -> shop.api { op call; }
readDb: shop.api -> shop.storageDb { op read; }
partnerCall: shop.web -> partner { op call; }
view summary "Summary" { focus shop.web; dependencies; hideExternal; depth system; }
"#,
    );
    assert_eq!(model.view_members("summary").unwrap(), ["shop", "shop.api", "shop.web"]);
    assert_eq!(model.view_paths("summary").unwrap(), ["shop"]);
}
