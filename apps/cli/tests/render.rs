use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

const DIM: &str = env!("CARGO_BIN_EXE_dim");
const SHOP: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../docs/examples/shop/main.dim");

struct Project(PathBuf);

impl Project {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("dim-render-{}-{name}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let project = Self(dir);
        project.write("dim.config", "");
        project
    }

    fn write(&self, name: &str, body: &str) {
        fs::write(self.0.join(name), format!("dim \"{}\";\n{body}\n", dim::model::VERSION)).unwrap();
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn data(html: &str) -> serde_json::Value {
    let (_, rest) = html
        .split_once(r#"<script type="application/json" id="data">"#)
        .unwrap();
    serde_json::from_str(rest.split_once("</script>").unwrap().0).unwrap()
}

#[test]
fn stdout_contains_offline_sdk_levels_arrows_and_flows() {
    let output = Command::new(DIM).args(["render", SHOP, "-o", "-"]).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let html = String::from_utf8(output.stdout).unwrap();
    assert!(!html.contains("fetch(") && !html.contains("<script src"));
    let model = data(&html);
    let levels = model["levels"].as_array().unwrap();
    assert_eq!(levels.len(), 4);
    assert_eq!(levels[0]["map"]["boxes"].as_array().unwrap().len(), 3);
    assert!(levels[3]["map"]["boxes"].as_array().unwrap().len() > 3);
    assert!(levels[3]["map"]["edges"][0]["path"].as_str().unwrap().starts_with('M'));
    assert!(levels[3]["flows"][0]["detail"]["steps"][0]["route"].is_number());
}

#[test]
fn escapes_html_and_preserves_previous_export_on_failure() {
    let dir = Project::new("escape");
    let title = "</script><script>alert(1)</script>";
    dir.write(
        "main.dim",
        &format!(r#"person test "{title}" {{ description "Example."; }}"#),
    );
    let mut cmd = Command::new(DIM);
    cmd.current_dir(&dir.0).args(["render", "main.dim"]);
    let output = cmd.output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let file = dir.0.join("main.html");
    let html = fs::read_to_string(&file).unwrap();
    assert!(!html.contains(title));
    assert_eq!(data(&html)["levels"][0]["map"]["boxes"][0]["text"], title);
    assert!(!cmd.args(["--view", "absent"]).output().unwrap().status.success());
    assert_eq!(fs::read_to_string(file).unwrap(), html);
}

struct Server(Child);
impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn preview(dir: &Project, options: &[&str]) -> (Server, impl Fn(&str) -> String + use<>) {
    let mut server = Server(
        Command::new(DIM)
            .current_dir(&dir.0)
            .args(["dev", "main.dim", "--port", "0"])
            .args(options)
            .stderr(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let mut log = BufReader::new(server.0.stderr.as_mut().unwrap());
    let mut url = String::new();
    log.read_line(&mut url).unwrap();
    let address = url
        .trim()
        .strip_prefix("Preview: http://")
        .unwrap_or_else(|| panic!("{url}"))
        .trim_end_matches('/');
    assert!(address.starts_with("127.0.0.1:"));
    let address = address.to_owned();
    let get = move |path: &str| {
        let mut stream = TcpStream::connect(&address).unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        write!(stream, "GET {path} HTTP/1.1\r\nHost: {address}\r\n\r\n").unwrap();
        let mut text = String::new();
        stream.read_to_string(&mut text).unwrap();
        text.split_once("\r\n\r\n").unwrap().1.to_owned()
    };
    (server, get)
}

#[test]
fn dev_keeps_selected_environment_on_reload() {
    let dir = Project::new("deployment-dev");
    let model = r#"system shop "Shop" { container web "Website" { role app; } }
environment prod "Production" { node zone "Zone" { deploy ui shop.web { replicas 2; } } }"#;
    dir.write("main.dim", model);
    let (_server, get) = preview(&dir, &["--environment", "prod"]);
    let before = data(&get("/"));
    assert_eq!(before["environment"], "prod");
    assert_eq!(before["levels"][1]["map"]["boxes"][1]["replicas"], 2);
    dir.write("main.dim", &model.replace("replicas 2", "replicas 4"));
    let after = data(&get("/"));
    assert_eq!(after["levels"][1]["map"]["boxes"][1]["replicas"], 4);
}

#[test]
fn dev_tracks_imports_and_recovers_from_errors() {
    let dir = Project::new("dev");
    dir.write("main.dim", r#"import "people.dim";"#);
    let (_server, get) = preview(&dir, &[]);
    assert!(data(&get("/"))["error"].is_string());
    let before = get("/revision");
    dir.write("people.dim", r#"person buyer "Buyer" { description "Customer."; }"#);
    let after = get("/revision");
    assert_ne!(before, after);
    assert_eq!(after, get("/revision"));
    let html = get("/");
    assert!(html.contains("fetch('/revision')"));
    assert_eq!(data(&html)["levels"][0]["map"]["boxes"][0]["text"], "Buyer");
    dir.write("dim.config", "style kind person { background blue; }");
    assert_ne!(after, get("/revision"));
    assert_eq!(data(&get("/"))["levels"][0]["map"]["boxes"][0]["background"], "blue");
    assert_eq!(get("/main.dim"), "Not found");
}

#[test]
fn named_view_keeps_lifted_dependencies_and_limits_detail() {
    let dir = Project::new("view");
    dir.write(
        "main.dim",
        r#"
person buyer "Buyer";
person other "Outside view";
system shop "Shop" { container web "Website" { role app; } }
browse: buyer -> shop.web { op use; }
view summary "Summary" { focus buyer; dependencies; depth system; }
"#,
    );
    let output = Command::new(DIM)
        .current_dir(&dir.0)
        .args(["render", "main.dim", "--view", "summary", "-o", "-"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let html = String::from_utf8(output.stdout).unwrap();
    let model = data(&html);
    assert_eq!(model["levels"].as_array().unwrap().len(), 1);
    assert_eq!(model["levels"][0]["map"]["routes"][0]["to"], "Shop");
    assert!(!html.contains("Outside view") && !html.contains("Website"));
}

#[test]
fn component_view_opens_nested_components_without_exposing_code_siblings() {
    let dir = Project::new("nested");
    dir.write(
        "main.dim",
        r#"
person buyer "Buyer";
system shop "Shop" {
 container web "Web" {
  role app;
  paradigm procedural;
  component cart "Cart" {
   description "Cart.";
   component detail "Detail" { description "Contents."; }
   function load "Hidden code" { description "Loads."; }
  }
 }
}
visit: buyer -> shop.web.cart.detail { op use; }
loadCart: buyer -> shop.web.cart.load { op use; }
view overview "Overview" { focus buyer shop; depth component; }
"#,
    );
    let output = Command::new(DIM)
        .current_dir(&dir.0)
        .args(["render", "main.dim", "--view", "overview", "-o", "-"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let model = data(&String::from_utf8(output.stdout).unwrap());
    let levels = model["levels"].as_array().unwrap();
    assert_eq!(levels.len(), 3);
    let map = &levels[2]["map"];
    assert_eq!(map["boxes"].as_array().unwrap().len(), 5);
    assert_eq!(map["routes"][0]["to"], "Detail");
    assert_eq!(map["routes"][1]["to"], "Cart");
    assert!(map["edges"][1]["path"].is_string());
}

#[test]
fn deployment_export_preserves_placement_provenance_and_direction() {
    let output = Command::new(DIM)
        .args(["render", SHOP, "--environment", "production", "-o", "-"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let html = String::from_utf8(output.stdout).unwrap();
    let model = data(&html);
    assert_eq!(model["environment"], "production");
    let levels = model["levels"].as_array().unwrap();
    assert_eq!(levels.len(), 3);
    let nodes = &levels[1]["map"];
    let route = nodes["routes"]
        .as_array()
        .unwrap()
        .iter()
        .position(|row| row["fromId"] == "aws.cluster" && row["toId"] == "aws.rds")
        .unwrap();
    assert_eq!(
        nodes["routes"][route]["sources"],
        serde_json::json!(["insertOrder", "selectOrder", "recordRefund"])
    );
    assert_eq!(nodes["edges"][route]["directions"], serde_json::json!(["push", "pull"]));
    let full = &levels[2]["map"];
    assert!(
        full["boxes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|b| b["container"] == "shop.api" && b["replicas"] == 3)
    );
    assert!(
        full["routes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["sources"][0] == "infra:serveWeb")
    );
    assert!(!html.contains("fetch("));
}

#[test]
fn deployment_selection_rejects_conflicts_and_unknown_environments() {
    for (options, expected) in [
        (vec!["--environment", "missing"], "unknown environment"),
        (
            vec!["--environment", "production", "--view", "summary"],
            "choose only one",
        ),
        (
            vec!["--view", "summary", "--environment", "production"],
            "choose only one",
        ),
    ] {
        let output = Command::new(DIM)
            .args(["render", SHOP, "-o", "-"])
            .args(options)
            .output()
            .unwrap();
        assert!(!output.status.success());
        assert!(String::from_utf8_lossy(&output.stderr).contains(expected));
        assert!(output.stdout.is_empty());
    }
}
