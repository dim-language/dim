#![cfg(feature = "map")]
mod common;

use common::{compile_dir, compile_files, docs, ok};
use dim::i18n::Lang;
use dim::map::DeploymentMap;
use dim::model::{Dir, Op};
use std::collections::HashSet;

#[test]
fn shop_aggregates_by_direction_and_keeps_provenance_at_every_depth() {
    let model = ok(compile_dir(&docs().join("examples/shop"), "main.dim"));
    assert!(DeploymentMap::new(&model, "missing").is_none());
    let map = DeploymentMap::new(&model, "production").unwrap();
    assert_eq!(map.max_depth(), 2);
    let full = map.project(&map.expanded_for_depth(2), Lang::En);
    let api = full
        .boxes
        .iter()
        .find(|b| b.scene.rect.id == "aws.cluster.apiPods")
        .unwrap();
    assert_eq!(api.container.as_deref(), Some("shop.api"));
    assert_eq!(api.replicas, Some(3));
    assert!(
        full.boxes
            .iter()
            .any(|b| b.scene.rect.id == "::payment.gateway" && b.scene.external)
    );
    assert!(full.routes.iter().all(|r| r.path.starts_with('M')));
    let cdn = full.routes.iter().find(|r| r.edge.from == "aws.cdn").unwrap();
    assert_eq!(cdn.edge.to, "aws.cluster.webPods");
    assert_eq!(cdn.edge.sources, ["infra:serveWeb"]);
    let mixed = map.project(&HashSet::from(["aws".into(), "aws.rds".into()]), Lang::Id);
    let db = mixed
        .routes
        .iter()
        .find(|r| r.edge.from == "aws.cluster" && r.edge.to == "aws.rds.primary")
        .unwrap();
    assert_eq!(db.edge.sources, ["insertOrder", "selectOrder", "recordRefund"]);
    assert_eq!(db.edge.ops, [Op::Write, Op::Read]);
    assert_eq!(
        db.edge.data.iter().map(|d| d.dir).collect::<Vec<_>>(),
        [Dir::Push, Dir::Pull]
    );
    assert!(db.meta.contains("kirim") && db.meta.contains("ambil"));
    let overview = map.lift_edges(&HashSet::from(["aws.rds".into()]));
    assert_eq!(overview.len(), 2);
    assert_eq!(overview[0].from, "::customer");
    assert_eq!(overview[0].to, "aws");
    assert_eq!(overview[1].to, "::payment.gateway");
}

#[test]
fn multiple_placements_cross_product_deduplicates_after_lifting_and_omits_absent_traffic() {
    let model = ok(compile_files(
        r#"dim "0.6";
person east "Buyer";
system shop "Shop" {
 container web "Web" { role app; }
 container api "API" { role service; }
 container reports "Reports" { role service; }
}
visit: east -> shop.web { op use; }
fetch: shop.web -> shop.api { op call; }
report: shop.api -> shop.reports { op call; }
environment prod "Production" {
 node east "East" {
  deploy first shop.web { replicas 5; }
  deploy second shop.web { replicas 1; }
 }
 node west "West" {
  deploy a shop.api { replicas 1; }
  deploy b shop.api { replicas 1; }
 }
 omit shop.reports;
}
"#,
        &[],
    ));
    let map = DeploymentMap::new(&model, "prod").unwrap();
    let all = map.project(&map.expanded_for_depth(1), Lang::En);
    assert_eq!(all.routes.iter().filter(|r| r.edge.sources == ["fetch"]).count(), 4);
    assert_eq!(all.routes.iter().filter(|r| r.edge.sources == ["visit"]).count(), 2);
    assert_eq!(all.routes.len(), 6);
    assert!(
        all.boxes
            .iter()
            .any(|b| b.scene.rect.id == "::shop.reports" && b.omitted)
    );
    let closed = map.lift_edges(&HashSet::new());
    assert_eq!(closed.len(), 2);
    assert_eq!((&*closed[0].from, &*closed[0].to), ("::east", "east"));
    assert_eq!((&*closed[1].from, &*closed[1].to), ("east", "west"));
    assert_eq!(closed[1].sources, ["fetch"]);
}

#[test]
fn same_container_pairs_distinct_placements_but_does_not_expand_replicas() {
    let model = ok(compile_files(
        r#"dim "0.6";
system sys "System" {
 container api "API" {
  role service;
  component a "A" { description "First."; }
  component b "B" { description "Second."; }
 }
}
run: sys.api.a -> sys.api.b { op call; }
environment prod "Production" {
 node zone "Zone" {
  deploy first sys.api { replicas 3; }
  deploy second sys.api { replicas 4; }
 }
}
"#,
        &[],
    ));
    let map = DeploymentMap::new(&model, "prod").unwrap();
    let edges = map.lift_edges(&map.expanded_for_depth(1));
    assert_eq!(edges.len(), 2);
    assert_eq!(edges[0].from, "zone.first");
    assert_eq!(edges[0].to, "zone.second");
    assert_eq!(edges[1].from, "zone.second");
    assert_eq!(edges[1].to, "zone.first");
    assert!(map.lift_edges(&HashSet::new()).is_empty());
}

#[test]
fn native_camera_keeps_boxes_fixed_and_inspection_traces_source_files() {
    let model = ok(compile_dir(&docs().join("examples/shop"), "main.dim"));
    let map = DeploymentMap::new(&model, "production").unwrap();
    let camera = map.zoom_layout(0.45);
    let closed = map.expanded_at_zoom(&camera, 0.1, &HashSet::new());
    let open = map.expanded_at_zoom(&camera, 2., &closed);
    let overview = map.project_at_zoom(&camera, &closed, 0.1, Lang::En);
    let full = map.project_at_zoom(&camera, &open, 2., Lang::En);
    assert_eq!((overview.width, overview.height), (full.width, full.height));
    assert!(closed.is_empty());
    assert!(open.contains("aws.cluster"));
    for b in &overview.boxes {
        let r = &b.scene.rect;
        let peer = full.boxes.iter().find(|p| p.scene.rect.id == r.id).unwrap();
        let f = &peer.scene.rect;
        assert_eq!((r.x, r.y, r.w, r.h), (f.x, f.y, f.w, f.h));
    }
    let api = "aws.cluster.apiPods";
    let reveal = map.reveal_scale(&camera, api);
    let opened = map.expanded_at_zoom(&camera, reveal, &closed);
    assert!(opened.contains("aws.cluster") && opened.contains("aws"));
    assert_eq!(map.reveal_scale(&camera, "::payment.gateway"), 0.);
    let info = map.inspect(api, Lang::En).unwrap();
    assert_eq!(info.kind_label, "Deploy × 3");
    assert_eq!(info.tech, "shop.api");
    assert_eq!(info.place.unwrap().file, "main.dim");
    assert!(info.links.iter().any(|l| l.id == "aws.rds.primary" && !l.incoming));
    let rows = map.outline(&HashSet::new(), "shop.api", Lang::En);
    assert_eq!(
        rows.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(),
        ["aws", "aws.cluster", api]
    );
    let sources = map.relations(&["infra:serveWeb", "selectOrder"], Lang::En);
    assert_eq!(sources[0].place.as_ref().unwrap().file, "main.dim");
    assert_eq!(sources[1].place.as_ref().unwrap().file, "shop.dim");
    assert_eq!(map.place("::payment.gateway").unwrap().file, "payment.dim");
}
