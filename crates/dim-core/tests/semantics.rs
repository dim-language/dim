use dim_core::{
    compile_with,
    format::format,
    load::MemLoader,
    model::{Dir, Op},
};

const CONFIG: &str = r#"dim "0.6";"#;

fn round_trip(files: &[(&str, &str)]) {
    let mut loader = MemLoader::new(files.iter().copied());
    let model = |loader: &MemLoader| {
        let output = loader.compile("main.dim").unwrap();
        assert!(!output.has_errors(), "{}", output.render_diagnostics());
        output.model.unwrap().to_json(false)
    };
    let original = model(&loader);
    for (name, _) in files {
        let text = loader.files.get_mut(*name).unwrap();
        *text = format(text).unwrap();
        assert_eq!(format(text).unwrap(), *text, "{name}");
        assert_eq!(model(&loader), original, "formatting {name}");
    }
}

#[test]
fn preserve_imports_amendments_and_replacements() {
    round_trip(&[
        ("dim.config", CONFIG),
        ("z.dim", r#"dim "0.6"; system shop "Shop" { description "Old"; }"#),
        (
            "a.dim",
            r#"dim "0.6"; extend shop { container api "API" {role service;} }"#,
        ),
        ("base.dim", r#"dim "0.6"; import "z.dim"; import "a.dim";"#),
        (
            "main.dim",
            r#"dim "0.6"; amends "base.dim";
            extend shop { unset description; description "New"; }
            remove shop.api;
            extend shop { container api "Replacement" { role service; } }
            remove shop.api;
            extend shop { container api "Latest" { role service; } }"#,
        ),
    ]);
}

#[test]
fn preserve_configuration_declarations_and_relations_across_scopes() {
    round_trip(&[
        (
            "dim.config",
            r#"dim "0.6"; tag ops "Ops"; tech sql "SQL";
            style tag ops {background info;} style role app {icon browser;}"#,
        ),
        (
            "main.dim",
            r#"dim "0.6";
            system buyer "Buyer";
            person visitor "Visitor";
            visit: visitor -> buyer {op use;}
            system shop "Shop" {
                container web "Web" {role app;}
                open: web -> api {op call;}
                container api "API" {
                    role service;
                    component cart "Cart" { description "Cart."; }
                    fetch: cart -> ::shop.web {op call;}
                }
            }
            extend shop { save: api -> web {op call;} }
            system other "Other" {
                description """
                    Preserve spaces.
                    """;
            }"#,
        ),
    ]);
}

#[test]
fn endpoint_protocol_controls_operations_and_derived_data() {
    use Dir::{Pull, Push};
    use Op::{Call, Publish, Subscribe};
    let loader = MemLoader::new([("dim.config", CONFIG)]);
    type Contract = (&'static str, &'static [(Op, &'static [Dir])]);
    let contracts: &[Contract] = &[
        (r#"http get "/cart"; returns 200 string;"#, &[(Call, &[Pull])]),
        (
            r#"grpc "Cart" "Get"; request int; returns string;"#,
            &[(Call, &[Push, Pull])],
        ),
        (
            r#"graphql query "cart"; param id: int; returns string;"#,
            &[(Call, &[Push, Pull])],
        ),
        (
            r#"event "Changed" on ::shop.events; payload string;"#,
            &[(Publish, &[Push]), (Subscribe, &[Pull])],
        ),
    ];
    let target = "shop.web.cart.getCart";
    for (contract, allowed) in contracts {
        for role in ["app", "service", "database", "storage", "cache", "queue"] {
            let src = format!(
                r#"dim "0.6"; person user "User"; system buyer "Buyer";
                system shop "Shop" {{
                    container events "Events" {{role queue;}}
                    container web "Web" {{role {role}; component cart "Cart" {{description "Cart.";
                        endpoint getCart "Get" {{description "Get."; {contract} }}
                    }} }}
                }}"#
            );
            let compile = |text: &str| compile_with("main.dim", text, &loader);
            let output = compile(&src);
            assert!(!output.has_errors(), "{}", output.render_diagnostics());
            let model = output.model.unwrap();
            for from in ["buyer", "user"] {
                let expected = if from == "user" { &[][..] } else { *allowed };
                assert_eq!(
                    model.relation_ops(from, target),
                    expected.iter().map(|(op, _)| *op).collect::<Vec<_>>()
                );
                for op in [Op::Use, Call, Op::Read, Op::Write, Publish, Subscribe] {
                    let relation = format!("{src}\nvisit: {from} -> {target} {{op {};}}", op.as_str());
                    let result = compile(&relation);
                    if let Some((_, dirs)) = expected.iter().find(|(o, _)| *o == op) {
                        assert!(!result.has_errors(), "{}", result.render_diagnostics());
                        let compiled = result.model.unwrap();
                        let data = &compiled.relation("visit").unwrap().data;
                        assert!(data.iter().all(|d| d.derived));
                        assert_eq!(data.iter().map(|d| d.dir).collect::<Vec<_>>(), *dirs);
                    } else {
                        assert!(
                            result.model.is_none() && result.diagnostics.iter().any(|d| d.code == "E405"),
                            "{relation}\n{}",
                            result.render_diagnostics()
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn branch_properties_are_rejected_at_the_key() {
    let loader = MemLoader::new([("dim.config", CONFIG)]);
    for branch in [
        r#"opt retryOrder "Retry" {timeout 2s; step send;}"#,
        r#"alt {case yes "Yes" {timeout 2s; step send;} case no "No" {step send;}}"#,
        r#"par {lane one "One" {timeout 2s; step send;} lane two "Two" {step send;}}"#,
    ] {
        let src = format!(
            r#"dim "0.6"; system a "A"; system b "B";
            send: a -> b {{op call;}}
            flow test "Test" {{description "Flow."; {branch} }}"#
        );
        let output = compile_with("main.dim", &src, &loader);
        assert!(output.model.is_none());
        assert_eq!(output.diagnostics.len(), 1, "{}", output.render_diagnostics());
        let d = &output.diagnostics[0];
        assert_eq!(d.code, "E204");
        assert_eq!(&src[d.span.start..d.span.end], "timeout");
    }
}
