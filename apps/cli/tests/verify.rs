use std::{fs, path::PathBuf, process::Command};

struct Project(PathBuf);
impl Project {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("dim-verify-{name}-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let p = Self(dir);
        fs::create_dir(p.0.join("proofs")).unwrap();
        let example = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../docs/examples/lean");
        for file in [
            "main.dim",
            "verification.dim",
            "dim.config",
            "lean-toolchain",
            "proofs/Shop.lean",
            "proofs/Refunds.lean",
        ] {
            fs::copy(example.join(file), p.0.join(file)).unwrap();
        }
        p
    }
    fn run(&self, args: &[&str], code: i32) -> String {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_dim"));
        cmd.current_dir(&self.0).args(args);
        if std::env::var_os("DIM_TEST_LEAN").is_none() {
            cmd.env("PATH", "");
        }
        let out = cmd.output().unwrap();
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(out.status.code(), Some(code), "{args:?}: {text}");
        text
    }
    fn write(&self, path: &str, body: &str) {
        fs::write(self.0.join(path), body).unwrap()
    }
}
impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn split_bindings_are_optional_and_visible_without_lean() {
    let p = Project::new("bindings");
    p.run(&["check", "verification.dim"], 0);
    p.run(&["fmt", "--check", "verification.dim"], 0);
    assert!(p.run(&["verify", "main.dim"], 0).contains("No Lean bindings"));
    let list = p.run(
        &["verify", "verification.dim", "--list", "--scope", "shop.api.payment"],
        0,
    );
    assert_eq!(list, "shop.api.payment.refunds -> proofs/Refunds.lean\n");
    p.run(&["verify", "verification.dim", "--scope", "shop.ap"], 2);
    p.run(&["verify", "verification.dim", "--list", "--export-lean"], 2);
    let json: serde_json::Value = serde_json::from_str(&p.run(&["parse", "verification.dim"], 0)).unwrap();
    assert_eq!(json["elements"][0]["verify"]["lean"], "proofs/Shop.lean");
    assert!(json["elements"][1].get("verify").is_none());
    assert!(
        p.run(&["diff", "main.dim", "verification.dim"], 0)
            .contains("proofs/Refunds.lean")
    );
    assert!(
        p.run(&["render", "verification.dim", "-o", "-"], 0)
            .contains("proofs/Shop.lean")
    );
    let export = p.run(&["verify", "verification.dim", "--export-lean"], 0);
    assert!(export.contains(r#"("persist", "shop.api", "write", "shop.db")"#));
    assert_eq!(export, p.run(&["verify", "main.dim", "--export-lean"], 0));
    if std::env::var_os("DIM_TEST_LEAN").is_none() {
        assert!(
            p.run(&["verify", "verification.dim"], 1)
                .contains("cannot prepare Lean")
        );
    }
    fs::remove_file(p.0.join("proofs/Refunds.lean")).unwrap();
    p.run(&["check", "verification.dim"], 0);
    assert!(
        p.run(&["verify", "verification.dim", "--scope", "shop.api"], 1)
            .contains("proofs/Refunds.lean")
    );
}

#[test]
fn inline_bindings_and_invalid_declarations() {
    let p = Project::new("validation");
    p.write(
        "main.dim",
        r#"dim "0.6"; system verify "Verify" { verify lean "Check.lean"; }"#,
    );
    assert_eq!(p.run(&["verify", "main.dim", "--list"], 0), "verify -> Check.lean\n");
    for prop in [
        r#"verify "a.lean";"#,
        r#"verify other "a.lean";"#,
        r#"verify lean "../a.lean";"#,
        r#"verify lean "/a.lean";"#,
        r#"verify lean "a.txt";"#,
        r#"verify lean "a.lean"; verify lean "b.lean";"#,
    ] {
        p.write("main.dim", &format!(r#"dim "0.6"; system shop "Shop" {{ {prop} }}"#));
        p.run(&["check", "main.dim"], 1);
    }
}

#[cfg(unix)]
#[test]
fn symlink_outside_project_fails_before_running_lean() {
    let p = Project::new("outside");
    let other = Project::new("other");
    p.write(
        "main.dim",
        r#"dim "0.6"; system shop "Shop" { verify lean "Link.lean"; }"#,
    );
    std::os::unix::fs::symlink(other.0.join("proofs/Shop.lean"), p.0.join("Link.lean")).unwrap();
    assert!(p.run(&["verify", "main.dim"], 1).contains("inside the entry directory"));
}

#[test]
fn lean_rechecks_changed_model_and_proof() {
    if std::env::var_os("DIM_TEST_LEAN").is_none() {
        return;
    }
    let p = Project::new("real");
    let check = ["verify", "verification.dim"];
    let report = p.run(&check, 0);
    assert!(report.contains("checked shop (") && report.contains("checked shop.api.payment.refunds"));
    let model = fs::read_to_string(p.0.join("main.dim")).unwrap();
    p.write("main.dim", &model.replace("persist: shop.api", "persist: shop.web"));
    assert!(p.run(&check, 1).contains("failed shop ("));
    let scoped = ["verify", "verification.dim", "--scope", "shop.api"];
    p.run(&scoped, 0);
    p.write("proofs/Refunds.lean", "theorem placeholder : False := by sorry\n");
    assert!(p.run(&scoped, 1).contains("failed shop.api.payment.refunds"));
}

#[test]
fn json_reports_distinguish_listing_execution_and_failure() {
    let p = Project::new("reports");
    let report = |args: &[&str], code| {
        let text = p.run(args, code);
        let doc: serde_json::Value = serde_json::from_str(&text).unwrap_or_else(|_| panic!("{text}"));
        assert_eq!(doc["schemaVersion"], 1);
        assert_eq!(doc["command"], "verify");
        doc
    };
    let list = report(&["verify", "verification.dim", "--list", "--json"], 0);
    assert_eq!(list["summary"]["listed"], 2);
    assert_eq!(list["summary"]["checked"], 0);
    let proof = ["verify", "verification.dim", "--json"];
    if std::env::var_os("DIM_TEST_LEAN").is_some() {
        let checked = report(&proof, 0);
        assert_eq!(checked["summary"]["checked"], 2);
        let src = fs::read_to_string(p.0.join("main.dim")).unwrap();
        p.write("main.dim", &src.replace("data push string", "data push int"));
        let failed = report(&proof, 1);
        assert_eq!(failed["summary"]["failed"], 1);
        assert_eq!(failed["summary"]["checked"], 1);
        assert_eq!(failed["bindings"][0]["id"], "shop");
        assert!(failed["bindings"][0]["message"].as_str().unwrap().contains("error"));
    } else {
        let missing = report(&proof, 1);
        assert_eq!(missing["summary"]["unknown"], 2);
    }
    p.write("main.dim", "invalid");
    let invalid = report(&proof, 1);
    assert!(!invalid["diagnostics"].as_array().unwrap().is_empty());
    assert!(invalid["summary"].is_null());
}
