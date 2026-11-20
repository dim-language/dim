use dim::load::MemLoader;
use dim::{Output, compile, compile_with};
use serde_json::json;

fn project(main: &str, text: &str, imports: &[(&str, &str)]) -> Output {
    let files = imports.iter().map(|&(key, value)| (key.into(), value.into())).collect();
    compile_with(main, text, &MemLoader { files })
}

fn model(out: &Output) -> &dim::model::Model {
    out.model
        .as_ref()
        .unwrap_or_else(|| panic!("{}", out.render_diagnostics()))
}

fn errors(out: &Output) -> Vec<&'static str> {
    out.diagnostics
        .iter()
        .filter(|d| d.is_error())
        .map(|d| d.code)
        .collect()
}

#[test]
fn versions_are_per_file_and_amends_comes_after_version() {
    let out = project(
        "main.dim",
        r#"; dim "0.5"; amends "base.dim"; import "dep.dim"; extend app { tech "Go" }"#,
        &[
            ("base.dim", r#"dim "0.4"; system app { tech "Rust" }"#),
            ("dep.dim", r#"dim "0.3"; person user"#),
        ],
    );
    assert_eq!(model(&out).version, "0.5");
    assert_eq!(model(&out).nodes[0].tech.as_deref(), Some("Go"));

    assert_eq!(
        errors(&compile(
            "local.dim",
            r#"dim "0.5"; dim "0.4"; system app { dim "0.5" }"#
        )),
        ["E005", "E005"]
    );
    for bad in [
        r#""1.0""#,
        r#""0.6""#,
        r#""00.5""#,
        r#""0.05""#,
        r#""0.5.0""#,
        r#""0.+5""#,
        "0.5",
    ] {
        let out = compile("local.dim", &format!("dim {bad}; system app;"));
        assert_eq!(errors(&out), ["E006"], "{bad}: {}", out.render_diagnostics());
        assert!(out.diagnostics[0].message.contains("0.5"));
    }
    let out = project(
        "main.dim",
        r#"import "dep.dim";"#,
        &[("dep.dim", r#"dim "0.6"; system dep;"#)],
    );
    assert_eq!(errors(&out), ["E006"]);
    assert_eq!(out.files[out.diagnostics[0].span.file as usize].name, "dep.dim");
}

#[test]
fn this_uses_the_current_scope_even_inside_extend() {
    let out = project(
        "main.dim",
        r#"import "base.dim";
           extend shop.api { this.orders -> ::shop.db { op write }; extend this.orders { this.save -> db { op write } } }"#,
        &[(
            "base.dim",
            r#"
            system shop {
              container api { component orders { code save { this -> this { op call } } } }
              container db;
            }"#,
        )],
    );
    let ends = model(&out)
        .edges
        .iter()
        .map(|e| (e.from.as_str(), e.to.as_str()))
        .collect::<Vec<_>>();
    assert_eq!(
        ends,
        [
            ("shop.api.orders.save", "shop.api.orders.save"),
            ("shop.api.orders", "shop.db"),
            ("shop.api.orders.save", "shop.db"),
        ]
    );

    let invalid = compile(
        "local.dim",
        "system app { container c { this -> this }; app -> app.this; this -> this.c; ::this -> c }; this -> app; remove this;",
    );
    assert_eq!(errors(&invalid), ["E021", "E024", "E022", "E024", "E024", "E024"]);
}

#[test]
fn source_is_lexical_relative_to_the_file_that_wrote_it() {
    let out = project(
        "workspace/main.dim",
        r#"
        import "nested/base.dim";
        extend app.svc { source "src/api.rs:42" }
        system docs { source "git+https://example.com/acme/repo#readme" }
        person user;
    "#,
        &[(
            "workspace/nested/base.dim",
            r#"
        system app { source "../src/./app.rs:1"; container svc; container db { source "../../shared/backup.sql" } }
    "#,
        )],
    );
    let value = serde_json::to_value(model(&out)).unwrap();
    let nodes = value["nodes"].as_array().unwrap();
    assert_eq!(nodes[0]["source"], json!({"path":"src/app.rs", "line":1, "url":null}));
    assert_eq!(nodes[1]["source"], json!({"path":"src/api.rs", "line":42, "url":null}));
    assert_eq!(
        nodes[2]["source"],
        json!({"path":"../shared/backup.sql", "line":null, "url":null})
    );
    assert_eq!(
        nodes[3]["source"],
        json!({"path":null, "line":null, "url":"git+https://example.com/acme/repo#readme"})
    );
    assert_eq!(nodes[4]["source"], json!(null));

    for path in [
        "",
        "/abs.rs",
        "C:/abs.rs",
        "broken\\path",
        "src.rs:0",
        "src.rs:hey",
        "src.rs:1:2",
        ":2",
    ] {
        let out = compile("main.dim", &format!("system s {{ source {} }}", json!(path)));
        assert_eq!(errors(&out), ["E039"], "{path}");
    }
    assert_eq!(
        errors(&compile("main.dim", r#"person p { source "src.rs" }"#)),
        ["E031"]
    );
}

#[test]
fn unset_can_clear_singletons_and_keyed_entries_before_revalidation() {
    let base = r#"system app {
      source "src/svc.rs"; external; shape browser;
      container api { prefix "/v1"; auth bearer; rate user "20/1m";
        component core {
          code run { form function; async; static; param value "int"; param extra "string";
                     throws "Fail" "one"; throws "Fail" "two"; throws "Gone"; returns "int" }
          code post { form endpoint; http POST "/items"; rate ip "10/1m"; rate user "4/1s";
                      body "Order"; query "page" "int"; query "sort" "string";
                      header "X-Auth" "string"; header "X-Time" "string";
                      cookie "id" "int"; sets header "id"; sets cookie "id";
                      throws 409 "one"; throws 409 "two"; throws 404; status 201 }
        }
      }
    }"#;
    let out = project(
        "main.dim",
        r#"
        dim "0.5"; amends "base.dim";
        extend app { unset source; unset external; unset shape; shape queue; unset shape; shape database }
        extend app.api { unset auth; unset rate; unset prefix }
        extend app.api.core.run { unset async; unset static; unset param value; param value "float"; unset throws "Fail"; unset returns }
        extend app.api.core.post { unset query "page"; unset header "x-auth"; unset cookie; unset sets cookie "id";
                                   unset body; unset status; unset throws 409; unset rate user }
    "#,
        &[("base.dim", base)],
    );
    let nodes = &model(&out).nodes;
    assert!(nodes[0].source.is_none());
    assert!(!nodes[0].external);
    assert_eq!(nodes[0].shape, "database");
    assert!(nodes[1].http_defaults.is_none());
    let run = nodes[3].code.as_ref().unwrap();
    assert!(!run.is_static && !run.is_async);
    assert!(run.returns.is_none());
    assert_eq!(
        run.params
            .iter()
            .map(|p| (p.name.as_str(), p.ty.as_str()))
            .collect::<Vec<_>>(),
        [("extra", "string"), ("value", "float")]
    );
    assert_eq!(run.throws.iter().map(|t| t.ty.as_str()).collect::<Vec<_>>(), ["Gone"]);
    let post = nodes[4].code.as_ref().unwrap();
    assert_eq!(post.throws.iter().map(|t| t.ty.as_str()).collect::<Vec<_>>(), ["404"]);
    let http = post.http.as_ref().unwrap();
    assert_eq!(http.path, "/items");
    assert_eq!(http.status, 200);
    assert!(http.body.is_none() && http.auth.is_none() && http.cookies.is_empty());
    assert_eq!(http.rate[0].value.key, "ip");
    assert_eq!(http.query[0].name, "sort");
    assert_eq!(http.headers[0].name, "X-Time");
    assert_eq!(http.sets[0].kind, "header");

    for (suffix, expected) in [
        ("extend app { unset description }", "E047"),
        ("extend app { unset unknown }", "E030"),
        ("extend app { unset source 3 }", "E032"),
        ("system another { unset external }", "E047"),
        ("extend app.api.core.run { unset param absent }", "E047"),
        ("extend app.api.core.post { unset http }", "E060"),
    ] {
        let out = project(
            "main.dim",
            &format!("amends \"base.dim\"; {suffix}"),
            &[("base.dim", base)],
        );
        assert_eq!(errors(&out), [expected], "{}", out.render_diagnostics());
    }
    assert_eq!(
        errors(&compile(
            "main.dim",
            "system app { external }; extend app { unset external };"
        )),
        ["E045"]
    );
}

#[test]
fn type_references_are_ordered_and_session_keeps_source_spans() {
    let base = r#"system s { container web { ui }; container api { component model {
      code t "Order" { form struct; code attr { form field; type "Vec<Order>" } }
      code e "Failure" { form enum }
      code run { form function; param p "Vec<Order>"; returns "[Order]"; throws "Result<Failure, Order>" }
      code post { form endpoint; http POST "/{item}"; param item "Order";
                  header "X-Custom" "Order"; cookie "session" "Order"; query "include" "Order";
                  body "Result<Failure, Order>"; returns "Order"; throws 404 "Order" }
    } } }
    s.web -> s.api.model.post;
    s.web -> s.api { op write; data "Order ∧ Failure" "Vec<Order>"; }
    "#;
    let out = project(
        "main.dim",
        r#"amends "base.dim";
        extend s.api.model.run { unset throws "Result<Failure, Order>";
                                  param p """
                                  Vec<Order\nFailure\tOrder>
                                  """;
                                  throws "Failure"; }
    "#,
        &[("base.dim", base)],
    );
    let out_model = model(&out);
    let code = |id: &str| {
        out_model
            .nodes
            .iter()
            .find(|n| n.id == id)
            .unwrap()
            .code
            .as_ref()
            .unwrap()
    };
    let order = "s.api.model.t";
    let failure = "s.api.model.e";
    assert_eq!(code("s.api.model.t.attr").type_refs, [order]);
    let run = code("s.api.model.run");
    assert_eq!(run.params[0].refs, [order, failure]);
    assert_eq!(run.returns.as_ref().unwrap().refs, [order]);
    assert_eq!(run.throws[0].refs, [failure]);
    let post = code("s.api.model.post");
    assert!(post.throws[0].refs.is_empty());
    let http = post.http.as_ref().unwrap();
    assert_eq!(http.query[0].refs, [order]);
    assert_eq!(http.headers[0].refs, [order]);
    assert_eq!(http.cookies[0].refs, [order]);
    assert_eq!(http.body.as_ref().unwrap().refs, [failure, order]);
    assert_eq!(out_model.edges[0].data[0].refs, [failure, order]);
    assert_eq!(out_model.edges[0].data[1].refs, [order]);
    assert_eq!(out_model.edges[1].data[0].refs, [order, failure]);

    let mut main_occurrences = Vec::new();
    for occurrence in &out.type_references {
        let span = occurrence.span;
        let raw = &out.files[span.file as usize].text[span.start..span.end];
        assert_eq!(raw, if occurrence.target == order { "Order" } else { "Failure" });
        if span.file == 0 {
            assert_eq!(occurrence.owner.as_deref(), Some("s.api.model.run"));
            main_occurrences.push(raw);
        }
    }
    assert_eq!(
        main_occurrences,
        ["Failure", "Order", "Order", "Failure", "Order", "Failure"]
    );
    assert_eq!(out.type_references.iter().filter(|r| r.span.file == 1).count(), 15);
}

#[test]
fn type_names_must_be_unique_in_the_final_model_even_without_references() {
    let src = r#"
        system a { container x { component c { code a "Config" { form enum }; code ax "Long Config" { form trait } } } }
        system b { container x { component c { code b "Config" { form struct }; code bx "Long Config" { form class } } } }
        system c { container x { component c { code c "Config" { form interface } } } }
    "#;
    let out = compile("base.dim", src);
    assert_eq!(errors(&out), ["E025"]);
    let duplicate = out.diagnostics.iter().find(|d| d.code == "E025").unwrap();
    for path in ["a.x.c.a", "b.x.c.b", "c.x.c.c"] {
        assert!(duplicate.message.contains(path));
    }
    let out = project(
        "main.dim",
        r#"amends "base.dim"; remove c; extend b.x.c.b { unset form }"#,
        &[("base.dim", src)],
    );
    assert!(model(&out).nodes.iter().any(|n| n.id == "a.x.c.a"));
}
