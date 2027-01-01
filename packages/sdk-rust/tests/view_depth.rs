#![cfg(feature = "map")]
mod common;
use common::{compile_files, ok};
use dim::map::{Tree, layout};

#[test]
fn open_parent_keeps_direct_edge_while_child_edge_lifts_and_returns() {
    let model = ok(compile_files(
        r#"dim "0.6";
person buyer "Buyer";
system shop "Shop" {
 container web "Web" {
  role app;
  component cart "Cart" {
   description "Cart.";
   component detail "Detail" { description "Contents."; }
  }
 }
}
direct: buyer -> shop.web.cart { op use; }
visit: buyer -> shop.web.cart.detail { op use; }
view overview "Overview" { focus buyer shop; depth component; }
"#,
        &[],
    ));
    let tree = Tree::with_depth(&model, &model.architecture.views["overview"]);
    let mut expanded = tree.expanded_for_level(3);
    assert_eq!(
        layout(&tree, &expanded)
            .boxes
            .into_iter()
            .map(|b| b.id)
            .collect::<Vec<_>>(),
        model.view_paths("overview").unwrap()
    );
    let open = tree.lift_edges(&expanded);
    assert_eq!(open.len(), 2);
    assert_eq!(open[0].to, "shop.web.cart");
    assert_eq!(open[0].sources, ["direct"]);
    assert_eq!(open[1].to, "shop.web.cart.detail");
    assert_eq!(open[1].sources, ["visit"]);
    tree.toggle(&mut expanded, "shop.web.cart");
    let closed = tree.lift_edges(&expanded);
    assert_eq!(closed.len(), 1);
    assert_eq!(closed[0].to, "shop.web.cart");
    assert_eq!(closed[0].sources, ["direct", "visit"]);
    tree.toggle(&mut expanded, "shop.web.cart");
    assert_eq!(tree.lift_edges(&expanded), open);
}
