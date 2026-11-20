//! Test integrasi terhadap spesifikasi (public/apps/docs/src/content/docs/referensi/spesifikasi.md): setiap aturan normatif dan setiap kode diagnostik.

use dim::compile;
use dim::model::{Dir, Model};

const SHOP: &str = include_str!("fixtures/shop-single.dim");

fn model(src: &str) -> Model {
    let out = compile("test.dim", src);
    assert!(!out.has_errors(), "error tak terduga:\n{}", out.render_diagnostics());
    out.model.unwrap()
}

fn codes(src: &str) -> Vec<&'static str> {
    compile("test.dim", src).diagnostics.iter().map(|d| d.code).collect()
}

fn assert_codes(src: &str, expected: &[&str]) {
    let out = compile("test.dim", src);
    let got: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert_eq!(got, expected, "diagnostik:\n{}", out.render_diagnostics());
}

// ---------------------------------------------------------------------------
// Contoh lengkap (§2)
// ---------------------------------------------------------------------------

#[test]
fn shop_example_has_no_diagnostics() {
    let out = compile("shop.dim", SHOP);
    assert!(out.diagnostics.is_empty(), "{}", out.render_diagnostics());
}

#[test]
fn shop_nodes_in_preorder() {
    let m = model(SHOP);
    let ids: Vec<_> = m.nodes.iter().map(|n| n.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "customer",
            "shop",
            "shop.web",
            "shop.web.checkout",
            "shop.web.checkout.button",
            "shop.api",
            "shop.api.checkout",
            "shop.api.checkout.handler",
            "shop.api.checkout.total",
            "shop.api.orders",
            "shop.api.orders.store",
            "shop.api.orders.repo",
            "shop.api.orders.repo.pool",
            "shop.api.orders.repo.find",
            "shop.api.orders.repo.save",
            "shop.db",
            "payment",
            "payment.gateway",
        ]
    );
}

#[test]
fn shop_node_fields() {
    let m = model(SHOP);
    let node = |id: &str| m.nodes.iter().find(|n| n.id == id).unwrap();

    let customer = node("customer");
    assert_eq!(customer.kind, "person");
    assert_eq!(customer.parent, None);
    assert_eq!(customer.description.as_deref(), Some("Belanja online"));

    let web = node("shop.web");
    assert_eq!(web.kind, "container");
    assert_eq!(web.parent.as_deref(), Some("shop"));
    assert!(web.ui);
    assert_eq!(web.tech.as_deref(), Some("Next.js"));

    let api = node("shop.api");
    assert_eq!(
        api.description.as_deref(),
        Some("Backend utama.\nMenangani checkout dan order.")
    );

    let db = node("shop.db");
    assert_eq!(db.shape, "database");

    assert!(node("payment").external);
    assert_eq!(node("payment.gateway").name, "Gateway API");

    let find = node("shop.api.orders.repo.find");
    assert_eq!(find.kind, "code");
    assert_eq!(find.parent.as_deref(), Some("shop.api.orders.repo"));
    assert_eq!(find.shape, "box");
}

#[test]
fn shop_edges() {
    let m = model(SHOP);
    let ids: Vec<_> = m.edges.iter().map(|e| e.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "customer->shop.web.checkout.button#0",
            "checkout_post",
            "shop.api.checkout.handler->shop.api.orders.repo.save#0",
            "shop.api.orders.repo.save->shop.db#0",
            "shop.api.orders.repo.find->shop.db#0",
            "shop.api.checkout.handler->payment.gateway#0",
            "shop.api.orders.repo->shop.api.orders.store#0",
            "shop.api.orders.repo.save->shop.api.orders.repo.pool#0",
            "shop.api.checkout.handler->shop.api.checkout.total#0",
            "shop.api.checkout.total->shop.api.checkout.total#0",
        ]
    );

    let post = &m.edges[1];
    assert_eq!(post.op, "call");
    assert_eq!(post.tech.as_deref(), Some("HTTPS/JSON"));
    assert_eq!(post.data.len(), 2);
    assert_eq!(post.data[0].dir, Dir::Push);
    assert_eq!(post.data[0].payload, ["CheckoutRequest"]);
    assert_eq!(post.data[1].dir, Dir::Pull);

    let read = &m.edges[4];
    assert_eq!(read.op, "read");
    assert_eq!(read.data[0].dir, Dir::Pull);
    assert_eq!(read.data[0].payload, ["Order"]);

    let first = &m.edges[0];
    assert_eq!(first.op, "use");
    assert!(first.data.is_empty());
    assert_eq!(first.label.as_deref(), Some("Klik checkout"));
}

#[test]
fn json_shape_matches_spec() {
    let m = model(SHOP);
    let v = serde_json::to_value(&m).unwrap();
    assert_eq!(v["version"], dim::model::VERSION);
    assert_eq!(v["flows"], serde_json::json!([]));

    let node = &v["nodes"][0];
    for key in [
        "id",
        "kind",
        "name",
        "parent",
        "description",
        "tech",
        "shape",
        "tags",
        "external",
        "ui",
        "code",
        "span",
    ] {
        assert!(node.get(key).is_some(), "node tidak punya field `{key}`");
    }
    assert!(node["tech"].is_null(), "field opsional harus null, bukan hilang");
    assert_eq!(node["tags"], serde_json::json!([]));

    let span = &node["span"];
    assert_eq!(span["file"], "test.dim");
    for key in ["line", "col", "endLine", "endCol"] {
        assert!(span.get(key).is_some(), "span tidak punya field `{key}`");
    }

    let edge = &v["edges"][4];
    for key in [
        "id",
        "from",
        "to",
        "label",
        "op",
        "category",
        "data",
        "tech",
        "description",
        "tags",
        "span",
    ] {
        assert!(edge.get(key).is_some(), "edge tidak punya field `{key}`");
    }
    assert_eq!(edge["category"], "interaction");
    assert!(node["code"].is_null(), "`code` bernilai null untuk elemen non-code");
    assert_eq!(
        edge["data"],
        serde_json::json!([{ "dir": "pull", "payload": ["Order"], "refs": [] }])
    );
}

#[test]
fn spans_are_one_based_lines_and_columns() {
    let m = model("person a;\n  system b {\n  }");
    assert_eq!((m.nodes[0].span.line, m.nodes[0].span.col), (1, 1));
    let b = &m.nodes[1].span;
    assert_eq!((b.line, b.col, b.end_line, b.end_col), (2, 3, 3, 4));
}

// ---------------------------------------------------------------------------
// Sintaks (§3–§4)
// ---------------------------------------------------------------------------

#[test]
fn name_defaults_to_id() {
    let m = model("system shop;");
    assert_eq!(m.nodes[0].name, "shop");
}

#[test]
fn whitespace_insensitive() {
    let a = model("system s { container a; container b; a -> b \"x\" { op call; data push } }");
    let b =
        model("system s\n{\n container a\n ;\n container b;\n a\n ->\n b\n \"x\"\n {\n op call;\n data push\n }\n}");
    assert_eq!(a.edges[0].id, b.edges[0].id);
    assert_eq!(a.nodes.len(), b.nodes.len());
}

#[test]
fn element_named_like_attribute() {
    let m = model("system s { container tech; container db; tech -> db; }");
    assert_eq!(m.edges[0].from, "s.tech");
}

#[test]
fn multiline_description() {
    let m = model("system s {\n  description \"\"\"\n    satu\n      dua\n    \"\"\";\n}");
    assert_eq!(m.nodes[0].description.as_deref(), Some("satu\n  dua"));
}

// ---------------------------------------------------------------------------
// Nesting dan identitas (§5)
// ---------------------------------------------------------------------------

#[test]
fn valid_nesting() {
    model(
        "person p;
         system s {
           container c {
             component a { component b { code x { code y; } } code z; }
           }
         }",
    );
}

#[test]
fn e010_nesting() {
    assert_codes("container c;", &["E010"]);
    assert_codes("system s { system t; }", &["E010"]);
    assert_codes("system s { component a; }", &["E010"]);
    assert_codes("system s { container c { code x; } }", &["E010"]);
    assert_codes("person p { container c; }", &["E010"]);
    assert_codes("system s { container c { component a { container d; } } }", &["E010"]);
}

#[test]
fn e011_duplicate_sibling() {
    assert_codes("system s; person s;", &["E011"]);
    assert_codes("system s { container a; container a; }", &["E011"]);
}

#[test]
fn same_id_under_different_parents() {
    model("system s { container a { component x; } container b { component x; } }");
}

// ---------------------------------------------------------------------------
// Atribut (§6)
// ---------------------------------------------------------------------------

#[test]
fn e030_unknown_attribute() {
    assert_codes("system s { desciption \"x\"; }", &["E030"]);
    assert_codes(
        "system s { container a; container b; a -> b { colour \"red\" } }",
        &["E030"],
    );
}

#[test]
fn e031_attribute_not_applicable() {
    assert_codes("person p { tech \"x\"; }", &["E031"]);
    assert_codes("system s { ui; }", &["E031"]);
    assert_codes("system s { op call; }", &["E031"]);
    assert_codes("system s { container a; container b; a -> b { shape box } }", &["E031"]);
}

#[test]
fn e032_wrong_values() {
    assert_codes("system s { tech; }", &["E032"]);
    assert_codes("system s { tech \"a\" \"b\"; }", &["E032"]);
    assert_codes("system s { shape \"database\"; }", &["E032"]);
    assert_codes("system s { external yes; }", &["E032"]);
    assert_codes("system s { tags; }", &["E032"]);
    assert_codes("system s { container a { tech \"x\"\n ui } }", &["E032"]);
}

#[test]
fn e033_duplicate_attribute() {
    assert_codes("system s { tech \"a\"; tech \"b\"; }", &["E033"]);
    assert_codes(
        "system s { container a; container b; a -> b { op read; op write } }",
        &["E033"],
    );
}

#[test]
fn e034_misplaced_statement() {
    assert_codes("tech \"x\";", &["E034"]);
    assert_codes(
        "system s { container a; container b; a -> b { container c; } }",
        &["E034"],
    );
    assert_codes("system s { container a; container b; a -> b { a -> b } }", &["E034"]);
}

#[test]
fn tags_and_shapes() {
    let m = model("system s { tags \"core\" \"legacy\"; shape queue; }");
    assert_eq!(m.nodes[0].tags, ["core", "legacy"]);
    assert_eq!(m.nodes[0].shape, "queue");
}

#[test]
fn w001_unknown_shape_falls_back_to_box() {
    let out = compile("t.dim", "system s { shape hexagon; }");
    assert_eq!(out.diagnostics.iter().map(|d| d.code).collect::<Vec<_>>(), ["W001"]);
    assert_eq!(out.model.unwrap().nodes[0].shape, "box");
}

#[test]
fn w002_unknown_op_is_kept() {
    let src = "system s { container a; container b; a -> b { op stream; data push } }";
    let out = compile("t.dim", src);
    assert_eq!(out.diagnostics.iter().map(|d| d.code).collect::<Vec<_>>(), ["W002"]);
    assert_eq!(out.model.unwrap().edges[0].op, "stream");
}

// ---------------------------------------------------------------------------
// Aliran data (§6.3)
// ---------------------------------------------------------------------------

const AB: &str = "system s { container a; container b; }\n";

fn edge_data(rel: &str) -> Vec<(Dir, Vec<String>)> {
    model(&format!("{AB}{rel}")).edges[0]
        .data
        .iter()
        .map(|d| (d.dir, d.payload.clone()))
        .collect()
}

#[test]
fn data_default_direction_from_op() {
    assert_eq!(edge_data("s.a -> s.b { op read }"), [(Dir::Pull, vec![])]);
    assert_eq!(edge_data("s.a -> s.b { op subscribe }"), [(Dir::Pull, vec![])]);
    assert_eq!(edge_data("s.a -> s.b { op write }"), [(Dir::Push, vec![])]);
    assert_eq!(
        edge_data("s.a -> s.b { op publish; data \"Event\" }"),
        [(Dir::Push, vec!["Event".into()])]
    );
}

#[test]
fn data_without_op_default_is_empty() {
    assert_eq!(edge_data("s.a -> s.b"), []);
    assert_eq!(edge_data("s.a -> s.b { op call }"), []);
}

#[test]
fn data_multiple_entries() {
    assert_eq!(
        edge_data("s.a -> s.b { op call; data push \"Req\" \"Meta\"; data pull \"Res\" }"),
        [
            (Dir::Push, vec!["Req".into(), "Meta".into()]),
            (Dir::Pull, vec!["Res".into()])
        ]
    );
}

#[test]
fn e035_direction_required() {
    assert_codes(&format!("{AB}s.a -> s.b {{ op call; data \"X\" }}"), &["E035"]);
    assert_codes(&format!("{AB}s.a -> s.b {{ data \"X\" }}"), &["E035"]);
}

#[test]
fn e032_bad_data() {
    assert_codes(&format!("{AB}s.a -> s.b {{ data }}"), &["E032"]);
    assert_codes(&format!("{AB}s.a -> s.b {{ data sideways \"X\" }}"), &["E032"]);
    assert_codes(&format!("{AB}s.a -> s.b {{ data push Order }}"), &["E032"]);
}

#[test]
fn w003_direction_contradicts_op() {
    let out = compile("t.dim", &format!("{AB}s.a -> s.b {{ op read; data push \"X\" }}"));
    assert_eq!(out.diagnostics.iter().map(|d| d.code).collect::<Vec<_>>(), ["W003"]);
    assert_eq!(out.model.unwrap().edges[0].data[0].dir, Dir::Push);
}

// ---------------------------------------------------------------------------
// Resolusi path (§7)
// ---------------------------------------------------------------------------

#[test]
fn relative_resolution_walks_up_scopes() {
    let m = model(
        "system shop {
           container api {
             component orders { code repo; }
             orders.repo -> db { op write }
           }
           container db;
         }",
    );
    assert_eq!(m.edges[0].from, "shop.api.orders.repo");
    assert_eq!(m.edges[0].to, "shop.db");
}

#[test]
fn absolute_path() {
    let m = model("system s { container a; container b { component x; x -> ::s.a; } }");
    assert_eq!(m.edges[0].from, "s.b.x");
    assert_eq!(m.edges[0].to, "s.a");
}

#[test]
fn w011_shadowing_and_absolute_escape() {
    let src = "system s {
                 container db;
                 container api {
                   component db;
                   component h;
                   h -> db;
                 }
               }";
    let out = compile("t.dim", src);
    assert_eq!(out.diagnostics.iter().map(|d| d.code).collect::<Vec<_>>(), ["W011"]);
    assert!(out.diagnostics[0].message.contains("::s.db"));
    assert_eq!(out.model.unwrap().edges[0].to, "s.api.db");

    let fixed = model(&src.replace("h -> db", "h -> ::s.db"));
    assert_eq!(fixed.edges[0].to, "s.db");
}

#[test]
fn no_shadowing_warning_for_cousins() {
    // `checkout` di web dan api bukan shadowing: api.checkout bukan di scope leluhur web.
    model(
        "system shop {
           container web { component checkout; checkout -> api.checkout; }
           container api { component checkout; }
         }",
    );
}

#[test]
fn e020_unresolved() {
    assert_codes(&format!("{AB}s.a -> s.c;"), &["E020"]);
    assert_codes(&format!("{AB}x -> s.a;"), &["E020"]);
    assert_codes(&format!("{AB}s.a -> ::a;"), &["E020"]);
    // Tidak ada pencarian ulang ke atas di tengah path.
    assert_codes(
        "system s { container a { component x; } container b; } s.b.a -> s.a;",
        &["E020"],
    );
}

#[test]
fn e021_self_relation() {
    assert_codes(&format!("{AB}s.a -> s.a;"), &["E021"]);
}

#[test]
fn e022_ancestor_relation() {
    assert_codes("system s { container a { component x; } } s.a.x -> s.a;", &["E022"]);
    assert_codes("system s { container a; } s -> s.a;", &["E022"]);
}

// ---------------------------------------------------------------------------
// Id relasi (§4.4, §9)
// ---------------------------------------------------------------------------

#[test]
fn default_edge_ids_count_same_pair() {
    let m = model(&format!(
        "{AB}s.a -> s.b \"1\"; x: s.a -> s.b \"2\"; s.b -> s.a; s.a -> s.b \"3\";"
    ));
    let ids: Vec<_> = m.edges.iter().map(|e| e.id.as_str()).collect();
    assert_eq!(ids, ["s.a->s.b#0", "x", "s.b->s.a#0", "s.a->s.b#2"]);
}

#[test]
fn default_edge_ids_stable_under_unrelated_insert() {
    let before = model(&format!("{AB}s.a -> s.b; s.b -> s.a;"));
    let after = model(&format!("{AB}s.b -> s.a; s.a -> s.b;"));
    let mut b: Vec<_> = before.edges.iter().map(|e| e.id.clone()).collect();
    let mut a: Vec<_> = after.edges.iter().map(|e| e.id.clone()).collect();
    b.sort();
    a.sort();
    assert_eq!(a, b);
}

#[test]
fn e023_duplicate_explicit_id() {
    assert_codes(&format!("{AB}x: s.a -> s.b; x: s.b -> s.a;"), &["E023"]);
}

// ---------------------------------------------------------------------------
// Lint person (§8.2)
// ---------------------------------------------------------------------------

#[test]
fn w010_person_to_non_ui() {
    let base = "person p; system s { container api { component h; } container web { ui; component page; } }\n";
    assert_codes(&format!("{base}p -> s.api.h;"), &["W010"]);
    assert_codes(&format!("{base}p -> s.api;"), &["W010"]);
    assert_codes(&format!("{base}s.api.h -> p;"), &["W010"]);
    assert_codes(&format!("{base}p -> s.web.page;"), &[]);
    assert_codes(&format!("{base}p -> s;"), &[]);
}

#[test]
fn w010_ui_on_component() {
    assert_codes(
        "person p; system s { container c { component page { ui; } } } p -> s.c.page;",
        &[],
    );
}

// ---------------------------------------------------------------------------
// Error dari lexer/parser lewat compile()
// ---------------------------------------------------------------------------

#[test]
fn lexer_and_parser_errors_surface() {
    assert_codes("system s { tech \"a\\q\"; }", &["E002"]);
    assert_codes("system s { description \"\"\"\n    a\n  b\n    \"\"\"; }", &["E004"]);
    // Posisi sama: diagnostik parser (E003) tetap sebelum analisis (E010).
    assert_codes("container flow;", &["E003", "E010"]);
    assert_codes("person a person b", &["E001"]);
    assert_codes("person user\nsystem shop;\nuser -> shop;", &["E001"]);
}

#[test]
fn relation_attribute_errors_reported_even_if_path_fails() {
    assert_codes(&format!("{AB}s.a -> s.zz {{ op call; data \"X\" }}"), &["E020", "E035"]);
}

#[test]
fn errors_produce_no_model() {
    let out = compile("t.dim", "container c;");
    assert!(out.model.is_none());
}

#[test]
fn diagnostics_sorted_by_position() {
    let c = codes("system s { container a; } s.a -> s.zz; s.yy -> s.a;");
    assert_eq!(c, ["E020", "E020"]);
    let out = compile("t.dim", "system s { container a; } s.a -> s.zz; s.yy -> s.a;");
    assert!(out.diagnostics[0].span.start < out.diagnostics[1].span.start);
}
