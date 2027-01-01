//! Contoh di spesifikasi v0.6. Contoh yang utuh dibaca langsung dari `apps/docs/src/content/docs/referensi`, jadi
//! test gagal kalau contoh di docs berubah dan tidak lagi valid.

mod common;

use common::*;
use dim::format::format;
use dim::model::{CodeForm, DataFlow, Dir, Element, Op, Protocol, RateKey, StyleSelector, TypeRef};
use serde_json::json;

/// Semua blok kode ```dim di satu halaman spesifikasi.
fn blocks(page: &str) -> Vec<String> {
    localized_blocks("", page)
}

fn localized_blocks(locale: &str, page: &str) -> Vec<String> {
    let text = std::fs::read_to_string(
        docs()
            .join("src/content/docs")
            .join(locale)
            .join("referensi")
            .join(page),
    )
    .unwrap();
    let mut out = Vec::new();
    let mut cur: Option<String> = None;
    for line in text.lines() {
        match (&mut cur, line.trim_start()) {
            (None, "```dim") => cur = Some(String::new()),
            (Some(b), "```") => {
                out.push(std::mem::take(b));
                cur = None;
            }
            (Some(b), _) => {
                b.push_str(line);
                b.push('\n');
            }
            _ => {}
        }
    }
    out
}

fn r(path: &str) -> TypeRef {
    TypeRef::Ref(path.into())
}

#[test]
fn short_example_section_2() {
    let b = blocks("spesifikasi.md");
    let (config, main) = (&b[0], &b[1]);
    assert!(config.starts_with("// dim.config") && main.starts_with("// main.dim"));
    let m = ok(compile_project(config, main, &[]));

    // `placeOrder` tidak menulis label atau data; datanya dari endpoint `createOrder` (SPEC §10.8).
    let place = m.relation("placeOrder").unwrap();
    assert_eq!(
        (place.from.as_str(), place.to.as_str()),
        ("shop.web.checkout", "shop.api.orders.createOrder")
    );
    assert_eq!(place.label, None);
    assert_eq!(
        place.data,
        [
            DataFlow {
                dir: Dir::Push,
                ty: r("shop.api.orders.cart"),
                derived: true
            },
            DataFlow {
                dir: Dir::Pull,
                ty: r("shop.api.orders.order"),
                derived: true
            },
        ]
    );
    let save = m.relation("saveOrder").unwrap();
    assert_eq!(save.op, Op::Write);
    assert_eq!(
        save.data,
        [DataFlow {
            dir: Dir::Push,
            ty: r("shop.api.orders.order"),
            derived: false
        }]
    );
    let steps: Vec<_> = m
        .flow("checkout")
        .unwrap()
        .all_steps()
        .iter()
        .map(|s| (s.relation.clone(), s.number.clone()))
        .collect();
    assert_eq!(
        steps,
        [
            ("openCheckout".into(), "1".into()),
            ("placeOrder".into(), "2".into()),
            ("saveOrder".into(), "3".into())
        ]
    );

    let Some(Element::Container(db)) = m.element("shop.db") else {
        panic!()
    };
    assert_eq!(db.base.tags, ["pci"]);
    assert_eq!(m.config.techs[1].version.as_deref(), Some("2.1"));
    assert_eq!(m.config.styles[0].selector, StyleSelector::Role("database".into()));
}

#[test]
fn json_output_section_16() {
    let b = blocks("spesifikasi.md");
    let m = ok(compile_project(&b[0], &b[1], &[]));
    let v = serde_json::to_value(&m).unwrap();
    assert_eq!(v["version"], "0.6");
    let el = |id: &str| {
        v["elements"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["id"] == id)
            .unwrap()
            .clone()
    };
    assert_eq!(
        el("shop"),
        json!({ "kind": "system", "id": "shop", "name": "Online Shop" })
    );
    assert_eq!(
        el("shop.api.orders.order"),
        json!({
            "kind": "code", "id": "shop.api.orders.order", "parent": "shop.api.orders", "name": "Order",
            "description": "An order that has been created.", "form": "record",
            "fields": [
                { "id": "id", "type": { "primitive": "uuid" } },
                { "id": "total", "type": { "primitive": "decimal" }, "description": "Total after discounts" }
            ]
        })
    );
    let ep = el("shop.api.orders.createOrder");
    assert_eq!(ep["kind"], "endpoint");
    assert_eq!(ep["protocol"], "http");
    assert_eq!(ep["method"], "post");
    assert_eq!(ep["fullPath"], "/orders");
    assert_eq!(ep["body"], json!({ "ref": "shop.api.orders.cart" }));
    assert_eq!(
        ep["returns"],
        json!({ "status": 201, "type": { "ref": "shop.api.orders.order" } })
    );
    let rel = v["relations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == "saveOrder")
        .unwrap();
    assert_eq!(
        rel,
        &json!({
            "id": "saveOrder", "from": "shop.api.orders", "to": "shop.db", "op": "write", "category": "interaction",
            "label": "Save order", "data": [{ "dir": "push", "type": { "ref": "shop.api.orders.order" } }]
        })
    );
    // Daftar kosong tetap ditulis di tingkat atas (SPEC §16.1).
    assert_eq!(v["environments"], json!([]));
    assert_eq!(v["config"]["scopes"], json!([]));
}

#[test]
fn prefix_auth_and_rate_section_10_7() {
    let src = v(r#"
system shop "Shop" {
  container api "API" {
    role service;
    prefix "/v1";
    auth bearer;
    rate ip 100 per 1m;

    component accounts "Auth" {
      description "Sign-in and token refresh.";
      prefix "/auth";
      rate user 10 per 1m;

      record credentials "Credentials" { description "Email and password."; field email: string; }
      record session "Session" { description "A signed-in session."; field token: string; }
      record invalidCredentials "InvalidCredentials" { description "Wrong email or password."; field reason: string; }

      endpoint login "Sign in" {
        description "Signs in with an email and password.";
        http post "/login";
        auth none;
        rate ip 5 per 1m;
        body credentials;
        returns 200 session;
        throws 401 invalidCredentials;
      }

      endpoint refresh "Refresh" {
        description "Refreshes a session.";
        http post "/refresh/{token}";
        param token: string;
        returns 200 session;
      }
    }
  }
}
"#);
    let m = ok(compile_files(&src, &[]));
    let Some(Element::Endpoint(login)) = m.element("shop.api.accounts.login") else {
        panic!()
    };
    let Protocol::Http(h) = &login.protocol else { panic!() };
    assert_eq!(h.full_path, "/v1/auth/login");
    assert_eq!(login.auth.as_ref().unwrap().scheme, dim::model::AuthScheme::None);
    let rates: Vec<_> = login
        .rates
        .iter()
        .map(|r| (r.key, r.limit, r.per.as_str(), r.per_ms))
        .collect();
    assert_eq!(
        rates,
        [(RateKey::Ip, 5, "1m", 60_000), (RateKey::User, 10, "1m", 60_000)]
    );
    let Some(Element::Endpoint(refresh)) = m.element("shop.api.accounts.refresh") else {
        panic!()
    };
    assert_eq!(
        refresh.auth.as_ref().unwrap().scheme,
        dim::model::AuthScheme::Bearer,
        "auth diwarisi dari container"
    );
    let Protocol::Http(h) = &refresh.protocol else { panic!() };
    assert_eq!(h.full_path, "/v1/auth/refresh/{token}");
}

#[test]
fn flow_numbering_section_12_3() {
    let flow = blocks("spesifikasi/komposisi-dan-flow.md")
        .into_iter()
        .find(|b| b.starts_with("flow checkout"))
        .unwrap();
    let src = v(&format!(
        r#"
person customer "Customer";
system shop "Shop" {{
  container web "Web" {{ role app; }}
  container api "API" {{ role service; }}
  container db "DB" {{ role database; }}
}}
openCheckout: customer -> shop.web {{ op use; }}
placeOrder: shop.web -> shop.api {{ op call; }}
validateCoupon: shop.web -> shop.api {{ op call; }}
saveOrder: shop.api -> shop.db {{ op write; }}
sendReceipt: shop.api -> shop.web {{ op call; }}
writeAudit: shop.api -> shop.db {{ op write; }}
showPaymentError: shop.api -> shop.web {{ op call; }}
{flow}"#
    ));
    let m = ok(compile_files(&src, &[]));
    let steps: Vec<_> = m
        .flow("checkout")
        .unwrap()
        .all_steps()
        .iter()
        .map(|s| format!("{} {}", s.relation, s.number))
        .collect();
    // Teks di SPEC §12.3.
    assert_eq!(
        steps,
        [
            "openCheckout 1",
            "placeOrder 2",
            "validateCoupon 3a.1",
            "saveOrder 4a.1",
            "sendReceipt 4a.2a.1",
            "writeAudit 4a.2b.1",
            "showPaymentError 4b.1"
        ]
    );
}

#[test]
fn deployment_section_13() {
    let env = blocks("spesifikasi/deployment.md")
        .into_iter()
        .find(|b| b.starts_with("environment production"))
        .unwrap();
    let config = format!(
        "{CONFIG}tech aws \"AWS\";\ntech cloudfront \"CloudFront\";\ntech alb \"ALB\";\ntech kubernetes \"Kubernetes\";\n"
    );
    let src = v(&format!(
        r#"
system shop "Shop" {{
  container web "Web" {{ role app; }}
  container api "API" {{ role service; }}
  container db "DB" {{ role database; tech postgres; }}
  container reports "Reports" {{ role service; }}
}}
{env}"#
    ));
    let m = ok(compile_project(&config, &src, &[]));
    let prod = m.environment("production").unwrap();
    assert_eq!(prod.omitted, ["shop.reports"]);
    let route = prod.relations.iter().find(|r| r.id == "route").unwrap();
    assert_eq!(
        (route.from.as_str(), route.to.as_str()),
        ("jakarta.lb", "jakarta.cluster.webPods")
    );
    let deploys: Vec<_> = prod
        .elements
        .iter()
        .filter_map(|e| {
            if let dim::model::DeploymentElement::Deploy(d) = e {
                Some((d.id.as_str(), d.container.as_str(), d.replicas))
            } else {
                None
            }
        })
        .collect();
    assert_eq!(
        deploys,
        [
            ("jakarta.cluster.webPods", "shop.web", 2),
            ("jakarta.cluster.apiPods", "shop.api", 3),
            ("jakarta.rds.primary", "shop.db", 1)
        ]
    );
}

#[test]
fn types_section_8() {
    let src = v(r#"
system shop "Shop" {
  container api "API" {
    role service;
    component orders "Orders" {
      description "Orders.";
      enum stage "Stage" { description "Stage."; variant pending; variant paid "Paid in full"; }
      union result "Result" { description "Outcome."; variant ok: uuid; variant failed: string; variant none; }
      record category "Category" {
        description "A product category that can be nested.";
        field name: string;
        field children: category[];
        field parent: category?;
        field counts: map<stage, int>;
        field prices: map<uuid, decimal>;
        field maybeList: string[]?;
        field listOfMaybe: string?[];
      }
      alias categoryId "CategoryId" { description "Id."; type ::shop.api.orders.category; }
    }
  }
}
"#);
    let m = ok(compile_files(&src, &[]));
    let Some(Element::Code(cat)) = m.element("shop.api.orders.category") else {
        panic!()
    };
    let CodeForm::Record(rec) = &cat.form else { panic!() };
    let types: Vec<_> = rec
        .fields
        .iter()
        .map(|f| serde_json::to_value(&f.ty).unwrap())
        .collect();
    assert_eq!(
        types,
        [
            json!({ "primitive": "string" }),
            json!({ "list": { "ref": "shop.api.orders.category" } }),
            json!({ "optional": { "ref": "shop.api.orders.category" } }),
            json!({ "map": { "key": { "ref": "shop.api.orders.stage" }, "value": { "primitive": "int" } } }),
            json!({ "map": { "key": { "primitive": "uuid" }, "value": { "primitive": "decimal" } } }),
            json!({ "optional": { "list": { "primitive": "string" } } }),
            json!({ "list": { "optional": { "primitive": "string" } } }),
        ]
    );
    let Some(Element::Code(u)) = m.element("shop.api.orders.result") else {
        panic!()
    };
    let CodeForm::Union(un) = &u.form else { panic!() };
    assert_eq!(un.variants[2].ty, None);
}

#[test]
fn multiline_prose_section_3_7() {
    let src = v(
        "system s \"S\" {\n  description \"\"\"\n    The main backend.\n    Handles checkout and orders.\n    \"\"\";\n}\n",
    );
    let m = ok(compile_files(&src, &[]));
    assert_eq!(
        m.elements[0].base().description.as_deref(),
        Some("The main backend.\nHandles checkout and orders.")
    );
}

#[test]
fn source_root_is_inherited_section_6_7() {
    let src = v(r#"
system shop "Online Shop" {
  source { root shopRepo; path "."; }

  container api "API" {
    role service;
    source { path "services/api"; line 12; }
  }
}
"#);
    let m = ok(compile_files(&src, &[]));
    let src = m.element("shop.api").unwrap().base().source.clone().unwrap();
    assert_eq!(
        (src.root.as_str(), src.path.as_str(), src.line),
        ("shopRepo", "services/api", Some(12))
    );
}

#[test]
fn meta_is_passed_through_section_6_8() {
    let src = v(
        "system s \"S\" {\n  meta {\n    \"owner\": \"checkout\",\n    \"costCenter\": 4120,\n    \"slo\": { \"availability\": 99.9 }\n  }\n}\n",
    );
    let m = ok(compile_files(&src, &[]));
    let meta = m.elements[0].base().meta.clone().unwrap();
    assert_eq!(
        serde_json::Value::Object(meta),
        json!({ "owner": "checkout", "costCenter": 4120, "slo": { "availability": 99.9 } })
    );
}

#[test]
fn canonical_form_example_section_17_3() {
    for locale in ["", "id"] {
        let b = localized_blocks(locale, "spesifikasi/bentuk-kanonik.md");
        let (before, after) = (&b[0], &b[1]);
        assert_eq!(format(before).unwrap(), *after);
        assert_eq!(format(after).unwrap(), *after);
        let original = ok(compile_files(before, &[]));
        let formatted = ok(compile_files(after, &[]));
        assert_eq!(original.to_json(false), formatted.to_json(false));
    }
}

#[test]
fn every_dim_block_formats_idempotently() {
    // Hampir semua contoh di spesifikasi adalah potongan, jadi yang diperiksa hanya formatter: setiap blok yang bisa
    // di-parse harus stabil setelah diformat sekali.
    let pages = [
        "spesifikasi.md",
        "spesifikasi/sintaks.md",
        "spesifikasi/konfigurasi.md",
        "spesifikasi/model.md",
        "spesifikasi/level-kode.md",
        "spesifikasi/tipe.md",
        "spesifikasi/relasi.md",
        "spesifikasi/endpoint.md",
        "spesifikasi/komposisi-dan-flow.md",
        "spesifikasi/deployment.md",
        "spesifikasi/bentuk-kanonik.md",
    ];
    let mut formatted = 0;
    for page in pages {
        for b in blocks(page) {
            if let Ok(once) = format(&b) {
                assert_eq!(format(&once).unwrap(), once, "{page}:\n{b}");
                formatted += 1;
            }
        }
    }
    // Sisanya template sintaks (`<id>`), contoh ❌ yang disengaja, dan contoh §10.7 yang memakai keyword `auth`.
    assert!(formatted >= 30, "hanya {formatted} blok yang bisa diformat");
}
