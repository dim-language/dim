use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
};

fn dim(args: &[&str], code: i32) -> Output {
    let output = Command::new(env!("CARGO_BIN_EXE_dim")).args(args).output().unwrap();
    assert_eq!(
        output.status.code(),
        Some(code),
        "{args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    output
}

const SHOP: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../docs/examples/shop/main.dim");

#[test]
fn check_keeps_stdout_clean() {
    let silent = dim(&["check", SHOP], 0);
    assert!(silent.stdout.is_empty() && silent.stderr.is_empty());
    let verbose = dim(&["check", "-v", SHOP], 0);
    assert!(verbose.stdout.is_empty());
    let report = String::from_utf8(verbose.stderr).unwrap();
    for field in ["elements:", "relations:", "flows:", " ms"] {
        assert!(report.contains(field));
    }
}

#[test]
fn parse_streams_valid_json_with_optional_locations() {
    let pretty = dim(&["parse", SHOP], 0);
    let plain: serde_json::Value = serde_json::from_slice(&pretty.stdout).unwrap();
    assert!(plain.get("spans").is_none());
    let compact = dim(&["parse", SHOP, "--spans", "--compact"], 0);
    assert_eq!(compact.stdout.iter().filter(|&&c| c == b'\n').count(), 1);
    let mut located: serde_json::Value = serde_json::from_slice(&compact.stdout).unwrap();
    assert!(located.as_object_mut().unwrap().remove("spans").is_some());
    assert_eq!(plain, located);
}

#[test]
fn help_and_actionable_usage_errors() {
    for name in ["check", "parse", "fmt", "init"] {
        let help = dim(&[name, "--help"], 0);
        assert_eq!(help.stdout, dim(&["help", name], 0).stdout);
        assert!(String::from_utf8(help.stdout).unwrap().contains("Example:"));
    }
    for (args, hint) in [
        (vec!["check"], "missing <file.dim>"),
        (vec!["check", SHOP, "--root", "a=b"], "requires --sources"),
        (vec!["check", "--sources", "--root", "a="], "<id>=<folder>"),
        (vec!["fmt", "--check", "--write"], "choose only one"),
        (vec!["parse", "--span"], "unknown option"),
    ] {
        let out = dim(&args, 2);
        assert!(out.stdout.is_empty());
        assert!(String::from_utf8(out.stderr).unwrap().contains(hint));
    }
}

struct Temp(PathBuf);
impl Temp {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("dim-cli-{name}-{}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn check_validates_each_line_even_for_shared_files() {
    let dir = Temp::new("sources");
    let main = dir.0.join("main.dim");
    fs::write(
        dir.0.join("dim.config"),
        r#"dim "0.6";
root shopRepo { repo "https://github.com/acme/shop"; branch "main"; }"#,
    )
    .unwrap();
    fs::write(
        &main,
        r#"dim "0.6";
system first "First" { source { root shopRepo; path "file"; line 1; } }
system second "Second" { source { root shopRepo; path "file"; line 2; } }"#,
    )
    .unwrap();
    let root = format!("shopRepo={}", dir.0.display());
    let args = ["check", main.to_str().unwrap(), "--sources", "--root", &root];
    fs::write(dir.0.join("file"), "one\n").unwrap();
    let errors = String::from_utf8(dim(&args, 1).stderr).unwrap();
    assert!(errors.contains("second") && errors.contains("main.dim:3:") && errors.contains("failed: 1 error"));
    fs::write(dir.0.join("file"), "one\ntwo").unwrap();
    dim(&args, 0);
}

#[test]
fn init_preserves_config_and_fmt_handles_directories() {
    let dir = Temp::new("format");
    let folder = dir.0.to_str().unwrap();
    dim(&["init", folder], 0);
    dim(&["init", folder], 1);
    let file = dir.0.join("main.dim");
    dim(&["parse", file.to_str().unwrap()], 0);
    dim(&["parse", dir.0.join("missing.dim").to_str().unwrap()], 2);
    fs::write(&file, "dim \"0.6\";  ").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(&dir.0, dir.0.join("loop")).unwrap();
    dim(&["fmt", folder, "--check"], 1);
    dim(&["fmt", folder, "--write"], 0);
    dim(&["fmt", folder, "--check"], 0);
    assert_eq!(
        fs::read(&file).unwrap(),
        dim(&["fmt", file.to_str().unwrap()], 0).stdout
    );
    fs::write(&file, "dim {").unwrap();
    assert!(dim(&["parse", file.to_str().unwrap()], 1).stdout.is_empty());
}

#[test]
fn readme_starter_and_lint_exit_codes() {
    let dir = Temp::new("starter");
    let folder = dir.0.to_str().unwrap();
    dim(&["init", folder], 0);
    let main = dir.0.join("main.dim");
    let path = main.to_str().unwrap();
    let readme = include_str!("../../../README.md");
    let sample = readme.split_once("```dim\n").unwrap().1.split_once("```").unwrap().0;
    assert_eq!(fs::read_to_string(&main).unwrap(), sample);
    dim(&["check", path], 0);
    dim(&["fmt", folder, "--check"], 0);
    assert!(
        String::from_utf8(dim(&["lint", path], 0).stderr)
            .unwrap()
            .contains("W005")
    );
    dim(&["lint", path, "--strict"], 1);
    let dir = Temp::new("existing-main");
    fs::write(dir.0.join("main.dim"), "existing").unwrap();
    dim(&["init", dir.0.to_str().unwrap()], 0);
    assert_eq!(fs::read_to_string(dir.0.join("main.dim")).unwrap(), "existing");
}

#[test]
fn lint_settings_change_severity_without_changing_check() {
    let dir = Temp::new("lint");
    let config = dir.0.join("dim.config");
    let main = dir.0.join("main.dim");
    let file = main.to_str().unwrap();
    fs::write(&main, include_str!("../src/starter.dim")).unwrap();
    for (level, exit) in [("off", 0), ("warn", 0), ("error", 1)] {
        fs::write(&config, format!("dim \"0.6\";\nlint \"W005\" {level};\n")).unwrap();
        dim(&["check", file], 0);
        let result = dim(&["lint", file], exit);
        assert_eq!(result.stderr.is_empty(), level == "off");
        dim(&["lint", file, "--strict"], i32::from(level != "off"));
    }
    fs::write(&config, "dim \"0.6\"; lint \"W999\" warn;").unwrap();
    assert!(
        String::from_utf8(dim(&["check", file], 1).stderr)
            .unwrap()
            .contains("E108")
    );
}

#[test]
fn static_implementation_checks_are_opt_in() {
    let dir = Temp::new("implementation");
    let main = dir.0.join("main.dim");
    let api = dir.0.join("openapi.json");
    let file = dir.0.join("lib.rs");
    fs::write(
        dir.0.join("dim.config"),
        r#"dim "0.6";
root shopRepo { repo "https://github.com/acme/shop"; branch "main"; }"#,
    )
    .unwrap();
    fs::write(
        &main,
        r#"dim "0.6";
system shop "Shop" {
  container api "API" {
    role service;
    paradigm procedural;
    component orders "Orders" {
      description "Orders.";
      function count "count_orders()" {
        description "Counts orders.";
        source { root shopRepo; path "lib.rs"; line 1; }
        param paid: bool;
        returns int;
      }
      endpoint list "List" {
        description "List orders.";
        http get "/orders";
        query paid: bool;
        returns 200 int;
      }
    }
  }
}"#,
    )
    .unwrap();
    let root = format!("shopRepo={}", dir.0.display());
    let args = [
        "check",
        main.to_str().unwrap(),
        "--sources",
        "--root",
        &root,
        "--symbols",
        "--openapi",
        api.to_str().unwrap(),
    ];
    let contract = r#"{"openapi":"3.1.0","paths":{"/orders":{"get":{"parameters":[{"in":"query","name":"paid","required":true,"schema":{"type":"boolean"}}],"responses":{"200":{"description":"OK","content":{"application/json":{"schema":{"type":"integer"}}}}}}}}}"#;
    fs::write(&api, contract).unwrap();
    let valid = "pub fn count_orders(paid: bool) -> i32 { panic!() }";
    fs::write(&file, valid).unwrap();
    dim(&args, 0);
    for (code, expected) in [
        (valid.replace("count_orders", "renamed"), "missing top-level"),
        ("// absent".to_string(), "missing top-level"),
        (format!("\n{valid}"), "moved from line 1"),
        (valid.replace("bool", "String"), "incompatible signature"),
        (valid.replace("i32", "bool"), "incompatible signature"),
    ] {
        fs::write(&file, code).unwrap();
        dim(&args[..5], 0);
        let stderr = String::from_utf8(dim(&args, 1).stderr).unwrap();
        assert!(
            stderr.contains(expected) && stderr.contains("main.dim:8:") && stderr.contains("lib.rs"),
            "{stderr}"
        );
    }
    fs::write(&file, valid.replace("i32", "Custom")).unwrap();
    assert!(String::from_utf8(dim(&args, 0).stderr).unwrap().contains("unknown:"));
    fs::write(&file, valid).unwrap();
    for (before, after, expected) in [
        ("200", "201", "missing response"),
        ("integer", "string", "incompatible response"),
        ("boolean", "integer", "incompatible query"),
        ("get", "post", "missing get"),
    ] {
        fs::write(&api, contract.replace(before, after)).unwrap();
        let stderr = String::from_utf8(dim(&args, 1).stderr).unwrap();
        assert!(
            stderr.contains(expected) && stderr.contains("openapi.json#/paths/~1orders/get"),
            "{stderr}"
        );
    }
    fs::write(&api, "{}").unwrap();
    dim(&args, 2);
    dim(&["check", main.to_str().unwrap(), "--symbols"], 2);
}

#[test]
fn record_metadata_is_optional_and_round_trips() {
    let dir = Temp::new("field-meta");
    let main = dir.0.join("main.dim");
    fs::write(dir.0.join("dim.config"), "dim \"0.6\";").unwrap();
    fs::write(
        &main,
        r#"dim "0.6";
system erp "ERP" {
  container purchases "Purchases" {
    role service;
    paradigm procedural;
    component procurement "Procurement" {
      description "Records supplier orders.";
      record purchase "Purchase" {
        description "A purchase.";
        field supplier: string "Vendor" { meta { "generator": { "ref": "supplier", "scale": 2 } } }
        field note: string;
      }
    }
  }
}"#,
    )
    .unwrap();
    let path = main.to_str().unwrap();
    let parse = || serde_json::from_slice::<serde_json::Value>(&dim(&["parse", path], 0).stdout).unwrap();
    let original = parse();
    let fields = &original["elements"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["form"] == "record")
        .unwrap()["fields"];
    assert_eq!(
        fields[0]["meta"]["generator"],
        serde_json::json!({"ref":"supplier","scale":2})
    );
    assert_eq!(fields[0]["description"], "Vendor");
    assert!(fields[1].get("meta").is_none());
    dim(&["fmt", "--write", path], 0);
    dim(&["fmt", "--check", path], 0);
    assert_eq!(parse(), original);
}
