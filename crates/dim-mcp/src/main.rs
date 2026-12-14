//! Line-delimited MCP over stdio. Only the launcher chooses the project.
mod query;

use dim::load::Loader;
use dim::model::Model;
use serde_json::{Value, json};
use std::io::{self, BufRead, Write};
use std::path::PathBuf;

struct Project {
    root: PathBuf,
    entry: String,
}

impl Loader for Project {
    fn load(&self, path: &str) -> Result<String, String> {
        let file = self.root.join(path).canonicalize().map_err(|e| e.to_string())?;
        if !file.starts_with(&self.root) || !file.is_file() {
            return Err("expected a file inside the project".into());
        }
        std::fs::read_to_string(file).map_err(|e| e.to_string())
    }
}

impl Project {
    fn compile(&self) -> Result<Model, String> {
        let text = self.load(&self.entry)?;
        let output = dim::compile_with(&self.entry, &text, self);
        let Some(model) = output.model else {
            return Err(output.render_diagnostics());
        };
        Ok(model)
    }
}

fn error(id: &Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}})
}

fn respond(project: &Project, line: &str) -> Option<Value> {
    let Ok(request) = serde_json::from_str::<Value>(line) else {
        return Some(error(&Value::Null, -32700, "Parse error"));
    };
    let id = &request["id"];
    let method = request["method"].as_str();
    if request["jsonrpc"] != "2.0"
        || method.is_none()
        || !(id.is_string() || id.is_i64() || id.is_u64() || request.get("id").is_none())
    {
        return Some(error(&Value::Null, -32600, "Invalid request"));
    }
    request.get("id")?; // Notifications never receive a response.
    let params = &request["params"];
    let invalid = || Some(error(id, -32602, "Invalid parameters"));
    if request.get("params").is_some() && !params.is_object() {
        return invalid();
    }
    let result = match method? {
        "initialize" => {
            let Some(version) = params["protocolVersion"].as_str() else {
                return invalid();
            };
            let negotiated = match version {
                "2024-11-05" | "2025-03-26" | "2025-06-18" => version,
                _ => "2025-11-25",
            };
            json!({"protocolVersion":negotiated,"capabilities":{"tools":{}},
                   "serverInfo":{"name":"dim-mcp","version":env!("CARGO_PKG_VERSION")}})
        }
        "ping" => json!({}),
        "tools/list" => json!({"tools":query::tools()}),
        "tools/call" => {
            let Some(name) = params["name"].as_str() else {
                return invalid();
            };
            let empty = json!({});
            let arguments = params.get("arguments").unwrap_or(&empty);
            let Some(args) = arguments.as_object() else {
                return invalid();
            };
            if let Err(message) = query::validate(name, args) {
                return Some(error(id, -32602, &message));
            }
            match project.compile().and_then(|m| query::run(&m, name, arguments)) {
                Ok(data) => json!({"content":[{"type":"text","text":data.to_string()}],"structuredContent":data}),
                Err(message) => json!({"isError":true,"content":[{"type":"text","text":message}]}),
            }
        }
        _ => return Some(error(id, -32601, "Method not found")),
    };
    Some(json!({"jsonrpc":"2.0","id":id,"result":result}))
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let usage = "Usage: dim-mcp <entry.dim>";
    let path = PathBuf::from(args.next().ok_or(usage)?);
    if args.next().is_some() || path.extension().is_none_or(|ext| ext != "dim") || !path.is_file() {
        return Err(usage.into());
    }
    let project = Project {
        root: path.parent().unwrap().join(".").canonicalize()?,
        entry: path.file_name().and_then(|n| n.to_str()).ok_or(usage)?.into(),
    };
    let mut out = io::stdout().lock();
    for line in io::stdin().lock().lines() {
        if let Some(reply) = respond(&project, &line?) {
            writeln!(out, "{reply}")?;
            out.flush()?;
        }
    }
    Ok(())
}

#[cfg(all(test, unix))]
#[test]
fn loader_rejects_parent_and_symlink_escape() {
    let temp = std::env::temp_dir().join(format!("dim-mcp-test-{}", std::process::id()));
    std::fs::create_dir(&temp).unwrap();
    let root = temp.join("project");
    std::fs::create_dir(&root).unwrap();
    std::fs::write(temp.join("outside.dim"), "outside").unwrap();
    std::os::unix::fs::symlink("../outside.dim", root.join("link.dim")).unwrap();
    let project = Project {
        root: root.canonicalize().unwrap(),
        entry: "main.dim".into(),
    };
    assert!(project.load("../outside.dim").is_err());
    assert!(project.load("link.dim").is_err());
    std::fs::remove_dir_all(temp).unwrap();
}
