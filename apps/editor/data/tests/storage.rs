//! The project's reads and writes against a fake disk that answers the storage requests a host would.
use std::collections::{BTreeMap, BTreeSet};

use dim_editor_data::{project_for_tests, DimEditor, Kind, LOCAL_ROOT};
use exact_runner::{Answer, DataSource, Outcome, Store, Value};
use serde_json::{json, Value as Json};

#[derive(Default)]
struct Disk {
    files: BTreeMap<String, (String, f64)>,
    dirs: BTreeSet<String>,
    clock: f64,
}

impl Disk {
    fn put(&mut self, path: &str, text: &str) {
        self.clock += 1.0;
        self.files.insert(path.to_string(), (text.to_string(), self.clock));
    }

    fn stat(&self, path: &str) -> Json {
        if let Some((text, modified)) = self.files.get(path) {
            json!({ "size": text.len(), "isFile": true, "isDirectory": false, "modifiedMs": modified })
        } else if self.dirs.contains(path) {
            json!({ "size": 0, "isFile": false, "isDirectory": true, "modifiedMs": 0 })
        } else {
            json!({ "error": format!("document ENOENT: {path}") })
        }
    }

    fn serve(&mut self, payload: &[u8]) -> Outcome {
        let req: Json = serde_json::from_slice(payload).unwrap();
        let path = req["args"]["path"].as_str().unwrap().to_string();
        let parent = path.rsplit_once('/').map(|(p, _)| p.to_string()).unwrap_or_default();
        let out = match req["op"].as_str().unwrap() {
            "fs.stat" => self.stat(&path),
            "fs.readdir" if self.dirs.contains(&path) => {
                let prefix = format!("{path}/");
                let names: Vec<String> = self
                    .files
                    .keys()
                    .filter_map(|k| k.strip_prefix(&prefix))
                    .filter(|n| !n.contains('/'))
                    .map(str::to_string)
                    .collect();
                json!(names)
            }
            "fs.readdir" => json!({ "error": format!("document ENOENT: {path}") }),
            "fs.readFile" => match self.files.get(&path) {
                Some((text, _)) => json!({ "base64": exact_runner::agent::base64(text.as_bytes()) }),
                None => json!({ "error": format!("document ENOENT: {path}") }),
            },
            "fs.mkdir" => {
                self.dirs.insert(path);
                Json::Null
            }
            "fs.atomicWriteFile" => {
                let expect = &req["args"]["expect"];
                let now = self.stat(&path);
                if !self.dirs.contains(&parent) && !self.files.contains_key(&path) {
                    json!({ "error": format!("document ENOENT: {parent}") })
                } else if !expect.is_null()
                    && (now["modifiedMs"] != expect["modifiedMs"] || now["size"] != expect["size"])
                {
                    json!({ "error": format!("document ECHANGED: {path} changed on disk since it was read") })
                } else {
                    self.put(&path, req["args"]["text"].as_str().unwrap());
                    Json::Null
                }
            }
            "fs.rm" => match self.files.remove(&path) {
                Some(_) => Json::Null,
                None => json!({ "error": format!("document ENOENT: {path}") }),
            },
            op => panic!("unexpected {op}"),
        };
        Outcome::Storage(serde_json::to_vec(&out).unwrap())
    }
}

/// Ask `source` with `args`, answering every storage request from `disk`, until it answers.
fn ask(src: &mut DimEditor, disk: &mut Disk, source: &str, args: &[Value]) -> Value {
    let mut store = Store::default();
    let mut answer = src.answer(&mut store, source, args).unwrap();
    loop {
        match answer {
            Answer::Now(v) => return v,
            Answer::Later(req) => {
                let outcome = disk.serve(req.storage.as_ref().expect("a storage request"));
                answer = src.parse(&mut store, source, args, outcome).unwrap();
            }
        }
    }
}

fn s(v: &str) -> Value {
    Value::str(v)
}

/// The reply's (ok, message).
fn reply(v: &Value) -> (bool, String) {
    match v {
        Value::Record(fields) => (
            matches!(fields[0], Value::Bool(true)),
            fields[1].as_str().unwrap_or_default().to_string(),
        ),
        other => panic!("not a reply: {other:?}"),
    }
}

fn local_fixture() -> Disk {
    let mut disk = Disk::default();
    disk.dirs.insert("app:/data/proyek".into());
    disk.put("app:/data/proyek/main.dim", "import \"lain.dim\";\nperson a \"A\";\n");
    disk.put("app:/data/proyek/lain.dim", "system b \"B\";\n");
    disk.put("app:/data/proyek/catatan.txt", "bukan dim");
    disk
}

#[test]
fn load_cannot_accept_an_external_path() {
    let mut src = DimEditor::default();
    assert!(src.answer(&mut Store::default(), "load", &[s("doc:/1/kecil")]).is_err());
    assert!(!src.grants().contains("doc:/"));
}

#[test]
fn a_new_local_project_starts_with_the_example() {
    let (mut src, mut disk) = (DimEditor::default(), Disk::default());
    disk.dirs.insert("app:/data".into());
    ask(&mut src, &mut disk, "load", &[]);
    let p = project_for_tests(&src);
    assert_eq!(p.kind, Kind::Local);
    assert_eq!(p.entry, "main.dim");
    assert_eq!(p.files.len(), 4);
    assert!(disk.files.contains_key("app:/data/proyek/to-be.dim"));
    assert!(!p.unsaved());

    // Each edit is written at once.
    ask(
        &mut src,
        &mut disk,
        "putText",
        &[s("shop.dim"), s("system shop \"Toko\";")],
    );
    assert_eq!(disk.files["app:/data/proyek/shop.dim"].0, "system shop \"Toko\";");

    // A second launch reads what is there.
    let mut again = DimEditor::default();
    ask(&mut again, &mut disk, "load", &[]);
    assert_eq!(
        project_for_tests(&again).files["shop.dim"].text,
        "system shop \"Toko\";"
    );
}

#[test]
fn rename_delete_and_undo_reach_the_disk() {
    let (mut src, mut disk) = (DimEditor::default(), local_fixture());
    ask(&mut src, &mut disk, "load", &[]);

    let (ok, message) = reply(&ask(&mut src, &mut disk, "renameFile", &[s("lain.dim"), s("toko")]));
    assert!(ok, "{message}");
    assert!(!disk.files.contains_key("app:/data/proyek/lain.dim"));
    assert_eq!(disk.files["app:/data/proyek/toko.dim"].0, "system b \"B\";\n");
    assert!(disk.files["app:/data/proyek/main.dim"]
        .0
        .starts_with("import \"toko.dim\";"));

    let (ok, _) = reply(&ask(&mut src, &mut disk, "deleteFile", &[s("toko.dim")]));
    assert!(ok);
    assert!(!disk.files.contains_key("app:/data/proyek/toko.dim"));
    assert_eq!(disk.files["app:/data/proyek/main.dim"].0, "person a \"A\";\n");

    let (ok, _) = reply(&ask(&mut src, &mut disk, "undoLast", &[]));
    assert!(ok);
    assert_eq!(disk.files["app:/data/proyek/toko.dim"].0, "system b \"B\";\n");
    assert!(disk.files["app:/data/proyek/main.dim"]
        .0
        .starts_with("import \"toko.dim\";"));

    let (ok, message) = reply(&ask(&mut src, &mut disk, "deleteFile", &[s("main.dim")]));
    assert!(!ok && message.contains("main file"), "{message}");
}

#[test]
fn a_map_edit_preserves_invalid_typing_and_is_undoable() {
    let (mut src, mut disk) = (DimEditor::default(), local_fixture());
    ask(&mut src, &mut disk, "load", &[]);
    let edit = |src: &mut DimEditor, disk: &mut Disk, op: &str, a: &str, b: &str, c: &str| {
        reply(&ask(src, disk, "editMap", &[s(op), s(a), s(b), s(c)]))
    };

    // An edit writes through to local storage.
    let (ok, focus) = edit(&mut src, &mut disk, "add", "b", "container", "Gudang");
    assert!(ok, "{focus}");
    assert_eq!(focus, "b.gudang");
    let p = project_for_tests(&src);
    assert!(p.files["lain.dim"].text.contains("container gudang \"Gudang\";"));
    assert_eq!(disk.files["app:/data/proyek/lain.dim"].0, p.files["lain.dim"].text);

    // A wrong edit is refused, and says why.
    let (ok, message) = edit(&mut src, &mut disk, "add", "b", "person", "X");
    assert!(!ok && message.contains("person"), "{message}");

    // Typing that breaks another file: the edit is planned from the last text that compiled and carried
    // over, and the broken typing stays.
    ask(
        &mut src,
        &mut disk,
        "putText",
        &[
            s("main.dim"),
            s("import \"lain.dim\";\nperson a \"A\";\nsystem rusak {\n"),
        ],
    );
    let (ok, message) = edit(&mut src, &mut disk, "rename", "b", "Toko", "");
    assert!(ok, "{message}");
    let p = project_for_tests(&src);
    assert!(p.files["lain.dim"].text.starts_with("system b \"Toko\""));
    assert!(p.files["main.dim"].text.ends_with("system rusak {\n"));

    // Undo and redo both write through to local storage.
    let (ok, message) = reply(&ask(&mut src, &mut disk, "undoLast", &[]));
    assert!(ok, "{message}");
    assert!(project_for_tests(&src).files["lain.dim"]
        .text
        .starts_with("system b \"B\" {"));
    let (ok, _) = reply(&ask(&mut src, &mut disk, "redoLast", &[]));
    assert!(ok);
    assert!(project_for_tests(&src).files["lain.dim"]
        .text
        .starts_with("system b \"Toko\""));
    assert_eq!(
        disk.files["app:/data/proyek/lain.dim"].0,
        project_for_tests(&src).files["lain.dim"].text
    );
}

#[test]
fn a_map_edit_in_the_local_project_is_written_at_once() {
    let (mut src, mut disk) = (DimEditor::default(), Disk::default());
    ask(&mut src, &mut disk, "load", &[]);
    let (ok, focus) = reply(&ask(
        &mut src,
        &mut disk,
        "editMap",
        &[s("delete"), s("shop.reports"), s(""), s("")],
    ));
    assert!(ok, "{focus}");
    let shop = &disk.files[&format!("{LOCAL_ROOT}/shop.dim")].0;
    assert!(!shop.contains("Laporan Harian"), "{shop}");
    let (ok, _) = reply(&ask(&mut src, &mut disk, "undoLast", &[]));
    assert!(ok);
    assert!(disk.files[&format!("{LOCAL_ROOT}/shop.dim")]
        .0
        .contains("Laporan Harian"));
}

#[test]
fn a_type_rename_updates_two_files_and_one_undo_restores_both() {
    let main =
        "dim \"0.5\";\nimport \"types.dim\";\nextend shop.api.orders { code find { returns \"Option<Order>\"; } }\n";
    let types = "system shop { container api { component orders { code order \"Order\" { form struct } } } }\n";
    let (mut src, mut disk) = (DimEditor::default(), Disk::default());
    disk.dirs.insert(LOCAL_ROOT.into());
    let main_path = format!("{LOCAL_ROOT}/main.dim");
    let type_path = format!("{LOCAL_ROOT}/types.dim");
    disk.put(&main_path, main);
    disk.put(&type_path, types);
    ask(&mut src, &mut disk, "load", &[]);
    let (ok, reason) = reply(&ask(
        &mut src,
        &mut disk,
        "editMap",
        &[s("rename"), s("shop.api.orders.order"), s("Purchase"), s("")],
    ));
    assert!(ok, "{reason}");
    assert!(disk.files[&type_path].0.contains("\"Purchase\""));
    assert!(disk.files[&main_path].0.contains("Option<Purchase>"));

    let (ok, reason) = reply(&ask(&mut src, &mut disk, "undoLast", &[]));
    assert!(ok, "{reason}");
    assert_eq!(disk.files[&main_path].0, main);
    assert_eq!(disk.files[&type_path].0, types);
}
