//! Synchronous JSON-RPC over stdio. Each request observes the last full document snapshot.
mod features;
mod project;

use project::Workspace;
use serde_json::{Value, json};
use std::io::{self, BufRead, Write};

fn read_message(reader: &mut impl BufRead) -> io::Result<Option<Value>> {
    let mut length = None;
    loop {
        let mut header = String::new();
        if reader.read_line(&mut header)? == 0 {
            return Ok(None);
        }
        if header.trim().is_empty() {
            break;
        }
        if let Some((name, value)) = header.split_once(':')
            && name.eq_ignore_ascii_case("Content-Length")
        {
            length = value.trim().parse::<usize>().ok();
        }
    }
    let len = length
        .filter(|n| *n <= 64 * 1024 * 1024)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "invalid Content-Length"))?;
    let mut bytes = vec![0; len];
    reader.read_exact(&mut bytes)?;
    Ok(Some(serde_json::from_slice(&bytes)?))
}

fn send(writer: &mut impl Write, value: Value) -> io::Result<()> {
    let text = value.to_string();
    write!(writer, "Content-Length: {}\r\n\r\n{text}", text.len())?;
    writer.flush()
}

fn initialize() -> Value {
    json!({
        "serverInfo":{"name":"dim-lsp","version":env!("CARGO_PKG_VERSION")},
        "capabilities":{
            "textDocumentSync":{"openClose":true,"change":1,"save":true},
            "completionProvider":{"triggerCharacters":["."]},
            "hoverProvider":true,"definitionProvider":true,"referencesProvider":true,
            "renameProvider":{"prepareProvider":true},
            "documentFormattingProvider":true,"codeActionProvider":{"codeActionKinds":["quickfix"]}
        }
    })
}

fn main() -> io::Result<()> {
    let mut reader = io::stdin().lock();
    let mut writer = io::stdout().lock();
    let mut workspace = Workspace::default();
    let mut initialized = false;
    let mut shutdown = false;
    while let Some(message) = read_message(&mut reader)? {
        let Some(method) = message["method"].as_str() else {
            continue;
        };
        let params = &message["params"];
        if method == "exit" {
            std::process::exit(if shutdown { 0 } else { 1 });
        }
        let Some(id) = message.get("id") else {
            if initialized && !shutdown && workspace.update(method, params) {
                for notification in workspace.diagnostics() {
                    send(&mut writer, notification)?;
                }
            }
            continue;
        };
        let result = match method {
            "initialize" if !initialized => {
                initialized = true;
                Ok(initialize())
            }
            _ if !initialized => Err((-32002, "Server not initialized")),
            _ if shutdown || method == "initialize" => Err((-32600, "Invalid server state")),
            "shutdown" => {
                shutdown = true;
                Ok(Value::Null)
            }
            _ => workspace.request(method, params),
        };
        let response = match result {
            Ok(result) => json!({"jsonrpc":"2.0","id":id,"result":result}),
            Err((code, message)) => json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}}),
        };
        send(&mut writer, response)?;
    }
    Ok(())
}
