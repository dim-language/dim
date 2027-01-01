//! Shared review operations must work without map or editing features.
mod common;
use common::{compile_files, compile_project, ok};
use dim::{
    diff::{Change, compare},
    lint::lint,
    model::LintLevel,
};

#[test]
fn lint_preserves_project_severity_and_source() {
    let out = compile_project(
        r#"dim "0.6"; lint "W005" error;"#,
        "dim \"0.6\";\nsystem shop \"Shop\" {\n container web \"Web\" { role app; }\n}",
        &[],
    );
    let findings = lint(out.model.as_ref().unwrap(), &out.references);
    let owner = findings.iter().find(|f| f.code == "W005").unwrap();
    assert_eq!(owner.id, "shop.web");
    assert_eq!(owner.level, LintLevel::Error);
    let location = owner.location.as_ref().unwrap();
    assert_eq!((location.file.as_str(), location.line), ("main.dim", 3));
}

#[test]
fn diff_pairs_stable_ids_before_field_changes() {
    let before = ok(compile_files(
        r#"dim "0.6"; person a "Buyer" { meta {"stableId":"abc"} }"#,
        &[],
    ));
    let after = ok(compile_files(
        r#"dim "0.6"; person b "Buyer" { meta {"stableId":"abc"} }"#,
        &[],
    ));
    assert_eq!(
        compare(before, after).unwrap(),
        [Change::Moved {
            from: "element a".into(),
            to: "b".into()
        }]
    );
}

#[test]
fn diff_compares_precedence_only_for_shared_style_properties() {
    let model = |tags: &str| {
        ok(compile_project(
            &format!(
                r#"dim "0.6"; {tags}
            style tag alpha {{ background blue; }}
            style tag beta {{ background warning; }}
            style tag logo {{ icon user; }}"#
            ),
            r#"dim "0.6"; system shop "Shop" { tags alpha beta logo; }"#,
            &[],
        ))
    };
    let before = model(r#"tag alpha "A"; tag beta "B"; tag logo "Logo";"#);
    let after = model(r#"tag logo "Logo"; tag beta "B"; tag alpha "A";"#);
    assert_eq!(
        compare(before.clone(), after).unwrap(),
        [Change::Field {
            key: "tag order".into(),
            field: "background".into(),
            before: Some(serde_json::json!(["alpha", "beta"])),
            after: Some(serde_json::json!(["beta", "alpha"])),
        }]
    );
    let extra = model(r#"tag logo "Logo"; tag alpha "A"; tag other "Other"; tag beta "B";"#);
    assert_eq!(compare(before, extra).unwrap(), [Change::Added("tag other".into())]);
}
