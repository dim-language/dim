//! Test integrasi endpoint HTTP (spesifikasi §13) dan bilangan bulat (§3.9).

use dim::load::MemLoader;
use dim::model::{Dir, Model};
use dim::{Output, compile, compile_with};
use serde_json::json;

const SPEC: &str = include_str!("../../../public/apps/docs/src/content/docs/referensi/spesifikasi/endpoint-http.md");

/// Contoh §13.1, diambil langsung dari spesifikasi supaya keduanya tidak bisa berbeda.
fn spec_example() -> &'static str {
    let section = SPEC.split("### 13.1 Contoh").nth(1).expect("§13.1 ada di spesifikasi");
    let start = section.find("```dim\n").expect("blok dim di §13.1") + "```dim\n".len();
    let len = section[start..].find("```").unwrap();
    &section[start..start + len]
}

fn wrap(body: &str) -> String {
    format!("system s {{ container c {{ component k {{\n{body}\n}} }} }}\n")
}

/// Endpoint dengan `description`, supaya test tidak terganggu W020.
fn ep(id: &str, body: &str) -> String {
    format!("code {id} {{ form endpoint; description \"Endpoint uji.\"; {body} }}")
}

fn model(src: &str) -> Model {
    let out = compile("test.dim", src);
    assert!(
        out.diagnostics.is_empty(),
        "diagnostik tak terduga:\n{}",
        out.render_diagnostics()
    );
    out.model.unwrap()
}

fn assert_codes(src: &str, expected: &[&str]) {
    let out = compile("test.dim", src);
    let got: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert_eq!(got, expected, "diagnostik:\n{}", out.render_diagnostics());
}

fn http<'m>(m: &'m Model, id: &str) -> &'m dim::http::HttpDetail {
    let node = m
        .nodes
        .iter()
        .find(|n| n.id == id)
        .unwrap_or_else(|| panic!("node {id}"));
    node.code
        .as_ref()
        .and_then(|c| c.http.as_ref())
        .unwrap_or_else(|| panic!("{id} bukan endpoint"))
}

fn project(files: &[(&str, &str)], main: &str) -> Output {
    let mut loader = MemLoader::default();
    for (name, text) in files {
        loader.files.insert((*name).to_string(), (*text).to_string());
    }
    let text = loader.files[main].clone();
    compile_with(main, &text, &loader)
}

// ---------------------------------------------------------------------------
// Contoh spesifikasi (§13.1, §13.4, §13.5, §13.6)
// ---------------------------------------------------------------------------

#[test]
fn spec_example_effective_values() {
    let m = model(spec_example());
    let summary = |id: &str| {
        let h = http(&m, id);
        let auth = h
            .auth
            .as_ref()
            .map(|a| (a.value.scheme.clone(), a.value.requires.clone()));
        let rate: Vec<_> = h
            .rate
            .iter()
            .map(|r| (r.value.key.as_str(), r.value.limit, r.value.window))
            .collect();
        (format!("{} {}", h.method, h.path), auth, rate)
    };
    assert_eq!(
        summary("app.api.auth.login"),
        (
            "POST /v1/auth/login".into(),
            Some(("none".into(), vec![])),
            vec![("ip", 5, 60), ("session", 200, 60)]
        )
    );
    assert_eq!(
        summary("app.api.auth.refresh"),
        (
            "POST /v1/auth/refresh".into(),
            Some(("cookie".into(), vec![])),
            vec![("ip", 10, 60), ("session", 200, 60)]
        )
    );
    assert_eq!(
        summary("app.api.memberships.suspend"),
        (
            "POST /v1/memberships/{id}/suspend".into(),
            Some(("bearer".into(), vec!["members:manage".into()])),
            vec![("ip", 100, 60), ("session", 5, 60)]
        )
    );
}

#[test]
fn spec_example_relation_is_filled_from_endpoint() {
    let m = model(spec_example());
    let e = m.edges.iter().find(|e| e.id == "login_post").unwrap();
    assert_eq!(e.op, "call");
    assert_eq!(e.label.as_deref(), Some("POST /v1/auth/login"));
    assert_eq!(e.data.len(), 2);
    assert_eq!(
        (e.data[0].dir, e.data[0].payload.as_slice()),
        (Dir::Push, &["LoginRequest".to_string()][..])
    );
    assert_eq!(
        (e.data[1].dir, e.data[1].payload.as_slice()),
        (Dir::Pull, &["AuthSession".to_string()][..])
    );
}

#[test]
fn spec_example_json_shape() {
    let m = model(spec_example());
    let v = serde_json::to_value(&m).unwrap();
    assert_eq!(v["version"], "0.5");
    let node = |id: &str| {
        v["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|n| n["id"] == id)
            .unwrap()
            .clone()
    };

    assert_eq!(
        node("app.api.auth.login")["code"]["http"],
        json!({
            "method": "POST",
            "path": "/v1/auth/login",
            "status": 200,
            "auth": { "scheme": "none", "requires": [], "from": "app.api.auth.login" },
            "rate": [
                { "key": "ip", "limit": 5, "window": 60, "from": "app.api.auth.login" },
                { "key": "session", "limit": 200, "window": 60, "from": "app.api" }
            ],
            "query": [],
            "headers": [],
            "cookies": [],
            "body": { "type": "LoginRequest", "description": "identifier dan password", "refs": [] },
            "sets": [
                { "kind": "cookie", "name": "refreshToken", "description": "httpOnly, hanya dikirim ke /v1/auth/refresh" }
            ]
        })
    );
    assert_eq!(
        node("app.api")["httpDefaults"],
        json!({
            "prefix": "/v1",
            "auth": { "scheme": "bearer", "requires": [] },
            "rate": [
                { "key": "ip", "limit": 100, "window": 60 },
                { "key": "session", "limit": 200, "window": 60 }
            ]
        })
    );
    assert_eq!(
        node("app.api.auth")["httpDefaults"],
        json!({ "prefix": "/auth", "auth": null, "rate": [] })
    );
    assert_eq!(node("app.api.auth.login")["httpDefaults"], json!(null));
    assert_eq!(node("app.web")["httpDefaults"], json!(null));
    assert_eq!(
        node("app.api.auth.login")["code"]["throws"],
        json!([
            { "type": "401", "description": "Identifier atau password salah", "refs": [] },
            { "type": "403", "description": "Sudah login", "refs": [] }
        ])
    );
    let refresh = node("app.api.auth.refresh");
    assert_eq!(
        refresh["code"]["http"]["headers"],
        json!([{ "name": "X-Refresh-Request-Id", "type": "UUID", "description": "Mencegah dua tab me-refresh bersamaan", "refs": [] }])
    );
    assert_eq!(
        refresh["code"]["http"]["cookies"],
        json!([{ "name": "refreshToken", "type": "string", "description": null, "refs": [] }])
    );
    assert_eq!(
        node("app.api.memberships.suspend")["code"]["params"],
        json!([{ "name": "id", "type": "UUID", "description": "Id membership", "refs": [] }])
    );
}

// ---------------------------------------------------------------------------
// Atribut endpoint (§13.2)
// ---------------------------------------------------------------------------

#[test]
fn endpoint_inputs_status_and_repeated_throws() {
    let m = model(&wrap(&ep(
        "list",
        r#"http GET "/orders";
           query "page" "int" "Mulai dari 1";
           query "status" "OrderStatus";
           header "If-None-Match" "string";
           status 203;
           returns "Order[]";
           throws 409 "Alasan pertama";
           throws 409 "Alasan kedua";"#,
    )));
    let h = http(&m, "s.c.k.list");
    assert_eq!(h.status, 203);
    assert_eq!(h.query.len(), 2);
    assert_eq!(h.query[0].description.as_deref(), Some("Mulai dari 1"));
    assert_eq!(h.headers[0].name, "If-None-Match");
    assert!(h.body.is_none());
    assert!(h.auth.is_none());
    let throws = &m.nodes.last().unwrap().code.as_ref().unwrap().throws;
    assert_eq!(throws.len(), 2);
    assert!(throws.iter().all(|t| t.ty == "409"));
}

#[test]
fn http_errors() {
    assert_codes(&wrap(&ep("a", "returns \"A\";")), &["E060"]);
    // `http` salah bentuk sudah E032; tidak ditambah E060.
    assert_codes(&wrap(&ep("a", r#"http "GET" "/a";"#)), &["E032"]);
    assert_codes(&wrap(&ep("a", r#"http post "/a";"#)), &["E061"]);
    assert_codes(&wrap(&ep("a", r#"http FETCH "/a";"#)), &["E061"]);
    assert_codes(&wrap(&ep("a", r#"http GET "a";"#)), &["E062"]);
    assert_codes(&wrap(&ep("a", r#"http GET "/a/";"#)), &["E062"]);
    assert_codes(&wrap(&ep("a", r#"http GET "/a/{1d}";"#)), &["E062"]);
    assert_codes(
        &wrap(&format!("prefix \"v1\"; {}", ep("a", r#"http GET "/a";"#))),
        &["E062"],
    );
}

#[test]
fn placeholders_and_params() {
    assert_codes(&wrap(&ep("a", r#"http GET "/o/{id}";"#)), &["E063"]);
    assert_codes(&wrap(&ep("a", r#"http GET "/o"; param id "UUID";"#)), &["E063"]);
    assert_codes(
        &wrap(&ep("a", r#"http GET "/a/{id}/b/{id}"; param id "UUID";"#)),
        &["E063"],
    );
    // Placeholder di `prefix` dipasangkan dengan `param` di endpoint.
    let nested = |param: &str| {
        wrap(&format!(
            "prefix \"/accounts/{{account}}\"; {}",
            ep("a", &format!("http GET \"/members\"; {param}"))
        ))
    };
    let m = model(&nested(r#"param account "UUID";"#));
    assert_eq!(http(&m, "s.c.k.a").path, "/accounts/{account}/members");
    assert_codes(&nested(""), &["E063"]);
}

#[test]
fn status_and_rate_ranges() {
    assert_codes(&wrap(&ep("a", r#"http GET "/a"; status 500;"#)), &["E064"]);
    assert_codes(&wrap(&ep("a", r#"http GET "/a"; status 199;"#)), &["E064"]);
    assert_codes(&wrap(&ep("a", r#"http GET "/a"; throws 302 "Pindah";"#)), &["E064"]);
    assert_codes(&wrap(&ep("a", r#"http GET "/a"; rate ip "5/1w";"#)), &["E064"]);
    assert_codes(&wrap(&ep("a", r#"http GET "/a"; rate ip "0/1m";"#)), &["E064"]);
}

#[test]
fn duplicate_routes() {
    let two = wrap(&format!(
        "{} {}",
        ep("a", r#"http GET "/o/{id}"; param id "UUID";"#),
        ep("b", r#"http GET "/o/{oid}"; param oid "UUID";"#)
    ));
    assert_codes(&two, &["E065"]);

    let other_method = wrap(&format!(
        "{} {}",
        ep("a", r#"http GET "/o";"#),
        ep("b", r#"http POST "/o";"#)
    ));
    model(&other_method);

    let other_container = format!(
        "system s {{ container c1 {{ component k {{ {a} }} }} container c2 {{ component k {{ {a} }} }} }}",
        a = ep("a", r#"http GET "/health";"#)
    );
    model(&other_container);
}

#[test]
fn http_warnings() {
    assert_codes(&wrap(&ep("a", r#"http GET "/a"; auth oauth2;"#)), &["W040"]);
    assert_codes(&wrap(&ep("a", r#"http GET "/a"; rate tenant "5/1m";"#)), &["W041"]);
    assert_codes(&wrap(&ep("a", r#"http GET "/a"; body "Filter";"#)), &["W042"]);
    assert_codes(&wrap(&ep("a", r#"http DELETE "/a"; body "Filter";"#)), &[]);
    assert_codes(
        "system s { container c { auth bearer; component k { code f { form function; description \"x\" } } } }",
        &["W043"],
    );
    // Hanya elemen tanpa endpoint di bawahnya yang kena W043.
    let src = format!(
        "system s {{ container c {{ rate ip \"9/1m\"; component k {{ {} }} component other {{ prefix \"/x\"; }} }} }}",
        ep("a", r#"http GET "/a";"#)
    );
    assert_codes(&src, &["W043"]);
}

#[test]
fn attributes_in_the_wrong_place() {
    assert_codes(
        &wrap(r#"code f { form function; description "x"; http GET "/a" }"#),
        &["E031"],
    );
    assert_codes(&wrap(&ep("a", r#"http GET "/a"; prefix "/x";"#)), &["E031"]);
    assert_codes(&wrap(&ep("a", r#"http GET "/a"; tech "NestJS";"#)), &["E031"]);
    assert_codes(&wrap(&ep("a", r#"http GET "/a"; async;"#)), &["E031"]);
    assert_codes(&wrap(&ep("a", r#"http GET "/a"; visibility public;"#)), &["E031"]);
    assert_codes("system s { auth bearer; }", &["E031"]);
    assert_codes("system s { container c { http GET \"/a\"; } }", &["E031"]);
    assert_codes(
        "system s { container a; container b; a -> b { http GET \"/a\" } }",
        &["E031"],
    );
    // Atribut endpoint tanpa `form` diterima, seperti atribut level kode lain (§6.4).
    assert_codes(&wrap(r#"code f { http GET "/a"; status 201 }"#), &[]);
}

#[test]
fn value_shapes() {
    assert_codes(&wrap(&ep("a", r#"http GET "/a"; auth none "admin";"#)), &["E032"]);
    assert_codes(&wrap(&ep("a", r#"http GET "/a"; auth bearer owner;"#)), &["E032"]);
    assert_codes(&wrap(&ep("a", r#"http GET "/a"; status "200";"#)), &["E032"]);
    assert_codes(&wrap(&ep("a", r#"http GET "/a"; throws "404";"#)), &["E032"]);
    assert_codes(&wrap(&ep("a", r#"http GET "/a"; sets body "x";"#)), &["E032"]);
    assert_codes(&wrap(&ep("a", r#"http GET "/a"; rate ip 5;"#)), &["E032"]);
    assert_codes(&wrap(&ep("a", r#"http GET "/a"; query page "int";"#)), &["E032"]);
    assert_codes(
        &wrap(r#"code f { form function; description "x"; throws 404 }"#),
        &["E032"],
    );
    assert_codes(&wrap("code f { tags 5 }"), &["E032"]);
    assert_codes(
        "system s { container a; container b; a -> b { data push 5 } }",
        &["E032"],
    );
}

#[test]
fn duplicate_names() {
    assert_codes(
        &wrap(&ep("a", r#"http GET "/a"; header "X-Id" "s"; header "x-id" "s";"#)),
        &["E036"],
    );
    assert_codes(
        &wrap(&ep("a", r#"http GET "/a"; query "q" "s"; query "q" "s";"#)),
        &["E036"],
    );
    assert_codes(
        &wrap(&ep("a", r#"http GET "/a"; rate ip "1/1m"; rate ip "2/1m";"#)),
        &["E036"],
    );
    // Nama sama di jenis berbeda tidak bentrok.
    assert_codes(
        &wrap(&ep(
            "a",
            r#"http GET "/a"; query "id" "s"; header "id" "s"; cookie "id" "s";"#,
        )),
        &[],
    );
}

#[test]
fn endpoint_code_rules() {
    assert_codes(&wrap(r#"code a { form endpoint; http GET "/a" }"#), &["W020"]);
    let inside_function = wrap(&format!(
        "code f {{ form function; description \"x\"; {} }}",
        ep("a", r#"http GET "/a";"#)
    ));
    assert_codes(&inside_function, &["W021"]);
    // Di dalam class controller: tidak ada W021, dan prefix/auth class diwariskan.
    let controller = wrap(&format!(
        "code ctl \"OrdersController\" {{ form class; description \"x\"; prefix \"/orders\"; auth bearer; {} }}",
        ep("show", r#"http GET "/{id}"; param id "UUID";"#)
    ));
    let m = model(&controller);
    let h = http(&m, "s.c.k.ctl.show");
    assert_eq!(h.path, "/orders/{id}");
    assert_eq!(h.auth.as_ref().unwrap().from, "s.c.k.ctl");
}

#[test]
fn structural_relations_cannot_touch_endpoints() {
    let src = wrap(&format!(
        "code m {{ form class; description \"x\" }} {} m -> a {{ op refers }}",
        ep("a", r#"http GET "/a";"#)
    ));
    assert_codes(&src, &["E037"]);
}

// ---------------------------------------------------------------------------
// Pewarisan (§13.4)
// ---------------------------------------------------------------------------

#[test]
fn root_paths() {
    let src = format!(
        "system s {{ container c {{ prefix \"/v1\"; component k {{ prefix \"/\"; {} {} }} }} }}",
        ep("index", r#"http GET "/";"#),
        ep("ping", r#"http GET "/ping";"#)
    );
    let m = model(&src);
    assert_eq!(http(&m, "s.c.k.index").path, "/v1");
    assert_eq!(http(&m, "s.c.k.ping").path, "/v1/ping");
    let bare = model(&wrap(&ep("root", r#"http GET "/";"#)));
    assert_eq!(http(&bare, "s.c.k.root").path, "/");
}

#[test]
fn nearest_auth_wins_whole() {
    let src = format!(
        "system s {{ container c {{ auth bearer \"member\"; component k {{ auth apikey; {} }} }} }}",
        ep("a", r#"http GET "/a";"#)
    );
    let m = model(&src);
    let auth = http(&m, "s.c.k.a").auth.clone().unwrap();
    assert_eq!((auth.value.scheme.as_str(), auth.value.requires.len()), ("apikey", 0));
    assert_eq!(auth.from, "s.c.k");
}

#[test]
fn rate_keys_are_sorted() {
    let src = wrap(&ep(
        "a",
        r#"http GET "/a"; rate zone "1/1s"; rate key "2/1h"; rate account "3/1d"; rate ip "4/1m";"#,
    ));
    let out = compile("test.dim", &src);
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert_eq!(codes, ["W041"]);
    let m = out.model.unwrap();
    let keys: Vec<_> = http(&m, "s.c.k.a")
        .rate
        .iter()
        .map(|r| (r.value.key.as_str(), r.value.window))
        .collect();
    assert_eq!(keys, [("ip", 60), ("account", 86_400), ("key", 3600), ("zone", 1)]);
}

#[test]
fn inheritance_follows_extend_and_amends() {
    let base = format!(
        "system s {{ container c {{ component k {{ {} }} }} }}",
        ep("a", r#"http POST "/a"; body "A"; returns "B";"#)
    );
    let main = r#"import "base.dim"; extend s.c { prefix "/v1"; auth bearer; rate ip "5/1m"; }"#;
    let to_be = r#"amends "main.dim"; extend s.c { rate ip "9/1m"; } extend s.c.k.a { auth none; }"#;
    let files = [("base.dim", base.as_str()), ("main.dim", main), ("to-be.dim", to_be)];

    let out = project(&files, "main.dim");
    assert!(out.diagnostics.is_empty(), "{}", out.render_diagnostics());
    let m = out.model.unwrap();
    let h = http(&m, "s.c.k.a");
    assert_eq!(h.path, "/v1/a");
    assert_eq!(h.auth.as_ref().unwrap().from, "s.c");
    assert_eq!(h.rate[0].value.limit, 5);

    let out = project(&files, "to-be.dim");
    assert!(out.diagnostics.is_empty(), "{}", out.render_diagnostics());
    let m = out.model.unwrap();
    let h = http(&m, "s.c.k.a");
    assert_eq!(h.auth.as_ref().unwrap().value.scheme, "none");
    assert_eq!(h.rate[0].value.limit, 9);
}

// ---------------------------------------------------------------------------
// Relasi ke endpoint (§13.5)
// ---------------------------------------------------------------------------

fn client_and_endpoint(endpoint_body: &str, rels: &str) -> String {
    wrap(&format!(
        "code f {{ form function; description \"Klien.\" }} code db {{ form class; description \"Repo.\" }} {} {rels}",
        ep("a", endpoint_body)
    ))
}

#[test]
fn written_parts_of_a_relation_win() {
    let src = client_and_endpoint(
        r#"http POST "/a"; body "A"; returns "B";"#,
        r#"f -> a "Kirim"; f -> a { op use }; f -> a { data pull "C" }; a -> db;"#,
    );
    let m = model(&src);
    let e = &m.edges;
    assert_eq!(
        (e[0].label.as_deref(), e[0].op.as_str(), e[0].data.len()),
        (Some("Kirim"), "call", 2)
    );
    assert_eq!(
        (e[1].label.as_deref(), e[1].op.as_str(), e[1].data.len()),
        (Some("POST /a"), "use", 2)
    );
    assert_eq!(e[2].data.len(), 1);
    assert_eq!(e[2].data[0].payload, ["C"]);
    // Relasi yang berawal dari endpoint tidak terpengaruh.
    assert_eq!((e[3].label.as_deref(), e[3].op.as_str()), (None, "use"));
}

#[test]
fn endpoint_without_body_or_returns_uses_op_rules() {
    let m = model(&client_and_endpoint(r#"http DELETE "/a";"#, "f -> a;"));
    let e = &m.edges[0];
    assert_eq!(e.op, "call");
    assert_eq!(e.label.as_deref(), Some("DELETE /a"));
    assert!(e.data.is_empty());
}

// ---------------------------------------------------------------------------
// Bilangan bulat (§3.9)
// ---------------------------------------------------------------------------

#[test]
fn integer_followed_by_letters_is_syntax_error() {
    assert_codes(&wrap(&ep("a", r#"http GET "/a"; status 201s;"#)), &["E001"]);
}
