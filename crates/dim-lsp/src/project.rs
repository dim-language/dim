use dim::{
    compile_with,
    load::{CONFIG_FILE, Loader},
    model::VERSION,
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};
use url::Url;

use crate::features::{Index, range};

fn path(uri: &str) -> Option<String> {
    let file = Url::parse(uri).ok()?.to_file_path().ok()?;
    let name = file.to_str()?;
    Some(if cfg!(windows) {
        name.replace('\\', "/")
    } else {
        name.to_owned()
    })
}

struct Document {
    uri: String,
    text: String,
}

#[derive(Default)]
pub struct Workspace {
    open: BTreeMap<String, Document>,
    projects: Vec<Index>,
    published: BTreeSet<String>,
}

impl Loader for Workspace {
    fn load(&self, name: &str) -> Result<String, String> {
        if let Some(doc) = self.open.get(name) {
            return Ok(doc.text.clone());
        }
        std::fs::read_to_string(name).map_err(|e| e.to_string())
    }
}

impl Workspace {
    fn uri(&self, name: &str) -> String {
        self.open
            .get(name)
            .map(|d| d.uri.clone())
            .unwrap_or_else(|| Url::from_file_path(name).expect("absolute project path").into())
    }

    pub fn update(&mut self, method: &str, params: &Value) -> bool {
        if method == "workspace/didChangeWatchedFiles" {
            return true;
        }
        let doc = &params["textDocument"];
        let Some(uri) = doc["uri"].as_str() else { return false };
        let Some(name) = path(uri) else { return false };
        match method {
            "textDocument/didOpen" | "textDocument/didChange" => {
                let change = if method == "textDocument/didOpen" {
                    doc
                } else {
                    &params["contentChanges"][0]
                };
                let Some(text) = change["text"].as_str() else {
                    return false;
                };
                self.open.insert(
                    name,
                    Document {
                        uri: uri.to_owned(),
                        text: text.to_owned(),
                    },
                );
            }
            "textDocument/didClose" => {
                self.open.remove(&name);
            }
            "textDocument/didSave" => {}
            _ => return false,
        }
        true
    }

    pub fn diagnostics(&mut self) -> Vec<Value> {
        // Prefer an open importer over treating its fragments as standalone entry points.
        let mut projects: Vec<_> = self
            .open
            .iter()
            .filter(|(name, _)| !Path::new(name).ends_with(CONFIG_FILE))
            .map(|(name, doc)| compile_with(name, &doc.text, self))
            .collect();
        projects.sort_by_key(|out| std::cmp::Reverse(out.files.len()));
        let mut covered = BTreeSet::new();
        projects.retain(|out| {
            if covered.contains(&out.files[0].name) {
                return false;
            }
            covered.extend(out.files.iter().map(|f| f.name.clone()));
            true
        });
        for name in self.open.keys().filter(|n| !covered.contains(*n)) {
            // A standalone config needs a minimal entry file for the SDK's config checks.
            let entry = dim::load::join_path(name, ".dim-lsp.dim");
            projects.push(compile_with(&entry, &format!("dim \"{VERSION}\";"), self));
        }
        self.projects = projects
            .into_iter()
            .map(|out| {
                let uris = out.files.iter().map(|file| self.uri(&file.name)).collect();
                Index::new(out, uris)
            })
            .collect();
        let mut by_uri: BTreeMap<String, Vec<Value>> = BTreeMap::new();
        for doc in self.open.values() {
            by_uri.entry(doc.uri.clone()).or_default();
        }
        for project in &self.projects {
            let out = &project.out;
            for d in &out.diagnostics {
                let file = &out.files[d.span.file as usize];
                let diagnostics = by_uri.entry(self.uri(&file.name)).or_default();
                let diagnostic = json!({"source":"dim","severity":1,"code":d.code,"message":d.message,
                    "range":range(&file.text,d.span.start,d.span.end)});
                if !diagnostics.contains(&diagnostic) {
                    diagnostics.push(diagnostic);
                }
            }
        }
        let previous = std::mem::replace(&mut self.published, by_uri.keys().cloned().collect());
        for uri in previous {
            by_uri.entry(uri).or_default();
        }
        by_uri
            .into_iter()
            .map(|(uri, diagnostics)| {
                json!({"jsonrpc":"2.0","method":"textDocument/publishDiagnostics",
            "params":{"uri":uri,"diagnostics":diagnostics}})
            })
            .collect()
    }

    pub fn request(&self, method: &str, params: &Value) -> Result<Value, (i32, &'static str)> {
        let uri = params["textDocument"]["uri"]
            .as_str()
            .ok_or((-32601, "Unknown method"))?;
        let name = path(uri).ok_or((-32602, "Expected file URI"))?;
        let (index, file) = self
            .projects
            .iter()
            .find_map(|index| index.out.files.iter().position(|f| f.name == name).map(|i| (index, i)))
            .ok_or((-32602, "Document is not open"))?;
        let result = index.request(method, file as u32, params)?;
        if method == "textDocument/rename"
            && let Some(changes) = result["changes"].as_object()
        {
            // A rename triggered on a reference may still edit a shared dependency.
            for other in self.projects.iter().filter(|other| !std::ptr::eq(*other, index)) {
                if other.uris.iter().any(|uri| changes.contains_key(uri)) {
                    return Err((-32602, "Shared declaration has multiple open entry points"));
                }
            }
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standalone_config_uses_unsaved_text() {
        let mut workspace = Workspace::default();
        let uri = Url::from_file_path(std::env::temp_dir().join("dim.config"))
            .unwrap()
            .to_string();
        let doc = json!({"textDocument":{"uri":uri,"text":"dim \"0.1\";"}});
        assert!(workspace.update("textDocument/didOpen", &doc));
        let messages = workspace.diagnostics();
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0]["params"]["uri"], uri);
        assert_eq!(messages[0]["params"]["diagnostics"][0]["code"], "E006");
    }
}
