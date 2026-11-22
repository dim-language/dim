//! Keadaan peta, isi siap gambar, teks id/en, dan panel samping, dari `docs/examples/shop`. Aturan dan teks ini
//! dulu ditulis ulang di viewer web dan editor; sekarang hanya di sini.
#![cfg(feature = "map")]

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::Path;

use dim::i18n::Lang;
use dim::load::MemLoader;
use dim::map::{MapView, Tree, ZoomLayout, inspect, text, view};
use dim::{Output, compile, compile_with};

fn shop() -> Output {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples/shop");
    let files: HashMap<String, String> = std::fs::read_dir(&root)
        .expect("contoh ada")
        .filter_map(|e| {
            let path = e.ok()?.path();
            let name = path.file_name()?.to_str()?.to_string();
            name.ends_with(".dim")
                .then(|| (name, std::fs::read_to_string(&path).unwrap()))
        })
        .collect();
    let out = compile_with("main.dim", &files["main.dim"], &MemLoader { files: files.clone() });
    assert!(!out.has_errors(), "{}", out.render_diagnostics());
    out
}

fn at_level(tree: &Tree, level: u8, flow: Option<&str>) -> MapView {
    MapView {
        expanded: tree.expanded_for_level(level).into_iter().collect(),
        flow: flow.map(str::to_string),
        pinned: None,
    }
}

#[test]
fn flow_steps_are_lifted_per_level_with_original_numbers() {
    let out = shop();
    let tree = Tree::new(out.model.as_ref().unwrap());
    let zoom = ZoomLayout::new(&tree);
    let z2 = view(&tree, &zoom, &at_level(&tree, 2, Some("checkout")), Lang::Id);
    let z4 = view(&tree, &zoom, &at_level(&tree, 4, Some("checkout")), Lang::En);

    // Di Z2 relasi dari API ke database digabung jadi satu panah, bagian dari alur.
    let db: Vec<usize> = (0..z2.routes.len())
        .filter(|&i| z2.routes[i].from == "API" && z2.routes[i].to == "Postgres")
        .collect();
    assert_eq!(db.len(), 1);
    assert!(z2.edges[db[0]].in_flow && z2.edges[db[0]].path.as_deref().is_some_and(|p| p.starts_with('M')));
    assert_eq!(
        z2.routes[db[0]].meta,
        "write, read · kirim Order, RefundId · ambil Order · 3 relasi"
    );

    let detail = z2.flow.as_ref().unwrap();
    assert_eq!(detail.title, "Langkah Checkout");
    assert_eq!(detail.steps.len(), 4);
    assert_eq!(detail.steps[2].meta.split(" · ").next(), Some("Langkah asal 5"));
    assert_eq!(
        detail.hidden.as_deref(),
        Some("3 langkah tidak tampil karena relasinya berada di dalam satu elemen di level ini.")
    );
    let detail = z4.flow.as_ref().unwrap();
    assert_eq!(detail.steps.len(), 7);
    assert_eq!(detail.hidden, None);
    assert!(detail.steps.iter().all(|s| !s.meta.starts_with("Original step")));
    assert_eq!(z4.flows[0].steps, "7 steps");
    assert_eq!(z4.to, "to");

    // Posisi kotak tidak bergantung pada level.
    let rect = |m: &dim::map::MapViewModel| {
        m.boxes
            .iter()
            .find(|b| b.scene.rect.id == "shop")
            .unwrap()
            .scene
            .rect
            .clone()
    };
    assert_eq!(rect(&z2), rect(&z4));
}

#[test]
fn view_state_follows_flow_pin_zoom_and_new_models() {
    let out = shop();
    let tree = Tree::new(out.model.as_ref().unwrap());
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
    // Panah yang disematkan menyala sendiri; alur tetap disorot.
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
    let small = compile("main.dim", "system shop { container api; } person a; a -> shop.api;");
    let small_tree = Tree::new(small.model.as_ref().unwrap());
    state.carry(&small_tree);
    assert_eq!(state.expanded, BTreeSet::from(["shop".to_string()]));
    assert_eq!((state.flow.clone(), state.pinned), (None, None));
}

#[test]
fn map_text_reads_naturally_in_both_languages() {
    assert_eq!(text::kind_name("system", None, true, Lang::Id), "Sistem eksternal");
    assert_eq!(text::kind_name("system", None, true, Lang::En), "External System");
    assert_eq!(text::kind_name("code", Some("class"), false, Lang::En), "class");
    assert_eq!(text::steps(1, Lang::En), "1 step");
    assert_eq!(text::merged_steps(2, 4, Lang::Id), "Langkah 2–4 digabung");
    assert_eq!(text::merged_steps(2, 4, Lang::En), "Steps 2–4 merged");
    assert_eq!(
        text::hidden_steps(1, Lang::En),
        "1 step is hidden because its relation is inside a single element at this level."
    );
    assert_eq!(text::step_range(2, 2, Lang::Id), "langkah 2");

    let out = shop();
    let tree = Tree::new(out.model.as_ref().unwrap());
    let m = view(&tree, &ZoomLayout::new(&tree), &MapView::default(), Lang::En);
    assert!(m.boxes.iter().any(|b| b.label == "Zoom to Online Shop"));
    assert_eq!(m.flow, None);
}

#[test]
fn the_tree_opens_systems_and_containers_first() {
    let out = shop();
    let tree = Tree::new(out.model.as_ref().unwrap());
    let rows = inspect::outline(&tree, &HashSet::new(), "");
    let names: Vec<(&str, usize)> = rows.iter().map(|r| (r.name.as_str(), r.depth)).collect();
    assert!(names.contains(&("Customer", 0)));
    assert!(names.contains(&("API", 1)));
    // Komponen tampil tertutup; kodenya tidak.
    let checkout = rows
        .iter()
        .find(|r| r.id == "shop.api.checkout")
        .expect("component row");
    assert!(checkout.branch && !checkout.open);
    assert!(!rows.iter().any(|r| r.id.starts_with("shop.api.checkout.")));

    let opened = inspect::outline(&tree, &HashSet::from(["shop.api.checkout".to_string()]), "");
    assert!(opened.iter().any(|r| r.id.starts_with("shop.api.checkout.")));
    let closed = inspect::outline(&tree, &HashSet::from(["shop".to_string()]), "");
    assert!(!closed.iter().any(|r| r.id.starts_with("shop.")));
}

#[test]
fn mixed_children_and_source_are_reported_from_the_model() {
    let out = compile(
        "main.dim",
        r#"system shop { container api { component orders {
        source "src/orders.rs:42"; code save; component store;
    } } }"#,
    );
    let tree = Tree::new(out.model.as_ref().unwrap());
    let orders = "shop.api.orders";
    assert_eq!(text::child_summary(&tree, orders, Lang::Id), "1 komponen, 1 kode");
    assert_eq!(
        text::child_summary(&tree, orders, Lang::En),
        "1 component, 1 code element"
    );
    assert_eq!(text::child_summary(&tree, "shop.api", Lang::En), "1 component");
    assert_eq!(text::child_summary(&tree, "shop.api.orders.save", Lang::En), "");
    assert_eq!(
        inspect::element(&tree, orders, Lang::En).unwrap().source,
        "src/orders.rs:42"
    );
}

#[test]
fn the_order_type_is_reachable_from_the_write_and_the_repository() {
    let out = shop();
    let tree = Tree::new(out.model.as_ref().unwrap());
    let write = inspect::relations(&tree, &["insert_order"]);
    let lookup = inspect::element(&tree, "shop.api.orders.repo.find", Lang::En).unwrap();
    for refs in [&write[0].types, &lookup.types] {
        let order = refs.iter().find(|ty| ty.name == "Order").unwrap();
        assert_eq!(order.id, "shop.api.orders.order");
    }
}

#[test]
fn a_search_keeps_the_matches_and_their_ancestors() {
    let out = shop();
    let tree = Tree::new(out.model.as_ref().unwrap());
    let rows = inspect::outline(&tree, &HashSet::new(), "postgres");
    let ids: Vec<&str> = rows.iter().map(|r| r.id.as_str()).collect();
    assert_eq!(ids, ["shop", "shop.db"]);
    assert!(inspect::outline(&tree, &HashSet::new(), "tidak ada").is_empty());
}

#[test]
fn an_element_lists_what_crosses_its_edge() {
    let out = shop();
    let tree = Tree::new(out.model.as_ref().unwrap());
    let api = inspect::element(&tree, "shop.api", Lang::Id).expect("api");
    assert_eq!(api.name, "API");
    assert_eq!(
        api.trail.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(),
        ["Online Shop"]
    );
    assert_eq!(api.place.file, "shop.dim");
    assert!(api.children.iter().any(|c| c.id == "shop.api.checkout"));
    // Web App memanggil masuk; Postgres dan gateway dipanggil keluar, masing-masing di level container.
    assert!(api.links.iter().any(|l| l.incoming && l.id == "shop.web"));
    assert!(api.links.iter().any(|l| !l.incoming && l.id == "shop.db"));
    assert!(api.links.iter().any(|l| !l.incoming && l.id == "payment.gateway"));
    assert!(api.links.iter().all(|l| !l.id.starts_with("shop.api")));
    let checkout = api.flows.iter().find(|f| f.id == "checkout").expect("flow");
    assert!(checkout.steps.starts_with("langkah 2"));
}

#[test]
fn a_flow_lists_its_steps_and_an_arrow_its_relations() {
    let out = shop();
    let tree = Tree::new(out.model.as_ref().unwrap());
    let f = inspect::flow(&tree, "checkout", Lang::Id).expect("flow");
    assert_eq!(f.steps.len(), 7);
    assert_eq!(f.steps[0].label, "Klik bayar");
    assert_eq!(f.steps[0].route, "Customer → CheckoutButton.onClick()");
    assert_eq!(f.steps[3].label, "Tagih dulu");
    assert_eq!(f.place.file, "main.dim");

    let r = inspect::relations(&tree, &["charge_gateway", "nope"]);
    assert_eq!(r.len(), 1);
    assert_eq!(r[0].label, "POST /charges");
    assert_eq!(r[0].tech, "HTTPS");
    assert_eq!(r[0].place.file, "main.dim");
}
