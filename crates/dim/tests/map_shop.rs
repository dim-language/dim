//! Peta dari `docs/examples/shop`, model yang sama dengan yang dipakai docs dan editor web.
#![cfg(feature = "map")]

use std::collections::HashSet;
use std::path::Path;

use dim::i18n::Lang;
use dim::map::{BoxKind, Curve, MapBox, MapView, Tree, ZoomLayout, geometry, layout, project_map, view};
use dim::model::{Dir, Model};

fn shop(file: &str) -> Model {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples/shop");
    let text = std::fs::read_to_string(root.join(file)).expect("contoh terbaca");
    let out = dim::compile_with(file, &text, &dim::load::FsLoader { root });
    assert!(!out.has_errors(), "{}", out.render_diagnostics());
    out.model.expect("model valid")
}

fn inside(inner: &MapBox, outer: &MapBox) -> bool {
    inner.x >= outer.x
        && inner.y >= outer.y
        && inner.x + inner.w <= outer.x + outer.w
        && inner.y + inner.h <= outer.y + outer.h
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
    let kinds: Vec<u8> = lay
        .boxes
        .iter()
        .map(|b| {
            let n = tree.node(&b.id).unwrap();
            if n.kind == "person" {
                0
            } else if n.external {
                2
            } else {
                1
            }
        })
        .collect();
    assert!(kinds.is_sorted(), "{kinds:?}");
    assert!(lay.boxes.windows(2).all(|w| w[0].x + w[0].w < w[1].x));
}

#[test]
fn every_level_keeps_children_inside_their_region() {
    let model = shop("main.dim");
    let tree = Tree::new(&model);
    for level in 1..=4 {
        let expanded = tree.expanded_for_level(level);
        assert_eq!(tree.level_of(&expanded), Some(level));
        let lay = layout(&tree, &expanded);
        for b in &lay.boxes {
            assert!(b.x >= 0.0 && b.y >= 0.0 && b.x + b.w <= lay.width && b.y + b.h <= lay.height);
            let parent = b.member.as_deref().or(tree.node(&b.id).unwrap().parent.as_deref());
            if let Some(parent) = parent {
                let p = lay.boxes.iter().find(|x| x.id == parent).expect("induk ikut digambar");
                assert!(p.region || p.card);
                assert!(inside(b, p), "{} di luar {}", b.id, p.id);
            }
        }
    }
}

#[test]
fn edges_lift_to_visible_ancestors() {
    let model = shop("main.dim");
    let tree = Tree::new(&model);
    let closed = HashSet::new();
    let lifted = tree.lift_edges(&closed);
    let top: HashSet<&str> = tree.children(None).iter().copied().collect();
    assert!(!lifted.is_empty());
    for e in &lifted {
        assert!(top.contains(e.from.as_str()) && top.contains(e.to.as_str()));
        assert_ne!(e.from, e.to);
        assert!(!e.sources.is_empty());
    }
    // Aggregasi: satu panah per pasangan berarah.
    let pairs: HashSet<(&str, &str)> = lifted.iter().map(|e| (e.from.as_str(), e.to.as_str())).collect();
    assert_eq!(pairs.len(), lifted.len());
    // Elemen terdalam terlihat sebagai leluhur top-level-nya.
    let deep = model.nodes.iter().find(|n| n.kind == "code").expect("ada elemen kode");
    let seen = tree.visible(&closed, &deep.id);
    assert!(top.contains(seen) && deep.id.starts_with(seen));
}

#[test]
fn flow_steps_merge_and_hide_when_lifted() {
    let model = shop("main.dim");
    let tree = Tree::new(&model);
    let flow = model.flows.first().expect("contoh punya flow");
    let closed = HashSet::new();
    let lifted = tree.lift_edges(&closed);
    let steps = tree.lift_flow(flow, &lifted);
    let shown: usize = steps.iter().map(|s| s.steps.len()).sum();
    assert!(shown <= flow.steps.len());
    assert!(
        steps.windows(2).all(|w| w[0].route != w[1].route),
        "step berurutan di panah sama digabung"
    );
    for s in &steps {
        assert!(
            s.steps
                .iter()
                .all(|&n| lifted[s.route].sources.contains(&flow.steps[n - 1].edge))
        );
    }
    // Di level kode tidak ada yang tersembunyi: tiap step punya panahnya sendiri.
    let all = tree.expanded_for_level(4);
    let full = tree.lift_flow(flow, &tree.lift_edges(&all));
    assert_eq!(full.iter().map(|s| s.steps.len()).sum::<usize>(), flow.steps.len());
}

#[test]
fn indexed_flow_keeps_labels_and_step_numbers() {
    let model = shop("main.dim");
    let tree = Tree::new(&model);
    let mut flow = model.flows[0].clone();
    let mut step = flow
        .steps
        .iter()
        .find(|step| step.edge == "insert_order")
        .unwrap()
        .clone();
    step.label = None;
    flow.steps = vec![step; 10];
    flow.steps[4].label = Some("Custom label".into());
    flow.steps[5].edge = "missing".into();

    let lifted = tree.lift_edges(&tree.expanded_for_level(2));
    let steps = tree.lift_flow(&flow, &lifted);
    let [step] = steps.as_slice() else {
        panic!("expected one merged step: {steps:?}")
    };
    assert_eq!(step.steps, [1, 2, 3, 4, 5, 7, 8, 9, 10]);
    assert_eq!(
        step.labels,
        [
            "INSERT orders",
            "INSERT orders",
            "INSERT orders",
            "INSERT orders",
            "Custom label",
            "INSERT orders",
            "INSERT orders",
            "INSERT orders",
            "INSERT orders",
        ]
    );
}

#[test]
fn shop_projection_keeps_route_sources_and_original_flow_steps() {
    let model = shop("main.dim");
    let tree = Tree::new(&model);
    let zoom = ZoomLayout::new(&tree);
    let z2 = tree.expanded_for_level(2);
    let projected = project_map(&tree, zoom.project(&tree, &z2), &z2, Some("checkout"));
    let api_to_db = projected
        .routes
        .iter()
        .filter(|r| r.edge.from == "shop.api" && r.edge.to == "shop.db")
        .collect::<Vec<_>>();
    let [route] = api_to_db.as_slice() else {
        panic!("expected one lifted route: {api_to_db:?}");
    };
    assert_eq!(
        route.edge.sources,
        ["insert_order", "record_refund", "select_order"]
    );
    assert_eq!(route.edge.ops, ["write", "read"]);
    assert_eq!(
        route
            .edge
            .data
            .iter()
            .map(|d| (d.dir, d.payload.as_slice()))
            .collect::<Vec<_>>(),
        [
            (Dir::Push, &["Order".to_string(), "RefundId".to_string()][..]),
            (Dir::Pull, &["Order".to_string()][..])
        ]
    );
    assert!(route.in_flow);
    assert!(route.geometry.is_some());
    assert_eq!(
        projected
            .flow_steps
            .into_iter()
            .flat_map(|s| s.steps)
            .collect::<Vec<_>>(),
        [1, 2, 5, 7]
    );
    assert_eq!(projected.hidden_steps, 3);

    let z4 = tree.expanded_for_level(4);
    let full = project_map(&tree, zoom.project(&tree, &z4), &z4, Some("checkout"));
    assert_eq!(
        full.flow_steps.into_iter().flat_map(|s| s.steps).collect::<Vec<_>>(),
        [1, 2, 3, 4, 5, 6, 7]
    );
    assert_eq!(full.hidden_steps, 0);
    let shop = |boxes: Vec<MapBox>| boxes.into_iter().find(|b| b.id == "shop").unwrap();
    assert_eq!(shop(projected.layout.boxes), shop(full.layout.boxes));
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
    let Curve::Quad(_, c, _) = bent.curve else {
        panic!("harus melengkung: {bent:?}")
    };
    assert!(c.y > wall.y + wall.h, "lengkung lewat di bawah kotak penghalang");

    let looped = geometry(&a, &a, &[&a]);
    assert!(matches!(looped.curve, Curve::Cubic(..)));
    assert_eq!(looped.curve.start().y, a.y);
}

#[test]
fn view_carries_text_flow_numbers_and_paint_order() {
    let model = shop("main.dim");
    let tree = Tree::new(&model);
    let zoom = ZoomLayout::new(&tree);
    let flow = model.flows.first().expect("contoh punya flow");
    let state = MapView {
        expanded: tree.expanded_for_level(4).into_iter().collect(),
        flow: Some(flow.id.clone()),
        pinned: None,
    };
    let s = view(&tree, &zoom, &state, Lang::Id);

    // Wilayah dan kartu digambar sebelum tempat dan baris kartu.
    let under = |b: &dim::map::view::ViewBox| matches!(b.scene.kind, BoxKind::Region | BoxKind::Card);
    let first_top = s.boxes.iter().position(|b| !under(b)).unwrap();
    assert!(s.boxes[first_top..].iter().all(|b| !under(b)));

    let member = s
        .boxes
        .iter()
        .find(|b| b.scene.kind == BoxKind::Member && b.scene.text.contains('('))
        .expect("ada method");
    assert!(!member.scene.text.contains("()("), "{}", member.scene.text);
    assert!(s.boxes.iter().any(|b| b.scene.kind_label.ends_with(" eksternal")));

    assert!(s.edges.iter().all(|e| e.path.is_some()));
    assert!(s.routes.iter().all(|r| !r.meta.is_empty()));
    let detail = s.flow.as_ref().expect("flow dipilih");
    assert_eq!(detail.hidden, None);
    assert_eq!(detail.steps.len(), flow.steps.len());
    assert!(
        detail
            .steps
            .iter()
            .all(|st| s.edges[st.route].in_flow && s.edges[st.route].hot)
    );
    let numbered: usize = s.badges.iter().map(|b| b.text.split(',').count()).sum();
    assert_eq!(numbered, detail.steps.len());
    assert_eq!(s.flows.iter().filter(|f| f.selected).count(), 1);

    // Tanpa flow: tidak ada nomor langkah, tidak ada panah yang disorot.
    let plain = view(&tree, &zoom, &MapView::default(), Lang::Id);
    assert!(plain.badges.is_empty() && plain.flow.is_none() && plain.edges.iter().all(|e| !e.in_flow && !e.hot));
    assert!(
        plain
            .boxes
            .iter()
            .any(|b| b.scene.kind == BoxKind::Place { opens: true })
    );
}
