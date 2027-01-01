mod common;
use common::{compile_files, ok};
use dim::{
    lint::lint,
    model::{LINT_CODES, LintLevel},
};

#[test]
fn lint_tracks_ancestors_and_excludes_internal_calls_from_service_traffic() {
    let mut model = ok(compile_files(
        r#"dim "0.6";
system shop "Shop" {
 meta {"owner":"Commerce"}
 container api "API" {
  role service;
  component cart "Cart" {
   description "Cart.";
   component detail "Detail" { description "Contents."; }
  }
  component db "DB" { description "Data."; }
  component unused "Unused" { description "Unused."; }
 }
 container remote "Remote" { role service; }
}
fetch: shop.api.cart.detail -> shop.api.db { op call; }
send: shop.api.db -> shop.remote { op call; }
flow sync "Sync" { description "Synchronize."; step send; }
"#,
        &[],
    ));
    let codes = |m: &dim::model::Model| lint(m, &[]).into_iter().map(|f| (f.code, f.id)).collect::<Vec<_>>();
    assert_eq!(
        codes(&model),
        [("W002", "shop.api".into()), ("W001", "shop.api.unused".into())]
    );
    for code in LINT_CODES {
        model.config.lint.insert(code.to_string(), LintLevel::Off);
    }
    assert!(codes(&model).is_empty());
    model.config.lint.insert("W007".into(), LintLevel::Warn);
    assert_eq!(codes(&model), [("W007", "sync".into())]);
    if let dim::model::Element::System(s) = &mut model.elements[0] {
        s.external = true;
    }
    assert!(codes(&model).is_empty());
}
