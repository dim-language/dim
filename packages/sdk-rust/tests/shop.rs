//! `apps/docs/examples/shop`: model yang sama dengan yang dipakai docs, editor, dan peta.

mod common;

use std::collections::HashMap;

use common::*;
use dim::compile_with;
use dim::format::format;
use dim::load::MemLoader;
use dim::model::{CodeForm, DataFlow, Dir, Element, FlowItem, Model, Op, Protocol, TypeRef};

const FILES: &[&str] = &["dim.config", "main.dim", "shop.dim", "payment.dim", "to-be.dim"];

fn files() -> HashMap<String, String> {
    let dir = docs().join("examples/shop");
    FILES
        .iter()
        .map(|f| (f.to_string(), std::fs::read_to_string(dir.join(f)).unwrap()))
        .collect()
}

fn compile(files: &HashMap<String, String>, main: &str) -> dim::Output {
    compile_with(main, &files[main], &MemLoader::new(files.clone()))
}

fn model(main: &str) -> Model {
    ok(compile(&files(), main))
}

fn r(path: &str) -> TypeRef {
    TypeRef::Ref(path.into())
}

#[test]
fn main_model_elements_in_application_order() {
    let m = model("main.dim");
    let ids: Vec<&str> = m.elements.iter().map(Element::id).collect();
    // `payment.dim` dan `shop.dim` di-import sebelum isi `main.dim` diterapkan (SPEC §11.4).
    assert_eq!(
        &ids[..4],
        [
            "payment",
            "payment.gateway",
            "payment.gateway.charges",
            "payment.gateway.charges.chargeRequest"
        ]
    );
    assert!(ids.iter().position(|i| *i == "shop") < ids.iter().position(|i| *i == "customer"));
    for e in &m.elements {
        if let Some(p) = e.parent() {
            let pi = ids.iter().position(|i| *i == p).unwrap();
            let ei = ids.iter().position(|i| *i == e.id()).unwrap();
            assert!(pi < ei, "induk `{p}` harus sebelum `{}`", e.id());
        }
    }
    let Some(Element::Container(api)) = m.element("shop.api") else {
        panic!()
    };
    assert_eq!(api.techs, ["rust", "axum"]);
    assert_eq!(
        api.base.description.as_deref(),
        Some("The main backend.\nHandles checkout and orders.")
    );
    let Some(Element::Container(gw)) = m.element("payment.gateway") else {
        panic!()
    };
    assert!(gw.external, "container di sistem eksternal ikut eksternal");
    let Some(Element::Container(db)) = m.element("shop.db") else {
        panic!()
    };
    assert_eq!(db.base.tags, ["ops"], "tag dari `extend shop.db` di main.dim");
}

#[test]
fn endpoints_resolve_handler_path_and_types() {
    let m = model("main.dim");
    let Some(Element::Endpoint(post)) = m.element("shop.api.checkout.post") else {
        panic!()
    };
    assert_eq!(post.handler.as_deref(), Some("shop.api.checkout.route"));
    let Protocol::Http(h) = &post.protocol else { panic!() };
    assert_eq!(h.full_path, "/checkout");
    assert_eq!(h.body, Some(r("shop.api.orders.cart")));
    assert_eq!(h.returns.status, 201);
    assert_eq!(h.throws[0].ty, r("shop.api.payments.paymentError"));
    let Some(Element::Endpoint(get)) = m.element("shop.api.orders.getOrder") else {
        panic!()
    };
    let Protocol::Http(h) = &get.protocol else { panic!() };
    assert_eq!(h.params[0].id, "id");
    assert_eq!(h.params[0].ty, r("shop.api.orders.orderId"));
}

#[test]
fn code_level_types() {
    let m = model("main.dim");
    let Some(Element::Code(item)) = m.element("shop.api.orders.item") else {
        panic!()
    };
    let CodeForm::Record(rec) = &item.form else { panic!() };
    assert_eq!(rec.fields[3].ty, TypeRef::List(Box::new(r("shop.api.orders.item"))));
    let Some(Element::Code(find)) = m.element("shop.api.orders.rows.find") else {
        panic!()
    };
    let CodeForm::Method(method) = &find.form else { panic!() };
    assert!(method.is_async);
    let ret = method.returns.as_ref().unwrap();
    assert_eq!(ret.ty, TypeRef::Optional(Box::new(r("shop.api.orders.order"))));
    assert_eq!(ret.description.as_deref(), Some("Empty if the order doesn't exist"));
    let Some(Element::Code(alias)) = m.element("shop.api.orders.money") else {
        panic!()
    };
    assert!(matches!(&alias.form, CodeForm::Alias(a) if a.ty == TypeRef::Primitive(dim::model::Primitive::Decimal)));
}

#[test]
fn relations_to_endpoints_take_data_from_the_contract() {
    let m = model("main.dim");
    let post = m.relation("postCheckout").unwrap();
    assert_eq!(post.op, Op::Call);
    assert_eq!(post.techs, ["https"]);
    assert_eq!(
        post.data,
        [
            DataFlow {
                dir: Dir::Push,
                ty: r("shop.api.orders.cart"),
                derived: true
            },
            DataFlow {
                dir: Dir::Pull,
                ty: r("shop.api.orders.orderId"),
                derived: true
            },
        ]
    );
    let detail = m.relation("getDetail").unwrap();
    assert_eq!(
        detail.data[0],
        DataFlow {
            dir: Dir::Push,
            ty: r("shop.api.orders.orderId"),
            derived: true
        }
    );
    let written = m.relation("insertOrder").unwrap();
    assert_eq!(
        written.data,
        [DataFlow {
            dir: Dir::Push,
            ty: r("shop.api.orders.order"),
            derived: false
        }]
    );
    assert_eq!(
        m.relation("repoContract").unwrap().category,
        dim::model::Category::Structure
    );
    let recursion = m.relation("sumBundle").unwrap();
    assert_eq!(recursion.from, recursion.to);
}

#[test]
fn flow_numbering_with_alt() {
    let m = model("main.dim");
    let checkout = m.flow("checkout").unwrap();
    let numbers: Vec<(&str, &str)> = checkout
        .all_steps()
        .iter()
        .map(|s| (s.relation.as_str(), s.number.as_str()))
        .collect();
    assert_eq!(
        numbers,
        [
            ("clickPay", "1"),
            ("postCheckout", "2"),
            ("runCheckout", "3"),
            ("computeTotal", "4"),
            ("charge", "5"),
            ("chargeGateway", "6"),
            ("saveOrder", "7a.1"),
            ("insertOrder", "7a.2"),
            ("showDeclined", "7b.1"),
        ]
    );
    let FlowItem::Alt(alt) = &checkout.steps[6] else {
        panic!()
    };
    assert_eq!(alt.number, "7");
    assert_eq!(
        alt.branches.iter().map(|b| b.letter.as_str()).collect::<Vec<_>>(),
        ["a", "b"]
    );
}

#[test]
fn production_environment() {
    let m = model("main.dim");
    let env = m.environment("production").unwrap();
    let ids: Vec<&str> = env.elements.iter().map(|e| e.id()).collect();
    assert_eq!(
        ids,
        [
            "aws",
            "aws.cdn",
            "aws.cluster",
            "aws.cluster.webPods",
            "aws.cluster.apiPods",
            "aws.rds",
            "aws.rds.primary",
            "aws.legacy",
            "aws.legacy.reportsVm"
        ]
    );
    assert_eq!(env.relations[0].from, "aws.cdn");
    assert_eq!(env.relations[0].to, "aws.cluster.webPods");
    assert!(env.omitted.is_empty());
}

#[test]
fn to_be_amends_the_base_model() {
    let m = model("to-be.dim");
    assert!(m.element("shop.reports").is_none());
    assert!(
        m.relation("nightlyReport").is_none(),
        "relasi ke elemen yang dihapus ikut hilang"
    );
    let Some(Element::Container(api)) = m.element("shop.api") else {
        panic!()
    };
    assert_eq!(
        api.techs,
        ["rust", "axum08"],
        "`extend` di file amends menimpa properti"
    );
    let announce = m.relation("announceCheckout").unwrap();
    assert_eq!(
        announce.data,
        [DataFlow {
            dir: Dir::Push,
            ty: r("shop.api.audit.checkoutEvent"),
            derived: true
        }]
    );
    let ingest = m.relation("ingestCheckout").unwrap();
    assert_eq!(ingest.data[0].dir, Dir::Pull);
    let env = m.environment("production").unwrap();
    let ids: Vec<&str> = env.elements.iter().map(|e| e.id()).collect();
    assert!(ids.contains(&"aws.managed.analyticsDb"));
    assert!(
        !ids.contains(&"aws.legacy.reportsVm"),
        "deploy container yang dihapus ikut hilang"
    );
}

#[test]
fn spans_are_kept_apart() {
    let m = model("main.dim");
    let spans = m.spans.as_ref().unwrap();
    let api = &spans.elements["shop.api"];
    assert_eq!((api.file.as_str(), api.line), ("shop.dim", 32));
    assert!(spans.config.contains_key("tech.postgres"));
    assert!(spans.config.contains_key("style.role.database"));
    assert!(spans.environments.contains_key("production.aws.cluster"));
    let json = m.to_json(false);
    assert!(!json.contains("\"spans\""));
    assert!(!json.contains("null"), "output tidak pernah memakai null (SPEC §16.1)");
    assert!(m.to_json(true).contains("\"spans\""));
}

#[test]
fn model_round_trips_through_json() {
    for main in ["main.dim", "to-be.dim"] {
        let m = model(main);
        let back: Model = serde_json::from_str(&m.to_json(true)).unwrap();
        assert_eq!(back, m);
    }
}

#[test]
fn fixture_files_are_canonical() {
    for (name, text) in files() {
        assert_eq!(format(&text).unwrap(), text, "`{name}` belum kanonik");
    }
}

#[test]
fn tutorial_steps_compile_and_are_canonical() {
    let dir = docs().join("src/examples/model-pertama");
    let config = std::fs::read_to_string(dir.join("dim.config")).unwrap();
    for main in ["sistem.dim", "container.dim", "checkout.dim", "kode.dim"] {
        let text = std::fs::read_to_string(dir.join(main)).unwrap();
        let out = compile_with(main, &text, &MemLoader::new([("dim.config", config.as_str())]));
        assert!(out.diagnostics.is_empty(), "{main}:\n{}", out.render_diagnostics());
        assert_eq!(format(&text).unwrap(), text, "`{main}` belum kanonik");
    }
    assert_eq!(format(&config).unwrap(), config);
}
