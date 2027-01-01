use std::fs;
use std::path::PathBuf;
use std::process::Command;

struct Project(PathBuf);

impl Project {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("dim-diff-{name}-{}", std::process::id()));
        fs::create_dir(&path).unwrap();
        let project = Self(path);
        project.write("dim.config", "");
        project
    }

    fn write(&self, file: &str, text: &str) {
        fs::write(self.0.join(file), format!("dim \"0.6\";\n{text}\n")).unwrap();
    }

    fn diff(&self, args: &[&str], success: bool) -> String {
        let out = Command::new(env!("CARGO_BIN_EXE_dim"))
            .current_dir(&self.0)
            .arg("diff")
            .args(args)
            .output()
            .unwrap();
        assert_eq!(out.status.success(), success, "{out:?}");
        if !success {
            assert!(out.stdout.is_empty());
        }
        String::from_utf8(if success { out.stdout } else { out.stderr }).unwrap()
    }

    fn git(&self, args: &[&str]) {
        let out = Command::new("git")
            .current_dir(&self.0)
            .args([
                "-c",
                "user.name=Dim Test",
                "-c",
                "user.email=test@example.org",
                "-c",
                "commit.gpgSign=false",
                "-c",
                "core.hooksPath=/dev/null",
            ])
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn ignores_comments_locations_and_declaration_order() {
    let p = Project::new("order");
    p.write("a.dim", r#"person a "A" {} person b "B" {}"#);
    p.write("b.dim", "// reordered\nperson b \"B\" {}\n\nperson a \"A\" {}");
    assert_eq!(p.diff(&["a.dim", "b.dim"], true), "No semantic changes.\n");
}

#[test]
fn pairs_moves_before_matching_paths_and_reports_edits() {
    let p = Project::new("moves");
    p.write(
        "a.dim",
        r#"person a "A" { meta {"stableId":"1"} }
        person b "B" { meta {"stableId":"2"} } person gone "Gone" {}"#,
    );
    p.write(
        "b.dim",
        r#"person b "Buyer" { meta {"stableId":"1"} }
        person a "B" { meta {"stableId":"2"} } person added "Added" {}"#,
    );
    assert_eq!(
        p.diff(&["a.dim", "b.dim"], true),
        "> element a -> b\n~ element b.name: \"A\" -> \"Buyer\"\n> element b -> a\n+ element added\n- element gone\n"
    );
}

#[test]
fn compares_relations_and_ordered_steps() {
    let p = Project::new("flows");
    let source = r#"person buyer "Buyer" {}
        system shop "Shop" {}
        open: buyer -> shop "Open" { op use; }
        pay: buyer -> shop "Pay" { op use; }
        flow checkout "Checkout" { step open; step pay; }"#;
    p.write("a.dim", source);
    p.write(
        "b.dim",
        &source
            .replace("Open", "Visit")
            .replace("step open; step pay;", "step pay; step open;"),
    );
    let report = p.diff(&["a.dim", "b.dim"], true);
    assert!(
        report.contains("~ relation open.label: \"Open\" -> \"Visit\""),
        "{report}"
    );
    assert!(report.contains("~ flow checkout.steps:"), "{report}");
}

#[test]
fn rejects_invalid_input_and_ambiguous_identity() {
    let p = Project::new("error");
    p.write(
        "a.dim",
        r#"person a "A" { meta {"stableId":"same"} }
        person b "B" { meta {"stableId":"same"} }"#,
    );
    assert!(p.diff(&["a.dim", "a.dim"], false).contains("duplicate meta.stableId"));
    p.write("a.dim", "person a \"A\";");
    p.write("bad.dim", "person");
    assert!(p.diff(&["a.dim", "bad.dim"], false).contains("bad.dim"));
    assert!(p.diff(&["--base", "HEAD"], false).contains("usage"));
}

#[test]
fn git_base_loads_a_nested_project_including_config_and_imports() {
    let p = Project::new("git");
    p.git(&["init", "-q"]);
    fs::create_dir(p.0.join("nested project")).unwrap();
    p.write("nested project/dim.config", r#"tech rust "Rust";"#);
    p.write("nested project/main.dim", r#"import "people.dim";"#);
    p.write("nested project/people.dim", r#"person a "Alice" {}"#);
    p.git(&["add", "."]);
    p.git(&["commit", "-qm", "base"]);
    p.write("nested project/people.dim", r#"person a "Bob" {}"#);
    p.write("nested project/dim.config", r#"tech rust "Rust 2024";"#);
    let entry = "nested project/main.dim";
    p.write(entry, r#"import "people.dim"; person extra "Extra" {}"#);
    assert_eq!(
        p.diff(&["--base", "HEAD", entry], true),
        "~ element a.name: \"Alice\" -> \"Bob\"\n+ element extra\n~ tech rust.name: \"Rust\" -> \"Rust 2024\"\n"
    );
    assert!(p.diff(&["--base", "missing-ref", entry], false).contains("missing-ref"));
}

#[test]
fn compares_lint_severity_across_projects() {
    let p = Project::new("lint");
    fs::create_dir(p.0.join("next")).unwrap();
    p.write("dim.config", r#"lint "W005" warn;"#);
    p.write("next/dim.config", r#"lint "W005" error;"#);
    p.write("main.dim", r#"person buyer "Buyer";"#);
    p.write("next/main.dim", r#"person buyer "Buyer";"#);
    assert!(
        p.diff(&["main.dim", "next/main.dim"], true)
            .contains(r#"~ lint W005.level: "warn" -> "error""#)
    );
}

fn json(p: &Project, args: &[&str], exit: i32) -> serde_json::Value {
    let out = Command::new(env!("CARGO_BIN_EXE_dim"))
        .current_dir(&p.0)
        .args(args)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(exit), "{args:?}: {out:?}");
    assert!(out.stderr.is_empty(), "{out:?}");
    let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["schemaVersion"], 1);
    assert_eq!(report["command"], args[0]);
    assert!(report["diagnostics"].is_array());
    report
}

#[test]
fn ci_diff_tracks_moves_and_points_to_original_files() {
    let p = Project::new("locations");
    p.git(&["init", "-q"]);
    p.write("main.dim", r#"import "people.dim";"#);
    p.write("people.dim", r#"person old "Old" { meta {"stableId":"buyer"} }"#);
    p.git(&["add", "."]);
    p.git(&["commit", "-qm", "before"]);
    p.write(
        "people.dim",
        "\nperson newBuyer \"New\" { meta {\"stableId\":\"buyer\"} }",
    );
    let report = json(&p, &["diff", "--base", "HEAD", "main.dim", "--json"], 0);
    assert_eq!(report["base"], "HEAD");
    let moved = &report["changes"][0];
    assert_eq!(moved["kind"], "moved");
    assert_eq!(moved["entity"], "element");
    assert_eq!(moved["previousId"], "old");
    assert_eq!(moved["id"], "newBuyer");
    for change in report["changes"].as_array().unwrap() {
        assert_eq!(change["beforeLocation"]["file"], "people.dim");
        assert_eq!(change["beforeLocation"]["line"], 2);
        assert_eq!(change["afterLocation"]["line"], 3);
    }
    let field = &report["changes"][1];
    assert_eq!(field["field"], "name");
    assert_eq!(field["before"], "Old");
    assert_eq!(field["after"], "New");
    p.write("other.dim", "person other \"New\";");
    let report = json(&p, &["diff", "--json", "main.dim", "other.dim"], 0);
    assert_eq!(report["changes"][0]["kind"], "removed");
    assert_eq!(report["changes"][1]["kind"], "added");
    let report = json(&p, &["diff", "main.dim", "main.dim", "--json"], 0);
    assert_eq!(report["changes"], serde_json::json!([]));
}

#[test]
fn rule_diagnostics_locate_both_files_even_on_matching_lines() {
    let p = Project::new("rule");
    p.write("main.dim", r#"import "policy.dim"; import "actions.dim";"#);
    p.write("policy.dim", "rule noCalls { from role app; to role service; }");
    p.write(
        "actions.dim",
        r#"call: shop.web -> shop.api { op call; }
system shop "Shop" {
  container web "Web" { role app; }
  container api "API" { role service; }
}"#,
    );
    for command in ["lint", "check"] {
        let report = json(&p, &[command, "--json", "main.dim"], 1);
        let item = &report["diagnostics"][0];
        assert_eq!(item["code"], "E802", "{report}");
        assert_eq!(item["ruleId"], "noCalls");
        assert_eq!(item["location"]["file"], "policy.dim");
        assert_eq!(item["relationId"], "call");
        assert_eq!(item["relationLocation"]["file"], "actions.dim");
        assert_eq!(item["location"]["line"], 2);
        assert_eq!(item["relationLocation"]["line"], 2);
    }
    p.write("empty.dim", "");
    let diff = json(&p, &["diff", "empty.dim", "main.dim", "--json"], 2);
    assert_eq!(diff["failedSide"], "after");
    assert_eq!(diff["diagnostics"][0]["code"], "E802");
    let text = p.diff(&["main.dim", "empty.dim"], false);
    assert!(
        text.contains("policy.dim:2:") && text.contains("actions.dim:2:"),
        "{text}"
    );
}

#[test]
fn json_lint_respects_exit_policy_and_shows_a_closed_cycle_once() {
    let p = Project::new("cycles");
    p.write("dim.config", r#"lint "W005" off;"#);
    p.write(
        "main.dim",
        r#"system shop "Shop" {
  container api "API" { role service; }
  container web "Web" { role app; }
  send: web -> api { op call; }
  back: api -> web { op call; }
}"#,
    );
    let lint = json(&p, &["lint", "--json", "main.dim"], 0);
    let findings = lint["findings"].as_array().unwrap();
    assert_eq!(findings.len(), 2);
    assert_eq!(findings[0]["code"], "W003");
    assert_eq!(findings[0]["id"], "shop.api");
    assert_eq!(findings[0]["location"]["line"], 3);
    assert_eq!(findings[0]["severity"], "warning");
    assert_eq!(
        findings[0]["cycle"],
        serde_json::json!(["shop.api", "shop.web", "shop.api"])
    );
    assert_eq!(findings[1]["cycle"], serde_json::json!([]));
    assert_eq!(
        json(&p, &["lint", "main.dim", "--strict", "--json"], 1)["findings"],
        lint["findings"]
    );
    p.write("dim.config", r#"lint "W003" error; lint "W005" off;"#);
    assert_eq!(
        json(&p, &["lint", "main.dim", "--json"], 1)["findings"][0]["severity"],
        "error"
    );
    p.write("rule.dim", r#"import "main.dim"; rule noCycles { acyclic container; }"#);
    let report = json(&p, &["check", "rule.dim", "--json"], 1);
    assert_eq!(report["diagnostics"][0]["cycle"], findings[0]["cycle"]);
    assert_eq!(report["diagnostics"][0]["relationId"], "back");
    assert_eq!(report["diagnostics"][0]["relationLocation"]["line"], 6);
}
