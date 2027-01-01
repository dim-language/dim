use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
};

struct Project(PathBuf);

impl Project {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("dim-openapi-{name}-{}", std::process::id()));
        fs::create_dir(&path).unwrap();
        fs::create_dir_all(path.join("spec/paths")).unwrap();
        let project = Self(path);
        project.write("dim.config", r#"dim "0.6";"#);
        project.write(
            "main.dim",
            r#"dim "0.6";
system shop "Shop" {
  container api "API" {
    role service;
    component orders "Orders" {
      description "Order management.";
      endpoint count "Count" { description "Counts orders."; http get "/count"; returns 200 int; }
    }
  }
}"#,
        );
        project
    }

    fn write(&self, path: &str, body: &str) {
        fs::write(self.0.join(path), body).unwrap();
    }

    fn run(&self, file: &str, exit: i32) -> Output {
        let out = Command::new(env!("CARGO_BIN_EXE_dim"))
            .current_dir(&self.0)
            .args(["check", "main.dim", "--sources", "--openapi", file, "--json"])
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(exit), "{out:?}");
        out
    }

    fn expect(&self, file: &str, bucket: &str) {
        let out = self.run(file, i32::from(bucket == "failed"));
        assert!(out.stderr.is_empty(), "{out:?}");
        let doc: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(doc["drift"]["openapi"][bucket], 1, "{doc}");
    }

    fn reference(&self, target: &str) {
        self.write(
            "spec/api.json",
            &serde_json::json!({"openapi":"3.1.0","paths":{"/count":{"$ref":target}}}).to_string(),
        );
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const PATH_ITEM: &str = r#"get:
  responses:
    200:
      description: |
        Number of orders
      content:
        application/json:
          schema: {type: integer}
"#;

#[test]
fn yaml_status_codes_aliases_and_file_relative_pointers() {
    let p = Project::new("yaml");
    p.write(
        "spec/api.yaml",
        "openapi: 3.1.0\nx-dim-files: {}\npaths:\n  /count:\n    $ref: 'paths/count.yml#/get~1count'\n",
    );
    p.write(
        "spec/paths/count.yml",
        r#"get/count:
  get:
    responses:
      200:
        description: Count
        content:
          application/json:
            schema:
              $ref: '#/types/count'
types:
  count: &count
    $ref: '../values.json#/result'
  copy: *count
"#,
    );
    p.write("spec/values.json", r#"{"result":{"type":"integer"}}"#);
    p.expect("spec/api.yaml", "checked");
    p.write("spec/values.json", r#"{"result":{"type":"string"}}"#);
    p.expect("spec/api.yaml", "failed");
    p.reference("./paths/result.yml");
    p.write("spec/paths/result.yml", PATH_ITEM);
    p.expect("spec/api.json", "checked");
}

#[test]
fn unsupported_or_broken_references_are_unknown() {
    let p = Project::new("missing");
    p.write("outside.yaml", PATH_ITEM);
    p.write("spec/broken.yml", "get: [");
    p.write("spec/first.yml", "$ref: second.yml");
    p.write("spec/second.yml", "$ref: first.yml");
    p.write("spec/valid.yml", PATH_ITEM);
    for target in [
        "../outside.yaml",
        "paths/../../outside.yaml",
        "https://example.invalid/path.yaml",
        "file:///outside.yaml",
        "%2e%2e/outside.yaml",
        "broken.yml",
        "first.yml",
        "missing.json",
        "valid.yml#/bad",
        "api.json#/paths/~1count",
    ] {
        p.reference(target);
        p.expect("spec/api.json", "unknown");
    }
    p.reference(p.0.join("outside.yaml").to_str().unwrap());
    p.expect("spec/api.json", "unknown");
}

#[cfg(unix)]
#[test]
fn symlink_file_and_directory_escapes_are_unknown() {
    let p = Project::new("links");
    p.write("outside.yaml", PATH_ITEM);
    std::os::unix::fs::symlink("../outside.yaml", p.0.join("spec/link.yaml")).unwrap();
    std::os::unix::fs::symlink("..", p.0.join("spec/folder")).unwrap();
    for target in ["link.yaml", "folder/outside.yaml"] {
        p.reference(target);
        p.expect("spec/api.json", "unknown");
    }
}

#[test]
fn invalid_entry_is_an_input_error_and_does_not_emit_partial_json() {
    let p = Project::new("syntax");
    for input in [
        "openapi: 3.0.0\npaths: [",
        "openapi: 3.0.0\npaths: {}\npaths: {}",
        "openapi: 3.0.0\npaths: {}\n---\npaths: {}",
    ] {
        p.write("spec/api.yml", input);
        let out = p.run("spec/api.yml", 2);
        assert!(out.stdout.is_empty());
        assert!(String::from_utf8_lossy(&out.stderr).contains("invalid YAML"));
    }
}

#[test]
fn file_count_and_total_input_bounds_turn_refs_into_unknowns() {
    let p = Project::new("limits");
    p.write("spec/path.yml", PATH_ITEM);
    p.reference("path.yml");
    p.expect("spec/api.json", "checked");
    p.write("spec/path.yml", "$ref: actual.yml");
    p.write("spec/actual.yml", PATH_ITEM);
    let refs = (0..64)
        .map(|i| format!("  - {{$ref: missing{i}.yaml}}\n"))
        .collect::<String>();
    p.write(
        "spec/api.yml",
        &format!("openapi: 3.0.3\nx-refs:\n{refs}paths:\n  /count: {{$ref: path.yml}}\n"),
    );
    p.expect("spec/api.yml", "unknown");
    fs::OpenOptions::new()
        .write(true)
        .open(p.0.join("spec/path.yml"))
        .unwrap()
        .set_len(32 * 1024 * 1024)
        .unwrap();
    p.expect("spec/api.json", "unknown");
}

#[test]
fn deny_unknown_changes_only_exit_policy_for_openapi_and_symbols() {
    let p = Project::new("policy");
    let run = |opts: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_dim"))
            .current_dir(&p.0)
            .args(["check", "main.dim"])
            .args(opts)
            .output()
            .unwrap()
    };
    let bad = run(&["--deny-unknown"]);
    assert_eq!(bad.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&bad.stderr).contains("--deny-unknown requires --sources"));
    let assert_policy = |opts: &[&str], category: &str| {
        let default = run(opts);
        assert_eq!(default.status.code(), Some(0), "{default:?}");
        let denied = run(&[opts, &["--deny-unknown"]].concat());
        assert_eq!(denied.status.code(), Some(1), "{denied:?}");
        assert!(denied.stderr.is_empty());
        assert_eq!(denied.stdout, default.stdout);
        let doc: serde_json::Value = serde_json::from_slice(&denied.stdout).unwrap();
        assert_eq!(doc["drift"][category]["unknown"], 1);
        assert_eq!(doc["drift"][category]["failed"], 0);
    };
    p.reference("missing.yml");
    let api = ["--sources", "--openapi", "spec/api.json", "--json"];
    assert_policy(&api, "openapi");
    let text = run(&["--sources", "--openapi", "spec/api.json", "--deny-unknown"]);
    assert_eq!(text.status.code(), Some(1));
    assert!(text.stdout.is_empty());
    assert!(String::from_utf8_lossy(&text.stderr).contains("--deny-unknown"));
    p.write("spec/missing.yml", PATH_ITEM);
    assert_eq!(run(&[&api[..], &["--deny-unknown"]].concat()).status.code(), Some(0));
    p.write("dim.config", include_str!("../../docs/examples/symbols/dim.config"));
    p.write(
        "main.dim",
        r#"dim "0.6";
system shop "Shop" {
  container api "API" {
    role service;
    paradigm procedural;
    component orders "Orders" {
      description "Order management.";
      function count "count()" {
        description "Counts orders.";
        source { root shopRepo; path "lib.ts"; }
        param paid: bool;
        returns int;
      }
    }
  }
}"#,
    );
    p.write("lib.ts", "export function count(paid: any): number { return 0; }");
    assert_policy(&["--sources", "--root", "shopRepo=.", "--symbols", "--json"], "symbols");
}
