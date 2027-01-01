use dim::load::{FsLoader, Loader};
use std::cell::RefCell;
use std::collections::HashMap;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::time::Duration;

// Track failed reads too, so creating a missing import or dim.config refreshes the page.
struct Inputs {
    disk: FsLoader,
    files: RefCell<HashMap<String, Result<String, String>>>,
}

impl Loader for Inputs {
    fn load(&self, path: &str) -> Result<String, String> {
        self.files
            .borrow_mut()
            .entry(path.into())
            .or_insert_with(|| self.disk.load(path))
            .clone()
    }
}

pub(super) fn serve(file: &Path, selection: super::Selection<'_>, port: u16) -> Result<(), String> {
    let server = TcpListener::bind(("127.0.0.1", port)).map_err(|e| format!("can't listen on port {port}: {e}"))?;
    let address = server.local_addr().map_err(|e| e.to_string())?.to_string();
    eprintln!("Preview: http://{address}/");
    let mut inputs = Inputs {
        disk: FsLoader {
            root: file.parent().unwrap_or(Path::new("")).into(),
        },
        files: RefCell::default(),
    };
    let mut revision = 0u64;
    let mut html = String::new();
    for stream in server.incoming() {
        let mut stream = stream.map_err(|e| e.to_string())?;
        let Ok(path) = request(&stream, &address) else { continue };
        if path != "/" && path != "/revision" {
            let _ = respond(&mut stream, "404 Not Found", "text/plain", "Not found");
            continue;
        }
        if revision == 0
            || inputs
                .files
                .borrow()
                .iter()
                .any(|(name, old)| inputs.disk.load(name) != *old)
        {
            inputs.files.get_mut().clear();
            let data = super::compile(file, selection, &inputs).unwrap_or_else(|error| {
                eprintln!("{error}");
                serde_json::json!({"error": error})
            });
            revision += 1;
            let live = include_str!("live.html").replace("REVISION", &revision.to_string());
            html = super::page(&data, &live);
        }
        if path == "/" {
            let _ = respond(&mut stream, "200 OK", "text/html", &html);
        } else {
            let _ = respond(&mut stream, "200 OK", "text/plain", &revision.to_string());
        }
    }
    Ok(())
}

fn request(stream: &TcpStream, address: &str) -> io::Result<String> {
    stream.set_read_timeout(Some(Duration::from_secs(1)))?;
    stream.set_write_timeout(Some(Duration::from_secs(3)))?;
    let mut lines = BufReader::new(stream.take(16384)).lines();
    let first = lines.next().transpose()?.unwrap_or_default();
    let mut host_ok = false;
    for line in lines {
        let line = line?;
        if line.is_empty() {
            break;
        }
        if let Some((key, value)) = line.split_once(':')
            && key.eq_ignore_ascii_case("host")
        {
            host_ok = value.trim() == address;
        }
    }
    match first.split_whitespace().collect::<Vec<_>>().as_slice() {
        ["GET", path, _] if host_ok => Ok(path.to_string()),
        _ => Ok(String::new()),
    }
}

fn respond(stream: &mut TcpStream, status: &str, mime: &str, body: &str) -> io::Result<()> {
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: {mime}; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}
