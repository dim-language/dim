//! The project's reads and writes against a fake disk that answers the storage requests a host would.
use std::collections::{BTreeMap, BTreeSet};

use dim_editor_data::{project_for_tests, Conflict, DimEditor, Kind, LOCAL_ROOT};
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

fn folder() -> Disk {
    let mut disk = Disk::default();
    disk.dirs.insert("doc:/1/kecil".into());
    disk.put("doc:/1/kecil/main.dim", "import \"lain.dim\";\nperson a \"A\";\n");
    disk.put("doc:/1/kecil/lain.dim", "system b \"B\";\n");
    disk.put("doc:/1/kecil/catatan.txt", "bukan dim");
    disk
}

#[test]
fn a_new_local_project_starts_with_the_example() {
    let (mut src, mut disk) = (DimEditor::default(), Disk::default());
    disk.dirs.insert("app:/data".into());
    ask(&mut src, &mut disk, "load", &[s(LOCAL_ROOT)]);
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
    ask(&mut again, &mut disk, "load", &[s(LOCAL_ROOT)]);
    assert_eq!(
        project_for_tests(&again).files["shop.dim"].text,
        "system shop \"Toko\";"
    );
}

#[test]
fn a_folder_saves_on_request_and_only_its_dim_files() {
    let (mut src, mut disk) = (DimEditor::default(), folder());
    ask(&mut src, &mut disk, "load", &[s("doc:/1/kecil")]);
    let p = project_for_tests(&src);
    assert_eq!(p.kind, Kind::Folder);
    assert_eq!(p.files.keys().collect::<Vec<_>>(), ["lain.dim", "main.dim"]);
    assert_eq!(p.name(), "kecil");

    ask(
        &mut src,
        &mut disk,
        "putText",
        &[s("lain.dim"), s("system b \"Baru\";\n")],
    );
    assert!(project_for_tests(&src).unsaved());
    assert_eq!(disk.files["doc:/1/kecil/lain.dim"].0, "system b \"B\";\n");
    let (ok, message) = reply(&ask(&mut src, &mut disk, "saveAll", &[]));
    assert!(ok, "{message}");
    assert_eq!(disk.files["doc:/1/kecil/lain.dim"].0, "system b \"Baru\";\n");
    assert!(!project_for_tests(&src).unsaved());
}

#[test]
fn a_change_on_disk_is_taken_or_kept_as_a_conflict() {
    let (mut src, mut disk) = (DimEditor::default(), folder());
    ask(&mut src, &mut disk, "load", &[s("doc:/1/kecil")]);

    // Without edits here, the disk's text is taken.
    disk.put("doc:/1/kecil/lain.dim", "system b \"Dari luar\";\n");
    ask(&mut src, &mut disk, "load", &[s("doc:/1/kecil")]);
    assert_eq!(
        project_for_tests(&src).files["lain.dim"].text,
        "system b \"Dari luar\";\n"
    );

    // With edits here, a save is refused and the disk's text waits as a conflict.
    ask(
        &mut src,
        &mut disk,
        "putText",
        &[s("lain.dim"), s("system b \"Punyaku\";\n")],
    );
    disk.put("doc:/1/kecil/lain.dim", "system b \"Lagi dari luar\";\n");
    let (ok, message) = reply(&ask(&mut src, &mut disk, "saveAll", &[]));
    assert!(!ok);
    assert!(message.contains("lain.dim"), "{message}");
    let f = &project_for_tests(&src).files["lain.dim"];
    assert_eq!(f.text, "system b \"Punyaku\";\n");
    assert_eq!(
        f.conflict,
        Some(Conflict::Changed("system b \"Lagi dari luar\";\n".into()))
    );

    // Keeping mine, the next save writes it over the disk's.
    ask(
        &mut src,
        &mut disk,
        "resolveConflict",
        &[s("lain.dim"), Value::Bool(true)],
    );
    let (ok, message) = reply(&ask(&mut src, &mut disk, "saveAll", &[]));
    assert!(ok, "{message}");
    assert_eq!(disk.files["doc:/1/kecil/lain.dim"].0, "system b \"Punyaku\";\n");
}

#[test]
fn rename_delete_and_undo_reach_the_disk() {
    let (mut src, mut disk) = (DimEditor::default(), folder());
    ask(&mut src, &mut disk, "load", &[s("doc:/1/kecil")]);

    let (ok, message) = reply(&ask(&mut src, &mut disk, "renameFile", &[s("lain.dim"), s("toko")]));
    assert!(ok, "{message}");
    assert!(!disk.files.contains_key("doc:/1/kecil/lain.dim"));
    assert_eq!(disk.files["doc:/1/kecil/toko.dim"].0, "system b \"B\";\n");
    assert!(disk.files["doc:/1/kecil/main.dim"]
        .0
        .starts_with("import \"toko.dim\";"));

    let (ok, _) = reply(&ask(&mut src, &mut disk, "deleteFile", &[s("toko.dim")]));
    assert!(ok);
    assert!(!disk.files.contains_key("doc:/1/kecil/toko.dim"));
    assert_eq!(disk.files["doc:/1/kecil/main.dim"].0, "person a \"A\";\n");

    let (ok, _) = reply(&ask(&mut src, &mut disk, "undoLast", &[]));
    assert!(ok);
    assert_eq!(disk.files["doc:/1/kecil/toko.dim"].0, "system b \"B\";\n");
    assert!(disk.files["doc:/1/kecil/main.dim"]
        .0
        .starts_with("import \"toko.dim\";"));

    let (ok, message) = reply(&ask(&mut src, &mut disk, "deleteFile", &[s("main.dim")]));
    assert!(!ok && message.contains("utama"), "{message}");
}

#[test]
fn a_new_file_in_a_folder_waits_for_save() {
    let (mut src, mut disk) = (DimEditor::default(), folder());
    ask(&mut src, &mut disk, "load", &[s("doc:/1/kecil")]);
    ask(&mut src, &mut disk, "addFile", &[]);
    assert!(!disk.files.contains_key("doc:/1/kecil/baru.dim"));
    assert!(project_for_tests(&src).files["main.dim"]
        .text
        .contains("import \"baru.dim\";"));
    reply(&ask(&mut src, &mut disk, "saveAll", &[]));
    assert_eq!(disk.files["doc:/1/kecil/baru.dim"].0, "");
    assert!(disk.files["doc:/1/kecil/main.dim"].0.contains("import \"baru.dim\";"));
}

#[test]
fn a_file_alone_and_a_root_that_will_not_open() {
    let (mut src, mut disk) = (DimEditor::default(), folder());
    disk.put("doc:/2/main.dim", "person a \"A\";\n");
    ask(&mut src, &mut disk, "load", &[s("doc:/2/main.dim")]);
    let p = project_for_tests(&src);
    assert_eq!((p.kind, p.entry.as_str()), (Kind::Single, "main.dim"));
    ask(&mut src, &mut disk, "putText", &[s("main.dim"), s("person b \"B\";\n")]);
    reply(&ask(&mut src, &mut disk, "saveAll", &[]));
    assert_eq!(disk.files["doc:/2/main.dim"].0, "person b \"B\";\n");

    disk.dirs.insert("app:/data".into());
    ask(&mut src, &mut disk, "load", &[s("doc:/9/hilang")]);
    let p = project_for_tests(&src);
    assert_eq!(p.kind, Kind::Local);
    assert!(p.message.contains("hilang"), "{}", p.message);
}

#[test]
fn a_map_edit_is_typing_saved_with_the_rest_and_undoable() {
    let (mut src, mut disk) = (DimEditor::default(), folder());
    ask(&mut src, &mut disk, "load", &[s("doc:/1/kecil")]);
    let edit = |src: &mut DimEditor, disk: &mut Disk, op: &str, a: &str, b: &str, c: &str| {
        reply(&ask(src, disk, "editMap", &[s(op), s(a), s(b), s(c)]))
    };

    // In a folder, an edit waits for ⌘S like typing.
    let (ok, focus) = edit(&mut src, &mut disk, "add", "b", "container", "Gudang");
    assert!(ok, "{focus}");
    assert_eq!(focus, "b.gudang");
    let p = project_for_tests(&src);
    assert!(p.files["lain.dim"].text.contains("container gudang \"Gudang\";"));
    assert!(p.files["lain.dim"].dirty());
    assert_eq!(disk.files["doc:/1/kecil/lain.dim"].0, "system b \"B\";\n");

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

    // Undo goes back one edit at a time, in memory; ⌘S then writes what is there.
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
    assert_eq!(disk.files["doc:/1/kecil/lain.dim"].0, "system b \"B\";\n");
}

#[test]
fn a_map_edit_in_the_local_project_is_written_at_once() {
    let (mut src, mut disk) = (DimEditor::default(), Disk::default());
    ask(&mut src, &mut disk, "load", &[s(LOCAL_ROOT)]);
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
