//! Bundle local documents once. Keep references as pointers so sharing and cycles
//! do not expand the input. The contract checker limits each resolution chain.
use serde_json::Value;
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Component, Path, PathBuf};

const MAX_FILES: usize = 64;
const MAX_BYTES: usize = 32 * 1024 * 1024;

fn read(path: &Path, budget: &mut usize) -> Result<Value, String> {
    let meta = fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    if !meta.is_file() {
        return Err("expected a regular file".into());
    }
    if meta.len() > *budget as u64 {
        return Err("OpenAPI input exceeds the 32 MiB limit".into());
    }
    let mut bytes = Vec::new();
    let result = File::open(path).and_then(|file| file.take(*budget as u64 + 1).read_to_end(&mut bytes));
    *budget = budget
        .checked_sub(bytes.len())
        .ok_or("OpenAPI input exceeds the 32 MiB limit")?;
    result.map_err(|e| e.to_string())?;
    let extension = path.extension().and_then(|ext| ext.to_str()).unwrap_or_default();
    if extension.eq_ignore_ascii_case("yaml") || extension.eq_ignore_ascii_case("yml") {
        // Use a YAML value first to reject duplicate keys and preserve numeric
        // response status keys when converting to JSON object names.
        let doc: serde_norway::Value = serde_norway::from_slice(&bytes).map_err(|e| format!("invalid YAML: {e}"))?;
        serde_json::to_value(doc).map_err(|e| format!("invalid YAML: {e}"))
    } else {
        serde_json::from_slice(&bytes).map_err(|e| e.to_string())
    }
}

struct Bundle {
    root: PathBuf,
    key: String,
    paths: Vec<PathBuf>,
    ids: HashMap<PathBuf, usize>,
}

impl Bundle {
    // Walk lexical components before touching the filesystem. A nested file can
    // refer back to a sibling folder, but never climb above the entry folder.
    fn target(&mut self, origin: usize, name: &str) -> Option<usize> {
        if name.is_empty() {
            return Some(origin);
        }
        if name.contains([':', '?', '\\', '%', '\0']) {
            return None;
        }
        let mut relative = self.paths[origin].parent()?.to_owned();
        for part in Path::new(name).components() {
            match part {
                Component::Normal(part) => relative.push(part),
                Component::CurDir => {}
                Component::ParentDir if relative.pop() => {}
                _ => return None,
            }
        }
        if let Some(id) = self.ids.get(&relative) {
            return Some(*id);
        }
        let id = self.paths.len();
        if id > MAX_FILES {
            return None;
        }
        self.paths.push(relative.clone());
        self.ids.insert(relative, id);
        Some(id)
    }

    fn local_path(&self, id: usize) -> Option<PathBuf> {
        let mut path = self.root.clone();
        for part in &self.paths[id] {
            path.push(part);
            if fs::symlink_metadata(&path).ok()?.is_symlink() {
                return None;
            }
        }
        let path = path.canonicalize().ok()?;
        path.starts_with(&self.root).then_some(path)
    }

    fn pointer(&mut self, origin: usize, reference: &str) -> Option<String> {
        let (name, pointer) = reference.split_once('#').unwrap_or((reference, ""));
        if (!pointer.is_empty() && !pointer.starts_with('/'))
            || pointer.contains(['%', '#'])
            || pointer.split('~').skip(1).any(|s| !s.starts_with(['0', '1']))
        {
            return None;
        }
        let id = self.target(origin, name)?;
        if id == 0 {
            // The private bundle must never make a broken input pointer valid.
            if pointer.split('/').nth(1) == Some(self.key.as_str()) {
                return None;
            }
            Some(format!("#{pointer}"))
        } else {
            Some(format!("#/{}/{id}{pointer}", self.key))
        }
    }

    fn rewrite(&mut self, origin: usize, doc: &mut Value) {
        let mut pending = vec![doc];
        while let Some(node) = pending.pop() {
            match node {
                Value::Object(map) => {
                    if let Some(value) = map.get_mut("$ref") {
                        *value = value
                            .as_str()
                            .and_then(|s| self.pointer(origin, s))
                            .map_or(Value::Null, Value::String);
                    }
                    pending.extend(map.values_mut());
                }
                Value::Array(items) => pending.extend(items),
                _ => {}
            }
        }
    }
}

pub(super) fn load(path: &Path) -> Result<Value, String> {
    let mut budget = MAX_BYTES;
    let mut doc = read(path, &mut budget)?;
    if !doc.is_object() {
        return Err("expected an OpenAPI object".into());
    }
    let mut key = "x-dim-files".to_owned();
    while doc.get(&key).is_some() {
        key.push('_');
    }
    let absolute = path.canonicalize().map_err(|e| e.to_string())?;
    let entry = PathBuf::from(absolute.file_name().ok_or("missing entry file name")?);
    let mut bundle = Bundle {
        root: absolute.parent().ok_or("missing entry folder")?.to_owned(),
        key,
        paths: vec![entry.clone()],
        ids: HashMap::from([(entry, 0)]),
    };
    bundle.rewrite(0, &mut doc);
    let mut files = serde_json::Map::new();
    let mut id = 1;
    while id < bundle.paths.len() {
        if let Some(path) = bundle.local_path(id)
            && let Ok(mut file) = read(&path, &mut budget)
            && !file.is_null()
        {
            bundle.rewrite(id, &mut file);
            files.insert(id.to_string(), file);
        }
        id += 1;
    }
    if !files.is_empty() {
        doc[bundle.key] = Value::Object(files);
    }
    Ok(doc)
}
