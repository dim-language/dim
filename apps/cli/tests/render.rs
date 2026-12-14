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

#[test]
fn dev_tracks_imports_and_recovers_from_errors() {
    let dir = Project::new("dev");
    dir.write("main.dim", r#"import "people.dim";"#);
    let mut server = Server(
        Command::new(DIM)
            .current_dir(&dir.0)
            .args(["dev", "main.dim", "--port", "0"])
            .stderr(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let mut log = BufReader::new(server.0.stderr.take().unwrap());
    let mut url = String::new();
    log.read_line(&mut url).unwrap();
    let address = url
        .trim()
        .strip_prefix("Preview: http://")
        .unwrap_or_else(|| panic!("{url}"))
        .trim_end_matches('/');
    assert!(address.starts_with("127.0.0.1:"));
    let get = |path: &str| {
        let mut stream = TcpStream::connect(address).unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        write!(stream, "GET {path} HTTP/1.1\r\nHost: {address}\r\n\r\n").unwrap();
        let mut text = String::new();
        stream.read_to_string(&mut text).unwrap();
        text.split_once("\r\n\r\n").unwrap().1.to_owned()
    };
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
