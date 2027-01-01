//! Peta dari `apps/docs/examples/shop`: lifting (SPEC §14), flow bercabang per level (§12.4), layout, style (§5.6),
//! label turunan (§9.6), isi siap gambar, dan panel samping.
#![cfg(feature = "map")]

mod common;

use std::collections::{BTreeSet, HashMap, HashSet};

use dim::i18n::Lang;
use dim::load::MemLoader;
use dim::map::{
    BoxKind, Curve, LiftedItem, MapBox, MapView, MapViewModel, Tree, ZoomLayout, appearance, geometry, inspect, layout,
    project_map, text, view,
};
use dim::model::{Background, Dir, Icon, Model, Op, TypeRef};

/// Fixture shop dari docs.
fn files() -> HashMap<String, String> {
    let root = common::docs().join("examples/shop");
    std::fs::read_dir(&root)
        .unwrap()
        .filter_map(|e| {
            let path = e.ok()?.path();
            let name = path.file_name()?.to_str()?.to_string();
            let text = std::fs::read_to_string(&path).ok()?;
            Some((name, text))
        })
        .collect()
}

fn shop(main: &str) -> Model {
    let files = files();
    common::ok(dim::compile_with(main, &files[main], &MemLoader::new(files.clone())))
}

fn r(path: &str) -> TypeRef {
    TypeRef::Ref(path.into())
}

fn inside(inner: &MapBox, outer: &MapBox) -> bool {
    inner.x >= outer.x
        && inner.y >= outer.y
        && inner.x + inner.w <= outer.x + outer.w
        && inner.y + inner.h <= outer.y + outer.h
}

fn at_level(tree: &Tree, level: u8, flow: Option<&str>) -> MapView {
    MapView {
        expanded: tree.expanded_for_level(level).into_iter().collect(),
        flow: flow.map(str::to_string),
        pinned: None,
    }
}

/// Nomor langkah di hasil lifting, termasuk cabang, dengan nomor asal yang digabung.
fn numbers(items: &[LiftedItem]) -> Vec<(String, Vec<String>)> {
    dim::map::tree::lifted_steps(items)
        .into_iter()
        .map(|s| (s.number.clone(), s.parts.iter().map(|p| p.number.clone()).collect()))
        .collect()
}

fn pairs(v: &[(&str, &[&str])]) -> Vec<(String, Vec<String>)> {
    v.iter()
        .map(|(n, parts)| (n.to_string(), parts.iter().map(|p| p.to_string()).collect()))
        .collect()
}

#[test]
fn level_one_shows_only_top_level_places() {
    let model = shop("main.dim");
    let tree = Tree::new(&model);
    let expanded = tree.expanded_for_level(1);
    assert!(expanded.is_empty());
    let lay = layout(&tree, &expanded);
    assert_eq!(lay.boxes.len(), tree.children(None).len());
    assert!(lay.boxes.iter().all(|b| !b.region && !b.card && b.depth == 0));
    // Orang di kiri, sistem eksternal di kanan.
    let ids: Vec<&str> = lay.boxes.iter().map(|b| b.id.as_str()).collect();
    assert_eq!(ids, ["customer", "shop", "payment"]);
    assert!(lay.boxes.windows(2).all(|w| w[0].x + w[0].w < w[1].x));
}

#[test]
fn every_level_keeps_children_and_card_rows_inside() {
    let model = shop("main.dim");
    let tree = Tree::new(&model);
    for level in 1..=4 {
        let expanded = tree.expanded_for_level(level);
        assert_eq!(tree.level_of(&expanded), Some(level));
        let lay = layout(&tree, &expanded);
        for b in &lay.boxes {
            assert!(b.x >= 0.0 && b.y >= 0.0 && b.x + b.w <= lay.width && b.y + b.h <= lay.height);
            let parent = b
                .member
                .as_deref()
                .or_else(|| tree.node(&b.id).and_then(|n| n.parent()));
            if let Some(parent) = parent {
                let p = lay.boxes.iter().find(|x| x.id == parent).expect("induk ikut digambar");
                assert!(p.region || p.card);
                assert!(inside(b, p), "{} di luar {}", b.id, p.id);
            }
        }
    }
    // Record dibuka jadi kartu dengan baris field; class: field dulu, lalu method dengan garis pemisah.
    let lay = layout(&tree, &tree.expanded_for_level(4));
    let rows = |card: &str| {
        lay.boxes
            .iter()
            .filter(|b| b.member.as_deref() == Some(card))
            .map(|b| (b.id.as_str(), b.field.is_some(), b.divider))
            .collect::<Vec<_>>()
    };
    assert!(lay.boxes.iter().any(|b| b.id == "shop.api.orders.order" && b.card));
    assert_eq!(
        rows("shop.api.orders.order"),
        [
            ("shop.api.orders.order#id", true, false),
            ("shop.api.orders.order#items", true, false),
            ("shop.api.orders.order#total", true, false),
        ]
    );
    assert_eq!(
        rows("shop.api.payments.client"),
        [
            ("shop.api.payments.client#baseUrl", true, false),
            ("shop.api.payments.client.charge", false, true),
        ]
    );
}

#[test]
fn relations_lift_and_aggregate_per_directed_pair() {
    let model = shop("main.dim");
    let tree = Tree::new(&model);

    let top = tree.lift_edges(&HashSet::new());
    let ends: Vec<(&str, &str)> = top.iter().map(|e| (e.from.as_str(), e.to.as_str())).collect();
    assert_eq!(ends, [("customer", "shop"), ("shop", "payment")]);

    let z2 = tree.lift_edges(&tree.expanded_for_level(2));
    let db = z2.iter().find(|e| e.from == "shop.api" && e.to == "shop.db").unwrap();
    assert_eq!(db.sources, ["insertOrder", "selectOrder", "recordRefund"]);
    assert_eq!(db.ops, [Op::Write, Op::Read]);
    assert!(!db.structural);
    let data: Vec<(Dir, &[TypeRef])> = db.data.iter().map(|d| (d.dir, d.types.as_slice())).collect();
    assert_eq!(
        data,
        [
            (
                Dir::Push,
                &[r("shop.api.orders.order"), r("shop.api.orders.refundId")][..]
            ),
            (Dir::Pull, &[r("shop.api.orders.order")][..]),
        ]
    );
    assert_eq!(db.label, None, "panah gabungan tidak memakai label satu relasi");
    let reports = z2.iter().find(|e| e.from == "shop.reports").unwrap();
    assert_eq!(reports.label.as_deref(), Some("SELECT orders"));

    // Panah struktural saja digambar putus-putus; rekursi tampil sebagai loop hanya kalau elemennya terlihat.
    let z4 = tree.lift_edges(&tree.expanded_for_level(4));
    assert!(z4.iter().any(|e| e.sources == ["repoContract"] && e.structural));
    let total = "shop.api.checkout.service.total";
    assert!(z4.iter().any(|e| e.from == total && e.to == total));
    assert!(!z2.iter().any(|e| e.from == e.to));
}

#[test]
fn checkout_is_lifted_per_level_with_its_branches() {
    let model = shop("main.dim");
    let tree = Tree::new(&model);
    let zoom = ZoomLayout::new(&tree);
    let flow = |level: u8| {
        let open = tree.expanded_for_level(level);
        project_map(&tree, zoom.project(&tree, &open), &open, Some("checkout"))
    };

    // Z1: seluruh `alt` hilang karena semua langkahnya di dalam `shop`.
    let z1 = flow(1);
    assert_eq!(numbers(&z1.flow), pairs(&[("1", &["1"]), ("2", &["6"])]));
    assert_eq!(z1.hidden_steps, 7);

    // Z2: cabang `declined` kosong, tapi `alt` tetap tampil dengan satu cabang yang tersisa.
    let z2 = flow(2);
    assert_eq!(
        numbers(&z2.flow),
        pairs(&[("1", &["1"]), ("2", &["2"]), ("3", &["6"]), ("4a.1", &["7a.2"])])
    );
    let LiftedItem::Alt(alt) = &z2.flow[3] else {
        panic!("{:?}", z2.flow[3])
    };
    assert_eq!(alt.branches.len(), 1);
    assert_eq!(
        (alt.branches[0].id.as_str(), alt.branches[0].letter.as_str()),
        ("paid", "a")
    );
    assert_eq!(z2.hidden_steps, 5);

    let z3 = flow(3);
    assert_eq!(z3.hidden_steps, 3);
    assert_eq!(
        z3.badges.iter().map(|b| b.text.as_str()).collect::<Vec<_>>(),
        ["1", "2", "3", "4", "5a.1", "5a.2"]
    );

    // Z4: semua langkah tampil dengan nomor model lengkap.
    let z4 = flow(4);
    assert_eq!(z4.hidden_steps, 0);
    let all: Vec<(String, Vec<String>)> = model.flows[0]
        .all_steps()
        .iter()
        .map(|s| (s.number.clone(), vec![s.number.clone()]))
        .collect();
    assert_eq!(numbers(&z4.flow), all);

    // Posisi kotak tidak bergantung pada level.
    let shop_box = |boxes: &[MapBox]| boxes.iter().find(|b| b.id == "shop").cloned().unwrap();
    assert_eq!(shop_box(&z2.layout.boxes), shop_box(&z4.layout.boxes));
}

#[test]
fn steps_merge_only_inside_one_sequence() {
    let main = common::v(
        r#"person user "User";
system app "App" {
  container web "Web" { role app; }
  container api "API" { role service; }
  a: web -> api { op call; }
  b: web -> api { op call; }
  c: web -> api { op call; }
}
open: user -> app.web { op use; }
flow f "F" {
  step a;
  step b;
  opt retry "Retry" { step c; }
  step a;
  par {
    lane x "X" { step open; }
    lane y "Y" { step b; }
  }
}
"#,
    );
    let model = common::ok(common::compile_files(&main, &[]));
    let tree = Tree::new(&model);
    let open = HashSet::from(["app".to_string()]);
    let lifted = tree.lift_edges(&open);
    let items = tree.lift_flow(&model.flows[0], &lifted);
    // `a` dan `b` jatuh ke panah yang sama dan berurutan: digabung. Blok `opt` memutus urutan.
    assert_eq!(
        numbers(&items),
        pairs(&[
            ("1", &["1", "2"]),
            ("2a.1", &["3a.1"]),
            ("3", &["4"]),
            ("4a.1", &["5a.1"]),
            ("4b.1", &["5b.1"]),
        ])
    );
    // Tertutup: semua relasi `web -> api` internal; hanya `open` yang tersisa, tetap di dalam `par`.
    let closed = tree.lift_edges(&HashSet::new());
    let items = tree.lift_flow(&model.flows[0], &closed);
    assert_eq!(numbers(&items), pairs(&[("1a.1", &["5a.1"])]));
    assert!(matches!(&items[0], LiftedItem::Par(b) if b.branches.len() == 1));
}

#[test]
fn styles_follow_kind_then_role_then_the_last_declared_tag() {
    let model = shop("main.dim");
    let tree = Tree::new(&model);
    let look = |id: &str| appearance(&model, tree.node(id).unwrap());
    assert_eq!(look("shop.web").icon, Some(Icon::Browser));
    assert_eq!(look("shop.web").background, Background::Blue);
    // `shop.db` diberi tag `ops` di main.dim: latar dari tag menimpa role, ikon tetap dari role.
    assert_eq!(look("shop.db").icon, Some(Icon::Database));
    assert_eq!(look("shop.db").background, Background::Info);
    assert_eq!(look("customer").icon, None);
    assert_eq!(look("customer").background, Background::Neutral);

    let config = format!(
        "{}{}",
        common::CONFIG,
        r#"tag core "Core";
style kind container { icon gear; background teal; }
style role service { icon server; }
style tag core { background danger; }
style tag pci { background warning; }
"#
    );
    let main = common::v(
        r#"system s "S" {
  container a "A" { role service; tags pci core; }
  container b "B" { role database; }
}
"#,
    );
    let model = common::ok(common::compile_project(&config, &main, &[]));
    let tree = Tree::new(&model);
    let look = |id: &str| appearance(&model, tree.node(id).unwrap());
    // `core` dideklarasikan setelah `pci`, jadi latarnya yang menang walau ditulis belakangan di style.
    assert_eq!(
        (look("s.a").icon, look("s.a").background),
        (Some(Icon::Server), Background::Danger)
    );
    assert_eq!(
        (look("s.b").icon, look("s.b").background),
        (Some(Icon::Gear), Background::Teal)
    );
}

#[test]
fn derived_labels_follow_the_relation_and_the_language() {
    let model = shop("main.dim");
    let tree = Tree::new(&model);
    let label = |id: &str, lang| text::relation_label(&tree, tree.relation(id).unwrap(), lang);
    assert_eq!(label("postCheckout", Lang::En).as_deref(), Some("POST /checkout"));
    assert_eq!(label("getDetail", Lang::Id).as_deref(), Some("GET /orders/{id}"));
    assert_eq!(
        label("insertOrder", Lang::En).as_deref(),
        Some("INSERT orders"),
        "label tertulis menang"
    );
    assert_eq!(label("repoContract", Lang::En).as_deref(), Some("implements"));
    assert_eq!(label("repoContract", Lang::Id).as_deref(), Some("mengimplementasi"));
    assert_eq!(label("clickPay", Lang::En).as_deref(), Some("Click pay"));
    assert_eq!(label("openDetail", Lang::En).as_deref(), Some("Open order details"));

    let main = common::v(
        r#"system s "S" {
  container api "API" {
    role service;
    component c "C" { description "C."; record order "Order" { description "O."; field id: uuid; } }
  }
  container db "DB" { role database; }
  save: api -> db { op write; data push api.c.order; }
  ping: api -> db { op read; }
}
"#,
    );
    let model = common::ok(common::compile_files(&main, &[]));
    let tree = Tree::new(&model);
    let label = |id: &str, lang| text::relation_label(&tree, tree.relation(id).unwrap(), lang);
    assert_eq!(label("save", Lang::En).as_deref(), Some("write Order"));
    assert_eq!(label("save", Lang::Id).as_deref(), Some("tulis Order"));
    assert_eq!(label("ping", Lang::En), None);
}

#[test]
fn zoom_keeps_open_elements_at_a_slightly_lower_scale() {
    let model = shop("main.dim");
    let tree = Tree::new(&model);
    let zoom = ZoomLayout::new(&tree);
    let scale = zoom.opening_scale("shop");
    let closed = HashSet::new();
    let open = zoom.expanded(&tree, scale, &closed);
    assert!(open.contains("shop"));
    assert!(zoom.expanded(&tree, scale * 0.95, &open).contains("shop"));
    assert!(!zoom.expanded(&tree, scale * 0.95, &closed).contains("shop"));
    assert!(!zoom.expanded(&tree, scale * 0.8, &open).contains("shop"));
    // Record yang hanya punya field juga terbuka saat cukup besar, dan baris field-nya ikut tampil.
    let order = "shop.api.orders.order";
    let big = zoom.reveal_scale(&tree, order).max(zoom.opening_scale(order)) * 1.01;
    let open = zoom.expanded(&tree, big, &HashSet::new());
    assert!(open.contains(order));
    let projected = zoom.project(&tree, &open);
    assert!(projected.boxes.iter().any(|b| b.id == format!("{order}#total")));
}

#[test]
fn amended_model_lays_out_too() {
    let model = shop("to-be.dim");
    let tree = Tree::new(&model);
    let lay = layout(&tree, &tree.expanded_for_level(2));
    assert!(lay.boxes.iter().any(|b| b.region));
    assert!(lay.width > 0.0 && lay.height > 0.0);
}

fn place(id: &str, x: f32, y: f32) -> MapBox {
    MapBox {
        id: id.into(),
        x,
        y,
        w: 100.0,
        h: 50.0,
        region: false,
        depth: 0,
        card: false,
        member: None,
        field: None,
        divider: false,
    }
}

#[test]
fn arrows_run_straight_bend_around_boxes_and_loop() {
    let a = place("a", 0.0, 0.0);
    let b = place("b", 300.0, 0.0);
    let wall = place("wall", 150.0, 0.0);

    let straight = geometry(&a, &b, &[&a, &b]);
    let Curve::Line(p, q) = straight.curve else {
        panic!("harus lurus: {straight:?}")
    };
    assert_eq!((p.x, p.y, q.x, q.y), (100.0, 25.0, 300.0, 25.0));
    assert_eq!(straight.curve.end_direction(), (1.0, 0.0));

    let bent = geometry(&a, &b, &[&a, &b, &wall]);
    let Curve::Elbow(p, u, v, q) = bent.curve else {
        panic!("expected orthogonal bypass: {bent:?}")
    };
    assert_eq!((p.x, u.y, v.x), (u.x, v.y, q.x));
    assert!(u.y > wall.y + wall.h);
    assert_eq!(bent.curve.end_direction(), (0., -1.));
    assert_eq!(bent.mid.y, u.y);

    let looped = geometry(&a, &a, &[&a]);
    assert!(matches!(looped.curve, Curve::Elbow(..)));
    assert_eq!(looped.curve.start().x, a.x + a.w);
    assert_eq!(looped.curve.end_direction(), (-1., 0.));
}

#[test]
fn card_rows_connect_from_the_side_and_avoid_solid_cards() {
    let mut a = place("a", 0., 0.);
    let mut b = place("b", 300., 100.);
    a.member = Some("first".into());
    b.member = Some("second".into());
    let mut card = place("card", 150., 0.);
    card.card = true;
    card.h = 150.;
    let route = geometry(&a, &b, &[&card]);
    let Curve::Detour(p, u, v, w, z, q) = route.curve else {
        panic!("expected side ports and a bypass: {route:?}")
    };
    assert_eq!((p.y, u.x, v.y, w.x, z.y), (u.y, v.x, w.y, z.x, q.y));
    assert!(v.y < card.y || v.y > card.y + card.h);
    assert_eq!(route.curve.end_direction(), (1., 0.));
}

#[test]
fn view_carries_text_styles_branches_and_paint_order() {
    let model = shop("main.dim");
    let tree = Tree::new(&model);
    let zoom = ZoomLayout::new(&tree);
    let s = view(&tree, &zoom, &at_level(&tree, 4, Some("checkout")), Lang::Id);

    // Wilayah dan kartu digambar sebelum tempat dan baris kartu.
    let under = |b: &dim::map::view::ViewBox| matches!(b.scene.kind, BoxKind::Region | BoxKind::Card);
    let first_top = s.boxes.iter().position(|b| !under(b)).unwrap();
    assert!(s.boxes[first_top..].iter().all(|b| !under(b)));

    let text_of = |id: &str| {
        &s.boxes
            .iter()
            .find(|b| b.scene.rect.id == id)
            .unwrap_or_else(|| panic!("{id}"))
            .scene
    };
    assert_eq!(
        text_of("shop.api.payments.client.charge").text,
        "charge(order: OrderId, amount: Money): ChargeId"
    );
    assert_eq!(text_of("shop.api.orders.item#bundle").text, "bundle: Item[]");
    assert_eq!(text_of("shop.api.checkout.service.total").visibility, Some("−"));
    assert_eq!(
        text_of("shop.api.checkout.post").detail.as_deref(),
        Some("POST /checkout")
    );
    assert_eq!(
        text_of("shop.api.orders.detail").detail.as_deref(),
        Some("(id: OrderId) → Order?")
    );
    assert_eq!(text_of("shop.db").detail.as_deref(), Some("PostgreSQL"));
    assert_eq!(text_of("shop.db").appearance.background, Background::Info);
    assert!(text_of("payment").external && text_of("payment.gateway").external);
    assert_eq!(text_of("payment").kind_label, "Sistem eksternal");

    assert!(s.edges.iter().all(|e| e.path.is_some()));
    assert!(s.routes.iter().all(|r| !r.meta.is_empty()));
    let detail = s.flow.as_ref().expect("flow dipilih");
    assert_eq!(detail.hidden, None);
    let rows: Vec<(&str, usize, Option<usize>)> = detail
        .steps
        .iter()
        .map(|st| (st.number.as_str(), st.depth, st.route))
        .collect();
    assert_eq!(rows.len(), 11);
    assert_eq!(rows[6].0, "7a");
    assert_eq!(rows[6].2, None);
    assert_eq!(detail.steps[6].meta, "pilihan · Payment succeeded");
    assert_eq!((rows[7].0, rows[7].1), ("7a.1", 1));
    assert_eq!(detail.steps[0].meta, "Click pay");
    assert_eq!(
        detail.steps[1].meta, "POST /checkout",
        "label turunan untuk step tanpa catatan"
    );
    for st in detail.steps.iter().filter_map(|st| st.route) {
        assert!(s.edges[st].in_flow && s.edges[st].hot);
    }
    let numbered: usize = s.badges.iter().map(|b| b.text.split(',').count()).sum();
    assert_eq!(numbered, 9);
    assert_eq!(s.flows.iter().filter(|f| f.selected).count(), 1);
    assert_eq!(s.flows[0].steps, "9 langkah");

    // Di Z2 langkah asal ditulis kalau nomornya berubah.
    let z2 = view(&tree, &zoom, &at_level(&tree, 2, Some("checkout")), Lang::En);
    let detail = z2.flow.as_ref().unwrap();
    let paid = detail.steps.iter().find(|st| st.number == "4a.1").unwrap();
    assert_eq!(paid.meta, "Original step 7a.2 · INSERT orders");
    assert_eq!(
        detail.hidden.as_deref(),
        Some("5 steps are hidden because their relations are inside individual elements at this level.")
    );
    let db = z2
        .routes
        .iter()
        .find(|r| r.from == "API" && r.to == "Postgres")
        .unwrap();
    assert_eq!(
        db.meta,
        "write, read · send Order, RefundId · receive Order · 3 relations"
    );

    // Tanpa flow: tidak ada nomor langkah, tidak ada panah yang disorot.
    let plain = view(&tree, &zoom, &MapView::default(), Lang::Id);
    assert!(plain.badges.is_empty() && plain.flow.is_none() && plain.edges.iter().all(|e| !e.in_flow && !e.hot));
    assert!(
        plain
            .boxes
            .iter()
            .any(|b| b.scene.kind == BoxKind::Place { opens: true })
    );
    let at = |m: &MapViewModel| {
        let r = &m.boxes.iter().find(|b| b.scene.rect.id == "shop").unwrap().scene.rect;
        (r.x, r.y, r.w, r.h)
    };
    assert_eq!(at(&plain), at(&s), "posisi kotak tidak bergantung pada level");
}

#[test]
fn view_state_follows_flow_pin_zoom_and_new_models() {
    let model = shop("main.dim");
    let tree = Tree::new(&model);
    let zoom = ZoomLayout::new(&tree);
    let mut state = MapView::default();

    assert!(state.at_zoom(&zoom, &tree, 0.5));
    assert!(
        !state.at_zoom(&zoom, &tree, 0.5),
        "zoom yang sama tidak mengubah apa pun"
    );

    state.select_flow("checkout");
    state.pin(1);
    assert_eq!((state.flow.as_deref(), state.pinned), (Some("checkout"), Some(1)));
    let m = view(&tree, &zoom, &state, Lang::Id);
    assert_eq!(m.edges.iter().filter(|e| e.hot).count(), 1);
    assert!(m.edges[1].hot);
    state.pin(1);
    assert_eq!(state.pinned, None);

    state.pin(0);
    assert!(state.at_zoom(&zoom, &tree, 2.0));
    assert_eq!(state.pinned, None, "zoom yang membuka elemen melepas panah");
    state.select_flow("checkout");
    assert_eq!(state.flow, None);

    // Model baru: elemen yang hilang dan alur yang hilang dilepas.
    state.expanded.insert("shop".into());
    state.expanded.insert("hilang".into());
    state.flow = Some("hilang".into());
    state.pinned = Some(3);
    let small = common::ok(common::compile_files(
        &common::v(
            "system shop \"Shop\" { container api \"API\" { role service; } }\nperson a \"A\";\nuse: a -> shop { op use; }\n",
        ),
        &[],
    ));
    state.carry(&Tree::new(&small));
    assert_eq!(state.expanded, BTreeSet::from(["shop".to_string()]));
    assert_eq!((state.flow.clone(), state.pinned), (None, None));
}

#[test]
fn map_text_reads_naturally_in_both_languages() {
    assert_eq!(text::kind_name("system", true, Lang::Id), "Sistem eksternal");
    assert_eq!(text::kind_name("system", true, Lang::En), "External System");
    assert_eq!(text::kind_name("class", false, Lang::En), "class");
    assert_eq!(text::steps(1, Lang::En), "1 step");
    assert_eq!(text::merged_steps("2", "4", Lang::Id), "Langkah 2–4 digabung");
    assert_eq!(text::merged_steps("2", "4", Lang::En), "Steps 2–4 merged");
    assert_eq!(text::step_range("2", "2", Lang::Id), "langkah 2");
    assert_eq!(
        text::branch_title("par", "Kirim struk", Lang::En),
        "parallel · Kirim struk"
    );

    let model = shop("main.dim");
    let tree = Tree::new(&model);
    assert_eq!(
        text::child_summary(&tree, "shop.api.orders", Lang::En),
        "2 endpoints, 12 code elements"
    );
    assert_eq!(text::child_summary(&tree, "shop.api.orders.order", Lang::Id), "3 field");
    let m = view(&tree, &ZoomLayout::new(&tree), &MapView::default(), Lang::En);
    assert!(m.boxes.iter().any(|b| b.label == "Zoom to Online Shop"));
    assert_eq!(m.flow, None);
}

#[test]
fn the_tree_opens_systems_and_containers_first() {
    let model = shop("main.dim");
    let tree = Tree::new(&model);
    let rows = inspect::outline(&tree, &HashSet::new(), "");
    let names: Vec<(&str, usize)> = rows.iter().map(|r| (r.name.as_str(), r.depth)).collect();
    assert!(names.contains(&("Customer", 0)));
    assert!(names.contains(&("API", 1)));
    let checkout = rows
        .iter()
        .find(|r| r.id == "shop.api.checkout")
        .expect("component row");
    assert!(checkout.branch && !checkout.open);
    assert_eq!(checkout.kind, "component");
    assert!(!rows.iter().any(|r| r.id.starts_with("shop.api.checkout.")));
    let web = rows.iter().find(|r| r.id == "shop.web").unwrap();
    assert_eq!(web.appearance.icon, Some(Icon::Browser));
    assert!(rows.iter().find(|r| r.id == "payment").unwrap().external);

    let opened = inspect::outline(&tree, &HashSet::from(["shop.api.checkout".to_string()]), "");
    assert!(opened.iter().any(|r| r.id.starts_with("shop.api.checkout.")));
    let closed = inspect::outline(&tree, &HashSet::from(["shop".to_string()]), "");
    assert!(!closed.iter().any(|r| r.id.starts_with("shop.")));

    let found = inspect::outline(&tree, &HashSet::new(), "postgres");
    let ids: Vec<&str> = found.iter().map(|r| r.id.as_str()).collect();
    assert_eq!(ids, ["shop", "shop.db"]);
    assert!(inspect::outline(&tree, &HashSet::new(), "tidak ada").is_empty());
}

#[test]
fn an_element_lists_what_crosses_its_edge() {
    let model = shop("main.dim");
    let tree = Tree::new(&model);
    let api = inspect::element(&tree, "shop.api", Lang::Id).expect("api");
    assert_eq!(api.name, "API");
    assert_eq!(api.node, "container");
    assert_eq!(api.tech, "Rust, axum");
    assert_eq!(
        api.trail.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(),
        ["Online Shop"]
    );
    assert_eq!(api.place.as_ref().unwrap().file, "shop.dim");
    assert!(api.children.iter().any(|c| c.id == "shop.api.checkout"));
    assert!(api.links.iter().any(|l| l.incoming && l.id == "shop.web"));
    assert!(api.links.iter().any(|l| !l.incoming && l.id == "shop.db"));
    assert!(api.links.iter().any(|l| !l.incoming && l.id == "payment.gateway"));
    assert!(api.links.iter().all(|l| !l.id.starts_with("shop.api")));
    let checkout = api.flows.iter().find(|f| f.id == "checkout").expect("flow");
    assert_eq!(checkout.steps, "langkah 2–7a.2");

    let find = inspect::element(&tree, "shop.api.orders.rows.find", Lang::En).unwrap();
    assert_eq!(find.tech, "(id: OrderId) → Order?");
    assert_eq!(
        find.types.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(),
        ["shop.api.orders.orderId", "shop.api.orders.order"]
    );
    let post = inspect::element(&tree, "shop.api.checkout.post", Lang::En).unwrap();
    assert_eq!(post.tech, "POST /checkout");
    assert!(post.types.iter().any(|c| c.name == "Cart"));
}

#[test]
fn a_flow_lists_its_steps_and_an_arrow_its_relations() {
    let model = shop("main.dim");
    let tree = Tree::new(&model);
    let f = inspect::flow(&tree, "checkout", Lang::Id).expect("flow");
    assert_eq!(f.steps.len(), 11);
    assert_eq!(f.steps[0].label, "Click pay");
    assert_eq!(f.steps[0].route, "Customer → CheckoutButton.onClick()");
    assert_eq!(f.steps[1].label, "POST /checkout");
    assert_eq!(f.steps[4].label, "Charge first");
    assert_eq!((f.steps[6].number.as_str(), f.steps[6].route.as_str()), ("7a", ""));
    assert_eq!((f.steps[9].number.as_str(), f.steps[9].depth), ("7b", 0));
    assert_eq!(f.place.as_ref().unwrap().file, "main.dim");

    let r = inspect::relations(&tree, &["chargeGateway", "nope"], Lang::En);
    assert_eq!(r.len(), 1);
    assert_eq!(r[0].label, "POST /charges");
    assert_eq!(r[0].tech, "HTTPS");
    assert_eq!(r[0].op, "call");
    assert_eq!(r[0].place.as_ref().unwrap().file, "main.dim");
    assert!(
        r[0].types
            .iter()
            .any(|t| t.id == "payment.gateway.charges.chargeRequest")
    );
}

#[test]
fn route_focus_includes_enclosing_groups_and_excludes_partial_names() {
    let ids = dim::map::focus_ids("shop.api.place", "payments.gateway");
    for id in ["shop", "shop.api", "shop.api.place", "payments", "payments.gateway"] {
        assert!(ids.iter().any(|s| s == id));
    }
    assert!(!ids.iter().any(|s| s == "shop.ap" || s.is_empty()));
}

#[test]
fn interactive_route_targets_fit_between_stationary_cards() {
    let model = shop("main.dim");
    let tree = Tree::new(&model);
    let scale = 0.45;
    let camera = ZoomLayout::with_label_targets(&tree, scale);
    let open = camera.expanded(&tree, scale, &HashSet::new());
    let projection = dim::map::project_map_at_zoom(&tree, camera.project(&tree, &open), &open, None, scale);
    let from = "shop.api.checkout";
    let to = "shop.api.payments";
    let route = projection
        .routes
        .iter()
        .find(|r| r.edge.from == from && r.edge.to == to)
        .unwrap();
    let anchor = route.geometry.unwrap().mid;
    let left = camera.box_of(from).unwrap();
    let right = camera.box_of(to).unwrap();
    assert!((anchor.x - left.x - left.w) * scale >= 12.);
    assert!((right.x - anchor.x) * scale >= 12.);
    let closer = camera.expanded(&tree, 1.5, &open);
    for b in camera.project(&tree, &closer).boxes {
        let full = camera.box_of(&b.id).unwrap();
        assert_eq!((b.x, b.y), (full.x, full.y));
    }
}

#[test]
fn shop_labels_clear_cards_from_overview_to_source_zoom() {
    let model = shop("main.dim");
    let tree = Tree::new(&model);
    let camera = ZoomLayout::with_label_targets(&tree, 0.45);
    for z in [0.185, 0.217, 0.241, 0.263, 0.288, 0.36, 0.45, 0.703125, 1.01, 1.37329] {
        let open = camera.expanded(&tree, z, &HashSet::new());
        let projection = dim::map::project_map_at_zoom(&tree, camera.project(&tree, &open), &open, None, z);
        for r in projection.routes {
            let e = &r.edge;
            let p = r.geometry.unwrap().mid;
            let n = e.sources.len();
            let w = if n > 1 {
                if z < 1. { 24. } else { 74. }
            } else if let Some(l) = text::route_label(&tree, e, Lang::En) {
                (l.len() as f32 * 6. + if z < 1. { 4. } else { 16. }).max(24.)
            } else {
                continue;
            };
            for b in &projection.layout.boxes {
                if b.member.is_some() {
                    continue;
                }
                let h = if b.region { 24. } else { (b.h * z).max(20.) };
                let dx = ((p.x * z + w / 2.).min((b.x + b.w) * z) - (p.x * z - w / 2.).max(b.x * z)).max(0.);
                let dy = ((p.y * z + 12.).min(b.y * z + h) - (p.y * z - 12.).max(b.y * z)).max(0.);
                assert!(dx < 2. || dy < 2., "zoom {z}: {} > {} overlaps {}", e.from, e.to, b.id);
            }
        }
    }
}
